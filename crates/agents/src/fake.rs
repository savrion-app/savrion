//! An agent that replays a recording from `fixtures/`. It really waits for answers and really changes files.
//! `SAVRION_FAKE` names the recording (fix, question, plan, fail, crash). Without it the first message decides:
//! one that contains such a name gets it, others get fix. A recording that was stopped goes on where it was with the next
//! message; an answer given again after Undo is followed (the step again, left out, or the new choice). Edits that the
//! folder already has are left out. A later message with `append src/cart.js` in it really adds a line to that file, for
//! tests of a task that goes on, and one with `run: npm test` asks for that command. Other later messages get a short
//! answer. `serve: <command> || <answer>` really runs a command, see `fake_serves.rs`.
//! `subagents` starts several subagents at once, and some go on after its answer. `fifty` starts 50 of them.
//! `SAVRION_FAKE_SPEED` is how much faster than real it goes, 1 without it. Both also work in `Start::env`.
//! `page: {"do":"read"}` in a message uses the page in the browser tab, see `fake_page.rs`.
//! `SAVRION_FAKE_USE`: so many tokens go before every step.
//! `SAVRION_FAKE_LOST`: it doesn't know any chat that it should go on with.
//! `SAVRION_FAKE_START`: so many milliseconds it needs before it hears anything, as a real one that loads its tool servers.
//! `SAVRION_FAKE_STARTS`: a file that gets a line for every start and every end. `<that file>.broken`: while it's there, one
//! that goes on with a chat ends at once. With `all` in that file every one does.
//! `SAVRION_FAKE_MEMORY`: a folder where it keeps what it was told, see `fake_memory.rs`.
//! `SAVRION_FAKE_FULL` (from the engine's pretend plan) makes every turn end as a used-up plan until a time.

use crate::step::unified;
use crate::*;
use serde::Deserialize;
use std::collections::VecDeque;
use std::time::Instant;
use tokio::sync::mpsc::unbounded_channel;

#[path = "fake_crowd.rs"]
mod crowd;
#[path = "fake_memory.rs"]
mod memory;
pub(crate) use memory::told;
#[path = "fake_page.rs"]
mod paged;
#[path = "fake_serves.rs"]
mod serves;
#[path = "fake_solve.rs"]
mod solve;

const RECORDINGS: [(&str, &str); 9] = [
    (
        "subagents",
        include_str!("../../../fixtures/subagents.jsonl"),
    ),
    ("fifty", include_str!("../../../fixtures/fifty.jsonl")),
    ("fix", include_str!("../../../fixtures/fix.jsonl")),
    ("question", include_str!("../../../fixtures/question.jsonl")),
    ("plan", include_str!("../../../fixtures/plan.jsonl")),
    ("fail", include_str!("../../../fixtures/fail.jsonl")),
    ("crash", include_str!("../../../fixtures/crash.jsonl")),
    ("more", include_str!("../../../fixtures/more.jsonl")),
    ("snake", include_str!("../../../fixtures/snake.jsonl")),
];

/// One line of a recording.
#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Line {
    Think(String),
    /// `{answer}` becomes what the user chose or typed.
    Say(String),
    Step(Recorded),
    Ask {
        kind: QuestionKind,
        parts: Vec<Part>,
    },
    /// Until `helper_done`, every line is done by this helper.
    Helper(String),
    HelperDone(bool),
    /// These start together. The recording goes on at once.
    Crowd(Vec<crowd::Member>),
    /// Until all of them are done that aren't in the background.
    Wait {},
    /// Said in a turn of its own, once those in the background are done.
    Later(String),
    Body(Body),
    /// The turn fails.
    Fail(Problem),
    /// The whole agent crashes.
    Gone(Problem),
}

#[derive(Deserialize, Clone)]
struct Recorded {
    kind: StepKind,
    title: String,
    why: Option<String>,
    file: Option<String>,
    ms: u64,
    ok: bool,
    /// For a command. Without it: 0 when it went well, else 1.
    code: Option<i32>,
    output: Option<String>,
    /// Changes `file`: `old` becomes `new`. A file without `old` in it becomes `new` as a whole.
    old: Option<String>,
    new: Option<String>,
    /// New files in the same edit, as one patch of Codex has them: a name and its text.
    #[serde(default)]
    also: Vec<(String, String)>,
    /// The command is for PowerShell, as with Codex.
    #[serde(default)]
    powershell: bool,
}

enum Halt {
    Stop,
    Now,
    Close,
}

struct Fake {
    subagent_model: Option<String>,
    rx: UnboundedReceiver<In>,
    out: UnboundedSender<Out>,
    how: Start,
    speed: f64,
    queue: VecDeque<(Id, String, When)>,
    helper: Option<Id>,
    ask: Option<Id>,
    running: Option<(Step, Instant)>,
    answer: String,
    /// The recording and its next line. A stopped one is at the line that was cut off.
    at: Option<(&'static str, usize)>,
    /// The lines of that recording whose step was really asked, so not left out.
    asked: Vec<usize>,
    steps: u64,
    /// The subagents that work now.
    crowd: Vec<crowd::Running>,
    later: Option<String>,
    serves: serves::Serves,
    page: page::Page,
    memory: memory::Memory,
    /// Pretend tokens of this turn.
    used: u64,
}

/// What comes after a later message.
enum Next {
    Play(&'static str, usize),
    /// The user doesn't want the step that their answer was taken back for.
    LeftOut,
    /// One line at the end of this file.
    Append(String),
    /// This command, which isn't really run.
    Run(String),
    /// The same, and then exactly this is said.
    Tells(Option<String>, String),
    /// This one is, and then something is said.
    Serve(String),
    Page(String),
    /// What it was told in this chat.
    Knows,
    /// It's asked to look at these changes.
    Looks(String),
    /// Both versions are in the copy, and this is what was asked.
    Solve(String),
}

const LEFT_OUT: &str = "Okay, I left that out. Tell me how you want to go on.";

pub fn start(how: Start, subagent_model: Option<String>) -> Session {
    let (tx, rx) = unbounded_channel();
    let (out, out_rx) = unbounded_channel();
    let speed = setting(&how, "SAVRION_FAKE_SPEED")
        .and_then(|s| s.parse().ok())
        .unwrap_or(1.0);
    let mut fake = Fake {
        subagent_model,
        page: page::Page::new(&how.plugs),
        rx,
        out,
        how,
        speed,
        queue: VecDeque::new(),
        helper: None,
        ask: None,
        running: None,
        answer: String::new(),
        at: None,
        asked: vec![],
        steps: 0,
        crowd: vec![],
        later: None,
        serves: Default::default(),
        memory: Default::default(),
        used: 0,
    };
    tokio::spawn(async move {
        let starts = setting(&fake.how, "SAVRION_FAKE_STARTS");
        note(&starts, "start");
        let slow = setting(&fake.how, "SAVRION_FAKE_START").and_then(|s| s.parse().ok());
        tokio::time::sleep(std::time::Duration::from_millis(slow.unwrap_or(0))).await;
        let resumes = fake.how.resume.is_some();
        let broken = |file: &String| {
            std::fs::read_to_string(format!("{file}.broken")).is_ok_and(|t| resumes || t == "all")
        };
        let problem = match starts.as_ref().is_some_and(broken) {
            true => Some(problem(
                ProblemKind::AgentCrashed,
                "The test agent is broken.",
                None,
            )),
            false => fake.live().await,
        };
        note(&starts, "end");
        fake.send(Out::Gone { problem });
    });
    Session { tx, rx: out_rx }
}

fn note(file: &Option<String>, what: &str) {
    let open = |f| {
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(f)
    };
    if let Some(mut f) = file.as_ref().and_then(|f| open(f).ok()) {
        let _ = std::io::Write::write_all(&mut f, format!("{what}\n").as_bytes());
    }
}

fn setting(how: &Start, name: &str) -> Option<String> {
    let own = how
        .env
        .iter()
        .find(|(k, _)| k == name)
        .map(|(_, v)| v.clone());
    own.or_else(|| std::env::var(name).ok())
}

impl Fake {
    async fn live(&mut self) -> Option<Problem> {
        let resumed = self.how.resume.clone();
        let mut first = resumed.is_none();
        if !first && setting(&self.how, "SAVRION_FAKE_LOST").is_some() {
            return Some(Problem {
                kind: ProblemKind::ChatLost,
                text: "The test agent lost this chat.".into(),
                detail: None,
            });
        }
        let session = resumed
            .clone()
            .filter(|_| !self.how.fork)
            .unwrap_or_else(new_id);
        if !self.memory.open(&self.how, resumed, &session) {
            return Some(Problem {
                kind: ProblemKind::ChatLost,
                text: "The test agent doesn't know that place in this chat.".into(),
                detail: None,
            });
        }
        let _writer = match memory::writer(&self.how, &session) {
            Ok(writer) => writer,
            Err(problem) => return Some(problem),
        };
        self.send(Out::Session { id: session });
        // A pretend one, so that the list in the message box can be tried.
        let (name, about) = (
            "release-notes".into(),
            "Writes what changed since the last version.".into(),
        );
        self.send(Out::Skills {
            skills: vec![Skill { name, about }],
        });
        loop {
            while self.queue.is_empty() {
                if self.crowd.is_empty()
                    && let Some(text) = self.later.take()
                {
                    // The agent goes on by itself when its subagents are done.
                    let id = new_id();
                    self.body(Body::Agent { id, text });
                    let lines = Lines::default();
                    self.body(Body::TurnDone { ms: 0, lines });
                }
                let Some(got) = self.heard(None).await else {
                    continue;
                };
                match self.take(got) {
                    Err(Halt::Close) => return None,
                    Err(Halt::Stop) => self.tidy(),
                    _ => {}
                }
            }
            let begun = Instant::now();
            // `suggest: ` and some words: it guesses after its turn that these come next.
            let guess = self
                .queue
                .front()
                .and_then(|(_, text, _)| text.split_once("suggest: "));
            let guess = guess.map(|(_, words)| words.to_string());
            self.body(Body::TurnStarted {});
            // A message that was sent with `Now` goes on in the same turn.
            let end = loop {
                let Some((id, text, _)) = self.queue.pop_front() else {
                    break Ok(());
                };
                self.tell_place();
                self.send(Out::Read { id });
                self.memory.hear(&text);
                if let Some(limits) = self.used_up() {
                    self.body(Body::PlanLimit { limits });
                    break Err(End::Failed(Problem {
                        kind: ProblemKind::PlanLimit,
                        text: "The pretend plan of the test agent is used up for now.".into(),
                        detail: None,
                    }));
                }
                let next = match first {
                    true if text.starts_with(COMMIT) => Next::Tells(
                        None,
                        "```\nCount every item\n\nThe total missed the quantity.\n```".into(),
                    ),
                    true if text.starts_with(REVIEW) => Next::Looks(text.clone()),
                    _ if text.ends_with("what do you know?") => Next::Knows,
                    _ if self.solves(&text) => Next::Solve(text.clone()),
                    _ if text.contains("page: ") => {
                        Next::Page(text.split_once("page: ").map_or("", |t| t.1).into())
                    }
                    _ if text.contains("make: ") => {
                        Next::Page(text.split_once("make: ").map_or("", |t| t.1).into())
                    }
                    _ if text.contains("serve: ") => {
                        Next::Serve(text.split_once("serve: ").map_or("", |t| t.1).into())
                    }
                    true if text.lines().any(|l| l.starts_with("say: ")) => {
                        let line = |name| text.lines().find_map(|l| l.strip_prefix(name));
                        let said = line("say: ").unwrap_or_default().replace(" | ", "\n");
                        Next::Tells(line("first: ").map(String::from), said)
                    }
                    true => Next::Play(self.choose(&text), 0),
                    false => self.next(&text),
                };
                first = false;
                let played = match next {
                    Next::Play(name, from) => self.play(name, from).await,
                    Next::LeftOut => self.left_out().await.map_err(End::Halt),
                    Next::Knows => self.say(&self.memory.words()).await.map_err(End::Halt),
                    Next::Append(file) => self.append(file).await.map_err(End::Halt),
                    Next::Run(command) => self.run(command).await.map_err(End::Halt),
                    Next::Tells(first, said) => self.tells(first, &said).await.map_err(End::Halt),
                    Next::Serve(text) => self.serve(&text).await.map_err(End::Halt),
                    Next::Looks(text) => self.looks(&text).await.map_err(End::Halt),
                    Next::Page(all) => self.pages(&all).await.map_err(End::Halt),
                    Next::Solve(text) => self.solve(&text).await.map_err(End::Halt),
                };
                match played {
                    Err(End::Halt(Halt::Now)) => self.tidy(),
                    end => break end,
                }
            };
            if end.is_ok() {
                // Subagents in the background go on.
                (self.ask, self.running, self.helper) = (None, None, None);
            } else {
                self.tidy();
            }
            let keeps = !matches!(end, Err(End::Halt(_) | End::Gone(_)));
            let programs = self.serves.over(keeps);
            if !programs.is_empty() {
                self.send(Out::Kept { programs });
            }
            self.tell_place();
            let input = std::mem::take(&mut self.used);
            if input > 0 {
                self.body(Body::Usage {
                    input,
                    cached: 0,
                    output: 0,
                    cost: None,
                });
            }
            let ms = begun.elapsed().as_millis() as u64;
            match end {
                Ok(()) => {
                    let lines = Lines::default();
                    self.body(Body::TurnDone { ms, lines });
                    if let Some(text) = guess {
                        self.send(Out::Suggests { text });
                    }
                }
                Err(End::Failed(problem)) => self.body(Body::TurnFailed { problem }),
                Err(End::Gone(problem)) => return Some(problem),
                Err(End::Halt(Halt::Close)) => return None,
                Err(End::Halt(_)) => {
                    for (id, ..) in std::mem::take(&mut self.queue) {
                        self.send(Out::Dropped { id });
                    }
                    self.body(Body::TurnStopped { ms, text: None });
                }
            }
        }
    }

    /// The limits to report while the pretend plan is used up.
    fn used_up(&self) -> Option<Vec<Limit>> {
        #[derive(Deserialize)]
        struct Full {
            until: Option<u64>,
            limits: Vec<Limit>,
        }
        let full: Full = serde_json::from_str(&setting(&self.how, "SAVRION_FAKE_FULL")?).ok()?;
        // A test with a pretend Codex (examples/pretend-codex.rs) starts the limit again there, also while this one runs.
        let plan = setting(&self.how, "PRETEND_CODEX_HOME")
            .and_then(|home| std::fs::read(PathBuf::from(home).join("pretend.json")).ok())
            .and_then(|text| serde_json::from_slice::<serde_json::Value>(&text).ok());
        if plan.is_some_and(|p| p["five"].as_f64() < Some(100.0)) {
            return None;
        }
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_millis() as u64);
        full.until.is_none_or(|u| now < u).then_some(full.limits)
    }

    fn choose(&self, text: &str) -> &'static str {
        let wanted = setting(&self.how, "SAVRION_FAKE").unwrap_or_else(|| text.to_lowercase());
        let named = RECORDINGS
            .iter()
            .map(|(name, _)| *name)
            .find(|name| wanted.contains(name));
        named.unwrap_or(if self.how.setting == Setting::PlanFirst {
            "plan"
        } else {
            "fix"
        })
    }

    /// Where a later message goes on: the answer given again after Undo, the rest of a stopped recording, or else a
    /// short answer.
    fn next(&mut self, text: &str) -> Next {
        let file = (text.split_once("append ")).and_then(|(_, t)| t.split_whitespace().next());
        if let Some(file) = file.filter(|f| !f.contains("..") && !f.contains(':')) {
            return Next::Append(file.into());
        }
        if let Some((_, command)) = text.split_once("run: ") {
            return Next::Run(command.trim().into());
        }
        if text.ends_with("what do you know?") {
            return Next::Knows;
        }
        // For a task that goes to Plan first later on.
        if text.ends_with("make a plan") {
            return Next::Play("plan", 0);
        }
        let more = Next::Play("more", 0);
        let Some((name, at)) = self.at else {
            return more;
        };
        let Ok(lines) = recording(name) else {
            return more;
        };
        let (len, at) = (lines.len(), at.min(lines.len()));
        let last = |want: &dyn Fn(&Line) -> bool| lines[..at].iter().rposition(want);
        if text.starts_with("The user took back their answer") {
            if text.contains("doesn't want that step") {
                self.at = Some((name, len));
                return Next::LeftOut;
            }
            // Reads are allowed without a question, so the answer was about a command or an edit that was asked.
            if text.contains("allows that step now") {
                let asked: Vec<usize> = self
                    .asked
                    .iter()
                    .copied()
                    .filter(|&i| {
                        i < at && matches!(&lines[i], Line::Step(r) if r.kind != StepKind::Read)
                    })
                    .collect();
                // Undo puts back the edit of that answer and every edit after it, so the first asked edit that is
                // missing again is the step. Otherwise it was the last step asked, such as a command.
                let put_back = asked.iter().find(|&&i| {
                    matches!(&lines[i], Line::Step(r) if r.new.is_some() && needed(&self.how.cwd, r))
                });
                return put_back
                    .or(asked.last())
                    .map_or(more, |&i| Next::Play(name, i));
            }
            let plan = |l: &Line| {
                matches!(
                    l,
                    Line::Ask {
                        kind: QuestionKind::Plan,
                        ..
                    }
                )
            };
            if text.contains("with your plan") {
                let Some(i) = last(&plan) else { return more };
                let agrees = text.contains("agrees with your plan");
                return Next::Play(name, if agrees { i + 1 } else { i });
            }
            let choice = |l: &Line| {
                matches!(
                    l,
                    Line::Ask {
                        kind: QuestionKind::Choice,
                        ..
                    }
                )
            };
            if let Some(i) = last(&choice) {
                if let Line::Ask { parts, .. } = &lines[i] {
                    self.answer = chosen(text, parts);
                }
                return Next::Play(name, i + 1);
            }
            return more;
        }
        // Continue or Try again after a stop.
        if at < len {
            return Next::Play(name, at);
        }
        more
    }

    async fn play(&mut self, name: &'static str, from: usize) -> Result<(), End> {
        let lines = recording(name)?;
        let len = lines.len();
        // On a folder that already has it all, say so instead of offering the same edits.
        if from == 0 && done_already(&self.how.cwd, &lines) {
            self.at = Some((name, len));
            let say = "I looked at the files. They already do this, so I changed nothing.";
            return Ok(self.say(say).await?);
        }
        if self.at.is_none_or(|(n, _)| n != name) {
            self.asked.clear();
        }
        for (i, line) in lines.into_iter().enumerate().skip(from) {
            self.at = Some((name, i));
            let steps = self.steps;
            match line {
                Line::Think(text) => {
                    let (id, begun) = (new_id(), Instant::now());
                    self.write(&id, DeltaKind::Thinking, &text).await?;
                    self.body(Body::Thinking {
                        id,
                        text,
                        ms: begun.elapsed().as_millis() as u64,
                    });
                }
                Line::Say(text) => self.say(&text.replace("{answer}", &self.answer)).await?,
                Line::Step(r) => {
                    if !self.step(r).await? {
                        self.at = Some((name, len));
                        self.say(LEFT_OUT).await?;
                        return Ok(());
                    }
                }
                Line::Ask { kind, parts } => self.question(kind, parts).await?,
                Line::Helper(title) => {
                    let id = new_id();
                    self.body(Body::HelperStarted {
                        id: id.clone(),
                        title,
                        parent: None,
                        asked: None,
                        role: None,
                        model: self.subagent_model.clone(),
                        stop: false,
                    });
                    self.helper = Some(id);
                }
                Line::HelperDone(ok) => {
                    if let Some(id) = self.helper.take() {
                        self.body(Body::HelperDone {
                            id,
                            ok,
                            end: None,
                            why: None,
                        });
                    }
                }
                Line::Crowd(all) => self.crowd_starts(all, None),
                Line::Wait {} => {
                    while self.crowd_waits() {
                        if let Some(got) = self.heard(None).await {
                            self.take(got)?;
                        }
                    }
                }
                Line::Later(text) => self.later = Some(text),
                Line::Body(body) => self.body(body),
                Line::Fail(p) => {
                    // Try again goes on after it.
                    self.at = Some((name, i + 1));
                    return Err(End::Failed(p));
                }
                Line::Gone(p) => return Err(End::Gone(p)),
            }
            if self.steps != steps {
                self.asked.push(i);
            }
            self.at = Some((name, i + 1));
        }
        self.at = Some((name, len));
        Ok(())
    }

    async fn append(&mut self, file: String) -> Result<(), Halt> {
        let mut text = std::fs::read_to_string(self.how.cwd.join(&file)).unwrap_or_default();
        text += &format!("// one more line, after {}\n", text.lines().count());
        let edit = Recorded {
            kind: StepKind::Edit,
            title: file.clone(),
            why: None,
            file: Some(file.clone()),
            ms: 100,
            ok: true,
            code: None,
            output: None,
            old: None,
            new: Some(text),
            also: vec![],
            powershell: false,
        };
        match self.step(edit).await? {
            true => self.say(&format!("I added a line to `{file}`.")).await,
            false => self.say(LEFT_OUT).await,
        }
    }

    async fn run(&mut self, title: String) -> Result<(), Halt> {
        // Tests can pause this pretend command until the desk is locked.
        if let Some(data) = std::env::var_os("SAVRION_DATA")
            && std::env::var_os("SAVRION_FAKE_COMMAND_GATE").is_some()
        {
            let gate = std::path::Path::new(&data).join("wait-for-desk");
            let end = tokio::time::Instant::now() + Duration::from_secs(60);
            // While Windows deletes a file, looking at it is refused. Only "not found" says that it's gone.
            while gate.try_exists().unwrap_or(true) {
                let now = tokio::time::Instant::now();
                if now >= end {
                    return Err(Halt::Stop);
                }
                if let Some(got) = self.heard(Some(now + Duration::from_millis(10))).await {
                    drop(self.take(got)?);
                }
            }
        }
        let command = Recorded {
            kind: StepKind::Command,
            title,
            why: None,
            file: None,
            ms: 100,
            ok: true,
            code: None,
            output: None,
            old: None,
            new: None,
            also: vec![],
            powershell: false,
        };
        match self.step(command).await? {
            true => self.say("That command is done.").await,
            false => self.say(LEFT_OUT).await,
        }
    }

    async fn tells(&mut self, first: Option<String>, said: &str) -> Result<(), Halt> {
        if let Some(command) = first {
            self.run(command).await?;
        }
        self.say(said).await
    }

    /// A list with one thing in every changed file. `no list` in the message: only words. `nothing wrong`: an empty list.
    /// `changes it too`: it first tries to change a file, which nobody allowed.
    async fn looks(&mut self, text: &str) -> Result<(), Halt> {
        if text.contains("changes it too") {
            let refused = !self
                .step(Recorded {
                    kind: StepKind::Edit,
                    title: "src/cart.js".into(),
                    why: None,
                    file: Some("src/cart.js".into()),
                    ms: 10,
                    ok: true,
                    code: None,
                    output: None,
                    old: None,
                    new: Some("changed by the reviewer\n".into()),
                    also: vec![],
                    powershell: false,
                })
                .await?;
            self.say(if refused {
                "I may not change it."
            } else {
                "I changed it."
            })
            .await?;
        }
        if text.contains("no list") {
            return self
                .say("I read it all. The total can still be wrong.")
                .await;
        }
        let names = text.lines().filter_map(|l| l.strip_prefix("+++ b/"));
        let all: Vec<_> = names
            .filter(|_| !text.contains("nothing wrong"))
            .zip(["low", "high", "medium"].into_iter().cycle())
            .map(|(file, weight)| {
                serde_json::json!({ "file": file, "line": 2, "weight": weight, "text": "An empty cart gives a wrong total." })
            })
            .collect();
        let list = serde_json::json!({ "findings": all });
        self.say(&format!("```json\n{list}\n```")).await
    }

    async fn say(&mut self, text: &str) -> Result<(), Halt> {
        let id = new_id();
        self.write(&id, DeltaKind::Text, text).await?;
        self.body(Body::Agent {
            id,
            text: text.into(),
        });
        self.pause(200).await
    }

    /// Writes like a model: a wait before the first word, then a few words at a time.
    async fn write(&mut self, id: &Id, kind: DeltaKind, text: &str) -> Result<(), Halt> {
        self.pause(700).await?;
        let words: Vec<&str> = text.split_inclusive(' ').collect();
        for part in words.chunks(3) {
            let add = part.concat();
            self.pause(25 + 5 * add.len() as u64 % 60).await?;
            self.send(Out::Delta {
                id: id.clone(),
                kind,
                add,
            });
        }
        Ok(())
    }

    /// Asks, and only then changes the file. False: the user said no. An edit that the folder already has, or that
    /// doesn't fit the file anymore, is left out.
    async fn step(&mut self, r: Recorded) -> Result<bool, Halt> {
        if r.new.is_some() && !needed(&self.how.cwd, &r) {
            return Ok(true);
        }
        let path = r.file.as_ref().map(|f| self.how.cwd.join(f));
        let change = path.zip(r.new).map(|(path, new)| {
            let before = std::fs::read_to_string(&path)
                .unwrap_or_default()
                .replace("\r\n", "\n");
            let old = r.old.unwrap_or_default();
            let after = if !old.is_empty() && before.contains(&old) {
                before.replacen(&old, &new, 1)
            } else {
                new
            };
            (path, before, after)
        });
        let diff = change
            .as_ref()
            .zip(r.file.as_ref())
            .map(|((_, before, after), f)| unified(f, before, after));
        let step = Step {
            id: new_id(),
            kind: r.kind,
            title: r.title,
            why: r.why,
            file: r.file,
            diff,
            more: (r.powershell.then(|| POWERSHELL.into()))
                .into_iter()
                .collect(),
        };
        let also: Vec<(Step, String)> = r
            .also
            .into_iter()
            .map(|(file, text)| {
                let step = Step {
                    id: new_id(),
                    kind: r.kind,
                    title: file.clone(),
                    why: None,
                    diff: Some(unified(&file, "", &text)),
                    file: Some(file),
                    more: vec![],
                };
                (step, text)
            })
            .collect();
        self.pause(400).await?;
        let ask = new_id();
        self.steps += 1;
        if let Some(n) = setting(&self.how, "SAVRION_FAKE_USE").and_then(|n| n.parse::<u64>().ok())
        {
            self.used += n;
            self.send(Out::Used {
                tokens: self.used,
                cost: None,
            });
        }
        self.send(Out::Step {
            ask: ask.clone(),
            helper: self.helper.clone(),
            step: step.clone(),
            place: Place::Inside,
            also: (also.iter())
                .map(|(s, _)| (s.clone(), Place::Inside))
                .collect(),
        });
        if let In::Deny { why, .. } = self.answer(ask).await? {
            self.body(Body::StepDone {
                step,
                ok: false,
                ms: 0,
                output: Some(why),
                full: None,
                code: None,
            });
            return Ok(false);
        }
        for (more, text) in also {
            let path = self.how.cwd.join(&more.title);
            let ok = std::fs::write(path, text).is_ok();
            self.body(Body::StepDone {
                step: more,
                ok,
                ms: 0,
                output: None,
                full: None,
                code: None,
            });
        }
        self.body(Body::StepStarted { step: step.clone() });
        let begun = Instant::now();
        self.running = Some((step.clone(), begun));
        self.pause(r.ms).await?;
        let (mut ok, mut output) = (r.ok, r.output);
        let code =
            (step.kind == StepKind::Command).then(|| r.code.unwrap_or(if ok { 0 } else { 1 }));
        if let Some((path, _, after)) = change {
            let made = path
                .parent()
                .map_or(Ok(()), std::fs::create_dir_all)
                .and_then(|_| std::fs::write(&path, after));
            if let Err(e) = made {
                (ok, output) = (false, Some(e.to_string()));
            }
        }
        self.running = None;
        self.body(Body::StepDone {
            step,
            ok,
            ms: begun.elapsed().as_millis() as u64,
            output,
            full: None,
            code,
        });
        self.after_step().await?;
        Ok(true)
    }

    // A replacement denial finishes the interrupted step without running it again.
    // Take its queued follow-ups before announcing the end of the turn.
    async fn left_out(&mut self) -> Result<(), Halt> {
        self.say(LEFT_OUT).await?;
        self.after_step().await
    }

    async fn after_step(&mut self) -> Result<(), Halt> {
        while let Some(i) = self
            .queue
            .iter()
            .position(|(.., when)| *when == When::AfterStep)
        {
            let Some((id, text, _)) = self.queue.remove(i) else {
                break;
            };
            self.tell_place();
            self.send(Out::Read { id });
            self.memory.hear(&text);
            self.say(&format!("Got it, I'll take that along: \"{text}\""))
                .await?;
        }
        Ok(())
    }

    async fn question(&mut self, kind: QuestionKind, parts: Vec<Part>) -> Result<(), Halt> {
        loop {
            let ask = new_id();
            let question = Question {
                id: ask.clone(),
                kind,
                asked: now(),
                parts: parts.clone(),
                step: None,
                steps: vec![],
                plan: None,
            };
            self.send(Out::Ask {
                ask: ask.clone(),
                helper: self.helper.clone(),
                question,
            });
            let given = match self.answer(ask).await? {
                In::Answer { given, .. } => given,
                In::Deny { why, .. } => vec![Given {
                    answers: vec![],
                    text: Some(why),
                }],
                _ => vec![],
            };
            // Each part has its own answers, and their ids may repeat between parts, so look only in the same part.
            let said = given.iter().enumerate().flat_map(|(i, g)| {
                let part = parts.get(i).map_or(&[][..], |p| &p.answers[..]);
                let label =
                    |id: &String| part.iter().find(|a| a.id == *id).map(|a| a.label.clone());
                g.answers.iter().filter_map(label).chain(g.text.clone())
            });
            self.answer = said.collect::<Vec<_>>().join(", ");
            if kind != QuestionKind::Plan
                || given.iter().any(|g| g.answers.iter().any(|a| a == "start"))
            {
                return Ok(());
            }
            self.say(&format!(
                "I changed the plan: {}. Is it good now?",
                self.answer
            ))
            .await?;
        }
    }

    async fn answer(&mut self, ask: Id) -> Result<In, Halt> {
        self.ask = Some(ask.clone());
        loop {
            let Some(got) = self.heard(None).await else {
                continue;
            };
            match self.take(got)? {
                Some(
                    In::Allow { ask: a } | In::Deny { ask: a, .. } | In::Answer { ask: a, .. },
                ) if a != ask => {}
                Some(answer) => {
                    self.ask = None;
                    return Ok(answer);
                }
                None => {}
            }
        }
    }

    async fn pause(&mut self, ms: u64) -> Result<(), Halt> {
        let seconds = if self.speed > 0.0 {
            ms as f64 / 1000.0 / self.speed
        } else {
            0.0
        };
        let until = tokio::time::Instant::now() + Duration::from_secs_f64(seconds);
        loop {
            match self.heard(Some(until)).await {
                Some(got) => drop(self.take(got)?),
                None if tokio::time::Instant::now() >= until => return Ok(()),
                None => {}
            }
        }
    }

    /// The next thing the engine says. None: it's `until`, or subagents did something meanwhile.
    async fn heard(&mut self, until: Option<tokio::time::Instant>) -> Option<Option<In>> {
        let first = self.crowd_due().into_iter().chain(until).min();
        let moment = async {
            match first {
                Some(m) => tokio::time::sleep_until(m).await,
                None => std::future::pending().await,
            }
        };
        tokio::select! {
            biased;
            got = self.rx.recv() => Some(got),
            _ = moment => {
                self.crowd_goes();
                None
            }
        }
    }

    /// Gives back answers, does the rest itself.
    fn take(&mut self, got: Option<In>) -> Result<Option<In>, Halt> {
        match got {
            None | Some(In::Close) => return Err(Halt::Close),
            Some(In::Stop) => return Err(Halt::Stop),
            Some(In::Send { id, text, when, .. }) => {
                if when == When::Now {
                    self.queue.push_front((id, text, when));
                    return Err(Halt::Now);
                }
                self.queue.push_back((id, text, when));
            }
            Some(In::Drop { id }) => {
                let before = self.queue.len();
                self.queue.retain(|q| q.0 != id);
                if self.queue.len() < before {
                    self.send(Out::Dropped { id });
                }
            }
            Some(In::Set { setting, .. }) => self.how.setting = setting.unwrap_or(self.how.setting),
            Some(answer) => return Ok(self.crowd_hears(answer)),
        }
        Ok(None)
    }

    /// Closes what was open when a turn ends early.
    fn tidy(&mut self) {
        if let Some(question) = self.ask.take() {
            self.body(Body::Expired { question });
        }
        if let Some((step, begun)) = self.running.take() {
            self.body(Body::StepDone {
                step,
                ok: false,
                ms: begun.elapsed().as_millis() as u64,
                output: None,
                full: None,
                code: None,
            });
        }
        if let Some(id) = self.helper.take() {
            let end = Some(HelperEnd::Stopped);
            self.body(Body::HelperDone {
                id,
                ok: false,
                end,
                why: None,
            });
        }
        self.crowd_stops(None);
        self.later = None;
    }

    fn body(&self, body: Body) {
        self.serves.hear(&body);
        let helper = match body {
            Body::HelperStarted { .. } | Body::HelperInfo { .. } | Body::HelperDone { .. } => None,
            _ => self.helper.clone(),
        };
        self.send(Out::Body { helper, body });
    }

    fn send(&self, out: Out) {
        // Nobody listens anymore: `rx` closes too, and that ends us.
        let _ = self.out.send(out);
    }
}

fn recording(name: &str) -> Result<Vec<Line>, End> {
    let text = RECORDINGS
        .iter()
        .find(|(n, _)| *n == name)
        .map_or("", |(_, t)| t);
    let read = |line: &str| {
        serde_json::from_str(line).map_err(|e| {
            End::Failed(problem(
                ProblemKind::Other,
                "This recording can't be read.",
                Some(format!("{name}: {e}")),
            ))
        })
    };
    text.lines().filter(|l| !l.is_empty()).map(read).collect()
}

/// The edit still has to be made: its `old` is in the file, or the whole file is still different.
fn needed(cwd: &std::path::Path, r: &Recorded) -> bool {
    let (Some(file), Some(new)) = (&r.file, &r.new) else {
        return false;
    };
    let before = std::fs::read_to_string(cwd.join(file))
        .unwrap_or_default()
        .replace("\r\n", "\n");
    match r.old.as_deref().filter(|o| !o.is_empty()) {
        Some(old) => before.contains(old) && !before.contains(new.as_str()),
        None => before != *new,
    }
}

/// The recording changes files, and the folder has all of it already.
fn done_already(cwd: &std::path::Path, lines: &[Line]) -> bool {
    let edits: Vec<&Recorded> = lines
        .iter()
        .filter_map(|l| match l {
            Line::Step(r) if r.new.is_some() => Some(r),
            _ => None,
        })
        .collect();
    !edits.is_empty() && !edits.iter().any(|r| needed(cwd, r))
}

/// The labels that the engine's words name: "Of your question 1, the user chose answer 2 and 3 of the 3 you offered."
/// and "The user wrote: ...".
fn chosen(text: &str, parts: &[Part]) -> String {
    let mut said = vec![];
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("Of your question ") {
            let (n, rest) = rest
                .split_once(", the user chose answer ")
                .unwrap_or_default();
            let numbers = rest.split(" of the ").next().unwrap_or_default();
            let part = n
                .parse::<usize>()
                .ok()
                .and_then(|n| parts.get(n.wrapping_sub(1)));
            for k in numbers
                .split(" and ")
                .filter_map(|k| k.trim().parse::<usize>().ok())
            {
                if let Some(a) = part.and_then(|p| p.answers.get(k.wrapping_sub(1))) {
                    said.push(a.label.clone());
                }
            }
        } else if let Some(words) = line.strip_prefix("The user wrote: ") {
            said.push(words.to_string());
        }
    }
    said.join(", ")
}

enum End {
    Halt(Halt),
    Failed(Problem),
    Gone(Problem),
}

impl From<Halt> for End {
    fn from(h: Halt) -> End {
        End::Halt(h)
    }
}
