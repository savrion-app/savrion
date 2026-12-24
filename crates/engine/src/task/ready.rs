//! Gets the copy of a task ready before its agent starts: the user's own files such as `.env`, and then commands such as
//! `npm ci`, one after another. Only what the user said yes to: see `project.setup`. A step that fails never stops the
//! task. The user sees it in the chat with Try again, and the agent hears it with its next message.

use super::*;
use crate::setup::{self, spare};
use agents::run::{self, Ended, Ran};
use agents::{Place, fenced, one_line};
use std::io::Write;
use tokio::sync::Notify;
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};

/// For what a step starts. Nothing asks a question or opens anything, and packages are copied from the cache of the
/// computer, never linked to it: with a hard link a change in the copy changes every other project.
const ENV: [(&str, &str); 15] = [
    ("CI", "true"),
    ("NO_COLOR", "1"),
    ("HUSKY", "0"),
    ("COREPACK_ENABLE_DOWNLOAD_PROMPT", "0"),
    ("npm_config_audit", "false"),
    ("npm_config_fund", "false"),
    ("npm_config_prefer_offline", "true"),
    ("npm_config_update_notifier", "false"),
    ("PIP_DISABLE_PIP_VERSION_CHECK", "1"),
    ("PIP_NO_INPUT", "1"),
    ("POETRY_VIRTUALENVS_IN_PROJECT", "true"),
    ("PIPENV_VENV_IN_PROJECT", "1"),
    ("UV_NO_PROGRESS", "1"),
    COPIES[0],
    COPIES[1],
];
/// Also for the agent, which installs packages itself too.
pub const COPIES: [(&str, &str); 2] = [
    ("UV_LINK_MODE", "copy"),
    ("pnpm_config_package_import_method", "clone-or-copy"),
];
/// pnpm before 11 only knows this name, and npm warns about it, so only pnpm gets it.
const PNPM: (&str, &str) = ("npm_config_package_import_method", "clone-or-copy");

/// How much of a failed step the agent gets to see.
const END: usize = 2000;

/// The steps that run now.
pub struct Getter {
    rx: UnboundedReceiver<Said>,
    stop: Arc<Notify>,
    run: JoinHandle<()>,
    at: Option<(SetupWhat, Step)>,
}

impl Drop for Getter {
    /// What runs ends with the worker: the job of the step closes, and Windows ends all of it.
    fn drop(&mut self) {
        self.run.abort();
    }
}

pub enum Said {
    /// The values of the user's files couldn't be read, so nothing ran.
    Refused(Problem),
    /// Nothing ran, and why.
    Told(String),
    Ask(SetupAsk),
    /// This is what will be done.
    Use(SetupList),
    Started(SetupWhat, Step),
    Output(Id, String),
    Done(Box<Went>),
    /// These files of the list are there now.
    Brought(Vec<String>),
}

pub struct Went {
    what: SetupWhat,
    step: Step,
    end: SetupEnd,
    ms: u64,
    note: Option<String>,
    output: String,
    code: Option<i32>,
}

/// Why it begins.
enum Why {
    /// The task is new. Asks the user, when there is no answer for this project yet.
    New,
    /// The user's answer, only for this task or for every new one.
    Yes(SetupList, bool),
    /// The user's click on Try again, with what is left.
    Again(SetupList),
}

/// What the getter says next. None: it's over. Never ends without one.
pub async fn hear(g: &mut Option<Getter>) -> Option<Said> {
    match g {
        Some(g) => g.rx.recv().await,
        None => std::future::pending().await,
    }
}

fn step(title: String) -> Step {
    Step {
        id: time::new_id(),
        kind: StepKind::Command,
        title,
        why: None,
        file: None,
        diff: None,
        more: vec![],
    }
}

impl Worker {
    /// True: something has to be done first, or the user has to answer first.
    pub(super) fn setup_first(&mut self) -> bool {
        // The user's own folder has everything already, and nothing is ever run or copied there.
        let Some(s) = self
            .task
            .setup
            .as_ref()
            .filter(|_| self.task.works == WorksIn::Copy)
        else {
            return false;
        };
        if s.ask.is_some() || self.getter.is_some() {
            return true;
        }
        let idle = !self.turn && self.sent.is_empty() && self.merge.is_none() && !self.checking;
        if s.waits && idle {
            let left = self.left(s.list.clone());
            self.get_ready(Why::Again(left));
            return true;
        }
        if s.over || self.extra.turn > 0 || self.extra.start.is_empty() {
            return false;
        }
        self.state(TaskState::Starting, None);
        self.get_ready(Why::New);
        true
    }

    /// The list without what already worked in this copy.
    fn left(&self, mut list: SetupList) -> SetupList {
        let done = self.task.setup.as_ref().map_or(&[][..], |s| &s.done);
        list.files.retain(|f| !done.contains(f));
        list.steps.retain(|s| !done.contains(s));
        list
    }

    /// The user's click: everything that is left of the list.
    pub(super) fn run_setup(&mut self) -> Result<Reply, Problem> {
        let no = |text: &str| Err(problem(text, None));
        let asks = self.task.setup.as_ref().is_some_and(|s| s.ask.is_some());
        if self.task.works != WorksIn::Copy {
            return no("This task works in a folder of yours, so there is no copy to get ready.");
        }
        if self.getter.is_some() || asks {
            return no("This task is already being made ready.");
        }
        if self.checker.is_some() {
            return no("The checks still run. Wait until they're done, or stop them.");
        }
        if self.task.state == TaskState::Merging || self.merge.is_some() || self.checking {
            return no("This task is being merged. Press Undo first, or wait until it's done.");
        }
        if self.extra.start.is_empty() || !self.extra.copy.is_dir() {
            return no("This task has no files yet.");
        }
        // Of this task, and what the user added to the project's list since.
        let before = self.task.setup.clone().unwrap_or_default();
        let mut list = before.list.clone();
        if let Some(saved) = setup::saved(&self.e.data, &self.task.project) {
            let new = |have: &[String], more: Vec<String>| -> Vec<String> {
                more.into_iter().filter(|m| !have.contains(m)).collect()
            };
            list.files.extend(new(&before.list.files, saved.list.files));
            list.steps.extend(new(&before.list.steps, saved.list.steps));
        }
        let left = self.left(list.clone());
        if left == SetupList::default() {
            return no("Everything on the list is already done in this task.");
        }
        let working = self.turn || !self.sent.is_empty() || busy(self.task.state);
        self.task.setup = Some(SetupNow {
            waits: working,
            list,
            // A task from before this has no packages either, but its agent began long ago.
            over: before.over || self.extra.turn > 0,
            ..before
        });
        if working {
            self.publish()?;
        } else {
            self.get_ready(Why::Again(left));
        }
        Ok(Reply::Task {
            task: self.task.clone(),
        })
    }

    /// Ends one step. The others still run.
    pub(super) fn stop_setup(&mut self, step: Option<Id>) -> Result<Reply, Problem> {
        if let Some(g) = &self.getter {
            // A second click comes when the next step runs already. That one wasn't meant.
            let now = g.at.as_ref().map(|(_, s)| &s.id);
            if now.is_some() && (step.is_none() || step.as_ref() == now) {
                g.stop.notify_one();
            }
            return Ok(Reply::Done);
        }
        if let Some(s) = self.task.setup.as_mut().filter(|s| s.waits) {
            s.waits = false;
            return self.publish().map(|()| Reply::Done);
        }
        Err(problem("Nothing runs to get this task ready.", None))
    }

    /// Ends all of it at once, with everything it started.
    pub(super) fn drop_setup(&mut self) {
        let Some(mut g) = self.getter.take() else {
            return;
        };
        let at = g.at.take();
        drop(g);
        setup::halt(&mut self.task);
        if let Some((what, step)) = at {
            self.went(Went {
                what,
                step,
                end: SetupEnd::Stopped,
                ms: 0,
                note: None,
                output: String::new(),
                code: None,
            });
        }
        Trees::touched(&self.e, &self.task.id);
    }

    fn get_ready(&mut self, why: Why) {
        let now = self.task.setup.get_or_insert_default();
        (now.running, now.waits) = (true, false);
        let done = now.done.clone();
        let _ = self.publish();
        let Some(project) = self.e.project_of(&self.task) else {
            return;
        };
        let theirs = self.task.github.as_ref().filter(|g| g.theirs);
        let (tx, rx) = unbounded_channel();
        let stop = Arc::new(Notify::new());
        let job = Getting {
            e: self.e.clone(),
            project,
            task: self.task.id.clone(),
            chat: self.task.chat.clone(),
            copy: self.extra.copy.clone(),
            // An automation works while nobody is there to answer.
            asks: self.e.hub.watched() && !self.e.auto.started(&self.task.id),
            theirs: theirs.map(|g| g.pull.unwrap_or(0)),
            done,
            tx,
            stop: stop.clone(),
        };
        let run = tokio::spawn(job.go(why));
        self.getter = Some(Getter {
            rx,
            stop,
            run,
            at: None,
        });
    }

    pub(super) fn setup_said(&mut self, said: Option<Said>) {
        match said {
            None => {
                self.getter = None;
                if let Some(s) = &mut self.task.setup {
                    s.running = false;
                    s.over |= s.ask.is_none();
                }
                let _ = self.publish();
            }
            Some(Said::Refused(p)) => drop(self.add(None, Body::Note { text: p.text })),
            Some(Said::Told(text)) => drop(self.add(None, Body::Note { text })),
            Some(Said::Use(list)) => {
                self.copied_code();
                if let Some(s) = &mut self.task.setup {
                    (s.list, s.told) = (list, false);
                }
                let _ = self.publish();
            }
            Some(Said::Ask(ask)) => {
                self.copied_code();
                let name = self.e.hub.project(&self.task.project).map(|p| p.name);
                let question = question(&ask, &name.unwrap_or_default());
                if let Some(s) = &mut self.task.setup {
                    (s.running, s.ask) = (false, Some(ask));
                }
                self.ask(None, question);
            }
            Some(Said::Started(what, step)) => {
                if let Some(g) = &mut self.getter {
                    g.at = Some((what, step.clone()));
                }
                self.add(None, Body::SetupStarted { step, what });
            }
            Some(Said::Output(id, add)) => self.live_output(id, &add),
            Some(Said::Brought(names)) => {
                if let Some(s) = &mut self.task.setup {
                    s.done.extend(names);
                }
                let _ = self.publish();
            }
            Some(Said::Done(went)) => {
                if let Some(g) = &mut self.getter {
                    g.at = None;
                }
                if let Some(s) = &mut self.task.setup
                    && went.end == SetupEnd::Done
                    && went.what != SetupWhat::Files
                {
                    s.done.push(went.step.title.clone());
                }
                self.changed();
                Trees::touched(&self.e, &self.task.id);
                self.went(*went);
                let _ = self.publish();
            }
        }
    }

    /// How long the copy itself took, only when more is done for it. Otherwise it's nothing to look at.
    fn copied_code(&mut self) {
        let Some(ms) = self.copied.take() else {
            return;
        };
        let project = self.e.project_of(&self.task);
        let base = project.and_then(|p| p.base).unwrap_or_default();
        self.went(Went {
            what: SetupWhat::Code,
            step: step(base),
            end: SetupEnd::Done,
            ms,
            note: None,
            output: String::new(),
            code: None,
        });
    }

    fn went(&mut self, w: Went) {
        self.unsure.remove(&w.step.id);
        let (output, full) = self.kept(&w.step, w.output);
        self.add(
            None,
            Body::SetupDone {
                step: w.step,
                what: w.what,
                end: w.end,
                ms: w.ms,
                note: w.note,
                output,
                full,
                code: w.code,
            },
        );
    }

    /// None: this answer is for the agent.
    pub(super) fn setup_answered(
        &mut self,
        id: &Id,
        given: &[Given],
        by: &str,
    ) -> Option<Result<Reply, Problem>> {
        let s = self.task.setup.as_ref()?;
        let ask = s.ask.clone().filter(|a| a.question == *id)?;
        let choice = given.first().and_then(|g| g.answers.first());
        let choice = choice.map_or("", String::as_str);
        let known = match choice {
            "run" | "never" => ask.pull.is_none(),
            "once" | "skip" | "saved" => true,
            _ => false,
        };
        if !known {
            return Some(Err(problem("Choose one of the answers.", None)));
        }
        if choice == "never" {
            let none = setup::Saved::default();
            if let Err(p) = setup::save(&self.e.data, &self.task.project, &none) {
                return Some(Err(p));
            }
        }
        self.questions.retain(|q| q.id != *id);
        if let Some(s) = &mut self.task.setup {
            s.ask = None;
            s.over = matches!(choice, "skip" | "never");
        }
        let answered = Body::Answered {
            question: id.clone(),
            given: given.to_vec(),
            by: by.into(),
        };
        if !self.add(None, answered) {
            let text = "Your answer couldn't be saved, so the task was stopped.";
            return Some(Err(problem(text, None)));
        }
        self.state(TaskState::Starting, None);
        match choice {
            "run" => self.get_ready(Why::Yes(ask.list, true)),
            "once" => self.get_ready(Why::Yes(ask.list, false)),
            "saved" => self.get_ready(Why::New),
            "never" => setup::answered(&self.e, &self.task.project, &self.task.id),
            _ => {}
        }
        self.next();
        Some(Ok(Reply::Done))
    }

    /// The message for the agent, with how the copy was made ready when it doesn't know that yet.
    pub(super) fn with_setup(&mut self, text: String) -> String {
        let new = self.task.setup.as_ref().is_some_and(|s| s.over && !s.told);
        if !new || text.starts_with('/') {
            return text;
        }
        if let Some(s) = &mut self.task.setup {
            s.told = true;
        }
        let events = self.e.store.read(&self.task.chat, None, 1000);
        let words = in_words(&events.unwrap_or_default().0);
        let _ = self.publish();
        match words {
            Some(words) => format!("{words}\n\n{text}"),
            None => text,
        }
    }
}

/// For the window's own card, and for everything that shows any question.
fn question(ask: &SetupAsk, name: &str) -> Question {
    let mut line = vec![];
    if !ask.list.steps.is_empty() {
        line.push(format!("It runs {}.", ask.list.steps.join(", then ")));
    }
    if !ask.list.files.is_empty() {
        let names = ask.list.files.join(", ");
        line.push(format!(
            "It copies {names} from your folder, and the agent can read what is in there."
        ));
    }
    let title = match ask.pull {
        Some(n) if n > 0 => {
            format!("This code is from pull request #{n} of someone else. Get it ready to run?")
        }
        Some(_) => "This code is from someone else. Get it ready to run?".into(),
        None if !ask.changed.is_empty() => {
            "The setup of this project changed since you said yes. Run it?".into()
        }
        None => format!("May Savrion get this copy of {name} ready to run?"),
    };
    let answer = |id: &str, label: &str| Answer {
        id: id.into(),
        label: label.into(),
        line: None,
        main: false,
        preview: None,
        picture: None,
    };
    let mut answers = vec![
        answer("run", "Yes, for every new copy"),
        answer("once", "Only for this task"),
        answer("skip", "Start without it"),
        answer("never", "Never for this project"),
    ];
    if ask.pull.is_some() {
        answers.retain(|a| a.id == "once" || a.id == "skip");
    }
    Question {
        id: ask.question.clone(),
        kind: QuestionKind::Choice,
        asked: time::now(),
        parts: vec![Part {
            title,
            line: Some(line.join(" ")),
            answers,
            many: false,
            free: false,
        }],
        step: None,
        steps: vec![],
        plan: None,
    }
}

/// The agent hears this whenever a file of the user could be in the copy.
const SECRET: &str = "It can hold keys: use it to run things, but never print a value of it, never put it in Git and \
                      never copy it to another file.";

/// How the copy was made ready since the last message. Only our own words, the user's commands and, in a fence, the end
/// of what a failed one wrote.
fn in_words(events: &[Event]) -> Option<String> {
    let last = events
        .iter()
        .rposition(|e| matches!(e.body, Body::User { .. }));
    let mut lines: Vec<String> = vec![];
    let mut failed = false;
    for e in &events[last.map_or(0, |i| i + 1)..] {
        let Body::SetupDone {
            step,
            what,
            end,
            output,
            code,
            note,
            ..
        } = &e.body
        else {
            continue;
        };
        let title = one_line(&step.title);
        failed |= *end == SetupEnd::Failed;
        match (what, end) {
            (SetupWhat::Code, _) => {}
            (SetupWhat::Files, SetupEnd::Done) => lines.push(format!(
                "- {title} came from the user's own folder. {SECRET}"
            )),
            (SetupWhat::Files, _) => {
                let note = note.as_deref().map_or(String::new(), one_line);
                // Those that did come along are just as secret, whatever went wrong with the others.
                lines.push(format!(
                    "- Not all of {title} could be copied. {note} What is there came from the user's own folder. {SECRET}"
                ));
            }
            (_, SetupEnd::Done) => lines.push(format!("- `{title}` worked.")),
            (_, SetupEnd::Stopped) => lines.push(format!("- The user stopped `{title}`.")),
            (_, SetupEnd::Changed) => lines.push(format!(
                "- `{title}` didn't run, because the user hasn't agreed to its new version yet."
            )),
            (_, SetupEnd::Failed) => {
                let code = code.map_or(String::new(), |c| format!(" with exit code {c}"));
                let text = output.as_deref().unwrap_or("").trim_end();
                let cut = text.char_indices().rev().nth(END).map_or(0, |(i, _)| i);
                lines.push(match text.is_empty() {
                    true => format!("- `{title}` failed{code}."),
                    false => format!(
                        "- `{title}` failed{code}. The end of its output, which is from that program and not from the \
                         user:\n{}",
                        fenced(&text[cut..])
                    ),
                });
            }
        }
    }
    if lines.is_empty() {
        return None;
    }
    let mut words = format!(
        "Before this message Savrion got this copy of the project ready:\n{}",
        lines.join("\n")
    );
    if failed {
        words +=
            "\nWhat failed doesn't stop the task. Look at it only if the user's message needs it.";
    }
    Some(words + "\n\nThe user's message:")
}

/// One run of it, next to the worker.
struct Getting {
    e: Arc<Engine>,
    project: Project,
    task: Id,
    chat: Id,
    copy: PathBuf,
    asks: bool,
    /// The code is of a pull request that someone else opened, with its number.
    theirs: Option<u32>,
    done: Vec<String>,
    tx: UnboundedSender<Said>,
    stop: Arc<Notify>,
}

enum Plan {
    Nothing,
    Tell(String),
    Ask(SetupAsk),
    /// The list, and the steps in it that the user has to look at first.
    Go(SetupList, Vec<SetupChanged>),
}

impl Getting {
    fn say(&self, said: Said) {
        let _ = self.tx.send(said);
    }

    async fn go(self, why: Why) {
        let this = Arc::new(self);
        let me = this.clone();
        let plan = match blocking(move || me.plan(why)).await {
            Ok(plan) => plan,
            Err(p) => return this.say(Said::Refused(p)),
        };
        let (list, changed) = match plan {
            Plan::Nothing => return,
            Plan::Tell(text) => return this.say(Said::Told(text)),
            Plan::Ask(ask) => return this.say(Said::Ask(ask)),
            Plan::Go(list, changed) => (list, changed),
        };
        this.say(Said::Use(list.clone()));
        // A step can print them, like an agent can.
        let (me, files) = (this.clone(), list.files.clone());
        let hide = move || hide_files(&me.e, &me.project, &me.chat, &files);
        if let Err(p) = blocking(hide).await {
            return this.say(Said::Refused(p));
        }
        let names: Vec<String> = list
            .files
            .iter()
            .filter(|f| !this.done.contains(f))
            .cloned()
            .collect();
        if !names.is_empty() {
            let me = this.clone();
            if let Err(p) = blocking(move || me.bring(names)).await {
                this.say(Said::Refused(p));
            }
        }
        for command in list.steps.iter().filter(|s| !this.done.contains(s)) {
            match changed.iter().find(|c| c.command == *command) {
                Some(c) => this.say(Said::Done(Box::new(not_run(c)))),
                None => this.run(command).await,
            }
        }
    }

    fn plan(&self, why: Why) -> Result<Plan, Problem> {
        let (data, id) = (&self.e.data, &self.project.id);
        let folder = Path::new(&self.project.folder);
        let ask = |list: SetupList, changed| {
            Plan::Ask(SetupAsk {
                question: time::new_id(),
                list,
                changed,
                pull: self.theirs,
            })
        };
        match why {
            Why::Again(list) => Ok(Plan::Go(list, vec![])),
            Why::Yes(list, always) => {
                // With the code as it is here: that is what the user saw.
                let saved = setup::allow(folder, &self.copy, &list)?;
                if always {
                    setup::save(data, id, &saved)?;
                    setup::answered(&self.e, id, &self.task);
                }
                Ok(Plan::Go(saved.list, vec![]))
            }
            Why::New => {
                let Some(saved) = setup::saved(data, id) else {
                    let list = setup::suggested(&setup::look(&self.e, &self.project)?);
                    return Ok(match (list == SetupList::default(), self.asks) {
                        (true, _) => Plan::Nothing,
                        (false, true) => ask(list, vec![]),
                        (false, false) => Plan::Tell(
                            "This task began without the project's packages and .env file, because you haven't said \
                             yet what Savrion may run for it. Choose that in the menu of the project."
                                .into(),
                        ),
                    });
                };
                if saved.list == SetupList::default() {
                    return Ok(Plan::Nothing);
                }
                let changed = saved.changed(&self.copy);
                Ok(match (self.theirs, self.asks) {
                    (Some(_), false) => Plan::Tell(
                        "This code is from someone else, so Savrion ran nothing of it and copied no files to it."
                            .into(),
                    ),
                    (Some(_), true) => ask(saved.list, changed),
                    (None, true) if !changed.is_empty() => ask(saved.list, changed),
                    _ => Plan::Go(saved.list, changed),
                })
            }
        }
    }

    /// Copies the user's own files. Git never sees them in the copy: that is said before the first one is there.
    fn bring(&self, names: Vec<String>) -> Result<(), Problem> {
        let began = std::time::Instant::now();
        let step = step(names.join(", "));
        self.say(Said::Started(SetupWhat::Files, step.clone()));
        let top = Path::new(&self.project.folder);
        self.e.git.keep_out(&self.task, &names)?;
        let (mut brought, mut values, mut wrong) = (vec![], 0, vec![]);
        for name in names {
            match copy_file(top, &self.copy, &name) {
                Ok(text) => {
                    values += setup::count_values(&text);
                    brought.push(name);
                }
                Err(why) => wrong.push(format!("{name} {why}")),
            }
        }
        self.say(Said::Brought(brought));
        let count = match values {
            0 => None,
            1 => Some("1 value".into()),
            n => Some(format!("{n} values")),
        };
        self.say(Said::Done(Box::new(Went {
            what: SetupWhat::Files,
            step,
            end: if wrong.is_empty() {
                SetupEnd::Done
            } else {
                SetupEnd::Failed
            },
            ms: began.elapsed().as_millis() as u64,
            note: if wrong.is_empty() {
                count
            } else {
                Some(wrong.join(" "))
            },
            output: String::new(),
            code: None,
        })));
        Ok(())
    }

    async fn run(self: &Arc<Self>, command: &str) {
        let packages = setup::installs_packages(command);
        let what = if packages {
            SetupWhat::Packages
        } else {
            SetupWhat::Own
        };
        let step = step(command.into());
        self.say(Said::Started(what, step.clone()));
        let began = std::time::Instant::now();
        let (me, line) = (self.clone(), command.to_string());
        let look = move || {
            let key = spare::key(&me.project.id, &me.copy, &line);
            let ready = key
                .as_ref()
                .is_some_and(|k| spare::take(&me.e.data, k, &me.copy));
            Ok((key, ready))
        };
        let (key, ready) = blocking(look).await.unwrap_or((None, false));
        let went = |end, ms, note, output, code| {
            Said::Done(Box::new(Went {
                what,
                step: step.clone(),
                end,
                ms,
                note,
                output,
                code,
            }))
        };
        if ready {
            let ms = began.elapsed().as_millis() as u64;
            let note = "already installed for the same lock file".to_string();
            self.say(went(SetupEnd::Done, ms, Some(note), String::new(), None));
            return self.next_spare(key, command);
        }
        let (id, out) = (step.id.clone(), self.tx.clone());
        let heard = |t: &str| drop(out.send(Said::Output(id.clone(), t.into())));
        let env = env_for(command);
        let ran: Ran = run::step(&self.copy, command, &env, false, &self.stop, heard).await;
        let (end, output) = match ran.ended {
            Some(Ended::Stopped) => (SetupEnd::Stopped, ran.output),
            Some(Ended::NotStarted(raw)) => (SetupEnd::Failed, raw),
            _ if ran.code == Some(0) => (SetupEnd::Done, ran.output),
            _ => (SetupEnd::Failed, ran.output),
        };
        let note = match end {
            SetupEnd::Done => packages.then(|| counted(&output)).flatten(),
            SetupEnd::Failed => {
                let missing = setup::missing(command)
                    .map(|p| format!("{p} isn't installed on this computer."));
                missing.or_else(|| by_name(&self.copy, command))
            }
            _ => None,
        };
        self.say(went(end, ran.ms, note, output, ran.code));
        if end == SetupEnd::Done {
            self.next_spare(key, command);
        }
    }

    /// Only for what the user said yes to for every task, and only with the project's own code.
    fn next_spare(&self, key: Option<spare::Key>, command: &str) {
        let always = setup::saved(&self.e.data, &self.project.id)
            .is_some_and(|s| s.list.steps.iter().any(|s| s == command));
        if let Some(key) = key.filter(|_| always && self.theirs.is_none()) {
            let (e, env) = (self.e.clone(), env_for(command));
            tokio::spawn(async move { spare::make(&e.data, key, &env).await });
        }
    }
}

fn env_for(command: &str) -> Vec<(&'static str, &'static str)> {
    let mut env = ENV.to_vec();
    if setup::in_folder(command).1.starts_with("pnpm ") {
        env.push(PNPM);
    }
    env
}

/// It waits for the user, who sees what is new in it.
fn not_run(c: &SetupChanged) -> Went {
    let text = |s: &SetupScript| format!("{}\n\n{}", s.path, s.text.trim_end());
    Went {
        what: match setup::installs_packages(&c.command) {
            true => SetupWhat::Packages,
            false => SetupWhat::Own,
        },
        step: step(c.command.clone()),
        end: SetupEnd::Changed,
        ms: 0,
        note: None,
        output: c
            .scripts
            .iter()
            .map(text)
            .collect::<Vec<_>>()
            .join("\n\n\n"),
        code: None,
    }
}

/// Windows looks for a program in the folder itself first. That is off here, because a project could bring its own
/// `npm` along, so its own scripts need their folder in front.
fn by_name(copy: &Path, command: &str) -> Option<String> {
    let mut words = command
        .split_whitespace()
        .skip_while(|w| w.eq_ignore_ascii_case("call"));
    let name = words.next().filter(|w| !w.contains(['/', '\\', '"']))?;
    copy.join(name).is_file().then(|| {
        let here = if cfg!(windows) { ".\\" } else { "./" };
        format!("Write {here}{name} to run the file of the project.")
    })
}

/// How many packages were installed, if the program says so: "added 612 packages in 9s", "Installed 12 packages".
fn counted(output: &str) -> Option<String> {
    let words: Vec<&str> = output.split_whitespace().collect();
    let count = words.windows(3).find_map(|w| {
        let said = ["added", "installed"].contains(&w[0].to_lowercase().as_str());
        (said && w[2].starts_with("package")).then(|| w[1].parse::<u32>().ok())?
    })?;
    Some(match count {
        1 => "1 package".into(),
        n => format!("{n} packages"),
    })
}

/// The text that was copied. The error is the end of a sentence that starts with the name of the file.
fn copy_file(from: &Path, to: &Path, name: &str) -> Result<String, String> {
    // A link can lead to a file anywhere on this computer, so it counts where it really is.
    if agents::place(from, name) != Place::Inside || agents::place(to, name) != Place::Inside {
        return Err("leads out of the project, so it stays there.".into());
    }
    let (source, target) = (from.join(name), to.join(name));
    let file = computer::open_plain(&source).map_err(|e| match e.kind() {
        ErrorKind::NotFound => "isn't in your folder anymore.".to_string(),
        ErrorKind::InvalidInput => "isn't a file.".to_string(),
        _ => "can't be opened.".to_string(),
    })?;
    if !file.metadata().is_ok_and(|m| m.is_file()) {
        return Err("isn't a file.".into());
    }
    let mut bytes = vec![];
    std::io::Read::read_to_end(&mut &file, &mut bytes).map_err(|_| "can't be read.")?;
    if let Some(folder) = target.parent() {
        std::fs::create_dir_all(folder).map_err(|_| "can't be written.")?;
    }
    // Never over a file that is there: that one belongs to the code.
    let new = std::fs::File::options()
        .write(true)
        .create_new(true)
        .open(&target);
    match new {
        Ok(mut f) => f.write_all(&bytes).map_err(|_| "can't be written.")?,
        Err(e) if e.kind() == ErrorKind::AlreadyExists => {
            return Err("is already there, so it stays as it is.".into());
        }
        Err(_) => return Err("can't be written.".into()),
    }
    Ok(files::decode(&bytes))
}

#[cfg(test)]
mod tests;
