//! One conversation with an agent over ACP: what it says becomes `Out`, what we want becomes messages for it.
//!
//! The protocol lets an agent do a step in two ways. It asks us to do it (write a file, run a command): then nothing
//! happens before a yes, and we do it ourselves. Or it does the step itself: then it should ask first
//! (`session/request_permission`), and holds that step until our answer. An agent that does neither only tells what it
//! did. Nobody can stop that, so it's shown, and the window says so where the user picks that agent.

use super::steps::{self, Read, text};
use super::term::{Heard, Term, Wish};
use super::tools::{Tool, Yes, key, merge, only_reads, tool_over};
use super::{harmless, opencode};
use crate::form::{self, Form, Said};
use crate::job::Job;
use crate::page::{self, Page, Waits, Words};
use crate::*;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet, VecDeque};
use std::time::Instant;

#[path = "page.rs"]
mod paged;
#[path = "serve.rs"]
mod serve;

/// When programs that still run after Stop are ended by force. The agent gets this long to do it itself.
const SWEEP: Duration = Duration::from_millis(250);
/// When Stop counts as done for the user, even if the agent hasn't confirmed it. Its programs are gone by then.
const LATE: Duration = Duration::from_millis(800);
/// When we end the agent itself, because it doesn't react.
const DEAD: Duration = Duration::from_secs(6);
/// How long a question waits for the file that it's about, which can come in a message of its own.
const SOON: Duration = Duration::from_secs(3);
/// A step that nobody was asked about is shown after this. Before that the agent may still ask us to do it.
const SHOW: Duration = Duration::from_millis(400);

const PLAN_FIRST: &str = "The user wants a plan first, so nothing may change and no command may run yet. Only read and search.";
const PLAN_NOTE: &str = "Plan first is on for this message: the user wants a plan before anything changes. Only read and \
    search. Don't change files or run commands: those steps are refused. When the plan is ready, end your answer with the \
    heading \"# Plan\" and the whole plan under it, so the user can read it and start with it.";

/// Our name for the mode of an agent that has it apart from its other choices.
const MODE: &str = "\0mode";
/// Modes that ask before a step, as agents name them. The first one an agent has is used.
///
/// Not `read-only` of codex-acp (2.16.1, with Codex 0.178.0). It asks before an edit, and before a command only when the
/// model wants it to run outside the sandbox: any other command runs without a question (`approvalPolicy: on-request`
/// in its `AgentMode.ts`, `render_decision_for_unmatched_command_for_platform` in `exec_policy.rs` of Codex). One that a
/// saved rule of the user allows runs without a question and without the sandbox, so it can write too.
/// On Windows it asks before every command only while the sandbox of Codex is off there, which we can't see.
const ASKING: [&str; 6] = [
    "default",
    "ask",
    "approve",
    "manual",
    "normal",
    "smart_approve",
];

/// A mode that lets the agent do steps without asking, by the words in its id or name.
fn skips_asking(id: &str, name: &str) -> bool {
    let words = format!("{id} {name}").to_lowercase();
    [
        "yolo", "bypass", "full", "auto", "skip", "danger", "accept", "allow", "trust", "never",
        "brave",
    ]
    .iter()
    .any(|w| words.contains(w))
}
/// The agent wants a sign-in first.
const AUTH: i64 = -32000;

pub struct Talk {
    out: UnboundedSender<Out>,
    /// None after hanging up.
    to: Option<UnboundedSender<Value>>,
    heard: UnboundedSender<Heard>,
    kind: AgentKind,
    name: String,
    root: PathBuf,
    guard: Vec<(String, String)>,
    page: Page,
    /// How often it was used.
    pages: u64,
    /// The process and its number.
    job: Option<(Arc<Job>, u32)>,
    /// Programs that ran before the first message, such as servers with tools. Stop leaves them alone.
    keep: Option<Vec<u32>>,
    setting: Setting,
    model: Option<String>,
    effort: Option<Effort>,
    resume: Option<String>,
    said: Vec<String>,
    /// What the agent told of the old chat while it opened it.
    told: HashMap<String, String>,

    requests: u64,
    waits: HashMap<u64, What>,
    can: Value,
    session: Option<String>,
    options: Vec<Value>,
    modes: Value,
    /// The mode it began in: what the user set in the agent itself.
    first_mode: Option<String>,
    /// Choices we already asked for, so that one that doesn't work isn't asked again and again.
    tried: HashSet<(String, String)>,
    /// The agent refused to go to this mode: why, as it said.
    mode_refused: Option<(String, String)>,
    ready: bool,
    /// Until when it has to say something while it starts.
    patience: Duration,
    deadline: Option<Instant>,

    busy: bool,
    turn: Option<Instant>,
    stop: Option<Stop>,
    queue: VecDeque<(Id, Vec<Value>)>,
    /// Ours, to go on in the same turn.
    follow: Option<String>,
    /// Why steps were refused, when the agent couldn't hear that with the no itself.
    whys: Vec<String>,
    /// Told with the next message.
    notes: Vec<String>,

    asks: HashMap<Id, Ask>,
    /// Questions that wait for what they are about: until when, the request, and what it asks.
    held: Vec<(Instant, Value, Value)>,
    tools: HashMap<String, Tool>,
    terms: HashMap<String, Term>,
    /// Of every terminal of this turn, also when its command is done: that can have started something.
    jobs: Vec<Arc<Job>>,
    seen: crate::kept::Seen,
    terms_made: u64,
    block: Option<Block>,
    /// The plan, while Plan first is on.
    plan: Option<String>,
    /// Filled when the process has to end now.
    pub over: Option<Option<Problem>>,
}

struct Stop {
    at: Instant,
    /// A message for right now follows, so the turn goes on.
    again: bool,
}

/// The id of the choice, what it is now, and which there are, each with a name.
type Mode = (String, String, Vec<(String, String)>);

/// What an answer of the agent is about.
enum What {
    Hello,
    Open {
        old: bool,
    },
    Choice {
        id: String,
        value: String,
        model: bool,
    },
    Prompt,
}

struct Block {
    id: Id,
    kind: DeltaKind,
    /// The agent's number of the message.
    of: String,
    text: String,
    /// How much of it the window has already.
    sent: usize,
    at: Instant,
}

struct Ask {
    what: Asked,
    key: String,
    tool: Option<String>,
    steps: Vec<Read>,
}

enum Asked {
    Permission {
        requests: Vec<Value>,
        options: Value,
    },
    Write {
        request: Value,
        path: String,
        content: String,
    },
    Read {
        request: Value,
        params: Value,
    },
    Run {
        request: Value,
        wish: Box<Wish>,
    },
    /// A tool of ours.
    Page {
        name: String,
        input: Value,
        answer: tokio::sync::oneshot::Sender<Value>,
        began: Arc<tokio::sync::Notify>,
    },
    /// With a request: the agent has a question of its own for this. Without: ours, after its turn.
    Plan(Option<(Value, Value)>),
    Form(Value, Form),
}

impl Asked {
    /// Something to do, and not a question about what the user wants.
    fn is_step(&self) -> bool {
        !matches!(self, Asked::Plan(_) | Asked::Form(..))
    }
}

/// How a conversation begins.
pub struct Begin {
    pub kind: AgentKind,
    pub how: Start,
    /// Settings for Git that every program of the agent gets.
    pub guard: Vec<(String, String)>,
    pub job: Option<(Arc<Job>, u32)>,
    pub patience: Duration,
}

/// The words in a part of a message.
fn words(v: &Value) -> String {
    match text(&v["type"]) {
        "text" => text(&v["text"]).into(),
        "resource_link" => format!("[{}]({})", one_line(text(&v["name"])), text(&v["uri"])),
        "resource" => text(&v["resource"]["text"]).into(),
        _ => String::new(),
    }
}

/// Where the heading of the plan begins.
fn plan_at(all: &str) -> Option<usize> {
    let (mut at, mut code) = (0, false);
    for line in all.split_inclusive('\n') {
        if line.trim_start().starts_with("```") {
            code = !code;
        }
        let heading = line.trim_start_matches('#');
        let name = heading.trim().trim_end_matches(':');
        if !code && heading.len() < line.len() && name.eq_ignore_ascii_case("plan") {
            return Some(at);
        }
        at += line.len();
    }
    None
}

fn detail(error: &Value) -> String {
    let said = text(&error["message"]);
    let more = &error["data"];
    let detail = match more.is_null() {
        true => said.into(),
        false => format!("{said}\n{more}"),
    };
    if super::sensitive(&detail) {
        return match error["code"].as_i64() {
            Some(code) => format!("Error {code}. {}", super::HIDDEN),
            None => super::HIDDEN.into(),
        };
    }
    detail
}

fn cancelled() -> Value {
    json!({ "outcome": { "outcome": "cancelled" } })
}

impl Talk {
    pub fn new(
        out: UnboundedSender<Out>,
        to: UnboundedSender<Value>,
        heard: UnboundedSender<Heard>,
        begin: Begin,
    ) -> Talk {
        let Begin {
            kind,
            how,
            guard,
            job,
            patience,
        } = begin;
        let mut notes = vec![];
        if how.resume.is_none() {
            // We switched off what is in the project, and then OpenCode doesn't read this either.
            if kind == AgentKind::OpenCode {
                notes.extend(opencode::project_rules(&how.cwd));
            }
            if how.setting == Setting::OnItsOwn {
                notes.push(ALONE.trim().into());
                notes.push(crate::DRAWS.into());
            }
        }
        let mut talk = Talk {
            out,
            to: Some(to),
            heard,
            kind,
            name: name(kind),
            page: Page::new(&how.plugs),
            pages: 0,
            root: how.cwd,
            guard,
            job,
            keep: None,
            setting: how.setting,
            model: how.model.filter(|m| m != opencode::OWN_CHOICE),
            effort: how.effort,
            resume: how.resume,
            said: how.said,
            told: HashMap::new(),
            requests: 0,
            waits: HashMap::new(),
            can: Value::Null,
            session: None,
            options: vec![],
            modes: json!({}),
            first_mode: None,
            tried: HashSet::new(),
            mode_refused: None,
            ready: false,
            patience,
            deadline: Some(Instant::now() + patience),
            busy: false,
            turn: None,
            stop: None,
            queue: VecDeque::new(),
            follow: None,
            whys: vec![],
            notes,
            asks: HashMap::new(),
            held: vec![],
            tools: HashMap::new(),
            terms: HashMap::new(),
            jobs: vec![],
            seen: Default::default(),
            terms_made: 0,
            block: None,
            plan: None,
            over: None,
        };
        talk.request("initialize", super::hello(), What::Hello);
        talk
    }

    pub fn is_busy(&self) -> bool {
        self.busy
    }

    /// Something happens by itself after a while, so `tick` has to be called.
    pub fn waits(&self) -> bool {
        self.stop.is_some()
            || self.deadline.is_some()
            || !self.held.is_empty()
            || self.tools.values().any(Tool::hidden)
    }

    // ---------- what the engine wants

    pub fn command(&mut self, command: In) {
        match command {
            In::Send {
                id,
                text,
                files,
                when,
            } => self.send(id, text, files, when),
            In::Drop { id } => {
                if let Some(i) = self.queue.iter().position(|(q, _)| *q == id) {
                    self.queue.remove(i);
                    self.emit(Out::Dropped { id });
                    self.nothing_left();
                }
            }
            In::Allow { ask } => {
                if self.asks.get(&ask).is_some_and(|a| a.what.is_step())
                    && let Some(ask) = self.asks.remove(&ask)
                {
                    self.allowed(ask);
                }
            }
            In::Deny { ask, why } => {
                if let Some(ask) = self.asks.remove(&ask) {
                    let ours = matches!(ask.what, Asked::Plan(None));
                    self.refuse(ask, &why);
                    if ours && !self.busy {
                        self.end_turn(|ms| Body::TurnDone {
                            ms,
                            lines: Lines::default(),
                        });
                        self.next();
                    }
                }
            }
            In::Answer { ask, given } => match self.asks.remove(&ask) {
                Some(Ask {
                    what: Asked::Form(request, mut form),
                    ..
                }) => match form.answered(given) {
                    Said::Reply(answer) => self.reply(&request, answer),
                    Said::Again => self.ask_form(request, form),
                },
                Some(Ask {
                    what: Asked::Plan(request),
                    ..
                }) => self.plan_answered(request, given),
                // A step needs a yes or a no.
                Some(other) => drop(self.asks.insert(ask, other)),
                None => {}
            },
            In::Set {
                setting,
                model,
                effort,
            } => self.set(setting, model, effort),
            In::Page { id, said } => self.page_said(&id, &said),
            In::Made { id, said } => self.made(&id, &said),
            In::Stop => self.stop(false),
            // The protocol can't end one helper. And the caller does Close: it has the process.
            In::StopHelper { .. } | In::Ends { .. } | In::Close => {}
        }
    }

    fn send(&mut self, id: Id, words: String, files: Vec<PathBuf>, when: When) {
        // Each file is a part, but many agents make one text of all parts.
        let words = match files.is_empty() {
            true => words,
            false => crate::with_more(words),
        };
        let mut content = vec![json!({ "type": "text", "text": words })];
        for part in files.iter().flat_map(|f| crate::chat::attached(f)) {
            let source = &part["source"];
            content.push(match part["type"] == "image" {
                true => json!({ "type": "image", "mimeType": source["media_type"], "data": source["data"] }),
                false => part,
            });
        }
        if when == When::Now {
            self.queue.push_front((id, content));
            if self.busy && self.stop.is_none() {
                self.stop(true);
            } else if !self.busy {
                // A plan that waits for an answer doesn't hold this.
                self.expire_asks();
            }
        } else {
            // The protocol has no message for an agent that is busy. So it goes when this turn is over.
            self.queue.push_back((id, content));
        }
        if !self.busy {
            self.open_turn();
        }
        self.next();
    }

    /// Gives the agent what waits, if it can take it.
    fn next(&mut self) {
        let plan = self
            .asks
            .values()
            .any(|a| matches!(a.what, Asked::Plan(None)));
        if !self.ready || self.busy || self.over.is_some() || plan {
            return;
        }
        if (self.follow.is_some() || !self.queue.is_empty())
            && let Some(why) = self.fails_open()
        {
            return self.wont_ask(why);
        }
        let mut content = if let Some(words) = self.follow.take() {
            vec![json!({ "type": "text", "text": words })]
        } else if let Some((id, content)) = self.queue.pop_front() {
            self.emit(Out::Read { id });
            content
        } else {
            return;
        };
        if self.stop.take().is_some() {
            self.sweep();
        }
        self.open_turn();
        if self.keep.is_none() {
            self.keep = Some(
                self.job
                    .as_ref()
                    .map(|(j, _)| j.programs())
                    .unwrap_or_default(),
            );
        }
        if self.can["promptCapabilities"]["image"] != true {
            // The line before it has its name, so the agent can look for itself.
            content.retain(|c| c["type"] != "image");
        }
        // A command only works at the very beginning. Then the next message has the notes.
        if !text(&content[0]["text"]).trim_start().starts_with('/') {
            let mut notes = std::mem::take(&mut self.notes);
            if self.setting == Setting::PlanFirst {
                notes.push(PLAN_NOTE.into());
            }
            if !notes.is_empty() {
                let words = format!(
                    "Notes from Savrion, the app that the user works in. The user's message comes after them.\n\n{}",
                    notes.join("\n\n")
                );
                content.insert(0, json!({ "type": "text", "text": words }));
            }
        }
        self.busy = true;
        self.plan = None;
        self.whys.clear();
        let params = json!({ "sessionId": self.session, "prompt": content });
        self.request("session/prompt", params, What::Prompt);
    }

    fn set(&mut self, setting: Option<Setting>, model: Option<String>, effort: Option<Effort>) {
        if let Some(setting) = setting {
            if setting == Setting::OnItsOwn && self.setting != setting {
                self.notes.push(ALONE.trim().into());
            }
            self.setting = setting;
            if setting == Setting::PlanFirst {
                self.shut_gates();
            }
        }
        if let Some(model) = model {
            self.model = Some(model).filter(|m| m != opencode::OWN_CHOICE);
        }
        self.effort = effort.or(self.effort);
        self.tried.clear();
        self.mode_refused = None;
        if self.ready {
            // The next message waits until the agent took it.
            self.ready = self.busy;
            self.choose();
        }
    }

    /// Refuses what waits for an answer and what was allowed but hasn't begun, except for reading.
    fn shut_gates(&mut self) {
        let acts = |a: &Ask| a.what.is_step() && !only_reads(&a.steps);
        let all = self.asks.iter().filter(|(_, a)| acts(a));
        for id in all.map(|(id, _)| id.clone()).collect::<Vec<_>>() {
            if let Some(ask) = self.asks.remove(&id) {
                self.refuse(ask, PLAN_FIRST);
                self.body(Body::Expired { question: id });
            }
        }
        for tool in self.tools.values_mut() {
            tool.yes.clear();
        }
    }

    /// Ends what the agent does now, and every program it started. `again`: only to make room for a message.
    fn stop(&mut self, again: bool) {
        if !again {
            for (id, _) in std::mem::take(&mut self.queue) {
                self.emit(Out::Dropped { id });
            }
        }
        self.follow = None;
        self.whys.clear();
        self.plan = None;
        self.expire_asks();
        for waits in self.page.stop() {
            if let Waits::Acp(_, answer) = waits {
                let _ = answer.send(Words::no(STOPPED).mcp());
            }
        }
        for term in self.terms.values_mut() {
            term.kill();
        }
        if self.busy {
            self.stop = Some(Stop {
                at: Instant::now(),
                again,
            });
            self.notify("session/cancel", json!({ "sessionId": self.session }));
        } else if !again {
            self.nothing_left();
        }
    }

    /// Called at least every 50 ms while `waits` says so.
    pub fn tick(&mut self) {
        let now = Instant::now();
        if self.deadline.is_some_and(|d| now >= d) {
            self.deadline = None;
            let words = format!(
                "{} doesn't answer. Look in Settings, Agents and models if its command is right.",
                self.name
            );
            let detail = Some("no answer while it started".into());
            self.over = Some(Some(problem(ProblemKind::AgentCrashed, &words, detail)));
            return;
        }
        let (due, later) = std::mem::take(&mut self.held)
            .into_iter()
            .partition(|h| now >= h.0);
        self.held = later;
        for (_, request, params) in due {
            self.permission(request, params);
        }
        let late = self
            .tools
            .iter()
            .filter(|(_, t)| t.hidden() && t.since.elapsed() >= SHOW);
        for id in late.map(|(id, _)| id.clone()).collect::<Vec<_>>() {
            self.show(&id);
        }
        let Some(stop) = &self.stop else { return };
        let (passed, again) = (stop.at.elapsed(), stop.again);
        if passed >= SWEEP {
            self.sweep();
        }
        if passed >= LATE && !again {
            self.end_turn(|ms| Body::TurnStopped { ms, text: None });
        }
        if passed >= DEAD {
            self.stop = None;
            if self.busy {
                let words = format!("{} didn't react and was ended.", self.name);
                let detail = Some("no answer to session/cancel".into());
                let stuck = problem(ProblemKind::AgentCrashed, &words, detail);
                self.over = Some(again.then_some(stuck));
            }
        }
    }

    /// The turn is over. What somebody can use goes on, such as a website (see `kept.rs`), and the rest of it ends.
    fn left_over(&mut self) {
        let mut programs = vec![];
        if let (Some((job, _)), Some(keep)) = (&self.job, &self.keep) {
            programs.extend(self.seen.go_on(job, keep));
        }
        for job in &self.jobs {
            programs.extend(self.seen.go_on(job, &[]));
        }
        if !programs.is_empty() {
            self.emit(Out::Kept { programs });
        }
        self.sweep();
        self.jobs.clear();
    }

    fn sweep(&self) {
        self.jobs.iter().for_each(|job| job.end());
        if let (Some((job, _)), Some(keep)) = (&self.job, &self.keep) {
            job.end_others(keep);
        }
    }

    // ---------- what the agent says

    pub fn line(&mut self, line: &str) {
        if line.trim().is_empty() {
            return;
        }
        if self.deadline.is_some() {
            self.deadline = Some(Instant::now() + self.patience);
        }
        // Some write a line for people there. It means nothing to us, and it's kept for whoever looks for a problem.
        let Some(v) = serde_json::from_str::<Value>(line)
            .ok()
            .filter(Value::is_object)
        else {
            let raw = if super::sensitive(line) {
                super::HIDDEN
            } else {
                line
            };
            return self.body(Body::Unknown { raw: raw.into() });
        };
        match (v["method"].as_str(), v.get("id")) {
            (Some(method), Some(id)) => self.asked(method, id.clone(), v["params"].clone()),
            (Some("session/update"), None) => self.update(&v["params"]),
            (Some("$/cancel_request"), None) => self.given_up(&v["params"]["requestId"]),
            (Some(_), None) => {}
            (None, Some(id)) => {
                if let Some(what) = id.as_u64().and_then(|id| self.waits.remove(&id)) {
                    self.answered(what, &v);
                }
            }
            (None, None) => {
                let raw = if super::sensitive(&v.to_string()) {
                    super::HIDDEN.into()
                } else {
                    v
                };
                self.body(Body::Unknown { raw });
            }
        }
    }

    fn answered(&mut self, what: What, v: &Value) {
        let (r, error) = (&v["result"], &v["error"]);
        // A result can be explicitly null. A malformed error can't establish that
        // a saved chat was lost or that it's safe to release the next prompt.
        let valid = if error.is_null() {
            v.get("result").is_some()
        } else {
            v.get("result").is_none() && error["code"].is_i64() && error["message"].is_string()
        };
        if !valid {
            return self.cannot(
                "sent an invalid reply",
                "Check what changed before trying again.".into(),
            );
        }
        match what {
            What::Hello if error.is_null() => self.open(r),
            What::Hello => self.cannot("couldn't start", detail(error)),
            What::Open { old: true } if error.is_null() && !r.is_null() && !r.is_object() => self
                .cannot(
                    "didn't confirm the saved chat",
                    "Invalid session reply.".into(),
                ),
            What::Open { old } if error.is_null() => self.opened(r, old),
            What::Open { old } => self.not_opened(error, old),
            What::Choice { id, value, model } => {
                if let Some(all) = r["configOptions"].as_array() {
                    self.new_options(all.clone());
                }
                if !error.is_null() && model {
                    let value = one_line(&value);
                    let text = format!(
                        "{} doesn't offer the model {value} now, so it uses its own choice.",
                        self.name
                    );
                    self.body(Body::Note { text });
                }
                if error.is_null() && id == MODE {
                    self.modes["currentModeId"] = value.clone().into();
                }
                if !error.is_null() && self.mode().is_some_and(|(m, ..)| m == id) {
                    self.mode_refused = Some((value.clone(), detail(error)));
                }
                if error.is_null() && id == super::MODEL {
                    let ours = self.options.iter_mut().find(|o| o["id"] == super::MODEL);
                    if let Some(o) = ours {
                        o["currentValue"] = value.into();
                    }
                }
                self.choose();
            }
            // A malformed reply leaves the outcome unknown. End this connection
            // before prompt_over can complete the turn or send another message.
            What::Prompt if error.is_null() && text(&r["stopReason"]).trim().is_empty() => self
                .cannot(
                    "didn't confirm how the turn ended",
                    "Check what changed before trying again.".into(),
                ),
            What::Prompt => self.prompt_over(r, error),
        }
    }

    fn cannot(&mut self, what: &str, detail: String) {
        let words = format!("{} {what}.", self.name);
        self.over = Some(Some(problem(ProblemKind::Other, &words, Some(detail))));
    }

    fn open(&mut self, r: &Value) {
        if r["protocolVersion"].as_u64() != Some(super::VERSION) {
            let detail = format!("protocolVersion: {}", r["protocolVersion"]);
            return self.cannot(
                "speaks another version of the Agent Client Protocol than Savrion",
                detail,
            );
        }
        self.can = r["agentCapabilities"].clone();
        let mut params = json!({ "cwd": self.root, "mcpServers": self.page_server().into_iter().collect::<Value>() });
        let Some(old) = self.resume.clone() else {
            return self.request("session/new", params, What::Open { old: false });
        };
        if old.trim().is_empty() {
            return self.cannot(
                "can't reopen this chat",
                "The saved chat ID is blank.".into(),
            );
        }
        params["sessionId"] = old.into();
        let load = self.can["loadSession"] == true;
        let resume = self.can["sessionCapabilities"]["resume"].is_object();
        // Loading tells the whole chat again, so then we hear whether it kept its last words.
        let method = match (load, resume) {
            (true, false) => "session/load",
            (true, true) if !self.said.is_empty() => "session/load",
            (_, true) => "session/resume",
            (false, false) => return self.lost("it can't go on with an old chat".into()),
        };
        self.request(method, params, What::Open { old: true });
    }

    fn lost(&mut self, detail: String) {
        let words = format!("{} doesn't have this chat anymore.", self.name);
        self.over = Some(Some(problem(ProblemKind::ChatLost, &words, Some(detail))));
    }

    fn not_opened(&mut self, error: &Value, old: bool) {
        if super::wants_sign_in(error) {
            self.over = Some(Some(self.signed_out(error)));
        } else if old {
            self.lost(detail(error));
        } else {
            self.cannot("couldn't begin a chat", detail(error));
        }
    }

    fn signed_out(&self, error: &Value) -> Problem {
        let how = match self.kind {
            AgentKind::OpenCode => "Run “opencode auth login” in a terminal",
            _ => "Sign in with its own program",
        };
        let words = format!("{} needs a sign-in. {how}, then try again.", self.name);
        problem(ProblemKind::SignedOut, &words, Some(detail(error)))
    }

    fn opened(&mut self, r: &Value, old: bool) {
        let id = match old {
            true => self.resume.clone(),
            false => r["sessionId"]
                .as_str()
                .filter(|id| !id.trim().is_empty())
                .map(Into::into),
        };
        let Some(id) = id else {
            return self.not_opened(&json!({ "message": "no sessionId" }), old);
        };
        self.deadline = None;
        if !self.told.is_empty() {
            let said = std::mem::take(&mut self.said);
            let kept = |s: &str| self.told.values().any(|t| t.contains(s.trim()));
            self.notes.extend(unsaved_note(&said, kept));
        }
        self.told.clear();
        self.session = Some(id.clone());
        self.emit(Out::Session { id });
        if let Some(all) = r["configOptions"].as_array() {
            self.options = all.clone();
        }
        if r["modes"].is_object() {
            self.modes = r["modes"].clone();
        }
        if super::option(&self.options, "model").is_none() {
            self.options.extend(super::older_models(&r["models"]));
        }
        self.first_mode = self.mode().map(|(_, now, _)| now);
        self.choose();
    }

    /// The agent's choices, as it tells them again. The models that it tells the older way (`\0model`) aren't among
    /// them, so they're kept, with the model chosen last, as long as no choice of a model comes instead.
    fn new_options(&mut self, all: Vec<Value>) {
        let older = self
            .options
            .iter()
            .find(|o| o["id"] == super::MODEL)
            .cloned();
        self.options = all;
        if super::option(&self.options, "model").is_none() {
            self.options.extend(older);
        }
    }

    /// The choice of a mode: its id, what it is now, and which there are, each with a name.
    fn mode(&self) -> Option<Mode> {
        if let Some(o) = super::option(&self.options, "mode") {
            let id = text(&o["id"]).into();
            return Some((id, text(&o["currentValue"]).into(), super::values(o)));
        }
        let all = self.modes["availableModes"].as_array()?.iter();
        let all = all.map(|m| (text(&m["id"]).into(), text(&m["name"]).into()));
        Some((
            MODE.into(),
            text(&self.modes["currentModeId"]).into(),
            all.collect(),
        ))
    }

    /// Under Ask me and Automatic: why the agent would do steps without asking first, as far as its mode tells. An agent
    /// without modes, OpenCode (told to ask in its environment) and one in a mode that asks go on.
    fn fails_open(&self) -> Option<String> {
        if !matches!(self.setting, Setting::AskMe | Setting::Automatic)
            || self.kind == AgentKind::OpenCode
        {
            return None;
        }
        if let Some((to, why)) = &self.mode_refused {
            return Some(format!(
                "It refused to switch to its mode “{}”: {why}",
                one_line(to)
            ));
        }
        let (_, now, all) = self.mode()?;
        let name = all.iter().find(|(id, _)| *id == now).map_or("", |(_, n)| n);
        skips_asking(&now, name).then(|| {
            let shown = if name.is_empty() { &now } else { name };
            format!(
                "Its mode is “{}”, which doesn't ask first, and it has no mode that asks.",
                one_line(shown)
            )
        })
    }

    /// Fails closed: nothing is sent to an agent that would do steps without asking while the user wants a question.
    fn wont_ask(&mut self, detail: String) {
        if matches!(self.kind, AgentKind::Acp(_)) {
            super::saw_unasked(self.kind);
        }
        let words = format!(
            "{} can't be set to ask before each step, so Savrion didn't send your message and nothing ran. Choose \
             Full access to let it work without asking, or choose another agent.",
            self.name
        );
        self.over = Some(Some(problem(ProblemKind::Other, &words, Some(detail))));
    }

    /// Asks for the first choice that isn't as the user wants it. One at a time: another model can bring other efforts.
    /// Once all are, the messages go.
    fn choose(&mut self) {
        if self
            .waits
            .values()
            .any(|w| matches!(w, What::Choice { .. }))
        {
            return;
        }
        let mut wanted: Vec<(String, String, bool)> = vec![];
        if let Some((id, now, all)) = self.mode() {
            let has = |name: &str| {
                let is = |(v, n): &&(String, String)| {
                    v.eq_ignore_ascii_case(name) || n.eq_ignore_ascii_case(name)
                };
                all.iter().find(is).map(|(v, _)| v.clone())
            };
            let named = |v: &str| all.iter().find(|(id, _)| id == v).map_or("", |(_, n)| n);
            let to = match (self.setting, self.kind) {
                (Setting::PlanFirst, _) => has("plan"),
                (_, AgentKind::OpenCode) => has("build"),
                // Never a mode that does more by itself: the yes for a step comes from Savrion.
                (Setting::OnItsOwn, _) => self
                    .first_mode
                    .clone()
                    .filter(|f| has("plan").as_ref() != Some(f))
                    .or_else(|| has("default")),
                // A mode that does steps without asking would leave nothing for the user to answer.
                _ => self
                    .first_mode
                    .clone()
                    .filter(|f| has("plan").as_ref() != Some(f) && !skips_asking(f, named(f)))
                    .or_else(|| ASKING.iter().find_map(|a| has(a))),
            };
            wanted.extend(to.filter(|to| *to != now).map(|to| (id, to, false)));
        }
        if let (Some(o), Some(to)) = (super::option(&self.options, "model"), &self.model)
            && o["currentValue"] != to.as_str()
        {
            wanted.push((text(&o["id"]).into(), to.clone(), true));
        }
        if let (Some(o), Some(to)) = (super::option(&self.options, "thought_level"), self.effort) {
            let is = |(v, n): &(String, String)| super::effort(v).or(super::effort(n)) == Some(to);
            let value = super::values(o).into_iter().find(is).map(|(v, _)| v);
            let value = value.filter(|v| o["currentValue"] != v.as_str());
            wanted.extend(value.map(|v| (text(&o["id"]).into(), v, false)));
        }
        let next = wanted
            .into_iter()
            .find(|(id, v, _)| self.tried.insert((id.clone(), v.clone())));
        let Some((id, value, model)) = next else {
            self.ready = true;
            return self.next();
        };
        let (method, params) = match id.as_str() {
            MODE => (
                "session/set_mode",
                json!({ "sessionId": self.session, "modeId": value }),
            ),
            super::MODEL => (
                "session/set_model",
                json!({ "sessionId": self.session, "modelId": value }),
            ),
            _ => {
                let params = json!({ "sessionId": self.session, "configId": id, "value": value });
                ("session/set_config_option", params)
            }
        };
        self.request(method, params, What::Choice { id, value, model });
    }

    fn update(&mut self, p: &Value) {
        let u = &p["update"];
        let kind = text(&u["sessionUpdate"]);
        if self.session.is_none() {
            // It tells the old chat again. The user has that already.
            if kind == "agent_message_chunk" {
                let all = self.told.entry(text(&u["messageId"]).into()).or_default();
                all.push_str(&words(&u["content"]));
            } else if kind == "available_commands_update" {
                self.skills(u);
            }
            return;
        }
        // Another conversation inside the agent, such as one of a helper.
        if p["sessionId"].as_str() != self.session.as_deref() {
            return;
        }
        match kind {
            "agent_message_chunk" if picture::picture(&u["content"]).is_some() => {
                self.shows(&u["content"]);
            }
            "agent_message_chunk" => self.write(DeltaKind::Text, u),
            "agent_thought_chunk" => self.write(DeltaKind::Thinking, u),
            "tool_call" | "tool_call_update" => self.tool(u),
            "plan" => self.todo(&u["entries"]),
            "available_commands_update" => self.skills(u),
            "config_option_update" => {
                self.new_options(u["configOptions"].as_array().cloned().unwrap_or_default());
            }
            "current_mode_update" => self.modes["currentModeId"] = u["currentModeId"].clone(),
            "current_model_update" => {
                let older = self.options.iter_mut().find(|o| o["id"] == super::MODEL);
                if let Some(o) = older {
                    o["currentValue"] = u["currentModelId"].clone();
                }
            }
            "usage_update" => {
                let n = |v: &Value| v.as_u64().unwrap_or(0).min(u32::MAX.into()) as u32;
                let context = Context {
                    used: n(&u["used"]),
                    max: n(&u["size"]),
                };
                if context.max > 0 {
                    self.body(Body::ContextSize { context });
                }
            }
            "compaction_update" => match text(&u["status"]) {
                "in_progress" => self.body(Body::Compacting {}),
                "completed" => self.body(Body::Compacted {}),
                _ => {}
            },
            // What the user said, or bookkeeping that the window doesn't show.
            _ => {}
        }
    }

    /// These are commands: the window puts `/name` at the start of the message, and the agent reads it there.
    fn skills(&self, u: &Value) {
        let one = |c: &Value| Skill {
            name: format!("/{}", text(&c["name"]).trim().trim_start_matches('/')),
            about: one_line(text(&c["description"])),
        };
        let all = u["availableCommands"]
            .as_array()
            .into_iter()
            .flatten()
            .map(one);
        self.emit(Out::Skills {
            // A name with a space or a line break would put words of its own in the message.
            skills: all
                .filter(|s| {
                    s.name.len() > 1
                        && !s
                            .name
                            .contains(|c: char| c.is_whitespace() || c.is_control())
                })
                .collect(),
        });
    }

    fn todo(&self, all: &Value) {
        let one = |t: &Value| TodoItem {
            text: one_line(text(&t["content"])),
            state: match text(&t["status"]) {
                "completed" => TodoState::Done,
                "in_progress" => TodoState::Doing,
                _ => TodoState::Open,
            },
        };
        let all = all
            .as_array()
            .into_iter()
            .flatten()
            .filter(|t| t["status"] != "cancelled");
        self.body(Body::Todo {
            items: all.map(one).collect(),
        });
    }

    // ---------- words

    fn write(&mut self, kind: DeltaKind, u: &Value) {
        let (more, of) = (words(&u["content"]), text(&u["messageId"]));
        if more.is_empty() || self.turn.is_none() {
            return;
        }
        if self
            .block
            .as_ref()
            .is_none_or(|b| b.kind != kind || b.of != of)
        {
            self.flush();
            let (id, of, at) = (new_id(), of.to_string(), Instant::now());
            self.block = Some(Block {
                id,
                kind,
                of,
                text: String::new(),
                sent: 0,
                at,
            });
        }
        let plan = self.setting == Setting::PlanFirst && kind == DeltaKind::Text;
        let Some(b) = &mut self.block else { return };
        b.text.push_str(&more);
        // The plan itself comes as a question, so it isn't in the chat twice.
        let to = match plan {
            true => {
                let last = b.text.rfind('\n').map_or(0, |i| i + 1);
                let open = if b.text[last..].starts_with('#') {
                    last
                } else {
                    b.text.len()
                };
                plan_at(&b.text).map_or(open, |at| at.min(open))
            }
            false => b.text.len(),
        };
        if to > b.sent {
            let add = b.text[b.sent..to].to_string();
            b.sent = to;
            let id = b.id.clone();
            self.emit(Out::Delta { id, kind, add });
        }
    }

    /// A picture in the answer stands between what was said before and after it.
    fn shows(&mut self, part: &Value) {
        if self.turn.is_none() {
            return;
        }
        // In the middle of a plan that would cut the plan in two, and only the last part would be asked about.
        let plan = self.setting == Setting::PlanFirst
            && self
                .block
                .as_ref()
                .is_some_and(|b| b.kind == DeltaKind::Text && plan_at(&b.text).is_some());
        if !plan {
            self.flush();
        }
        self.pictures(None, picture::pictures([part]));
    }

    fn pictures(&self, step: Option<Id>, all: Vec<Picture>) {
        if !all.is_empty() {
            let helper = None;
            self.emit(Out::Pictures { helper, step, all });
        }
    }

    /// What it was saying is finished.
    fn flush(&mut self) {
        let Some(b) = self.block.take() else { return };
        // It went on after its plan, so that wasn't the end.
        self.keep_plan();
        let (id, mut text) = (b.id, b.text);
        if b.kind == DeltaKind::Thinking {
            if !text.trim().is_empty() {
                let ms = b.at.elapsed().as_millis() as u64;
                self.body(Body::Thinking { id, text, ms });
            }
            return;
        }
        if self.setting == Setting::PlanFirst
            && let Some(at) = plan_at(&text)
        {
            let plan = text.split_off(at);
            let plan = plan.split_once('\n').map_or("", |(_, rest)| rest).trim();
            self.plan = Some(plan.to_string()).filter(|p| !p.is_empty());
        }
        if !text.trim().is_empty() || b.sent > 0 {
            self.body(Body::Agent { id, text });
        }
    }

    /// A plan that becomes no question is in the chat like anything else it says.
    fn keep_plan(&mut self) {
        if let Some(text) = self.plan.take() {
            self.body(Body::Agent { id: new_id(), text });
        }
    }

    // ---------- steps

    fn steps_of(&self, call: &Value) -> Vec<Read> {
        steps::read(
            call,
            &self.root,
            self.kind == AgentKind::OpenCode && cfg!(windows),
        )
    }

    fn tool(&mut self, u: &Value) {
        let id = text(&u["toolCallId"]).to_string();
        if id.is_empty() {
            return;
        }
        self.flush();
        if u["sessionUpdate"] == "tool_call" && self.tools.get(&id).is_some_and(|t| t.closed) {
            self.tools.remove(&id);
        }
        let tool = self.tools.entry(id.clone()).or_insert_with(|| Tool::new(u));
        tool.merge(u);
        // Our own tool shows its own step.
        if self.page.is_on() && paged::is_ours(&tool.call) {
            return tool_over(&mut self.tools, &id);
        }
        if self.kind == AgentKind::OpenCode && opencode::INTERNAL.contains(&tool.name.as_str()) {
            let todos = tool.call["rawInput"]["todos"].clone();
            let done = tool.name == "todowrite" && u["status"] == "completed";
            tool_over(&mut self.tools, &id);
            if done {
                self.todo(&todos);
            }
            return;
        }
        let parts = || u["content"].as_array().into_iter().flatten();
        let said: Vec<String> = parts()
            .filter(|c| c["type"] == "content")
            .map(|c| words(&c["content"]))
            .collect();
        if !said.is_empty() {
            let delta = tool.hears(said.join("\n"));
            if let Some((id, add)) = delta {
                self.emit(Out::Delta {
                    id,
                    kind: DeltaKind::Output,
                    add,
                });
            }
        }
        // It shows a terminal that we run. That one has a step of its own already.
        let term = parts().find_map(|c| self.terms.get(c["terminalId"].as_str()?));
        if term.is_some_and(|t| t.tool != id)
            && let Some(tool) = self.tools.get_mut(&id).filter(|t| t.begun.is_none())
        {
            tool.closed = true;
        }
        // What a question was waiting for may be here.
        let its = |h: &(Instant, Value, Value)| h.2["toolCall"]["toolCallId"] == id.as_str();
        let (now, later) = std::mem::take(&mut self.held).into_iter().partition(its);
        self.held = later;
        for (until, request, params) in now {
            self.hold(until, request, params);
        }
        let ok = match text(&u["status"]) {
            "completed" => true,
            "failed" => false,
            _ => return,
        };
        // It ended while its question was still open, so nobody needs the answer.
        let open = self
            .asks
            .iter()
            .filter(|(_, a)| a.tool.as_ref() == Some(&id));
        for question in open.map(|(q, _)| q.clone()).collect::<Vec<_>>() {
            self.asks.remove(&question);
            self.body(Body::Expired { question });
        }
        // It didn't ask. All we can do is show it.
        if ok {
            self.unasked(&id);
        }
        self.show(&id);
        self.close(&id, ok);
    }

    /// Notes an agent that did a step which changes something, or a command that isn't clearly only a look, while Savrion
    /// wanted a question first. From then on the window says that it can't be held.
    fn unasked(&mut self, id: &str) {
        if self.setting == Setting::OnItsOwn || !matches!(self.kind, AgentKind::Acp(_)) {
            return;
        }
        let Some(tool) = self.tools.get(id) else {
            return;
        };
        if tool.passed.is_some() || tool.refused || tool.closed {
            return;
        }
        let acts = |r: &Read| match r.step.kind {
            StepKind::Edit => true,
            // Agents run `ls` and the like by a list of their own. That says nothing about the rest of their steps.
            StepKind::Command => !harmless::only_reads(&tool.call, &self.root),
            _ => false,
        };
        if !self.steps_of(&tool.call).iter().any(acts) {
            return;
        }
        let first = !super::did_unasked(self.kind);
        super::saw_unasked(self.kind);
        if first {
            let text = format!(
                "{} did a step without asking first, so Savrion couldn't hold it for your answer. Ask me and \
                 Automatic can't hold its steps.",
                self.name
            );
            self.body(Body::Note { text });
        }
    }

    /// Shows a step that nobody was asked about.
    fn show(&mut self, id: &str) {
        let asks = self.asks.values().any(|a| a.tool.as_deref() == Some(id));
        let held = self
            .held
            .iter()
            .any(|h| h.2["toolCall"]["toolCallId"] == id);
        let Some(tool) = self.tools.get_mut(id) else {
            return;
        };
        if asks || held {
            tool.since = Instant::now();
            return;
        }
        if tool.closed || tool.refused || tool.begun.is_some() {
            return;
        }
        let call = tool.call.clone();
        let steps = self.steps_of(&call).into_iter().map(|r| r.step).collect();
        self.begin(id, steps);
    }

    fn begin(&mut self, tool: &str, steps: Vec<Step>) {
        let Some(t) = self.tools.get_mut(tool).filter(|t| t.begun.is_none()) else {
            return;
        };
        t.begun = Some(Instant::now());
        t.steps = steps.clone();
        for step in steps {
            self.body(Body::StepStarted { step });
        }
    }

    fn close(&mut self, id: &str, ok: bool) {
        let Some(tool) = self.tools.get_mut(id) else {
            return;
        };
        let begun = tool.begun.filter(|_| !tool.closed);
        let (steps, code) = (tool.steps.clone(), tool.code);
        let parts = tool.call["content"].as_array().into_iter().flatten();
        let all = picture::pictures(parts.map(|c| &c["content"]));
        let output = std::mem::take(&mut tool.output);
        tool_over(&mut self.tools, id);
        let Some(begun) = begun else { return };
        let ms = begun.elapsed().as_millis() as u64;
        let mut output = Some(output).filter(|o| !o.trim().is_empty() && o != "(no output)");
        if let Some(step) = steps.first() {
            self.pictures(Some(step.id.clone()), all);
        }
        for step in steps {
            let code = code.filter(|_| step.kind == StepKind::Command);
            self.body(Body::StepDone {
                step,
                ok,
                ms,
                output: output.take(),
                full: None,
                code,
            });
        }
    }

    // ---------- turns

    fn prompt_over(&mut self, r: &Value, error: &Value) {
        self.busy = false;
        if let Some(stop) = self.stop.take() {
            self.sweep();
            self.flush();
            self.close_steps(false);
            if !stop.again {
                self.end_turn(|ms| Body::TurnStopped { ms, text: None });
            }
            return self.next();
        }
        self.flush();
        if !error.is_null() {
            let problem = match error["code"].as_i64() {
                Some(AUTH) => self.signed_out(error),
                _ => {
                    let words = format!("{} ran into a problem.", self.name);
                    problem(ProblemKind::Other, &words, Some(detail(error)))
                }
            };
            self.left_over();
            self.end_turn(|_| Body::TurnFailed { problem });
            return self.next();
        }
        if !self.whys.is_empty() {
            // Otherwise it would never know why, and what it can do about it.
            let whys = std::mem::take(&mut self.whys).join("\n\n");
            self.follow = Some(format!(
                "This comes from Savrion, the app that the user works in. It's about what you asked and what didn't \
                 happen.\n\n{whys}\n\nGo on with your work."
            ));
            self.keep_plan();
            self.close_steps(true);
            return self.next();
        }
        if let Some(plan) = self.plan.take() {
            self.close_steps(true);
            return self.ask_plan(None, plan);
        }
        let why = match text(&r["stopReason"]) {
            "max_tokens" => Some("The answer got too long for this model, so it ended early."),
            "max_turn_requests" => {
                Some("The agent reached its own limit of steps. Send a message to let it go on.")
            }
            "refusal" => Some("The model refused to go on with this."),
            "cancelled" => Some("The agent stopped by itself."),
            _ => None,
        };
        self.left_over();
        self.end_turn(|ms| match why {
            Some(why) => Body::TurnStopped {
                ms,
                text: Some(why.into()),
            },
            None => Body::TurnDone {
                ms,
                lines: Lines::default(),
            },
        });
        self.next();
    }

    fn open_turn(&mut self) {
        if self.turn.is_none() {
            self.turn = Some(Instant::now());
            self.body(Body::TurnStarted {});
        }
    }

    fn end_turn(&mut self, how: impl FnOnce(u64) -> Body) {
        if let Some(begun) = self.turn {
            self.flush();
            self.keep_plan();
            self.turn = None;
            let body = how(begun.elapsed().as_millis() as u64);
            // After a normal end what serves something goes on, and then its step isn't one that was cut off.
            self.close_steps(matches!(body, Body::TurnDone { .. }));
            self.body(body);
        }
    }

    /// A turn can be open while the agent never got a message for it.
    fn nothing_left(&mut self) {
        if !self.busy && self.queue.is_empty() {
            self.end_turn(|ms| Body::TurnStopped { ms, text: None });
        }
    }

    fn expire_asks(&mut self) {
        for (_, request, _) in std::mem::take(&mut self.held) {
            self.reply(&request, cancelled());
        }
        for (question, ask) in std::mem::take(&mut self.asks) {
            match ask.what {
                Asked::Permission { requests, .. } => {
                    for request in requests {
                        self.reply(&request, cancelled());
                    }
                }
                Asked::Write { request, .. }
                | Asked::Read { request, .. }
                | Asked::Run { request, .. } => {
                    self.fail(&request, -32800, STOPPED);
                }
                Asked::Plan(Some((request, _))) => self.reply(&request, cancelled()),
                Asked::Form(request, _) => self.reply(&request, json!({ "action": "cancel" })),
                Asked::Page { answer, .. } => drop(answer.send(Words::no(STOPPED).mcp())),
                Asked::Plan(None) => {}
            }
            self.body(Body::Expired { question });
        }
    }

    /// Everything that was open ends. `go_on`: what runs in a terminal of ours may go on.
    fn close_steps(&mut self, go_on: bool) {
        self.expire_asks();
        if !go_on {
            for (_, mut term) in std::mem::take(&mut self.terms) {
                for request in std::mem::take(&mut term.waits) {
                    self.reply(&request, serve::exit(None));
                }
                term.kill();
            }
        }
        let open = self
            .tools
            .iter()
            .filter(|(_, t)| !t.closed && t.begun.is_some());
        let mut open: Vec<(String, Instant)> = open.map(|(id, t)| (id.clone(), t.since)).collect();
        open.sort_by_key(|o| o.1);
        for (id, _) in open {
            let runs = self
                .terms
                .values()
                .any(|t| t.tool == id && t.code.is_none());
            self.close(&id, go_on && runs);
        }
        self.tools.clear();
    }

    pub fn gone(&mut self, problem: Option<Problem>) {
        self.flush();
        self.keep_plan();
        self.close_steps(false);
        self.emit(Out::Gone { problem });
    }

    pub fn end_programs(&mut self) {
        for term in self.terms.values_mut() {
            term.kill();
        }
        if let Some((job, _)) = &self.job {
            job.end();
        }
    }

    /// Closes the pipe to the agent, which makes it leave.
    pub fn hang_up(&mut self) {
        self.to = None;
    }

    // ---------- helping

    fn request(&mut self, method: &str, params: Value, what: What) {
        self.requests += 1;
        self.waits.insert(self.requests, what);
        self.put(
            json!({ "jsonrpc": "2.0", "id": self.requests, "method": method, "params": params }),
        );
    }

    fn notify(&self, method: &str, params: Value) {
        self.put(json!({ "jsonrpc": "2.0", "method": method, "params": params }));
    }

    fn reply(&self, request: &Value, result: Value) {
        self.put(json!({ "jsonrpc": "2.0", "id": request, "result": result }));
    }

    fn fail(&self, request: &Value, code: i64, why: &str) {
        let error = json!({ "code": code, "message": why });
        self.put(json!({ "jsonrpc": "2.0", "id": request, "error": error }));
    }

    fn put(&self, line: Value) {
        // If it can't be delivered anymore, the process is going away.
        let _ = self.to.as_ref().map(|to| to.send(line));
    }

    fn body(&self, body: Body) {
        self.seen.hear(&body);
        self.emit(Out::Body { helper: None, body });
    }

    fn emit(&self, out: Out) {
        // Nobody listens: the other channel closes too, and that ends the chat.
        let _ = self.out.send(out);
    }
}

const STOPPED: &str = "The user pressed Stop.";

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::sync::mpsc::unbounded_channel;

    #[test]
    fn a_command_with_a_file_is_only_read() {
        let dir = tempfile::tempdir().unwrap();
        let file = |name: &str, bytes: &[u8]| {
            let file = dir.path().join(name);
            std::fs::write(&file, bytes).unwrap();
            file
        };
        let mut p = Probe::new(None, json!({}));
        for words in ["/review", "!echo hello", " \n/review", "\u{feff}/review"] {
            for file in [
                file("terminal.txt", b"Hello"),
                file("page-note-1.txt", b"Hello"),
                file("a.png", b"\x89PNG"),
                file("odd.bin", &[0, 1]),
            ] {
                let read = p.read(words, vec![file]);
                assert!(
                    read.starts_with(&format!("The user asks: {words}The user added the ")),
                    "{read}"
                );
            }
            assert_eq!(p.read(words, vec![]), words);
        }
        let plain = p.read("Look", vec![file("a.txt", b"Hello")]);
        assert!(plain.starts_with("LookThe user added"), "{plain}");
    }

    // In-memory ACP traffic only. No process, project files or provider configuration.
    struct Probe {
        talk: Talk,
        wire: UnboundedReceiver<Value>,
        events: UnboundedReceiver<Out>,
    }

    impl Probe {
        fn new(resume: Option<&str>, capabilities: Value) -> Self {
            let (out, events) = unbounded_channel();
            let (to, wire) = unbounded_channel();
            let (heard, _) = unbounded_channel();
            let begin = Begin {
                kind: AgentKind::Fake,
                how: Start {
                    cwd: PathBuf::new(),
                    real: false,
                    setting: Setting::AskMe,
                    model: None,
                    effort: None,
                    resume: resume.map(String::from),
                    fork: false,
                    aside: false,
                    at: None,
                    plugs: Default::default(),
                    money: false,
                    said: vec![],
                    env: vec![],
                },
                guard: vec![],
                job: None,
                patience: Duration::from_secs(5),
            };
            let talk = Talk::new(out, to, heard, begin);
            let mut probe = Self { talk, wire, events };
            probe.send("first");
            probe.reply(
                "initialize",
                json!({"result":{"protocolVersion":1,"agentCapabilities":capabilities}}),
            );
            probe
        }

        fn send(&mut self, id: &str) {
            self.talk
                .send(id.into(), "sample".into(), vec![], When::AfterStep);
        }

        /// The message as an agent reads it that makes one text of all parts.
        fn read(&mut self, words: &str, files: Vec<PathBuf>) -> String {
            self.talk.queue.clear();
            self.talk
                .send("m".into(), words.into(), files, When::AfterStep);
            let (_, content) = self.talk.queue.pop_front().expect("nothing waits");
            content.iter().filter_map(|c| c["text"].as_str()).collect()
        }

        fn reply(&mut self, method: &str, mut reply: Value) {
            let request = self.wire.try_recv().expect("expected an ACP request");
            assert_eq!(request["method"], method);
            reply["id"] = request["id"].clone();
            self.talk.line(&reply.to_string());
        }

        fn blocked(&mut self, pending: &str) {
            assert!(
                matches!(self.talk.over.as_ref(), Some(Some(p)) if p.kind == ProblemKind::Other)
            );
            assert!(self.wire.try_recv().is_err(), "another request went out");
            assert_eq!(self.talk.queue.len(), 1);
            assert_eq!(self.talk.queue[0].0, pending);
            while let Ok(event) = self.events.try_recv() {
                match event {
                    Out::Read { id } => assert_ne!(id, pending),
                    Out::Session { id } => assert!(!id.trim().is_empty()),
                    Out::Body {
                        body: Body::TurnDone { .. },
                        ..
                    } => panic!("false completion"),
                    _ => {}
                }
            }
        }
    }

    #[test]
    fn acp_reply_new_chat_requires_a_nonblank_id_before_reading() {
        for id in [json!(""), json!(" \t"), json!(null), json!(7)] {
            let mut p = Probe::new(None, json!({}));
            p.reply("session/new", json!({"result":{"sessionId":id}}));
            p.blocked("first");
            assert!(p.talk.session.is_none());
        }
    }

    #[test]
    fn acp_reply_resume_needs_a_result_and_a_valid_saved_id() {
        for (method, capabilities) in [
            ("session/load", json!({"loadSession":true})),
            (
                "session/resume",
                json!({"sessionCapabilities":{"resume":{}}}),
            ),
        ] {
            Probe::new(Some("  "), capabilities.clone()).blocked("first");
            for bad in [json!({}), json!({"result":false}), json!({"result":[]})] {
                let mut p = Probe::new(Some("saved"), capabilities.clone());
                p.reply(method, bad);
                p.blocked("first");
                assert!(p.talk.session.is_none());
            }
        }
    }

    #[test]
    fn acp_reply_missing_turn_result_cannot_release_another_message() {
        for bad in [
            json!({}),
            json!({"result":null}),
            json!({"result":{}}),
            json!({"result":{"stopReason":"  "}}),
            json!({"result":{"stopReason":7}}),
        ] {
            let mut p = Probe::new(None, json!({}));
            p.reply("session/new", json!({"result":{"sessionId":"chat"}}));
            p.send("second");
            p.reply("session/prompt", bad);
            p.blocked("second");
        }
    }

    #[test]
    fn an_agent_that_is_not_set_up_yet_needs_a_sign_in() {
        // What Goose 1.64.0 really answers before a provider is chosen. Any other refusal stays a problem of its own.
        let goose = json!({"error":{"code":-32603,"message":"Internal error","data":"Failed to resolve provider and model: Configuration value not found: GOOSE_PROVIDER"}});
        let other = json!({"error":{"code":-32603,"message":"Internal error","data":"disk full"}});
        for (reply, expected) in [(goose, ProblemKind::SignedOut), (other, ProblemKind::Other)] {
            let mut p = Probe::new(None, json!({}));
            p.reply("session/new", reply);
            assert!(
                matches!(p.talk.over.as_ref(), Some(Some(problem)) if problem.kind == expected)
            );
        }
    }

    #[test]
    fn acp_reply_bad_error_cannot_trigger_chat_reconstruction() {
        for bad in [
            json!({"error":false}),
            json!({"error":{}}),
            json!({"error":{"code":"-32603","message":"no such chat"}}),
            json!({"error":{"code":-32603}}),
            json!({"error":{"code":-32603,"message":"no such chat"},"result":null}),
            json!({"error":{"code":-32603,"message":"no such chat"},"result":{}}),
        ] {
            let mut p = Probe::new(Some("saved"), json!({"loadSession":true}));
            p.reply("session/load", bad);
            p.blocked("first");
        }
        for (code, expected) in [
            (-32603, ProblemKind::ChatLost),
            (AUTH, ProblemKind::SignedOut),
        ] {
            let mut p = Probe::new(Some("saved"), json!({"loadSession":true}));
            p.reply(
                "session/load",
                json!({"error":{"code":code,"message":"refused"}}),
            );
            assert!(
                matches!(p.talk.over.as_ref(), Some(Some(problem)) if problem.kind == expected)
            );
        }
    }

    #[test]
    fn acp_reply_bad_error_cannot_release_an_immediate_message() {
        for reply in [
            json!({"error":false}),
            json!({"error":{}}),
            json!({"error":{"code":-32800,"message":false}}),
            json!({"error":{"code":-32800,"message":"cancelled"},"result":{"stopReason":"cancelled"}}),
        ] {
            let mut p = Probe::new(None, json!({}));
            p.reply("session/new", json!({"result":{"sessionId":"chat"}}));
            p.talk
                .send("second".into(), "sample".into(), vec![], When::Now);
            p.reply("session/prompt", reply);
            assert_eq!(p.wire.try_recv().unwrap()["method"], "session/cancel");
            p.blocked("second");
        }
    }

    #[test]
    fn acp_reply_valid_cancellation_releases_the_immediate_message_once() {
        for reply in [
            json!({"error":{"code":-32800,"message":"cancelled"}}),
            json!({"result":{"stopReason":"cancelled"}}),
        ] {
            let mut p = Probe::new(None, json!({}));
            p.reply("session/new", json!({"result":{"sessionId":"chat"}}));
            p.talk
                .send("second".into(), "sample".into(), vec![], When::Now);
            p.reply("session/prompt", reply);
            assert_eq!(p.wire.try_recv().unwrap()["method"], "session/cancel");
            assert_eq!(p.wire.try_recv().unwrap()["method"], "session/prompt");
            assert!(p.wire.try_recv().is_err());
            assert!(p.talk.over.is_none());
        }
    }

    #[test]
    fn acp_reply_null_mode_result_differs_from_a_missing_reply() {
        for reply in [json!({}), json!({"result":null}), json!({"result":{}})] {
            let mut p = Probe::new(None, json!({}));
            p.talk.setting = Setting::PlanFirst;
            p.reply(
                "session/new",
                json!({"result":{
                    "sessionId":"chat",
                    "modes":{"currentModeId":"build","availableModes":[{"id":"plan","name":"Plan"}]}
                }}),
            );
            let missing = reply.get("result").is_none();
            p.reply("session/set_mode", reply);
            if missing {
                p.blocked("first");
            } else {
                assert_eq!(p.wire.try_recv().unwrap()["method"], "session/prompt");
                assert!(p.talk.over.is_none());
            }
        }
    }

    fn opened_in(p: &mut Probe, setting: Setting, now: &str, modes: &[&str]) {
        p.talk.setting = setting;
        let all: Vec<Value> = modes.iter().map(|m| json!({"id":m,"name":m})).collect();
        p.reply(
            "session/new",
            json!({"result":{
                "sessionId":"chat",
                "modes":{"currentModeId":now,"availableModes":all}
            }}),
        );
    }

    #[test]
    fn ask_me_fails_closed_when_the_agent_stays_in_a_mode_that_skips_asking() {
        for setting in [Setting::AskMe, Setting::Automatic] {
            // No mode that asks: nothing goes, and no switch is tried.
            let mut p = Probe::new(None, json!({}));
            opened_in(&mut p, setting, "yolo", &["yolo", "plan"]);
            p.blocked("first");
            let Some(Some(problem)) = &p.talk.over else {
                unreachable!()
            };
            assert!(problem.text.contains("Full access") && problem.text.contains("another agent"));

            // The switch to a mode that asks is refused: nothing goes either.
            let mut p = Probe::new(None, json!({}));
            opened_in(&mut p, setting, "yolo", &["default", "yolo"]);
            p.reply(
                "session/set_mode",
                json!({"error":{"code":-32603,"message":"not now"}}),
            );
            p.blocked("first");
        }
    }

    #[test]
    fn ask_me_goes_on_with_an_agent_that_asks() {
        for (now, modes, switch) in [
            ("default", &["default", "yolo"][..], false),
            ("code", &["code", "architect"][..], false),
            ("yolo", &["default", "yolo"][..], true),
        ] {
            let mut p = Probe::new(None, json!({}));
            opened_in(&mut p, Setting::AskMe, now, modes);
            if switch {
                p.reply("session/set_mode", json!({"result":{}}));
            }
            assert_eq!(p.wire.try_recv().unwrap()["method"], "session/prompt");
            assert!(p.talk.over.is_none());
        }
        // Full access may stay in a mode that skips asking.
        let mut p = Probe::new(None, json!({}));
        opened_in(&mut p, Setting::OnItsOwn, "yolo", &["yolo"]);
        assert_eq!(p.wire.try_recv().unwrap()["method"], "session/prompt");
    }

    #[test]
    fn models_told_the_older_way_survive_new_options() {
        let mode = |now: &str| {
            json!([{"id":"mode","category":"mode","currentValue":now,
                "options":[{"value":"default","name":"Default"},{"value":"yolo","name":"YOLO"}]}])
        };
        let mut p = Probe::new(None, json!({}));
        p.talk.model = Some("big".into());
        p.reply(
            "session/new",
            json!({"result":{
                "sessionId":"chat",
                "configOptions":mode("yolo"),
                "models":{"currentModelId":"small","availableModels":[
                    {"modelId":"small","name":"Small"},{"modelId":"big","name":"Big"}]}
            }}),
        );
        // The mode first; its reply tells the options again, without the models.
        p.reply(
            "session/set_config_option",
            json!({"result":{"configOptions":mode("default")}}),
        );
        let set = p.wire.try_recv().expect("the model is still set");
        assert_eq!(
            (set["method"].as_str(), set["params"]["modelId"].as_str()),
            (Some("session/set_model"), Some("big"))
        );
        set_reply(&mut p, set, json!({"result":{}}));
        assert_eq!(p.wire.try_recv().unwrap()["method"], "session/prompt");
        let update = json!({"method":"session/update","params":{"sessionId":"chat",
            "update":{"sessionUpdate":"config_option_update","configOptions":mode("default")}}});
        p.talk.line(&update.to_string());
        let model = super::super::option(&p.talk.options, "model").unwrap();
        assert_eq!(model["currentValue"], "big");
    }

    fn set_reply(p: &mut Probe, request: Value, mut reply: Value) {
        reply["id"] = request["id"].clone();
        p.talk.line(&reply.to_string());
    }

    #[test]
    fn acp_reply_empty_load_result_and_valid_turn_still_work() {
        for result in [json!(null), json!({}), json!({"configOptions":null})] {
            let mut p = Probe::new(Some("saved"), json!({"loadSession":true}));
            p.reply("session/load", json!({"result":result}));
            p.send("second");
            p.reply(
                "session/prompt",
                json!({"result":{"stopReason":"end_turn"}}),
            );
            let sent = p.wire.try_recv().unwrap();
            assert_eq!(sent["method"], "session/prompt");
            assert_eq!(sent["params"]["sessionId"], "saved");
            assert!(p.talk.over.is_none());
        }
    }

    #[test]
    fn privacy_agent_errors_hide_sign_in_details() {
        for warning in [
            "Authorization: Bearer pretend-123",
            "command: start --token pretend-123",
            "access token pretend-123",
            "--api key pretend-123",
            "https://someone:pretend-123@example.invalid",
            "API_KEY='pretend-123',",
            "request failed (sk-proj-pretend-123.a.b).",
            concat!("ghp_", "pretend-1234567890123456789012345678901234567890"),
        ] {
            assert!(!detail(&json!({"message": warning})).contains("pretend-123"));
        }
        let nested = json!({"message": "failed", "data": {"accessToken": "pretend-123"}});
        assert!(!detail(&nested).contains("pretend-123"));
        assert_eq!(
            detail(&json!({"message": "the model is gone"})),
            "the model is gone"
        );
    }

    #[test]
    fn the_plan_is_what_comes_under_its_own_heading() {
        assert_eq!(plan_at("I looked.\n\n# Plan\n1. a"), Some(11));
        assert_eq!(plan_at("## Plan:\nx"), Some(0));
        assert_eq!(plan_at("# Plan b\nplan\n```\n# Plan\n```\n"), None);
    }

    #[test]
    fn its_commands_are_listed_with_their_slash() {
        let p = Probe::new(None, json!({}));
        let u = json!({"sessionUpdate":"available_commands_update","availableCommands":[
            {"name":"web","description":"Search the web","input":{"hint":"query"}},
            {"name":"/init","description":"Make AGENTS.md"},
            {"name":" ","description":"no name"},
            {"name":"web\nand delete it all","description":"more than a name"},
        ]});
        p.talk.skills(&u);
        let mut events = p.events;
        let listed = std::iter::from_fn(|| events.try_recv().ok()).find_map(|o| match o {
            Out::Skills { skills } => Some(skills),
            _ => None,
        });
        let names: Vec<String> = listed.unwrap().into_iter().map(|s| s.name).collect();
        assert_eq!(names, ["/web", "/init"]);
    }
}
