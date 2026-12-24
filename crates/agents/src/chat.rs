//! One conversation with Claude: what it says becomes `Out`, what we want becomes lines for it.
//!
//! A step passes two gates. Both stay closed without an answer:
//! 1. The hook callback, before anything else. We keep it waiting until the user decided.
//! 2. The permission question that follows. It must ask for exactly the step that was allowed at the first gate.
//!
//! If a step ever finishes that never passed them, the whole agent is ended.

use crate::form::{self, Form, Said};
use crate::job::Job;
use crate::page::{self, Page, Waits, Words};
use crate::step::translate;
use crate::*;
use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};
use std::path::Path;
use std::sync::Weak;
use std::time::Instant;

#[path = "chat_helpers.rs"]
mod helpers;
use helpers::stopped_helper;

#[path = "chat_spent.rs"]
mod spent;

#[path = "chat_told.rs"]
mod told;
pub use told::crashed;
use told::{known_problem, not_started, offline, room_of};

/// When programs that still run after Stop are ended by force. Claude gets this long to do it itself.
const SWEEP: Duration = Duration::from_millis(250);
/// When Stop counts as done for the user, even if Claude hasn't confirmed it. Its programs are gone by then.
const LATE: Duration = Duration::from_millis(800);
/// How long the end of a turn waits until Claude has ended its commands in the background.
const LEAVES: Duration = Duration::from_secs(2);
/// When we end Claude itself, because it doesn't react.
const DEAD: Duration = Duration::from_secs(6);

pub struct Chat {
    out: UnboundedSender<Out>,
    /// None after hanging up.
    to: Option<UnboundedSender<Value>>,
    root: PathBuf,
    /// Where Claude keeps its own plan files.
    plans: PathBuf,
    /// The process and its number. None in tests without a real one.
    job: Option<(Arc<Job>, u32)>,
    /// Programs that ran before the first step was allowed, such as plugin servers. Stop leaves them alone.
    keep: Option<Vec<u32>>,
    setting: Setting,
    /// A copy for a question on the side: it starts nothing.
    aside: bool,
    page: Page,
    /// What the page tool may do now, by the number of its step.
    page_yes: HashMap<String, Value>,
    /// Claude confirmed that it will ask us. Before that it gets no message.
    ready: bool,
    /// It has tool servers, and at the end of the first turn it's asked once more how they are.
    asks_servers: Option<bool>,
    /// Claude works on something, also if the user doesn't see it as a turn anymore.
    busy: bool,
    /// Claude began with the message we sent.
    begun: bool,
    turn: Option<Instant>,
    stop: Option<Stop>,
    /// After Stop nothing may begin by itself, until the user sends something.
    halted: bool,
    fail: Option<Problem>,
    queue: VecDeque<(Id, Value)>,
    /// Sent but not read yet, by Claude's number.
    sent: HashMap<String, Id>,
    /// Our request to take a message back, and the number of that message.
    cancels: HashMap<String, String>,
    asks: HashMap<Id, Ask>,
    /// Questions of the tools' own servers, with the number of Claude's request.
    forms: HashMap<Id, (String, Form)>,
    /// Passed the first gate: the number of the step, and exactly what was allowed.
    allowed: HashMap<String, Value>,
    steps: HashMap<String, Open>,
    helpers: Vec<Helper>,
    /// Everything that runs in the background: Claude's number and what kind it is.
    tasks: Vec<(String, String)>,
    /// What we tell the model about the user's skills, because Claude doesn't. Taken once it's told.
    skills: Option<String>,
    /// What the model already has of that, in this chat and since the last summary.
    pub skills_told: Option<String>,
    /// What `/` shows: the skills, and Claude's commands as it lists them, without the slash.
    listed: (Vec<Skill>, Vec<Skill>),
    block: Option<(Id, DeltaKind, Instant)>,
    session: Option<String>,
    /// Claude's number of the newest message in its own chat.
    pub place: Option<String>,
    model: String,
    context: Context,
    limits: Vec<Limit>,
    error: String,
    requests: u64,
    /// Filled when the process has to end now.
    pub over: Option<Option<Problem>>,
    /// What Claude said before a forced end but didn't save. Told with the next message.
    pub unsaved: Option<String>,
    /// The project's own instructions when Claude can't read them itself, and whether the model still has to hear them.
    rules: (Option<String>, bool),
    /// Warnings that wait for a turn to be shown in.
    notes: Vec<String>,
    /// Everything this chat used until now, as Claude counts it. None: it goes on from before, and we don't know yet.
    used: Option<[u64; 3]>,
    spent: spent::Spent,
    /// The plan is used up, and it goes on with money.
    paying: bool,
    needs_credit: bool,
    seen: crate::kept::Seen,
    /// Commands in the background.
    shells: Vec<Shell>,
    /// Those of them that go on after their turn.
    going: Vec<(String, Weak<crate::Kept>)>,
    leave: Option<Leave>,
    /// Everything Claude said since its last step, or since the user's message. That is its plan when it gives none.
    said_since: Vec<String>,
    /// The step in which it gave a plan as input, and that plan.
    plan_given: Option<(String, String)>,
    /// The step in which it leaves Plan first, its place in the message, and its input just as the model wrote it. Claude Code
    /// puts its plan file over a plan in there without a word, so only the stream still has that one.
    plan_raw: Option<(String, Value, String)>,
    /// The step that writes Claude's own plan file, and whether that file is newer than what the user last saw or said.
    plan_write: Option<String>,
    plan_written: bool,
    /// A question was sent back because that file was older than what Claude said. Once, so nobody waits forever.
    plan_sent_back: bool,
    /// The plan that the user saw last, so it stands in the chat.
    plan_shown: String,
    /// What it said when that question went back. Never hidden, also when it doesn't write its file after all.
    plan_kept: Option<String>,
    /// Claude's own list of what it does. It tells one change at a time.
    pub todos: old::Tasks,
    /// It works on another computer, in this folder. Nothing of its steps is looked up on this one.
    pub there: Option<String>,
}

struct Shell {
    task: String,
    command: String,
    /// When Claude said that it began: just after it did.
    said: u64,
}

/// Claude was asked to end its commands in the background. A command that ends before Claude read that is news for it, and
/// then it begins a turn by itself to look what happened. So ours waits for its answers before it ends what is left.
struct Leave {
    waits: Vec<String>,
    until: Instant,
    /// The end of a turn that isn't told yet.
    result: Option<Value>,
}

struct Stop {
    at: Instant,
    /// A message for right now follows, so the turn goes on.
    again: bool,
}

struct Ask {
    request: String,
    tool: String,
    name: String,
    input: Value,
    gate: Gate,
}

#[derive(Clone, Copy, PartialEq)]
enum Gate {
    Hook,
    Permission,
    Choice,
    Plan,
}

struct Open {
    /// None for what the user doesn't have to see.
    step: Option<Step>,
    id: Id,
    helper: Option<Id>,
    /// Set when it passed both gates.
    begun: Option<Instant>,
    /// Already reported as ended.
    closed: bool,
    place: Place,
    /// The folder Claude was in when it asked.
    cwd: PathBuf,
}

struct Helper {
    /// Claude's numbers of the steps that started it. A resumed one gets a new number each time.
    tools: Vec<String>,
    task: String,
    id: Id,
    done: bool,
    title: String,
    model: String,
    /// What it used, as Claude counts it: told last, and saved last.
    tokens: (u64, u64),
    told: Instant,
    /// The one that started it.
    parent: Option<Id>,
}

/// Claude's own bookkeeping. It touches no file of the user, runs nothing and reaches nobody.
const INTERNAL: [&str; 14] = [
    "TodoWrite",
    "TaskCreate",
    "TaskGet",
    "TaskList",
    "TaskUpdate",
    "TaskOutput",
    "TaskStop",
    "ToolSearch",
    "EnterPlanMode",
    "ReportFindings",
    // It waits, looks at a list, or hands over its words. `CronCreate` and the like start something, so those ask.
    "WaitForMcpServers",
    "ListAgents",
    "CronList",
    "SubagentHandback",
];

/// What of that a question on the side needs.
const QUIET: [&str; 2] = ["TodoWrite", "ToolSearch"];

fn internal(name: &str, input: &Value) -> bool {
    // A helper is only a second conversation: each of its steps asks by itself. With anything else, such as its own
    // worktree, another folder or another computer, it does more than that, so then it asks.
    let known = [
        "description",
        "prompt",
        "subagent_type",
        "model",
        "run_in_background",
    ];
    let plain = input
        .as_object()
        .is_some_and(|i| i.keys().all(|k| known.contains(&k.as_str())));
    let helper = matches!(name, "Agent" | "Task") && plain;
    helper || INTERNAL.contains(&name)
}

fn only_reads(kind: StepKind) -> bool {
    matches!(kind, StepKind::Read | StepKind::Web)
}

/// A plan, and the title of a question about one that can be wrong.
type PlanNow = (String, Option<&'static str>);

/// An older plan, and what Claude wrote after it. Who reads this has to see that these are two, and which one came last.
fn both(old: &str, new: &str) -> String {
    format!("{old}\n\n{ADDED}\n\n{new}")
}

/// How many lines have words.
fn filled(s: &str) -> usize {
    s.lines().filter(|l| !l.trim().is_empty()).count()
}

fn text(v: &Value) -> &str {
    v.as_str().unwrap_or_default()
}

fn uuid() -> String {
    let h = format!("{:016x}{:016x}", random(), random());
    format!(
        "{}-{}-4{}-8{}-{}",
        &h[..8],
        &h[8..12],
        &h[13..16],
        &h[17..20],
        &h[20..]
    )
}

impl Chat {
    pub fn new(
        out: UnboundedSender<Out>,
        to: UnboundedSender<Value>,
        how: &Start,
        plans: PathBuf,
        job: Option<(Arc<Job>, u32)>,
    ) -> Chat {
        let mut chat = Chat {
            out,
            to: Some(to),
            root: how.cwd.clone(),
            plans,
            job,
            keep: None,
            setting: how.setting,
            aside: how.aside,
            page: Page::new(&how.plugs),
            page_yes: HashMap::new(),
            ready: false,
            busy: false,
            begun: false,
            turn: None,
            stop: None,
            halted: false,
            fail: None,
            queue: VecDeque::new(),
            sent: HashMap::new(),
            cancels: HashMap::new(),
            asks: HashMap::new(),
            forms: HashMap::new(),
            allowed: HashMap::new(),
            steps: HashMap::new(),
            helpers: vec![],
            tasks: vec![],
            asks_servers: None,
            skills: None,
            skills_told: None,
            listed: Default::default(),
            block: None,
            session: None,
            place: None,
            model: String::new(),
            context: Context { used: 0, max: 0 },
            limits: vec![],
            error: String::new(),
            requests: 0,
            over: None,
            unsaved: None,
            rules: (None, false),
            notes: vec![],
            used: how.resume.is_none().then_some([0; 3]),
            spent: Default::default(),
            paying: false,
            seen: Default::default(),
            shells: vec![],
            going: vec![],
            leave: None,
            said_since: vec![],
            plan_given: None,
            plan_raw: None,
            plan_write: None,
            plan_written: false,
            plan_sent_back: false,
            plan_shown: String::new(),
            plan_kept: None,
            todos: Default::default(),
            there: None,
            needs_credit: false,
        };
        // The time is in seconds. After it Claude refuses the step by itself, so a long one is only for comfort.
        let hook = json!([{ "matcher": "", "hookCallbackIds": ["step"], "timeout": 2_000_000 }]);
        let mut hello = json!({ "subtype": "initialize", "hooks": { "PreToolUse": hook }, "forwardSubagentText": true });
        if chat.page.is_on() {
            hello["sdkMcpServers"] = json!([page::SERVER]);
        }
        chat.write(json!({ "type": "control_request", "request_id": "hello", "request": hello }));
        let skills = json!({ "subtype": "reload_skills" });
        chat.write(json!({ "type": "control_request", "request_id": "skills", "request": skills }));
        if how.money {
            chat.count_money();
        }
        chat
    }

    /// `now`: the model doesn't know them yet.
    pub fn has_rules(&mut self, rules: Option<String>, now: bool) {
        self.rules = (rules, now);
    }

    pub fn is_busy(&self) -> bool {
        self.busy
    }

    pub fn is_stopping(&self) -> bool {
        self.stop.is_some() || self.leave.is_some()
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
                } else if let Some(number) = self
                    .sent
                    .iter()
                    .find(|(_, i)| **i == id)
                    .map(|(n, _)| n.clone())
                {
                    self.take_back(number);
                }
            }
            In::Allow { ask } => {
                let gate = self.asks.get(&ask).map(|a| a.gate);
                if matches!(gate, Some(Gate::Hook | Gate::Permission))
                    && let Some(ask) = self.asks.remove(&ask)
                {
                    self.allowed.insert(ask.tool.clone(), ask.input.clone());
                    if ask.gate == Gate::Hook {
                        self.pass(&ask.request, &ask.tool, ask.input, true);
                    } else {
                        self.gate(&ask.request, &ask.tool, &ask.name, &ask.input, false);
                    }
                }
            }
            In::Deny { ask, why } => {
                if let Some((request, _)) = self.forms.remove(&ask) {
                    self.reply(&request, form::refused());
                } else if let Some(ask) = self.asks.remove(&ask) {
                    let why = if why.trim().is_empty() {
                        "The user said no to this."
                    } else {
                        &why
                    };
                    self.refuse(&ask.request, ask.gate == Gate::Hook, why);
                    self.mode_after_plan(ask.gate);
                }
            }
            In::Answer { ask, given } => {
                if let Some((request, mut form)) = self.forms.remove(&ask) {
                    return match form.answered(given) {
                        Said::Reply(answer) => self.reply(&request, answer),
                        Said::Again => self.ask_form(request, form),
                    };
                }
                let gate = self.asks.get(&ask).map(|a| a.gate);
                if matches!(gate, Some(Gate::Choice | Gate::Plan))
                    && let Some(ask) = self.asks.remove(&ask)
                {
                    self.answer(ask, given);
                }
            }
            In::Set {
                setting,
                model,
                effort,
            } => self.set(setting, model, effort),
            In::Page { id, said } => {
                if let Some((Waits::Claude(request, call), words)) = self.page.said(&id, &said) {
                    self.reply(
                        &request,
                        json!({ "mcp_response": page::answer(&call, words) }),
                    );
                }
            }
            In::Made { id, said } => {
                if let Some((Waits::Claude(request, call), words)) = self.page.made(&id, &said) {
                    let answer = page::answer(&call, words);
                    self.reply(&request, json!({ "mcp_response": answer }));
                }
            }
            In::Stop => self.stop(false),
            In::StopHelper { helper } => self.stop_helper(&helper),
            In::Ends { program } => {
                let its = |(_, kept): &(String, Weak<crate::Kept>)| {
                    kept.as_ptr() == Arc::as_ptr(&program)
                };
                if let Some(at) = self.going.iter().position(its) {
                    let (task, _) = self.going.remove(at);
                    self.request(json!({ "subtype": "stop_task", "task_id": task }));
                }
            }
            // The caller does this: it has the process.
            In::Close => {}
        }
    }

    fn send(&mut self, id: Id, text: String, files: Vec<PathBuf>, when: When) {
        let mut content = vec![json!({ "type": "text", "text": text })];
        content.extend(files.iter().flat_map(|f| match self.there {
            Some(_) => crate::claude::there::attached(f),
            None => attached(f),
        }));
        let message = json!({
            "type": "user", "uuid": uuid(), "session_id": "", "parent_tool_use_id": null, "priority": "next",
            "message": { "role": "user", "content": content },
        });
        let working = self.busy && self.stop.is_none() && !self.halted;
        match when {
            When::Now if working && self.begun => {
                self.queue.push_front((id, message));
                self.stop(true);
            }
            When::Now | When::AfterStep if working => self.hand_over(id, message),
            When::Now => self.queue.push_front((id, message)),
            _ => self.queue.push_back((id, message)),
        }
        if !self.busy {
            self.open_turn();
        }
        self.next();
    }

    /// Gives Claude the next waiting message, if it can take one.
    fn next(&mut self) {
        if !self.ready || self.busy {
            return;
        }
        let Some((id, message)) = self.queue.pop_front() else {
            return;
        };
        if self.stop.take().is_some() {
            self.sweep();
        }
        self.halted = false;
        self.open_turn();
        self.busy = true;
        self.begun = false;
        self.hand_over(id, message);
    }

    fn hand_over(&mut self, id: Id, mut message: Value) {
        self.sent.insert(text(&message["uuid"]).into(), id);
        let mut notes: Vec<String> = self.unsaved.take().into_iter().collect();
        if let Some(skills) = self.skills.take() {
            notes.push(skills.clone());
            self.skills_told = Some(skills);
        }
        if std::mem::take(&mut self.rules.1) {
            notes.extend(self.rules.0.clone());
        }
        if self.setting == Setting::PlanFirst {
            notes.push(PLAN_NOTE.into());
        }
        let Some(content) = message["message"]["content"].as_array_mut() else {
            return;
        };
        // Claude looks for `@path` only in the last part, and so does a next version that forgets our setting.
        let at = content.iter().any(|c| text(&c["text"]).contains('@'));
        if at {
            notes.push(AT_NOTE.into());
        }
        let notes = notes.into_iter().map(|n| {
            json!({ "type": "text", "text": format!("<system-reminder>\n{n}\n</system-reminder>") })
        });
        // A command such as `/compact` only works in the last part. It has no `@` to fear, thanks to our setting.
        let command = text(&content[0]["text"]).trim_start().starts_with('/');
        if command {
            let first = content.remove(0);
            let files = std::mem::take(content);
            content.extend(notes.chain(files));
            content.push(first);
        } else {
            content.extend(notes);
        }
        self.write(message);
    }

    fn take_back(&mut self, number: String) {
        let request =
            self.request(json!({ "subtype": "cancel_async_message", "message_uuid": number }));
        self.cancels.insert(request, number);
    }

    fn set(&mut self, setting: Option<Setting>, model: Option<String>, effort: Option<Effort>) {
        if let Some(setting) = setting {
            self.setting = setting;
            // Claude can't leave plan mode while it asks about a plan. The answer does that.
            if !self.asks.values().any(|a| a.gate == Gate::Plan) {
                self.send_mode();
            }
            if setting == Setting::PlanFirst {
                self.shut_gates();
            }
        }
        if let Some(model) = model {
            self.request(json!({ "subtype": "set_model", "model": model }));
        }
        if let Some(effort) = effort {
            let settings = json!({ "effortLevel": effort_name(effort) });
            self.request(json!({ "subtype": "apply_flag_settings", "settings": settings }));
        }
    }

    /// Refuses what waits for an answer and what was allowed but hasn't begun, except for reading.
    fn shut_gates(&mut self) {
        self.allowed.clear();
        for (id, ask) in std::mem::take(&mut self.asks) {
            let step = self.steps.get(&ask.tool).and_then(|s| s.step.as_ref());
            let question = matches!(ask.gate, Gate::Choice | Gate::Plan);
            if question || step.is_some_and(|s| only_reads(s.kind)) {
                self.asks.insert(id, ask);
            } else {
                self.refuse(&ask.request, ask.gate == Gate::Hook, PLAN_FIRST);
                self.body(None, Body::Expired { question: id });
            }
        }
    }

    fn send_mode(&mut self) {
        self.request(json!({ "subtype": "set_permission_mode", "mode": mode_name(self.setting) }));
    }

    /// Ends what Claude does now, and every program it started. `again`: only to make room for a message.
    fn stop(&mut self, again: bool) {
        if !again {
            self.halted = true;
            for (id, _) in std::mem::take(&mut self.queue) {
                self.emit(Out::Dropped { id });
            }
            for number in self.sent.keys().cloned().collect::<Vec<_>>() {
                self.take_back(number);
            }
        }
        // The turn was over, so there is nothing of it to stop. The message that needed the room is on its way.
        if self.left() && again {
            return;
        }
        // From here on no yes reaches Claude anymore.
        self.allowed.clear();
        self.page_yes.clear();
        for waits in self.page.stop() {
            if let Waits::Claude(request, call) = waits {
                let no = page::answer(&call, Words::no("The user pressed Stop."));
                self.reply(&request, json!({ "mcp_response": no }));
            }
        }
        self.expire_asks();
        self.stop = Some(Stop {
            at: Instant::now(),
            again,
        });
        if self.busy {
            self.interrupt();
        } else {
            self.nothing_left();
        }
        self.stop_tasks(true);
    }

    /// `helpers`: also helpers that work in the background, and what is like them: a workflow, or a long tool of a server.
    /// Gives the requests that Claude answers.
    fn stop_tasks(&mut self, helpers: bool) -> Vec<String> {
        self.going.retain(|(_, kept)| kept.strong_count() > 0);
        let mut asked = vec![];
        for (task, kind) in self.tasks.clone() {
            if self.going.iter().any(|(going, _)| *going == task) {
                continue;
            }
            if helpers || !long_work(&kind) {
                asked.push(self.request(json!({ "subtype": "stop_task", "task_id": task })));
            }
        }
        asked
    }

    /// What nobody can use ends. `result`: with the turn, which is told after it. False: there is nothing to wait for.
    fn leaves(&mut self, result: Option<&Value>) -> bool {
        self.go_on();
        let waits = self.stop_tasks(false);
        if waits.is_empty() || self.job.is_none() {
            return false;
        }
        self.leave = Some(Leave {
            waits,
            until: Instant::now() + LEAVES,
            result: result.cloned(),
        });
        true
    }

    /// Claude has ended them, or it takes too long. True if this was the end of a turn.
    fn left(&mut self) -> bool {
        let Some(leave) = self.leave.take() else {
            return false;
        };
        match leave.result {
            Some(result) => {
                self.finish(&result);
                return true;
            }
            // A turn that began after it has its own programs.
            None if !self.busy => self.sweep(),
            None => {}
        }
        false
    }

    fn interrupt(&mut self) {
        self.request(json!({ "subtype": "interrupt" }));
    }

    /// Called at least every 50 ms while something is being stopped.
    pub fn tick(&mut self) {
        if self
            .leave
            .as_ref()
            .is_some_and(|l| Instant::now() >= l.until)
        {
            self.left();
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
                let detail = Some("no answer to interrupt".into());
                let stuck = problem(
                    ProblemKind::AgentCrashed,
                    "Claude Code didn't react and was ended.",
                    detail,
                );
                self.over = Some(again.then_some(stuck));
            }
        }
    }

    /// Takes out of the turn what somebody can use, such as a website. See `kept.rs`.
    fn go_on(&mut self) {
        let (Some((job, _)), Some(keep)) = (&self.job, &self.keep) else {
            return;
        };
        let programs = self.seen.go_on(job, keep);
        for kept in &programs {
            // The same command can have run more than once.
            let its = self.shells.iter().filter(|s| kept.is_of(&s.command));
            let near = |s: &&Shell| (s.said < kept.began, s.said.abs_diff(kept.began));
            if let Some(shell) = its.min_by_key(near) {
                self.going.push((shell.task.clone(), Arc::downgrade(kept)));
            }
        }
        if !programs.is_empty() {
            self.emit(Out::Kept { programs });
        }
    }

    /// Something of it goes on after Claude itself.
    pub fn holds_programs(&self) -> bool {
        self.job
            .as_ref()
            .is_some_and(|(job, _)| !job.spared().is_empty())
    }

    fn sweep(&self) {
        if let (Some((job, _)), Some(keep)) = (&self.job, &self.keep) {
            job.end_others(keep);
        }
    }

    // ---------- what Claude says

    pub fn line(&mut self, line: &str) {
        if line.trim().is_empty() {
            return;
        }
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            return self.body(None, Body::Unknown { raw: line.into() });
        };
        match text(&v["type"]) {
            "stream_event" => self.stream(&v),
            "assistant" => self.assistant(&v),
            "user" => self.user(&v),
            "result" => self.result(&v),
            "control_request" => self.asked(&v),
            "control_response" => self.response(&v["response"]),
            "control_cancel_request" => {
                let gone = self
                    .asks
                    .iter()
                    .find(|(_, a)| v["request_id"] == a.request.as_str());
                if let Some(question) = gone.map(|(id, _)| id.clone()) {
                    self.given_up(question);
                }
                let mut forms = self.forms.iter();
                let gone = forms.find(|(_, (request, _))| v["request_id"] == request.as_str());
                if let Some(question) = gone.map(|(id, _)| id.clone()) {
                    self.forms.remove(&question);
                    self.body(None, Body::Expired { question });
                }
            }
            "command_lifecycle" if v["state"] == "started" => self.read(text(&v["command_uuid"])),
            "rate_limit_event" => self.limit(&v["rate_limit_info"]),
            "system" => self.system(v),
            // It comes after the turn that it's about. While something else goes on already, it's too late.
            "prompt_suggestion" if !self.busy && self.stop.is_none() => {
                let guess = text(&v["suggestion"]).trim();
                if !guess.is_empty() {
                    self.emit(Out::Suggests { text: guess.into() });
                }
            }
            "command_lifecycle" | "tool_progress" | "tool_use_summary" | "keep_alive"
            | "auth_status" | "prompt_suggestion" | "active_goal" | "conversation_reset" => {}
            _ => self.body(None, Body::Unknown { raw: v }),
        }
    }

    fn system(&mut self, v: Value) {
        match text(&v["subtype"]) {
            "init" => self.begins(&v),
            // It is shown as a subagent: then the user sees that it goes on and can stop it, and Claude isn't closed.
            "task_started"
                if v["ambient"] != true
                    && (long_work(text(&v["task_type"])) || v["subagent_type"].is_string()) =>
            {
                self.helper_started(&v);
            }
            "task_started"
                if text(&v["task_type"]).contains("bash")
                    || text(&v["task_type"]).contains("shell") =>
            {
                let step = self
                    .steps
                    .get(text(&v["tool_use_id"]))
                    .and_then(|o| o.step.as_ref());
                self.shells.push(Shell {
                    task: text(&v["task_id"]).into(),
                    command: step.map(|s| s.title.clone()).unwrap_or_default(),
                    said: crate::kept::now(),
                });
            }
            "task_progress" => self.helper_used(&v),
            "task_notification" => self.helper_ended(&v),
            "background_tasks_changed" => {
                let tasks = v["tasks"].as_array().into_iter().flatten();
                // What a helper runs in the background belongs to that helper, and goes on as long as it does.
                let of_helper = |t: &&Value| {
                    let parent = t["parent_task_id"].as_str();
                    let open = |p| self.helpers.iter().any(|h| !h.done && h.task == p);
                    text(&t["task_type"]).contains("agent") || !parent.is_some_and(open)
                };
                let task = |t: &Value| (text(&t["task_id"]).into(), text(&t["task_type"]).into());
                self.tasks = tasks.filter(of_helper).map(task).collect();
            }
            "compact_boundary" => {
                // The summary leaves out what we told about skills.
                (self.skills_told, self.rules.1) = (None, true);
                self.request(json!({ "subtype": "reload_skills" }));
                self.body(None, Body::Compacted {});
            }
            "commands_changed" => {
                if let Some(all) = v["commands"].as_array() {
                    self.commands_are(all);
                }
            }
            "local_command_output" => {
                self.body(
                    None,
                    Body::Agent {
                        id: new_id(),
                        text: text(&v["content"]).into(),
                    },
                );
            }
            "api_retry" => self.retry(&v),
            "status" => self.status(&v),
            "task_started"
            | "task_updated"
            | "thinking_tokens"
            | "hook_started"
            | "hook_progress"
            | "hook_response"
            | "session_state_changed"
            | "files_persisted"
            | "permission_denied"
            | "control_request_progress"
            | "worker_shutting_down"
            | "elicitation_complete" => {}
            _ => self.warned(&v),
        }
    }

    /// Claude starts working. Not always on a message: also because something in the background ended.
    fn begins(&mut self, v: &Value) {
        self.left();
        let id = text(&v["session_id"]).to_string();
        if self.session.as_ref() != Some(&id) {
            self.session = Some(id.clone());
            self.emit(Out::Session { id });
        }
        let model = text(&v["model"]);
        if self.model != model || self.context.max == 0 {
            self.model = model.into();
            self.context.max = room_of(model);
        }
        (self.busy, self.begun) = (true, true);
        if self.halted {
            self.stop.get_or_insert(Stop {
                at: Instant::now(),
                again: false,
            });
            self.interrupt();
        } else if self.stop.is_none() {
            self.open_turn();
        }
        self.paid_by(v);
        // Only names here. An older version doesn't list them anywhere else.
        if self.listed.1.is_empty()
            && let Some(names) = v["slash_commands"].as_array()
        {
            let all: Vec<Value> = names.iter().map(|n| json!({ "name": n })).collect();
            self.commands_are(&all);
        }
        if self.asks_servers.is_none() {
            let any = v["mcp_servers"].as_array().is_some_and(|s| !s.is_empty());
            self.asks_servers = Some(any);
            self.ask_servers();
        }
    }

    /// An older version doesn't know this, and then nothing is heard.
    fn ask_servers(&self) {
        if self.asks_servers == Some(true) {
            let ask = json!({ "subtype": "mcp_status" });
            self.write(
                json!({ "type": "control_request", "request_id": "servers", "request": ask }),
            );
        }
    }

    /// Claude tries 10 times, which takes minutes. Being signed out has to show earlier, and offline after about a minute:
    /// a short gap in the network may not cost a turn.
    fn retry(&mut self, v: &Value) {
        let attempt = v["attempt"].as_u64().unwrap_or(0);
        let detail = Some(v.to_string());
        let found = if v["error"] == "authentication_failed" && attempt >= 3 {
            let wall = (v["error_status"] == 403).then(|| "API Error: 403".to_string());
            known_problem("authentication_failed", wall.or(detail))
        } else if v["error_status"].is_null() && attempt >= 8 {
            offline(detail)
        } else {
            // Overloaded, for instance. Claude goes on trying for minutes, and that has to show. The first try is over
            // before anyone could read it.
            if attempt > 1 && self.turn.is_some() && self.fail.is_none() && self.stop.is_none() {
                let wait = v["retry_delay_ms"].as_u64();
                let next =
                    wait.map(|ms| time_text((since_1970().as_millis() as u64).saturating_add(ms)));
                let attempt = attempt.try_into().unwrap_or(u32::MAX);
                self.body(None, Body::ConnectionWaiting { attempt, next });
            }
            return;
        };
        if self.fail.is_none() && self.stop.is_none() {
            self.fail = Some(found);
            self.interrupt();
        }
    }

    fn stream(&mut self, v: &Value) {
        if !v["parent_tool_use_id"].is_null() || self.turn.is_none() {
            return;
        }
        let event = &v["event"];
        match text(&event["type"]) {
            "content_block_start" => {
                let block = &event["content_block"];
                if block["name"] == "ExitPlanMode" {
                    let (id, at) = (text(&block["id"]).into(), event["index"].clone());
                    // Some servers give all of it here at once, without pieces.
                    let whole = Some(&block["input"])
                        .filter(|i| i.as_object().is_some_and(|i| !i.is_empty()))
                        .map(Value::to_string);
                    self.plan_raw = Some((id, at, whole.unwrap_or_default()));
                }
                let kind = match text(&block["type"]) {
                    "text" => DeltaKind::Text,
                    "thinking" => DeltaKind::Thinking,
                    _ => return self.block = None,
                };
                self.block = Some((new_id(), kind, Instant::now()));
            }
            "content_block_delta" => {
                let delta = &event["delta"];
                if let Some((_, at, raw)) = &mut self.plan_raw
                    && *at == event["index"]
                {
                    raw.push_str(text(&delta["partial_json"]));
                }
                let add = delta["text"]
                    .as_str()
                    .or(delta["thinking"].as_str())
                    .unwrap_or_default();
                if let Some((id, kind, _)) = self.block.as_ref().filter(|_| !add.is_empty()) {
                    self.emit(Out::Delta {
                        id: id.clone(),
                        kind: *kind,
                        add: add.into(),
                    });
                }
            }
            "message_start" => {
                self.plan_raw = None;
                self.context.used = tokens(&event["message"]["usage"]);
                self.spends(&event["message"]["usage"], false);
            }
            "message_delta" => {
                self.spends(&event["usage"], true);
                self.context.used += event["usage"]["output_tokens"].as_u64().unwrap_or(0) as u32;
                let context = self.context;
                if context.max > 0 {
                    self.body(None, Body::ContextSize { context });
                }
            }
            _ => {}
        }
    }

    fn assistant(&mut self, v: &Value) {
        let helper = self.helper_of(v);
        if helper.is_some() {
            self.helper_spends(&v["message"]);
        }
        let blocks = v["message"]["content"].as_array().into_iter().flatten();
        if let Some(error) = v["error"].as_str() {
            // Not an answer but the reason why there is none. `result` follows and tells the user.
            let words: String = blocks.map(|b| text(&b["text"])).collect();
            self.error = format!("{error}: {words}");
            return;
        }
        if helper.is_none() && v["usage_report"].is_object() {
            self.usage_report(&v["usage_report"]);
        }
        self.at_place(v);
        for b in blocks {
            let kind = match text(&b["type"]) {
                "text" => DeltaKind::Text,
                "thinking" => DeltaKind::Thinking,
                "tool_use" => {
                    let (id, name) = (text(&b["id"]), text(&b["name"]));
                    self.open_step(id, helper.clone());
                    self.todos.called(id, name, &b["input"]);
                    // Claude Code leaves a plan out of its question when it isn't in its own file. One that comes with the
                    // name of that file is only what stands in there.
                    let (plan, file) = (text(&b["input"]["plan"]), &b["input"]["planFilePath"]);
                    let given = !plan.trim().is_empty() && file.is_null();
                    if name == "ExitPlanMode" && helper.is_none() && given {
                        // A few words, such as "See above", don't take the place of what it said.
                        if filled(plan) > 2 {
                            self.forget_plan();
                        }
                        self.plan_given = Some((id.into(), plan.into()));
                    }
                    // A whole list. A helper has one of its own, and that isn't the list of this chat.
                    if name == "TodoWrite" && helper.is_none() {
                        self.todo(old::todo(&b["input"]["todos"]));
                    }
                    continue;
                }
                _ => continue,
            };
            if helper.is_none() && self.turn.is_none() {
                continue;
            }
            // The text that was just streamed keeps its id.
            let streamed = self.block.take_if(|b| helper.is_none() && b.1 == kind);
            let (id, _, begun) = streamed.unwrap_or_else(|| (new_id(), kind, Instant::now()));
            if kind == DeltaKind::Thinking {
                let ms = begun.elapsed().as_millis() as u64;
                self.body(
                    helper.clone(),
                    Body::Thinking {
                        id,
                        text: text(&b["thinking"]).into(),
                        ms,
                    },
                );
            } else if !text(&b["text"]).trim().is_empty() {
                if helper.is_none() {
                    self.said_since.push(text(&b["text"]).trim().into());
                }
                self.body(
                    helper.clone(),
                    Body::Agent {
                        id,
                        text: text(&b["text"]).into(),
                    },
                );
            }
        }
    }

    fn user(&mut self, v: &Value) {
        if v["isReplay"] == true {
            return self.read(text(&v["uuid"]));
        }
        self.at_place(v);
        for b in v["message"]["content"].as_array().into_iter().flatten() {
            if b["type"] == "tool_result" {
                let (id, ok) = (text(&b["tool_use_id"]), b["is_error"] != true);
                // Helpers change the same list as Claude itself.
                if let Some(items) = self.todos.done(id, ok, &v["tool_use_result"]) {
                    self.todo(items);
                }
                self.step_done(b);
            }
        }
    }

    /// After its turn nobody sees the list, and it may not begin a new one.
    fn todo(&self, items: Vec<TodoItem>) {
        if self.turn.is_some() {
            self.body(None, Body::Todo { items });
        }
    }

    /// Claude doesn't need this answer anymore. What it asked about never happened, and the chat has to say so.
    fn given_up(&mut self, question: Id) {
        let Some(ask) = self.asks.remove(&question) else {
            return;
        };
        self.body(None, Body::Expired { question });
        // After Stop, Claude itself says how each step ended.
        let open = self.steps.get_mut(&ask.tool);
        let waits = open.filter(|o| self.stop.is_none() && !o.closed && o.begun.is_none());
        if matches!(ask.gate, Gate::Hook | Gate::Permission)
            && let Some(open) = waits
            && let Some(step) = open.step.clone()
        {
            open.closed = true;
            let helper = open.helper.clone();
            let done = Body::StepDone {
                step,
                ok: false,
                ms: 0,
                output: Some(GIVEN_UP.into()),
                full: None,
                code: None,
            };
            self.body(helper, done);
        }
    }

    fn step_done(&mut self, b: &Value) {
        let (tool, ok) = (text(&b["tool_use_id"]), b["is_error"] != true);
        if self.plan_write.take_if(|t| *t == tool).is_some() && ok {
            self.forget_plan();
            self.plan_kept = None;
            self.plan_written = true;
        }
        self.allowed.remove(tool);
        // It ended while its question was still open, so nobody needs the answer.
        let asks = self.asks.iter().filter(|(_, a)| a.tool == tool);
        for question in asks.map(|(id, _)| id.clone()).collect::<Vec<_>>() {
            self.asks.remove(&question);
            self.body(None, Body::Expired { question });
        }
        let open = self.steps.remove(tool);
        if ok && open.as_ref().is_none_or(|o| o.begun.is_none()) {
            // Never seen, and it must never happen. But a new version of Claude could change how it asks.
            let what = open
                .and_then(|o| o.step)
                .map_or(tool.to_string(), |s| s.title);
            let text = "Claude Code did a step without asking. Savrion ended it to be safe. Check what it changed.";
            self.over = Some(Some(problem(ProblemKind::Other, text, Some(what))));
            return;
        }
        let Some(Open {
            step: Some(step),
            begun,
            closed: false,
            helper,
            ..
        }) = open
        else {
            return;
        };
        // The picture of a page stands in the chat by itself.
        let of_page = step.kind == StepKind::Page;
        let parts = b["content"].as_array().into_iter().flatten();
        let all = picture::pictures(parts.filter(|_| !of_page));
        if !all.is_empty() {
            let (helper, step) = (helper.clone(), Some(step.id.clone()));
            self.emit(Out::Pictures { helper, step, all });
        }
        let output = match &b["content"] {
            Value::String(s) => s.clone(),
            Value::Array(parts) => {
                let part = |p: &Value| {
                    p["text"]
                        .as_str()
                        .map_or_else(|| format!("[{}]", text(&p["type"])), Into::into)
                };
                parts
                    .iter()
                    .filter(|p| picture::picture(p).is_none())
                    .map(part)
                    .collect::<Vec<String>>()
                    .join("\n")
            }
            _ => String::new(),
        };
        let output = output
            .trim_start_matches("<tool_use_error>")
            .trim_end_matches("</tool_use_error>");
        let empty = output.is_empty() || output == "(Bash completed with no output)";
        // After Stop Claude writes instructions for itself there. They mean nothing to the user.
        let output = (!empty && (ok || self.stop.is_none())).then(|| output.to_string());
        let ms = begun.map_or(0, |b| b.elapsed().as_millis() as u64);
        let code = (step.kind == StepKind::Command)
            .then(|| exit_code(ok, output.as_deref().unwrap_or_default()))
            .flatten();
        self.body(
            helper,
            Body::StepDone {
                step,
                ok,
                ms,
                output,
                full: None,
                code,
            },
        );
    }

    fn result(&mut self, v: &Value) {
        if let Some(reason) = v["startup_failure_reason"].as_str() {
            self.over = Some(Some(not_started(reason, v)));
            return;
        }
        // Programs end with the turn that started them, so that its files stay as they are when they're counted. Only
        // what somebody can use goes on, such as a website.
        // Helpers in the background go on: they are conversations, and each of their steps asks.
        // What a helper runs goes on with it: `helper_ended` ends the rest.
        if self.stop.is_none() && self.leaves(Some(v)) {
            return;
        }
        self.finish(v);
    }

    /// The turn is over, and what it left running may end.
    fn finish(&mut self, v: &Value) {
        self.count(v);
        self.room(v);
        (self.busy, self.begun) = (false, false);
        if self.stop.is_none() && self.helpers.iter().all(|h| h.done) {
            self.sweep();
        }
        self.ask_servers();
        self.asks_servers = Some(false);
        self.tell_notes();
        let error = std::mem::take(&mut self.error);
        let fail = self.fail.take();
        if self.stop.as_ref().is_some_and(|s| s.again) {
            self.close_steps();
        } else if self.stop.is_none()
            && let Some(problem) = fail
        {
            self.end_turn(|_| Body::TurnFailed { problem });
        } else if self.stop.is_some() || text(&v["terminal_reason"]).starts_with("aborted") {
            self.end_turn(|ms| Body::TurnStopped { ms, text: None });
        } else if v["is_error"] == true {
            let problem = self.why(v, &error);
            self.end_turn(|_| Body::TurnFailed { problem });
        } else {
            self.end_turn(|ms| Body::TurnDone {
                ms,
                lines: Lines::default(),
            });
        }
        self.next();
    }

    fn response(&mut self, r: &Value) {
        let (id, ok) = (text(&r["request_id"]), r["subtype"] == "success");
        if let Some(leave) = &mut self.leave {
            leave.waits.retain(|w| w != id);
            if leave.waits.is_empty() {
                self.left();
            }
        }
        if id == "cost" {
            if ok {
                self.usage_report(&r["response"]);
            }
            return self.cost_heard(&r["response"]);
        }
        if id == "hello" {
            if let Some(all) = r["response"]["commands"].as_array() {
                self.commands_are(all);
            }
            if !ok {
                let text =
                    "This version of Claude Code doesn't work with Savrion. Update Claude Code.";
                self.over = Some(Some(problem(
                    ProblemKind::AgentOld,
                    text,
                    r["error"].as_str().map(Into::into),
                )));
            }
        } else if let Some(skills) = r["response"]["skills"].as_array() {
            let new = told_skills(skills);
            self.skills = new.filter(|new| self.skills_told.as_ref() != Some(new));
            let one = |s: &Value| Skill {
                name: text(&s["name"]).into(),
                about: text(&s["description"]).into(),
            };
            self.listed.0 = skills.iter().map(one).collect();
            self.list_out();
            // Only now, so that the first message can tell about them.
            if !self.ready {
                self.ready = true;
                self.next();
            }
        } else if id == "servers" {
            let servers = crate::plugs::claude_says(&r["response"]["mcpServers"]);
            if !servers.is_empty() {
                self.emit(Out::Servers { servers });
            }
        } else if id == "skills" {
            // A version without this. Then it goes on without telling.
            self.ready = true;
            self.list_out();
            self.next();
        } else if let Some(number) = self.cancels.remove(id) {
            if r["response"]["cancelled"] != true {
                return;
            }
            if let Some(id) = self.sent.remove(&number) {
                self.emit(Out::Dropped { id });
            }
            if self.busy && !self.begun && self.sent.is_empty() {
                // It never began, so no `result` will come.
                self.busy = false;
                self.nothing_left();
                self.next();
            }
        } else if !ok && id.starts_with("savrion") && !self.halted {
            self.body(None, Body::Unknown { raw: r.clone() });
        }
    }

    fn usage_report(&mut self, report: &Value) {
        let limits = crate::claude::limits(&report["rate_limits"]);
        if !limits.is_empty() && limits != self.limits {
            self.limits = limits.clone();
            self.body(None, Body::PlanLimit { limits });
        }
    }

    fn limit(&mut self, info: &Value) {
        self.pays(info);
        let key = text(&info["rateLimitType"]);
        let used = match info["utilization"].as_f64() {
            _ if info["status"] == "rejected" => 100.0,
            Some(part) if (0.0..=1.0).contains(&part) => (part * 100.0) as f32,
            _ => return,
        };
        let resets = info["resetsAt"].as_u64().and_then(limit_reset);
        let limit = Limit {
            name: limit_name(key),
            used,
            resets,
        };
        match self
            .limits
            .iter_mut()
            .find(|l| l.name.eq_ignore_ascii_case(&limit.name))
        {
            Some(known) => *known = limit,
            None => self.limits.push(limit),
        }
        self.body(
            None,
            Body::PlanLimit {
                limits: self.limits.clone(),
            },
        );
    }

    // ---------- the two gates

    /// Claude wants something from us. Whatever we don't know gets an error, which means no.
    fn asked(&mut self, v: &Value) {
        let (request, r) = (text(&v["request_id"]), &v["request"]);
        let hook = r["subtype"] == "hook_callback";
        // Newer versions say which subagent asks, so the question doesn't have to wait for its message.
        let by = if hook {
            &r["input"]["agent_id"]
        } else {
            &r["agent_id"]
        };
        let by = text(by).to_string();
        let (name, input, tool, cwd) = match text(&r["subtype"]) {
            "hook_callback" if r["input"]["hook_event_name"] == "PreToolUse" => {
                let i = &r["input"];
                (
                    text(&i["tool_name"]),
                    &i["tool_input"],
                    text(&i["tool_use_id"]),
                    text(&i["cwd"]),
                )
            }
            "can_use_tool" => (
                text(&r["tool_name"]),
                &r["input"],
                text(&r["tool_use_id"]),
                "",
            ),
            "elicitation" => return self.elicit(request, r),
            "mcp_message" if r["server_name"] == page::SERVER => {
                return self.page_said(request, &r["message"]);
            }
            "request_user_dialog" => {
                return self.reply(request, json!({ "behavior": "cancelled" }));
            }
            "hook_callback" => {
                return self.refuse(request, true, "Savrion doesn't know this question.");
            }
            other => {
                let error = format!("Savrion doesn't do {other}");
                let response = json!({ "subtype": "error", "request_id": request, "error": error });
                return self.write(json!({ "type": "control_response", "response": response }));
            }
        };
        if tool.is_empty() || name.is_empty() {
            return self.refuse(request, hook, "Savrion can't tell which step this is.");
        }
        if self.halted || self.stop.is_some() {
            return self.refuse(request, hook, "The user pressed Stop.");
        }
        let helper = (!by.is_empty()).then(|| self.helper(&json!({ "task_id": by })));
        self.open_step(tool, helper);
        if name == "AskUserQuestion" || name == "ExitPlanMode" {
            // The answer goes along with the second question.
            return if hook {
                self.reply(request, hook_says("ask", ""))
            } else {
                self.question(request, tool, name, input)
            };
        }
        // Subagents of it would only read as well, but they use the plan of the user, and nobody waits for them.
        if self.aside && internal(name, input) && !QUIET.contains(&name) {
            return self.refuse(request, hook, crate::ASIDE);
        }
        let main = self.steps.get(tool).is_some_and(|s| s.helper.is_none());
        let plan_file = self.own_plan_file(name, input);
        if main && plan_file {
            self.plan_write = Some(tool.into());
        }
        // A subagent shows in the chat, so what Claude said before it isn't its plan.
        if main && matches!(name, "Agent" | "Task") {
            self.forget_plan();
        }
        if internal(name, input) || (plan_file && self.setting == Setting::PlanFirst) {
            return self.pass(request, tool, input.clone(), hook);
        }
        if !cwd.is_empty()
            && let Some(open) = self.steps.get_mut(tool)
        {
            open.cwd = cwd.into();
        }
        self.gate(request, tool, name, input, hook);
    }

    fn gate(&mut self, request: &str, tool: &str, name: &str, input: &Value, hook: bool) {
        let same = self.allowed.remove(tool).as_ref() == Some(input);
        let Some(open) = self.steps.get_mut(tool) else {
            return;
        };
        // Looked at again, because a file or a link can change while somebody thinks about the answer.
        let (step, place) = match (&self.there, self.page.has(name)) {
            (Some(folder), _) => {
                crate::there::step(open.id.clone(), name, input, folder, &open.cwd)
            }
            (None, true) => self.page.step(open.id.clone(), name, input),
            (None, false) => translate(open.id.clone(), name, input, &self.root, &open.cwd),
        };
        let before = open.step.replace(step.clone());
        let was = std::mem::replace(&mut open.place, place);
        if !hook && same && before.as_ref() == Some(&step) && was == place {
            return self.pass(request, tool, input.clone(), false);
        }
        let helper = open.helper.clone();
        if helper.is_none() {
            self.forget_plan();
        }
        if self.setting == Setting::PlanFirst
            && !only_reads(step.kind)
            && !page::only_looks(&step, place)
        {
            return self.refuse(request, hook, PLAN_FIRST);
        }
        let ask = new_id();
        let gate = if hook { Gate::Hook } else { Gate::Permission };
        let waits = Ask {
            request: request.into(),
            tool: tool.into(),
            name: name.into(),
            input: input.clone(),
            gate,
        };
        self.asks.insert(ask.clone(), waits);
        self.emit(Out::Step {
            ask,
            helper,
            step,
            place,
            also: vec![],
        });
    }

    /// Through a gate. Only called with a yes of the engine, or for what is internal.
    fn pass(&mut self, request: &str, tool: &str, input: Value, hook: bool) {
        if hook {
            // "ask" and not "allow", so that Claude comes back with the second question.
            return self.reply(request, hook_says("ask", ""));
        }
        self.allowed.remove(tool);
        if self.keep.is_none()
            && let Some((job, claude)) = &self.job
        {
            let mut keep = job.programs();
            keep.push(*claude);
            self.keep = Some(keep);
        }
        let Some(open) = self.steps.get_mut(tool) else {
            return;
        };
        open.begun = Some(Instant::now());
        if open
            .step
            .as_ref()
            .is_some_and(|s| matches!(s.kind, StepKind::Page | StepKind::Make))
        {
            self.page_yes.insert(tool.into(), input.clone());
        }
        let started = open.step.clone().map(|step| (open.helper.clone(), step));
        if let Some((helper, step)) = started {
            self.body(helper, Body::StepStarted { step });
        }
        self.reply(
            request,
            json!({ "behavior": "allow", "updatedInput": input }),
        );
    }

    /// Claude talks with our tool. A call only counts for a step that was allowed just now, with exactly that input, and once.
    fn page_said(&mut self, request: &str, message: &Value) {
        if message["method"] != "tools/call" {
            let nothing = json!({ "jsonrpc": "2.0", "result": {} });
            let answer = page::serve(message, &self.page.list()).unwrap_or(nothing);
            return self.reply(request, json!({ "mcp_response": answer }));
        }
        let (call, p) = (&message["id"], &message["params"]);
        let tool = text(&p["_meta"]["claudecode/toolUseId"]);
        let input = self.page_yes.remove(tool).filter(|i| *i == p["arguments"]);
        let step = self
            .steps
            .get(tool)
            .filter(|o| !o.closed && o.begun.is_some());
        let what = match (input, step.and_then(|o| o.step.clone())) {
            _ if self.halted || self.stop.is_some() => Err("The user pressed Stop."),
            (Some(input), Some(step)) => match self.page.read(text(&p["name"]), &input) {
                // The yes was for another tool of ours.
                Ok(page::Do::Page(_)) if step.kind != StepKind::Page => Err("This wasn't allowed."),
                Ok(page::Do::Make(_)) if step.kind != StepKind::Make => Err("This wasn't allowed."),
                what => what.map(|what| (step, what)),
            },
            _ => Err("This wasn't allowed."),
        };
        match what {
            Ok((step, what)) => {
                let ask = self
                    .page
                    .ask(Waits::Claude(request.into(), call.clone()), &step, what);
                self.emit(ask);
            }
            Err(why) => self.reply(
                request,
                json!({ "mcp_response": page::answer(call, Words::no(why)) }),
            ),
        }
    }

    fn refuse(&mut self, request: &str, hook: bool, why: &str) {
        let no = if hook {
            hook_says("deny", why)
        } else {
            json!({ "behavior": "deny", "message": why })
        };
        self.reply(request, no);
    }

    /// In plan mode Claude writes its plan to a file of its own, outside the project.
    fn own_plan_file(&self, name: &str, input: &Value) -> bool {
        let file = Path::new(text(&input["file_path"]));
        let plain = |n: &str| {
            n.chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        };
        let name_of = file
            .file_name()
            .and_then(|n| n.to_str())
            .and_then(|n| n.strip_suffix(".md"));
        matches!(name, "Write" | "Edit")
            && file.parent() == Some(&self.plans)
            && name_of.is_some_and(plain)
    }

    /// A server of the user's own tools wants to know something.
    fn elicit(&mut self, request: &str, r: &Value) {
        if self.halted || self.stop.is_some() {
            return self.reply(request, form::refused());
        }
        let server = text(&r["mcp_server_name"]);
        let url = (r["mode"] == "url").then(|| text(&r["url"]));
        match Form::read(server, text(&r["message"]), url, &r["requested_schema"]) {
            Some(form) => self.ask_form(request.into(), form),
            None => {
                self.reply(request, form::refused());
                self.body(None, form::not_shown(server));
            }
        }
    }

    fn ask_form(&mut self, request: String, form: Form) {
        let ask = new_id();
        let question = form.question(ask.clone());
        self.forms.insert(ask.clone(), (request, form));
        self.emit(Out::Ask {
            ask,
            helper: None,
            question,
        });
    }

    fn question(&mut self, request: &str, tool: &str, name: &str, input: &Value) {
        let mut input = input.clone();
        let helper = self.steps.get(tool).and_then(|s| s.helper.clone());
        let (gate, kind, parts) = if name == "ExitPlanMode" {
            let file = text(&input["plan"]);
            let (mut plan, mut doubt) = (file.to_string(), None);
            if helper.is_none() {
                (plan, doubt) = match self.plan_now(tool, file) {
                    Ok(now) => now,
                    Err(why) => return self.refuse(request, false, why),
                };
                // Start writes this plan over that file, so the old text is saved in the chat first.
                let old = file.trim();
                if !plan.contains(old) && !self.plan_shown.contains(old) {
                    self.note(format!("{OLD_STAYS}\n\n{old}"));
                }
                self.plan_shown = plan.clone();
            }
            // Claude Code tells Claude the plan of its file on a yes. It takes another one from us, and saves that there.
            if !file.trim().is_empty() && file.trim() != plan.trim() {
                input["plan"] = plan.clone().into();
            }
            // Nobody can say yes to a plan that isn't there.
            let none = plan.trim().is_empty();
            let button = |id: &str, label: &str, main| Answer {
                id: id.into(),
                label: label.into(),
                line: None,
                main,
                preview: None,
                picture: None,
            };
            let start = button("start", "Start with this plan", doubt.is_none());
            let again = button(AGAIN, "Ask for the plan again", doubt.is_some() && !none);
            let (kind, title, answers) = match (none, doubt) {
                (true, _) => (QuestionKind::Choice, GAVE_NONE, vec![again]),
                (_, Some(title)) => (QuestionKind::Plan, title, vec![start, again]),
                _ => (QuestionKind::Plan, "Start with this plan?", vec![start]),
            };
            let part = Part {
                title: title.into(),
                line: (!none).then_some(plan),
                answers,
                many: false,
                free: true,
            };
            (Gate::Plan, kind, vec![part])
        } else {
            self.forget_plan();
            let option = |(i, o): (u32, &Value)| {
                let preview = o["preview"].as_str().filter(|p| !p.trim().is_empty());
                Answer {
                    id: i.to_string(),
                    label: text(&o["label"]).into(),
                    line: o["description"].as_str().map(Into::into),
                    main: false,
                    preview: preview.map(Into::into),
                    // Only a name. The engine judges if it is a picture in the copy.
                    picture: preview.and_then(picture_in),
                }
            };
            let part = |q: &Value| Part {
                title: text(&q["question"]).into(),
                line: None,
                answers: (1..)
                    .zip(q["options"].as_array().into_iter().flatten())
                    .map(option)
                    .collect(),
                many: q["multiSelect"] == true,
                free: true,
            };
            let parts = input["questions"]
                .as_array()
                .into_iter()
                .flatten()
                .map(part)
                .collect();
            (Gate::Choice, QuestionKind::Choice, parts)
        };
        let ask = new_id();
        let question = Question {
            id: ask.clone(),
            kind,
            asked: now(),
            parts,
            step: None,
            steps: vec![],
            plan: None,
        };
        let waits = Ask {
            request: request.into(),
            tool: tool.into(),
            name: name.into(),
            input,
            gate,
        };
        self.asks.insert(ask.clone(), waits);
        self.emit(Out::Ask {
            ask,
            helper,
            question,
        });
    }

    fn forget_plan(&mut self) {
        self.said_since.clear();
        self.plan_given = None;
    }

    /// What the user or Claude does from here on is newer than any plan so far.
    fn plan_is_old(&mut self) {
        self.forget_plan();
        self.plan_written = false;
        self.plan_sent_back = false;
        self.plan_kept = None;
    }

    /// The newest plan of Claude, and what the question says when that may not be a whole or the newest one. `file`: what
    /// Claude Code says is in its plan file, of any age. An error goes back to Claude: only Claude knows which plan is right.
    fn plan_now(&mut self, tool: &str, file: &str) -> Result<PlanNow, &'static str> {
        let file = Some(file.trim()).filter(|f| !f.is_empty());
        // In the input of this same step.
        let raw = self.plan_raw.take_if(|(step, _, _)| step == tool);
        // Without any input there are no pieces of it either.
        let raw = raw.map(|(_, _, raw)| {
            if raw.trim().is_empty() {
                "{}".into()
            } else {
                raw
            }
        });
        let raw = raw.and_then(|raw| serde_json::from_str::<Value>(&raw).ok());
        let raw = raw.map(|raw| text(&raw["plan"]).to_string());
        let given = self.plan_given.take_if(|(step, _)| step == tool);
        let given = raw.or(given.map(|(_, plan)| plan));
        // An answer that came in one piece. Claude Code only says what is in its file, and there can be a newer plan.
        let unknown = given.is_none() && file.is_some() && !self.plan_written;
        let given = given.filter(|p| !p.trim().is_empty());
        let written = self.plan_written;
        if let Some(plan) = &given {
            let now = match file {
                // It can be about the file it just wrote, or replace it. Those words stand nowhere else, so both show.
                Some(file) if written && file != plan.trim() => Some(both(file, plan.trim())),
                _ => (filled(plan) > 2).then(|| plan.clone()),
            };
            if let Some(now) = now {
                self.plan_is_old();
                return Ok((now, None));
            }
        }
        // A few words in there are like words in its answer, unless they are the same ones.
        let given = given.map(|p| p.trim().to_string());
        let new = given.filter(|p| !self.said_since.contains(p));
        self.said_since.extend(new);
        let mut said = std::mem::take(&mut self.said_since).join("\n\n");
        if unknown && !self.plan_sent_back {
            self.plan_sent_back = true;
            self.plan_kept = Some(said).filter(|s| !s.is_empty());
            return Err(UNKNOWN_PLAN);
        }
        // What went back still counts, unless it said the same again.
        let kept = self.plan_kept.take().filter(|k| !said.contains(k));
        let again = kept.is_some();
        if let Some(kept) = kept {
            said = format!("{kept}\n\n{said}").trim().to_string();
        }
        let lines = filled(&said);
        // A sign of Chinese, Japanese or Korean says about as much as three letters.
        let size = |c: char| -> usize { if c > '\u{2e80}' { 3 } else { 1 } };
        let short = lines < 3 && said.chars().map(size).sum::<usize>() < 160;
        let old = match self.plan_given.take() {
            // One that Claude Code refused.
            Some((_, plan)) if !written || file.is_none() => Some(plan.trim().to_string()),
            _ => file.map(Into::into),
        };
        // It is still only known what the file says, so the question says where the plan comes from.
        let doubt = unknown.then_some(FROM_FILE);
        let now = match old {
            Some(old) if said.is_empty() || old == said || (written && lines < 3) => (old, doubt),
            // It said that plan again with a few words around it. All of it stands in there, so nothing is lost.
            Some(old) if said.contains(&old) => (said, doubt),
            // A few words after it can be about it, or replace it.
            Some(old) if lines < 3 => (both(&old, &said), doubt),
            Some(_) if file.is_some() && !self.plan_sent_back => {
                self.plan_sent_back = true;
                self.plan_kept = Some(said);
                return Err(OLD_PLAN);
            }
            // It can be a new plan, or only more about this one. Start writes what shows over that file, so its text stays.
            Some(old) if file.is_some() || again || written => (both(&old, &said), doubt),
            _ => (said, short.then_some(IS_SHORT)),
        };
        self.plan_is_old();
        Ok(now)
    }

    fn answer(&mut self, ask: Ask, given: Vec<Given>) {
        let mut input = ask.input;
        if ask.gate == Gate::Plan {
            if !given.iter().any(|g| g.answers.iter().any(|a| a == "start")) {
                let again = given.iter().any(|g| g.answers.iter().any(|a| a == AGAIN));
                let said: Vec<String> = given.into_iter().filter_map(|g| g.text).collect();
                let why = match said.join("\n") {
                    _ if again && text(&input["plan"]).trim().is_empty() => NO_PLAN.into(),
                    _ if again => WHOLE_PLAN.into(),
                    s if s.trim().is_empty() => {
                        "The user doesn't want to start with this plan.".into()
                    }
                    s => format!("The user wants the plan changed: {s}"),
                };
                self.refuse(&ask.request, false, &why);
                return self.mode_after_plan(Gate::Plan);
            }
            if self.setting == Setting::PlanFirst {
                self.setting = Setting::AskMe;
            }
            if let Some(input) = input.as_object_mut() {
                // Commands that the plan wants to run without asking.
                input.remove("allowedPrompts");
            }
        } else {
            let mut answers = serde_json::Map::new();
            for (q, g) in input["questions"]
                .as_array()
                .into_iter()
                .flatten()
                .zip(given)
            {
                let label = |id: &String| {
                    let i = id.parse::<usize>().ok()?.checked_sub(1)?;
                    q["options"][i]["label"].as_str().map(Into::into)
                };
                let chosen: Vec<String> =
                    g.answers.iter().filter_map(label).chain(g.text).collect();
                if !chosen.is_empty() {
                    answers.insert(text(&q["question"]).into(), chosen.join(", ").into());
                }
            }
            input["answers"] = answers.into();
        }
        self.pass(&ask.request, &ask.tool, input, false);
    }

    /// The setting changed while the plan was open, and the plan wasn't accepted. Claude hears it now.
    fn mode_after_plan(&mut self, gate: Gate) {
        if gate == Gate::Plan && self.setting != Setting::PlanFirst {
            self.send_mode();
        }
    }

    // ---------- helping

    fn open_step(&mut self, tool: &str, helper: Option<Id>) {
        let new = || Open {
            step: None,
            id: new_id(),
            helper,
            begun: None,
            closed: false,
            place: Place::Unknown,
            cwd: self.root.clone(),
        };
        self.steps.entry(tool.into()).or_insert_with(new);
    }

    fn helper_of(&mut self, v: &Value) -> Option<Id> {
        let tool = v["parent_tool_use_id"].as_str()?;
        let of = json!({
            "tool_use_id": tool, "task_id": v["agent_id"], "description": v["task_description"],
            "subagent_type": v["subagent_type"],
        });
        let id = self.helper(&of);
        if let Some(model) = v["message"]["model"]
            .as_str()
            .filter(|m| m.starts_with("claude"))
            && let Some(h) = self.helpers.iter_mut().find(|h| h.id == id)
            && h.model != model
        {
            h.model = model.into();
            let (id, model) = (id.clone(), Some(model.into()));
            let info = Body::HelperInfo {
                id,
                model,
                tokens: None,
                stop: None,
            };
            self.body(None, info);
        }
        Some(id)
    }

    fn read(&mut self, number: &str) {
        if let Some(id) = self.sent.remove(number) {
            self.plan_is_old();
            self.begun = true;
            self.tell_place();
            self.emit(Out::Read { id });
            // Its own number is also the newest place now.
            self.place = Some(number.into());
        }
    }

    fn tell_place(&self) {
        if let Some(at) = self.place.clone() {
            self.emit(Out::Point { at, whole: true });
        }
    }

    /// What Claude keeps in its own chat. A subagent has one for itself.
    fn at_place(&mut self, v: &Value) {
        if v["parent_tool_use_id"].is_null()
            && v["isSidechain"] != true
            && let Some(at) = v["uuid"].as_str()
        {
            self.place = Some(at.into());
        }
    }

    fn open_turn(&mut self) {
        if self.turn.is_none() {
            self.turn = Some(Instant::now());
            self.body(None, Body::TurnStarted {});
            self.tell_notes();
        }
    }

    fn end_turn(&mut self, how: impl FnOnce(u64) -> Body) {
        // Something in the background can wake Claude up, without a message.
        self.plan_is_old();
        if let Some(begun) = self.turn.take() {
            let body = how(begun.elapsed().as_millis() as u64);
            // After a normal end helpers may go on in the background.
            if !matches!(body, Body::TurnDone { .. }) {
                self.close_steps();
            }
            // "Stopped" on the screen must be true: Claude can confirm Stop before the sweep's time.
            if matches!(body, Body::TurnStopped { .. }) {
                self.sweep();
            }
            self.tell_place();
            self.body(None, body);
        }
    }

    /// A turn can be open while Claude never got, or never began with, a message for it.
    fn nothing_left(&mut self) {
        if !self.busy && self.queue.is_empty() {
            self.end_turn(|ms| Body::TurnStopped { ms, text: None });
        }
    }

    fn expire_asks(&mut self) {
        let forms = std::mem::take(&mut self.forms);
        let forms = forms.into_keys();
        for question in std::mem::take(&mut self.asks).into_keys().chain(forms) {
            self.body(None, Body::Expired { question });
        }
    }

    /// Everything that was open ends before its time.
    fn close_steps(&mut self) {
        self.expire_asks();
        let mut bodies = vec![];
        for open in self.steps.values_mut().filter(|o| !o.closed) {
            open.closed = true;
            if let (Some(step), Some(begun)) = (&open.step, open.begun) {
                let ms = begun.elapsed().as_millis() as u64;
                let done = Body::StepDone {
                    step: step.clone(),
                    ok: false,
                    ms,
                    output: None,
                    full: None,
                    code: None,
                };
                bodies.push((open.helper.clone(), done));
            }
        }
        for h in self.helpers.iter_mut().filter(|h| !h.done) {
            h.done = true;
            bodies.push((None, stopped_helper(&h.id)));
        }
        for (helper, body) in bodies {
            self.body(helper, body);
        }
    }

    pub fn gone(&mut self, problem: Option<Problem>) {
        self.left();
        self.close_steps();
        self.emit(Out::Gone { problem });
    }

    pub fn end_programs(&self) {
        if let Some((job, _)) = &self.job {
            job.end();
        }
    }

    /// Closes the pipe to Claude, which makes it leave.
    pub fn hang_up(&mut self) {
        self.to = None;
    }

    fn request(&mut self, request: Value) -> String {
        self.requests += 1;
        let id = format!("savrion{}", self.requests);
        self.write(json!({ "type": "control_request", "request_id": id, "request": request }));
        id
    }

    fn reply(&self, request: &str, response: Value) {
        let response = json!({ "subtype": "success", "request_id": request, "response": response });
        self.write(json!({ "type": "control_response", "response": response }));
    }

    fn write(&self, line: Value) {
        // If it can't be delivered anymore, the process is going away.
        let _ = self.to.as_ref().map(|to| to.send(line));
    }

    /// Claude's own commands, which work without its terminal: built in, the user's and those of plugins and servers.
    fn commands_are(&mut self, all: &[Value]) {
        // A prompt of a server is shown as "server:prompt (MCP)", and runs as `/mcp__server__prompt`.
        let one = |c: &Value| {
            let name = text(&c["name"]).trim_start_matches('/');
            let name = match name.strip_suffix(" (MCP)").and_then(|n| n.split_once(':')) {
                Some((server, prompt)) => format!("mcp__{server}__{prompt}"),
                None => name.into(),
            };
            let about = text(&c["description"]).into();
            Skill { name, about }
        };
        let fine = |c: &Skill| !c.name.is_empty() && !c.name.contains(char::is_whitespace);
        let all: Vec<Skill> = all.iter().map(one).filter(fine).collect();
        // Before the skills are known a list without them would replace the whole one.
        if all != self.listed.1 {
            self.listed.1 = all;
            if self.ready {
                self.list_out();
            }
        }
    }

    /// Skills by name, then each command that isn't one of them as `/name`.
    fn list_out(&self) {
        let (skills, commands) = &self.listed;
        let new = |c: &&Skill| !skills.iter().any(|s| s.name == c.name);
        let commands = commands.iter().filter(new).map(|c| Skill {
            name: format!("/{}", c.name),
            about: c.about.clone(),
        });
        let skills = skills.iter().cloned().chain(commands).collect();
        self.emit(Out::Skills { skills });
    }

    fn body(&self, helper: Option<Id>, body: Body) {
        self.seen.hear(&body);
        self.emit(Out::Body { helper, body });
    }

    fn emit(&self, out: Out) {
        // Nobody listens: the other channel closes too, and that ends the chat.
        let _ = self.out.send(out);
    }
}

/// Claude stops telling the model about plan mode when it may not attach files by itself. The plan goes in the answer and not in
/// the `plan` input: Claude Code drops that input, or refuses it (from 2.1.352), when the plan isn't in a file of its own.
const PLAN_NOTE: &str = "Plan first is on for this message: the user wants a plan before anything changes. Only read and search. \
Don't change files or run commands: those steps are refused. When the plan is ready, write the whole plan as your answer, and \
right after it call ExitPlanMode without input. The user then reads that answer as the plan and can start with it. Do the same \
with the whole new plan when the user wants it changed.";

/// The answer to a plan that wasn't there, and what Claude hears then.
const AGAIN: &str = "plan-again";
const GAVE_NONE: &str = "Claude is ready to start, but no plan came with its question";
const IS_SHORT: &str = "This is short for a plan. Start with it?";
const NO_PLAN: &str = "The user saw no plan, because none came with this. Write the whole plan as your answer, and right after \
it call ExitPlanMode again, without input.";
/// The window folds it by its first words: `OLD_PLAN` in `ui/src/rows.ts`.
const OLD_STAYS: &str = "When you start with the plan below, it takes the place of the one in Claude's plan file. The old one is \
kept here:";
const WHOLE_PLAN: &str = "The user wants to see the whole plan again. Write it to your plan file. Then call ExitPlanMode again, \
without input.";
const FROM_FILE: &str = "This plan comes from Claude's plan file. Start with it?";
const UNKNOWN_PLAN: &str = "The user was not asked yet. If your plan changed, write the whole new plan to your plan file. Then \
call ExitPlanMode again, without input.";
const ADDED: &str = "Claude added this when it asked:";
const OLD_PLAN: &str = "The user was not asked yet: your plan file holds an older plan than your answer. If the plan changed, \
write the whole new plan to that file. Then call ExitPlanMode again, without input.";

const AT_NOTE: &str = "Nothing was attached for paths with an at sign in this message, and nothing was read. \
Read a file with a tool if you need it.";

const SKILLS: &str = "The following skills are available for use with the Skill tool:";

/// In the words Claude uses itself, at most about 250 signs for each.
fn told_skills(skills: &[Value]) -> Option<String> {
    let line = |s: &Value| {
        let about: String = text(&s["description"]).chars().take(250).collect();
        format!("- {}: {about}", text(&s["name"]))
    };
    let lines: Vec<String> = skills.iter().take(200).map(line).collect();
    (!lines.is_empty()).then(|| format!("{SKILLS}\n\n{}", lines.join("\n")))
}

/// Text files up to this size are sent whole. Pictures up to the size the API takes.
const MAX_TEXT: u64 = 256 * 1024;
const MAX_PICTURE: u64 = 5 * 1024 * 1024;

/// A file the user picked, as parts of the message, named. Text and pictures go along. Of anything else only the name
/// goes, and the model can ask to read it.
pub(crate) fn attached(file: &Path) -> Vec<Value> {
    let name = file.display();
    let size =
        std::fs::metadata(file).map_or(u64::MAX, |m| if m.is_file() { m.len() } else { u64::MAX });
    let bytes = (size <= MAX_PICTURE)
        .then(|| std::fs::read(file).ok())
        .flatten();
    let words = |t: String| json!({ "type": "text", "text": t });
    let Some(bytes) = bytes else {
        return vec![words(format!(
            "The user added the file {name}. Read it if you need it."
        ))];
    };
    if let Some(kind) = picture(&bytes) {
        let data = json!({ "type": "base64", "media_type": kind, "data": base64(&bytes) });
        return vec![
            words(format!("The user added the picture {name}:")),
            json!({ "type": "image", "source": data }),
        ];
    }
    match String::from_utf8(bytes) {
        Ok(t) if size <= MAX_TEXT && !t.contains('\0') => {
            vec![words(format!("The user added the file {name}:\n\n{t}"))]
        }
        _ => vec![words(format!(
            "The user added the file {name}. Read it if you need it."
        ))],
    }
}

/// A picture as Claude takes it. None: it isn't one, or it's too large.
pub(crate) fn picture_block(file: &Path) -> Option<Value> {
    let fits = std::fs::metadata(file).is_ok_and(|m| m.is_file() && m.len() <= MAX_PICTURE);
    let bytes = fits.then(|| std::fs::read(file).ok()).flatten()?;
    let kind = picture(&bytes)?;
    let data = json!({ "type": "base64", "media_type": kind, "data": base64(&bytes) });
    Some(json!({ "type": "image", "source": data }))
}

fn picture(b: &[u8]) -> Option<&'static str> {
    match b {
        [0x89, b'P', b'N', b'G', ..] => Some("image/png"),
        [0xff, 0xd8, 0xff, ..] => Some("image/jpeg"),
        [b'G', b'I', b'F', b'8', ..] => Some("image/gif"),
        [
            b'R',
            b'I',
            b'F',
            b'F',
            _,
            _,
            _,
            _,
            b'W',
            b'E',
            b'B',
            b'P',
            ..,
        ] => Some("image/webp"),
        _ => None,
    }
}

pub(crate) fn base64(bytes: &[u8]) -> String {
    const SIGNS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for part in bytes.chunks(3) {
        let n = part
            .iter()
            .enumerate()
            .fold(0u32, |n, (i, b)| n | (*b as u32) << (16 - 8 * i));
        for i in 0..4 {
            let sign = SIGNS[(n >> (18 - 6 * i)) as usize & 63] as char;
            out.push(if i <= part.len() { sign } else { '=' });
        }
    }
    out
}

const GIVEN_UP: &str = "Claude Code gave this up before there was an answer, so it didn't happen.";
const PLAN_FIRST: &str = "The user chose Plan first: only read files and websites, and run no commands. Then show your plan.";

fn hook_says(decision: &str, why: &str) -> Value {
    let why = if why.is_empty() {
        "Savrion asks the user"
    } else {
        why
    };
    json!({ "hookSpecificOutput": {
        "hookEventName": "PreToolUse", "permissionDecision": decision, "permissionDecisionReason": why,
    }})
}

fn tokens(usage: &Value) -> u32 {
    let keys = [
        "input_tokens",
        "cache_creation_input_tokens",
        "cache_read_input_tokens",
    ];
    keys.iter()
        .map(|k| usage[k].as_u64().unwrap_or(0) as u32)
        .sum()
}

pub fn mode_name(setting: Setting) -> &'static str {
    // Claude has more of these, but the engine decides. For Claude everything else is "ask".
    if setting == Setting::PlanFirst {
        "plan"
    } else {
        "default"
    }
}

pub fn effort_name(effort: Effort) -> &'static str {
    match effort {
        Effort::Low => "low",
        Effort::Medium => "medium",
        Effort::High => "high",
        Effort::Extra => "xhigh",
        Effort::Max => "max",
    }
}

pub fn limit_name(key: &str) -> String {
    match key {
        "" => "Plan".into(),
        "five_hour" | "session" => "5 hours".into(),
        "seven_day" | "weekly_all" => "Week".into(),
        "overage" => "Extra usage".into(),
        "seven_day_overage_included" => "Week, with extra usage".into(),
        _ => match key.strip_prefix("seven_day_") {
            Some(model) => format!("Week, {}", model.replace('_', " ")),
            None => key.replace('_', " "),
        },
    }
}

/// It goes on after the answer. All of it is a conversation or a tool whose steps ask.
fn long_work(kind: &str) -> bool {
    kind.contains("agent") || matches!(kind, "local_workflow" | "mcp_task")
}

/// What was said about skills since the last summary, from Claude's own file of the chat.
pub fn skills_in(saved: &[u8]) -> Option<String> {
    let mut told = None;
    for line in saved.split(|b| *b == b'\n') {
        let has = |words: &[u8]| line.windows(words.len()).any(|w| w == words);
        let summary = has(b"compact_boundary");
        if !summary && !has(SKILLS.as_bytes()) {
            continue;
        }
        let Ok(v) = serde_json::from_slice::<Value>(line) else {
            continue;
        };
        if v["type"] == "system" && v["subtype"] == "compact_boundary" {
            told = None;
        } else if v["type"] == "user" {
            let parts = v["message"]["content"].as_array().into_iter().flatten();
            let ours = |p: &Value| {
                let t = text(&p["text"]).strip_prefix("<system-reminder>\n")?;
                let t = t.strip_suffix("\n</system-reminder>")?;
                t.starts_with(SKILLS).then(|| t.to_string())
            };
            told = parts.filter_map(ours).next_back().or(told);
        }
    }
    told
}

#[cfg(test)]
#[path = "chat_tests_quiet.rs"]
mod quiet;
#[cfg(test)]
#[path = "chat_tests.rs"]
mod tests;
#[cfg(test)]
#[path = "chat_tests_helpers.rs"]
mod tests_helpers;
#[cfg(test)]
#[path = "chat_tests_pictures.rs"]
mod tests_pictures;
#[cfg(test)]
#[path = "chat_tests_todo.rs"]
mod tests_todo;
#[cfg(test)]
#[path = "chat_tests_told.rs"]
mod tests_told;

/// The exit code of Claude's Bash tool. A failed command's result begins with "Exit code N"; without it the number is
/// unknown. A 0 there on a failure can only be the command's own output, so it doesn't count.
pub(crate) fn exit_code(ok: bool, output: &str) -> Option<i32> {
    if ok {
        return Some(0);
    }
    let first = output.lines().next()?.trim();
    let n: i32 = first.strip_prefix("Exit code ")?.trim().parse().ok()?;
    (n != 0).then_some(n)
}

/// A picture that a preview names: `![...](path)`, or the whole preview being one path of a picture.
pub(crate) fn picture_in(preview: &str) -> Option<String> {
    let named = match preview.find("](") {
        Some(i) if preview[..i].contains("![") => {
            let rest = &preview[i + 2..];
            rest[..rest.find(')')?].trim()
        }
        _ => preview.trim(),
    };
    let named = named.trim_matches(['<', '>', '"', '\'']);
    let kind = std::path::Path::new(named)
        .extension()?
        .to_str()?
        .to_ascii_lowercase();
    let picture = ["png", "jpg", "jpeg", "gif", "webp", "bmp", "avif"].contains(&kind.as_str());
    (picture && !named.contains(['\n', '\r']) && !named.contains("://")).then(|| named.to_string())
}
