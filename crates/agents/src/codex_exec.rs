//! Codex where Savrion can't stand beside it: on another computer of the user, and in the cloud of OpenAI. Its other
//! drivers ask us before each step through a door on this computer, and nothing there can reach that. This one uses
//! `codex exec --json`, which Codex documents for programs: one process for each message, and a line for all it does.
//! It never asks anything, so "Ask me" isn't possible, and a step is only told when it already runs.
//!
//! The cloud is `codex exec --cloud`, from Codex 0.175 on. It takes the code from GitHub, not from this computer, and Stop
//! only ends our watching: Codex has no command that stops it there.

use crate::job::{Job, command};
use crate::there::{self, Spot, There, other};
use crate::*;
use serde_json::Value;
use std::collections::{HashMap, VecDeque};
use std::path::Path;
use std::process::Stdio;
use std::time::Instant;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, ChildStdout};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

const AGENT: &str = "Codex";
const PLAN: &str = "Only look, and make a plan. Don't change anything yet.";
/// The most of an output that goes into the chat file, as for the other agents.
const SHOWN: usize = 4000;
/// Above this a message of Codex isn't a line of text anymore.
const LONGEST: u64 = 64 << 20;

fn text(v: &Value) -> &str {
    v.as_str().unwrap_or_default()
}

/// Starts nothing yet: that happens with the first message.
pub(crate) fn start(how: Start, spot: Spot) -> Result<Session, Problem> {
    if matches!(spot, Spot::There(_)) && how.setting == Setting::AskMe {
        return Err(asks());
    }
    if how.resume.as_deref().is_some_and(|id| !is_chat(id)) {
        return Err(problem(
            ProblemKind::ChatLost,
            "Savrion can't find this chat of Codex anymore.",
            None,
        ));
    }
    let (tx, commands) = unbounded_channel();
    let (out, out_rx) = unbounded_channel();
    let name = match &spot {
        Spot::There(there) => there.name.clone(),
        Spot::Cloud { .. } => "the cloud".into(),
    };
    let elsewhere = matches!(spot, Spot::There(_));
    let driver = Driver {
        out,
        chat: how.resume.clone(),
        how,
        spot,
        waiting: VecDeque::new(),
    };
    tokio::spawn(driver.run(commands));
    let rx = if elsewhere {
        there::pass_on(out_rx, name, AGENT)
    } else {
        out_rx
    };
    Ok(Session { tx, rx })
}

fn asks() -> Problem {
    other(
        "Codex can't ask you before a step when it works on another computer. Choose Plan first, Automatic or Full access.",
        None,
    )
}

/// The number of a chat, as Codex makes them. It becomes an argument, so nothing else is taken.
fn is_chat(id: &str) -> bool {
    id.len() == 36 && id.chars().all(|c| c.is_ascii_hexdigit() || c == '-') && !id.starts_with('-')
}

struct Driver {
    out: UnboundedSender<Out>,
    how: Start,
    spot: Spot,
    chat: Option<String>,
    waiting: VecDeque<(Id, String, Vec<PathBuf>)>,
}

/// The process of one message.
struct Run {
    child: Child,
    job: Arc<Job>,
    out: BufReader<ChildStdout>,
    errors: tokio::task::JoinHandle<String>,
}

enum End {
    /// The turn is over, and the next message can go.
    Next,
    /// The engine let go, or it can't go on.
    Over(Option<Problem>),
}

impl Driver {
    fn emit(&self, out: Out) {
        let _ = self.out.send(out);
    }

    fn body(&self, body: Body) {
        self.emit(Out::Body { helper: None, body });
    }

    async fn run(mut self, mut commands: UnboundedReceiver<In>) {
        let problem = loop {
            let Some(next) = self.waiting.pop_front() else {
                match commands.recv().await {
                    None | Some(In::Close) => break None,
                    Some(what) => match self.hear(what) {
                        Ok(()) => continue,
                        Err(p) => break Some(p),
                    },
                }
            };
            match self.turn(next, &mut commands).await {
                End::Next => {}
                End::Over(problem) => break problem,
            }
        };
        for (id, ..) in self.waiting.drain(..) {
            let _ = self.out.send(Out::Dropped { id });
        }
        self.emit(Out::Gone { problem });
    }

    /// What can be done at any moment.
    fn hear(&mut self, what: In) -> Result<(), Problem> {
        match what {
            In::Send {
                id, text, files, ..
            } => self.waiting.push_back((id, text, files)),
            In::Drop { id } => {
                let before = self.waiting.len();
                self.waiting.retain(|(i, ..)| *i != id);
                if self.waiting.len() < before {
                    self.emit(Out::Dropped { id });
                }
            }
            In::Set {
                setting,
                model,
                effort,
            } => {
                let there = matches!(self.spot, Spot::There(_));
                if there && setting == Some(Setting::AskMe) {
                    return Err(asks());
                }
                self.how.setting = setting.unwrap_or(self.how.setting);
                self.how.model = model.or(self.how.model.take());
                self.how.effort = effort.or(self.how.effort);
            }
            // It never asks anything, has no page and keeps no programs.
            _ => {}
        }
        Ok(())
    }

    async fn turn(
        &mut self,
        next: (Id, String, Vec<PathBuf>),
        commands: &mut UnboundedReceiver<In>,
    ) -> End {
        let (id, message, files) = next;
        // Getting there can take a minute, and Stop has to work in that time too.
        let mut held = vec![];
        let run = {
            let opening = self.begin(&message, &files);
            tokio::pin!(opening);
            loop {
                tokio::select! {
                    run = &mut opening => break Some(run),
                    what = commands.recv() => match what {
                        None | Some(In::Close) => return End::Over(None),
                        Some(In::Stop) => break None,
                        Some(what) => held.push(what),
                    }
                }
            }
        };
        for what in held {
            if let Err(p) = self.hear(what) {
                return End::Over(Some(p));
            }
        }
        let mut run = match run {
            Some(Ok(run)) => run,
            // Stopped before it began. What was set in that time counts for the next one.
            None => {
                self.emit(Out::Dropped { id });
                return End::Next;
            }
            Some(Err(problem)) => {
                self.emit(Out::Dropped { id });
                return End::Over(Some(problem));
            }
        };

        let mut said = Said::new(match &self.spot {
            Spot::There(there) => there.folder.clone(),
            Spot::Cloud { .. } => String::new(),
        });
        let mut read = false;
        let mut line = vec![];
        loop {
            tokio::select! {
                n = next_line(&mut run.out, &mut line) => {
                    if !n {
                        break;
                    }
                    let Ok(v) = serde_json::from_slice::<Value>(&line) else {
                        line.clear();
                        continue;
                    };
                    line.clear();
                    if v["type"] == "thread.started" && is_chat(text(&v["thread_id"])) {
                        self.chat = Some(text(&v["thread_id"]).into());
                        self.emit(Out::Session { id: text(&v["thread_id"]).into() });
                    }
                    if !read && v["type"] == "turn.started" {
                        read = true;
                        self.emit(Out::Read { id: id.clone() });
                    }
                    said.line(&v).into_iter().for_each(|b| self.body(b));
                }
                what = commands.recv() => match what {
                    None | Some(In::Close) => {
                        run.job.end();
                        return End::Over(None);
                    }
                    Some(In::Stop) => {
                        run.job.end();
                        if !read {
                            self.emit(Out::Dropped { id: id.clone() });
                        }
                        self.stopped(&mut said, read);
                        return End::Next;
                    }
                    Some(what) => if let Err(p) = self.hear(what) {
                        run.job.end();
                        return End::Over(Some(p));
                    }
                }
            }
        }
        let status = run.child.wait().await.ok();
        run.job.end();
        let errors = tokio::time::timeout(Duration::from_secs(1), run.errors).await;
        let errors = errors.ok().and_then(Result::ok).unwrap_or_default();
        let all_well = status.is_some_and(|s| s.success());
        if said.over && (all_well || said.problem.is_some()) {
            if let Some(end) = said.end() {
                self.body(end);
            }
            return End::Next;
        }
        if !read {
            self.emit(Out::Dropped { id });
        }
        said.shut().into_iter().for_each(|b| self.body(b));
        let why = said.problem.take().unwrap_or_else(|| self.why(&errors));
        End::Over(Some(why))
    }

    /// Ended by the user. What we can't end is said, because it can still change something.
    fn stopped(&self, said: &mut Said, read: bool) {
        said.shut().into_iter().for_each(|b| self.body(b));
        if !read {
            return;
        }
        let note = match &self.spot {
            Spot::Cloud { .. } => {
                "Savrion doesn't follow it anymore. Codex has no way to stop its cloud from here, so it may go on there. You \
                 can stop it on chatgpt.com/codex."
                    .to_string()
            }
            Spot::There(there) => format!("What already ran on {} may go on for a moment.", there.name),
        };
        self.body(Body::Note { text: note });
        self.body(Body::TurnStopped {
            ms: said.ms(),
            text: None,
        });
    }

    fn why(&self, errors: &str) -> Problem {
        let detail = Some(errors.trim().to_string()).filter(|e| !e.is_empty());
        match &self.spot {
            // `there::pass_on` says it with the name of the computer.
            Spot::There(_) => known(errors).unwrap_or_else(|| {
                problem(
                    ProblemKind::AgentCrashed,
                    "Codex stopped by itself.",
                    detail,
                )
            }),
            Spot::Cloud { .. } => cloud_words(errors),
        }
    }

    async fn begin(&self, message: &str, files: &[PathBuf]) -> Result<Run, Problem> {
        let mut words: Vec<String> = vec![];
        let mut pictures: Vec<&PathBuf> = vec![];
        for file in files {
            match (there::as_words(file), &self.spot) {
                (Some(text), _) => words.push(text),
                // Codex reads the picture here and sends it itself.
                (None, Spot::Cloud { .. }) if crate::chat::picture_block(file).is_some() => {
                    pictures.push(file)
                }
                (None, _) => words.push(there::stays(file)),
            }
        }
        if matches!(self.spot, Spot::There(_)) && self.how.setting == Setting::PlanFirst {
            words.push(PLAN.into());
        }
        words.push(message.into());
        let prompt = words.join("\n\n");
        match &self.spot {
            Spot::There(there) => self.begin_there(there, prompt).await,
            Spot::Cloud { folder } => self.begin_cloud(folder.as_deref(), &pictures, prompt).await,
        }
    }

    async fn begin_there(&self, there: &There, prompt: String) -> Result<Run, Problem> {
        let args = there_args(&self.how, self.chat.as_deref());
        let line = there::starts(there, &[], "codex", &args)?;
        let line = there::open(there, AGENT, line).await?;
        write(line.stdin, prompt);
        Ok(Run {
            child: line.child,
            job: line.job,
            out: line.out,
            errors: line.errors,
        })
    }

    async fn begin_cloud(
        &self,
        folder: Option<&Path>,
        pictures: &[&PathBuf],
        prompt: String,
    ) -> Result<Run, Problem> {
        let exe = crate::installed::find(AgentKind::Codex).ok_or_else(|| {
            let text = "Codex isn't installed on this computer, or it's too old.";
            problem(ProblemKind::AgentMissing, text, None)
        })?;
        let failed = |e: std::io::Error| other("Codex can't start here.", Some(e.to_string()));
        let mut c = command(exe);
        c.args(cloud_args(&self.how, self.chat.as_deref()));
        for picture in pictures {
            c.arg("--image").arg(picture);
        }
        c.arg("-");
        c.current_dir(folder.map_or_else(std::env::temp_dir, Path::to_path_buf));
        crate::accounts::give(&mut c, &self.how.env);
        c.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = c.spawn().map_err(failed)?;
        crate::leftovers::agent(&child);
        let job = Arc::new(Job::new(&child).map_err(failed)?);
        let pipes = (child.stdin.take(), child.stdout.take(), child.stderr.take());
        let (Some(stdin), Some(stdout), Some(mut stderr)) = pipes else {
            return Err(failed(std::io::Error::other("no pipes")));
        };
        write(stdin, prompt);
        let errors = tokio::spawn(async move {
            let (mut all, mut part) = (vec![], [0; 4096]);
            while let Ok(n @ 1..) = stderr.read(&mut part).await {
                all.extend_from_slice(&part[..n]);
                all.drain(..all.len().saturating_sub(4096));
            }
            String::from_utf8_lossy(&all).into_owned()
        });
        Ok(Run {
            child,
            job,
            out: BufReader::new(stdout),
            errors,
        })
    }
}

/// Codex begins when the pipe closes. Apart, because it can say something before it read everything.
fn write(mut stdin: ChildStdin, prompt: String) {
    tokio::spawn(async move {
        let _ = stdin.write_all(prompt.as_bytes()).await;
        let _ = stdin.shutdown().await;
    });
}

/// False: it's over. Adds to `line`, so a part that was read stays when something else came first.
async fn next_line(out: &mut BufReader<ChildStdout>, line: &mut Vec<u8>) -> bool {
    let left = LONGEST.saturating_sub(line.len() as u64);
    matches!(out.take(left).read_until(b'\n', line).await, Ok(1..))
}

fn there_args(how: &Start, chat: Option<&str>) -> Vec<String> {
    let mut all: Vec<String> = vec![
        "exec".into(),
        "--json".into(),
        "--skip-git-repo-check".into(),
    ];
    match how.setting {
        Setting::OnItsOwn => all.push("--dangerously-bypass-approvals-and-sandbox".into()),
        Setting::Automatic => all.push("--sandbox=workspace-write".into()),
        // Ask me never gets here. If it does, it may only look.
        Setting::PlanFirst | Setting::AskMe => all.push("--sandbox=read-only".into()),
    }
    if let Some(model) = &how.model {
        all.push(format!("--model={model}"));
    }
    if let Some(effort) = how.effort {
        let name = match effort {
            Effort::Low => "low",
            Effort::Medium => "medium",
            Effort::High => "high",
            Effort::Extra => "xhigh",
            Effort::Max => "max",
        };
        all.extend(["-c".into(), format!("model_reasoning_effort=\"{name}\"")]);
    }
    if let Some(chat) = chat {
        all.extend(["resume".into(), chat.into()]);
    }
    all.push("-".into());
    all
}

/// Without the last `-`, because pictures can come before that. The cloud refuses a sandbox, an effort and, in a chat that
/// goes on, a model.
fn cloud_args(how: &Start, chat: Option<&str>) -> Vec<String> {
    let mut all: Vec<String> = ["exec", "--cloud", "--json", "--skip-git-repo-check"]
        .map(String::from)
        .into();
    match (chat, &how.model) {
        (Some(chat), _) => all.extend(["resume".into(), chat.into()]),
        (None, Some(model)) => all.push(format!("--model={model}")),
        (None, None) => {}
    }
    all
}

/// Turns the lines of one message into what the engine knows.
struct Said {
    folder: String,
    began: Instant,
    /// Its number for a step, and ours, with when it began.
    steps: HashMap<String, (Vec<Step>, Instant)>,
    over: bool,
    problem: Option<Problem>,
}

impl Said {
    fn new(folder: String) -> Self {
        Self {
            folder,
            began: Instant::now(),
            steps: HashMap::new(),
            over: false,
            problem: None,
        }
    }

    fn ms(&self) -> u64 {
        self.began.elapsed().as_millis() as u64
    }

    fn line(&mut self, v: &Value) -> Vec<Body> {
        let message = |v: &Value| text(v).to_string();
        match text(&v["type"]) {
            "turn.started" => {
                self.began = Instant::now();
                vec![Body::TurnStarted {}]
            }
            "turn.completed" => {
                self.over = true;
                // An error that it got over by itself.
                self.problem = None;
                let number = |key: &str| v["usage"][key].as_u64().unwrap_or(0);
                let mut all = self.shut();
                // `input` of Savrion is without what was cached.
                let cached = number("cached_input_tokens");
                all.push(Body::Usage {
                    input: number("input_tokens").saturating_sub(cached),
                    cached,
                    output: number("output_tokens"),
                    cost: None,
                });
                all
            }
            "turn.failed" => {
                self.over = true;
                let said = message(&v["error"]["message"]);
                self.problem = Some(self.failed(&said));
                self.shut()
            }
            // `turn.failed` follows when it stops because of it.
            "error" => {
                let said = message(&v["message"]);
                self.problem = Some(self.failed(&said));
                vec![]
            }
            kind @ ("item.started" | "item.updated" | "item.completed") => {
                self.item(kind, &v["item"])
            }
            _ => vec![],
        }
    }

    fn failed(&self, said: &str) -> Problem {
        // The cloud has no folder.
        if self.folder.is_empty() {
            cloud_words(said)
        } else {
            failed(said)
        }
    }

    fn end(&mut self) -> Option<Body> {
        Some(match self.problem.take() {
            Some(problem) => Body::TurnFailed { problem },
            None => Body::TurnDone {
                ms: self.ms(),
                lines: Lines::default(),
            },
        })
    }

    /// Steps that never ended.
    fn shut(&mut self) -> Vec<Body> {
        let open: Vec<_> = self.steps.drain().collect();
        let one = |(_, (steps, began)): (String, (Vec<Step>, Instant))| {
            let ms = began.elapsed().as_millis() as u64;
            steps
                .into_iter()
                .map(move |step| done(step, false, ms, None, None))
        };
        open.into_iter().flat_map(one).collect()
    }

    fn item(&mut self, kind: &str, i: &Value) -> Vec<Body> {
        let over = kind == "item.completed";
        let words = || text(&i["text"]).to_string();
        match text(&i["type"]) {
            "agent_message" if over => vec![Body::Agent {
                id: new_id(),
                text: words(),
            }],
            "reasoning" if over => vec![Body::Thinking {
                id: new_id(),
                text: words(),
                ms: 0,
            }],
            "todo_list" => {
                let one = |t: &Value| TodoItem {
                    text: text(&t["text"]).into(),
                    state: if t["completed"] == true {
                        TodoState::Done
                    } else {
                        TodoState::Open
                    },
                };
                vec![Body::Todo {
                    items: i["items"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .map(one)
                        .collect(),
                }]
            }
            // A warning, and the turn goes on.
            "error" if over => vec![Body::Note {
                text: format!("Codex says: {}", text(&i["message"])),
            }],
            "command_execution" | "file_change" | "mcp_tool_call" | "tool_call" | "web_search" => {
                self.step(over, i)
            }
            _ => vec![],
        }
    }

    fn step(&mut self, over: bool, i: &Value) -> Vec<Body> {
        let id = text(&i["id"]).to_string();
        let mut all = vec![];
        if !self.steps.contains_key(&id) {
            let steps = steps_of(i, &self.folder);
            all.extend(steps.iter().map(|s| Body::StepStarted { step: s.clone() }));
            self.steps.insert(id.clone(), (steps, Instant::now()));
        }
        if !over {
            return all;
        }
        let Some((steps, began)) = self.steps.remove(&id) else {
            return all;
        };
        let ms = began.elapsed().as_millis() as u64;
        let code = i["exit_code"].as_i64().and_then(|c| i32::try_from(c).ok());
        let ok = !matches!(text(&i["status"]), "failed" | "declined") && code.unwrap_or(0) == 0;
        let output = match text(&i["type"]) {
            "command_execution" => Some(text(&i["aggregated_output"]).to_string()),
            "mcp_tool_call" if i["error"].is_object() => {
                Some(text(&i["error"]["message"]).to_string())
            }
            _ => None,
        };
        let output = output.map(|o| last_part(&o)).filter(|o| !o.is_empty());
        // A web search only has its words at the end.
        let fresh = steps_of(i, &self.folder);
        for (n, mut step) in steps.into_iter().enumerate() {
            if let Some(f) = fresh.get(n).filter(|f| !f.title.is_empty()) {
                step.title = f.title.clone();
            }
            all.push(done(step, ok, ms, output.clone(), code));
        }
        all
    }
}

fn done(step: Step, ok: bool, ms: u64, output: Option<String>, code: Option<i32>) -> Body {
    Body::StepDone {
        step,
        ok,
        ms,
        output,
        full: None,
        code,
    }
}

/// The end counts: that's where it says how it went.
fn last_part(output: &str) -> String {
    let output = output.trim_end();
    let skip = output.chars().count().saturating_sub(SHOWN);
    if skip == 0 {
        return output.into();
    }
    format!("…{}", output.chars().skip(skip + 1).collect::<String>())
}

fn steps_of(i: &Value, folder: &str) -> Vec<Step> {
    let step = |kind: StepKind, title: String| Step {
        id: new_id(),
        kind,
        title,
        why: None,
        // Never one: that would be a file of this computer.
        file: None,
        diff: None,
        more: vec![],
    };
    let short = |path: &str| {
        let top = folder.trim_end_matches('/');
        let inside = path
            .strip_prefix(top)
            .and_then(|p| p.strip_prefix('/'))
            .filter(|_| !top.is_empty());
        inside.unwrap_or(path).to_string()
    };
    match text(&i["type"]) {
        "command_execution" => vec![step(StepKind::Command, text(&i["command"]).into())],
        "file_change" => {
            let one = |c: &Value| {
                let mut s = step(StepKind::Edit, short(text(&c["path"])));
                if c["kind"] == "delete" {
                    s.more.push("Deletes this file.".into());
                }
                s
            };
            i["changes"]
                .as_array()
                .into_iter()
                .flatten()
                .map(one)
                .collect()
        }
        "mcp_tool_call" => {
            let mut s = step(
                StepKind::Tool,
                format!("{} {}", text(&i["server"]), text(&i["tool"]))
                    .trim()
                    .into(),
            );
            if i["arguments"].as_object().is_some_and(|a| !a.is_empty()) {
                s.more.push(i["arguments"].to_string());
            }
            vec![s]
        }
        "web_search" => vec![step(StepKind::Web, text(&i["query"]).into())],
        _ => vec![step(StepKind::Tool, text(&i["tool"]).into())],
    }
}

/// What it said about why it stops, when that is something everybody meets.
fn known(said: &str) -> Option<Problem> {
    let detail = Some(said.trim().to_string()).filter(|s| !s.is_empty());
    let low = said.to_lowercase();
    let has = |all: &[&str]| all.iter().any(|w| low.contains(w));
    if has(&["usage limit", "usage_limit"]) {
        return Some(problem(
            ProblemKind::PlanLimit,
            "Your Codex limit is reached for now.",
            detail,
        ));
    }
    if has(&[
        "401 unauthorized",
        "not logged in",
        "codex login",
        "token_expired",
        "refresh token",
    ]) {
        return Some(problem(
            ProblemKind::SignedOut,
            "You are signed out of Codex. Sign in again to go on.",
            detail,
        ));
    }
    None
}

fn failed(said: &str) -> Problem {
    let detail = Some(said.trim().to_string()).filter(|s| !s.is_empty());
    known(said).unwrap_or_else(|| other("Codex stopped with an error.", detail))
}

/// The cloud says more, and what to do is somewhere else than here.
fn cloud_words(said: &str) -> Problem {
    if let Some(known) = known(said) {
        return known;
    }
    let detail = Some(said.trim().to_string()).filter(|s| !s.is_empty());
    let low = said.to_lowercase();
    let has = |all: &[&str]| all.iter().any(|w| low.contains(w));
    if has(&["unexpected argument '--cloud'"]) {
        return other(
            "This version of Codex can't work in the cloud. Update Codex, and then try again.",
            detail,
        );
    }
    if has(&["waiting for approval or user input"]) {
        return other(
            "Codex asks you something in the cloud, and Savrion can't show that question. Answer it on chatgpt.com/codex, and \
             then go on here.",
            detail,
        );
    }
    if has(&["before retrying submission"]) {
        return other(
            "Savrion doesn't know if your message arrived in the cloud. Look on chatgpt.com/codex before you send it again.",
            detail,
        );
    }
    if has(&[
        "disconnected",
        "error sending request",
        "dns error",
        "timed out",
    ]) {
        return problem(
            ProblemKind::Offline,
            "The connection with the cloud was lost. Codex goes on there. You can see it on chatgpt.com/codex.",
            detail,
        );
    }
    other(
        "Codex couldn't work in the cloud. The words of Codex are in Details. Its cloud needs a ChatGPT plan that has it, and \
         GitHub connected on chatgpt.com/codex.",
        detail,
    )
}

/// Whether this version of Codex has the cloud in the way that Savrion uses it.
pub fn has_cloud(version: &str) -> bool {
    let mut parts = version.split(['.', '-']).map(|p| p.parse::<u32>().ok());
    let (Some(Some(major)), Some(Some(minor))) = (parts.next(), parts.next()) else {
        return false;
    };
    (major, minor) >= (0, 175)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn how(setting: Setting) -> Start {
        Start {
            cwd: PathBuf::new(),
            real: false,
            setting,
            model: Some("some-model".into()),
            effort: Some(Effort::Extra),
            resume: None,
            fork: false,
            at: None,
            aside: false,
            said: vec![],
            env: vec![],
            plugs: Plugs::default(),
            money: false,
        }
    }

    const CHAT: &str = "0199a213-81c0-7800-8aa1-bbab2a035a53";

    #[test]
    fn each_setting_is_a_real_limit_there() {
        let args = there_args(&how(Setting::Automatic), None);
        assert!(
            args.contains(&"--sandbox=workspace-write".to_string()) && args.last().unwrap() == "-"
        );
        assert!(args.contains(&"model_reasoning_effort=\"xhigh\"".to_string()));
        for setting in [Setting::PlanFirst, Setting::AskMe] {
            assert!(there_args(&how(setting), None).contains(&"--sandbox=read-only".to_string()));
        }
        let args = there_args(&how(Setting::OnItsOwn), Some(CHAT));
        assert!(args.contains(&"--dangerously-bypass-approvals-and-sandbox".to_string()));
        assert_eq!(args[args.len() - 3..], ["resume", CHAT, "-"]);
    }

    #[test]
    fn the_cloud_only_gets_what_it_takes() {
        let first = cloud_args(&how(Setting::OnItsOwn), None);
        assert_eq!(
            first,
            [
                "exec",
                "--cloud",
                "--json",
                "--skip-git-repo-check",
                "--model=some-model"
            ]
        );
        let next = cloud_args(&how(Setting::OnItsOwn), Some(CHAT));
        assert_eq!(next[4..], ["resume", CHAT]);
        assert!(has_cloud("0.175.0") && has_cloud("0.179.0") && has_cloud("1.0.0"));
        assert!(!has_cloud("0.174.2") && !has_cloud("") && !has_cloud("new"));
    }

    #[test]
    fn a_chat_number_cannot_be_an_option() {
        assert!(is_chat(CHAT));
        for bad in [
            "",
            "--last",
            "-199a213-81c0-7800-8aa1-bbab2a035a53",
            "0199a213-81c0-7800-8aa1-bbab2a035a5g",
        ] {
            assert!(!is_chat(bad), "{bad}");
        }
    }

    #[test]
    fn its_lines_become_steps_and_an_end() {
        let mut said = Said::new("/home/me/work".into());
        let lines = [
            json!({"type":"thread.started","thread_id":CHAT}),
            json!({"type":"turn.started"}),
            json!({"type":"item.started","item":{"id":"1","type":"command_execution","command":"npm test","status":"in_progress"}}),
            json!({"type":"item.completed","item":{"id":"1","type":"command_execution","command":"npm test","aggregated_output":"1 failed\n","exit_code":1,"status":"failed"}}),
            json!({"type":"item.completed","item":{"id":"2","type":"file_change","changes":[{"path":"/home/me/work/a.js","kind":"update"},{"path":"/tmp/b","kind":"delete"}],"status":"completed"}}),
            json!({"type":"item.completed","item":{"id":"3","type":"agent_message","text":"Fixed."}}),
            json!({"type":"turn.completed","usage":{"input_tokens":100,"cached_input_tokens":40,"output_tokens":7}}),
        ];
        let all: Vec<Body> = lines.iter().flat_map(|l| said.line(l)).collect();
        let started = |b: &&Body| matches!(b, Body::StepStarted { .. });
        assert_eq!(all.iter().filter(started).count(), 3);
        let ended: Vec<_> = all
            .iter()
            .filter_map(|b| match b {
                Body::StepDone { step, ok, code, .. } => {
                    Some((step.title.as_str(), *ok, *code, step.file.clone()))
                }
                _ => None,
            })
            .collect();
        assert_eq!(
            ended,
            [
                ("npm test", false, Some(1), None),
                ("a.js", true, None, None),
                ("/tmp/b", true, None, None)
            ]
        );
        assert!(all.iter().any(|b| matches!(
            b,
            Body::Usage {
                input: 60,
                cached: 40,
                output: 7,
                ..
            }
        )));
        assert!(matches!(said.end(), Some(Body::TurnDone { .. })));
    }

    #[test]
    fn a_step_that_never_ends_is_closed_and_the_reason_is_plain() {
        let mut said = Said::new(String::new());
        said.line(&json!({"type":"item.started","item":{"id":"1","type":"web_search","query":""}}));
        let all = said.line(
            &json!({"type":"turn.failed","error":{"message":"You've hit your usage limit."}}),
        );
        assert!(matches!(all[..], [Body::StepDone { ok: false, .. }]));
        let Some(Body::TurnFailed { problem }) = said.end() else {
            panic!()
        };
        assert!(problem.kind == ProblemKind::PlanLimit);
        assert!(
            cloud_words("error: unexpected argument '--cloud' found")
                .text
                .contains("Update Codex")
        );
        let asks = "Cloud thread x is waiting for approval or user input. Open it in an interactive client to continue.";
        assert!(cloud_words(asks).text.contains("chatgpt.com/codex"));
    }
}
