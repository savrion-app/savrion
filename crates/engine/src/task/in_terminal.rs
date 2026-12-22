//! The chat in the agent's own terminal, instead of here. The user asks for it with one choice and comes back with one.
//!
//! Only one program may write in a chat of an agent: with two, messages get lost. So our agent is gone before the terminal
//! opens, messages wait here while it's open, and the next message starts our agent again in the same chat. What was said over
//! there is read from the agent's own file, each turn when it's over and the rest at the end. The engine saves nothing about
//! the terminal itself: after a crash the terminal is gone, and the chat has what was over by then.

use super::*;
use crate::terms::{self, Terms};
use tokio::sync::mpsc::unbounded_channel;

#[derive(Default)]
pub(super) struct Terminal {
    open: Option<Opened>,
    /// It's time to look what was said.
    look: bool,
    /// The program is gone. With its exit code.
    over: Option<Option<i32>>,
    /// Something of it is in the chat.
    said: bool,
    /// The user went back in it to before the terminal opened.
    back: bool,
    /// A part can't be shown.
    misses: bool,
    /// When the user last said something in this chat over there.
    talked: u64,
}

pub(super) struct Opened {
    term: TermInfo,
    ears: UnboundedReceiver<terms::Heard>,
    place: Place,
    /// The files just before, so that the user can go back to that moment. Until it's in the chat.
    files: Option<String>,
}

/// Where the agent keeps this chat, and up to where the chat here has it.
#[derive(Clone)]
struct Place {
    agent: AgentKind,
    home: PathBuf,
    session: String,
    folder: String,
    file: PathBuf,
    upto: u64,
    /// Where the agent tells which chat is open.
    told: PathBuf,
    /// In milliseconds.
    began: u64,
}

/// What was read in one look.
#[derive(Default)]
pub(super) struct Heard {
    said: old::Later,
    told: Vec<agents::Told>,
    /// Only at the end: another chat was used over there. Some: the agent said so itself.
    other: Option<Other>,
}

enum Other {
    Sure,
    /// One in the same folder changed. Somebody can have done that in another window.
    Maybe,
}

fn is_folder(a: &str, b: &str) -> bool {
    let plain = |p: &str| match cfg!(windows) {
        true => PathBuf::from(p.to_lowercase()),
        false => p.into(),
    };
    plain(a) == plain(b)
}

/// If this chat is the one that is open there. It says so at its start too, so without a word of it nobody knows.
/// `talked`: the user said something here at that moment, and that is newer than what the agent told.
fn still_this(told: &[agents::Told], session: &str, talked: u64) -> Option<bool> {
    let last = told.last()?;
    Some(last.session == session || talked > last.at)
}

pub(super) async fn hear(terminal: &mut Option<Terminal>) -> terms::Heard {
    match terminal {
        Some(Terminal {
            open: Some(o),
            over: None,
            ..
        }) => o.ears.recv().await.unwrap_or(terms::Heard::Over(None)),
        _ => std::future::pending().await,
    }
}

/// The pretend agent plays Claude Code and Codex in a terminal when a test brings a program for it.
fn pretend(e: &Engine) -> Option<(PathBuf, PathBuf)> {
    let program = std::env::var_os("SAVRION_FAKE_TERMINAL").filter(|_| e.fake)?;
    Some((program.into(), e.data.join("pretend")))
}

impl Place {
    fn look(&mut self, e: &Engine, task: &Id, last: bool) -> Result<Heard, Problem> {
        // First what it told: what was said after that is newer.
        let told = agents::told_there(&self.told);
        let said = self.read(e, task, last)?;
        let other = last.then(|| self.other(e, &told)).flatten();
        Ok(Heard { said, told, other })
    }

    /// Whether something was said in another chat over there.
    fn other(&self, e: &Engine, told: &[agents::Told]) -> Option<Other> {
        if told.is_empty() {
            // Our own chats aren't a surprise: they have their place here.
            let ours: HashSet<String> = lock(&e.extras)
                .values()
                .filter_map(|x| x.session.clone())
                .collect();
            let new = old::since(self.agent, &self.home, self.began);
            let other =
                |c: &old::Found| is_folder(&c.cwd, &self.folder) && !ours.contains(&c.session);
            return new.iter().any(other).then_some(Other::Maybe);
        }
        let used = |t: &&agents::Told| {
            // A new chat has no file before its first message.
            let Some(file) = old::file_of(self.agent, &self.home, &t.session) else {
                return false;
            };
            let chat = old::read(self.agent, &file, &self.folder, &mut |_, _| None);
            let new = |l: &old::Line| l.at >= t.at && matches!(l.body, Body::User { .. });
            chat.map_or(true, |c| c.lines.iter().any(new))
        };
        let mut others = told.iter().filter(|t| t.session != self.session);
        others.any(|t| used(&t)).then_some(Other::Sure)
    }

    fn read(&mut self, e: &Engine, task: &Id, last: bool) -> Result<old::Later, Problem> {
        let cant = |detail: String| problem("The file of this chat can't be read.", Some(detail));
        // The program can put it somewhere else, when the user goes to another folder in it.
        if let Some(file) = old::file_of(self.agent, &self.home, &self.session) {
            self.file = file;
        }
        let (size, _) = old::stamp(&self.file).ok_or_else(|| cant("it's gone".into()))?;
        if size < self.upto {
            return Err(cant("it was made again".into()));
        }
        if size == self.upto {
            return Ok(old::Later {
                upto: size,
                ..Default::default()
            });
        }
        let mut pictures = vec![];
        let mut keep = |name: &str, base64: &str| {
            let file = files::keep(&e.data, name, base64).ok()?;
            let file = file.to_string_lossy().into_owned();
            pictures.push(file.clone());
            Some(file)
        };
        // Its own numbers count from 1, and those are in the chat already.
        let name = format!("{}-", time::new_id());
        let from = (self.upto, last);
        let said = old::later(self.agent, &self.file, &self.folder, from, &name, &mut keep);
        files::belongs(&e.data, task, &pictures);
        said.map_err(|e| cant(e.to_string()))
    }
}

impl Worker {
    fn its_name(&self) -> String {
        match self.task.agent {
            AgentKind::Fake => "The agent".into(),
            agent => agents::name(agent),
        }
    }

    /// Why this can't be done while the chat is open over there. A message that comes while it closes just waits.
    pub(super) fn refuses_in_terminal(&self, call: &Call) -> Option<Problem> {
        use Call::*;
        let t = self.terminal.as_ref()?;
        let closed = t
            .open
            .as_ref()
            .is_some_and(|o| !self.e.terms.has(&o.term.id));
        let talks = match call {
            TaskSend { .. } => !closed,
            TaskSet {
                setting,
                model,
                effort,
                ..
            } => !closed && (setting.is_some() || model.is_some() || effort.is_some()),
            TaskUndo { look, .. } => !look,
            TaskTerminal { .. }
            | TaskAnswer { .. }
            | TaskAnswerUndo { .. }
            | TaskContinue { .. }
            | TaskGoesAgain { .. }
            | TaskGoesOn { .. }
            | TaskRestore { .. }
            | TaskBack { .. }
            | TaskBackUndo { .. }
            | TaskHandover { .. }
            | TaskMove { .. }
            | TaskPlace { .. }
            | TaskCommit { .. }
            | TaskMerge { .. }
            | TaskMergeNow { .. }
            | TaskMergeUndo { .. }
            | TaskPull { .. }
            | TaskPush { .. }
            | TaskSolve { .. }
            | TaskSolveBack { .. }
            | TaskChecksRun { .. }
            | TaskSetupRun { .. }
            | QueuePromote { .. }
            | QueueApprove { .. } => true,
            _ => false,
        };
        let name = self.its_name();
        let text = match closed {
            true => format!("{name} is still closing. Try again in a moment."),
            false => format!(
                "This chat is open in {name}'s own terminal. Go back to the chat there first."
            ),
        };
        talks.then(|| problem(&text, None))
    }

    /// Why this chat can't go to the terminal now.
    fn stays_here(&self) -> Option<&'static str> {
        let model = self.task.model.as_deref();
        let has = agents::has_terminal(self.task.agent) && !self.e.fake;
        if !has && pretend(&self.e).is_none() {
            return Some("This agent can't open a chat in its own terminal from here.");
        }
        if self.at_work_now() {
            return Some("The agent is still working. Wait until it's done, or stop it first.");
        }
        if self.own_runs() || self.checking || self.undoing.is_some() || self.backing.is_some() {
            return Some("This task is busy with something else. Try again in a moment.");
        }
        if self.merge.is_some() || self.task.state == TaskState::Merging {
            return Some("This task is being merged. Press Undo first, or wait until it's done.");
        }
        if self.moving.is_some() || self.task.moving.is_some() {
            return Some("This task moves to another agent. Cancel that first.");
        }
        if model.is_some_and(crate::connect::through) {
            return Some(
                "The model of this chat comes through your connection in Savrion, and that doesn't work in the terminal.",
            );
        }
        // The agent doesn't have this chat as it is here: it comes from elsewhere, went back, moved or was merged.
        let differs = self.extra.session.is_none()
            || self.extra.is_old()
            || self.extra.cut.is_some()
            || self.extra.handover.is_some()
            || self.extra.pending_handoff.is_some()
            || self.extra.merged
            || self.task.state == TaskState::Merged;
        differs
            .then_some("Send a message here first. After that this chat can open in the terminal.")
    }

    /// An agent that only waits for the next message isn't at work.
    fn at_work_now(&self) -> bool {
        self.turn
            || !self.sent.is_empty()
            || !self.questions.is_empty()
            || self.subagents_work()
            || self.task.queue.iter().any(|q| self.can_go(q))
    }

    pub(super) fn open_in_terminal(&mut self, size: (u16, u16), to: Asker) {
        if let Some(text) = self.stays_here() {
            return to.reply(Err(problem(text, None)));
        }
        let account = match self.e.accounts.find(self.task.agent, &self.task.account) {
            Ok(account) => account,
            Err(p) => return to.reply(Err(p)),
        };
        let folder = match crate::tree::copy_of(&self.e, &self.task.id) {
            Ok(folder) => folder,
            Err(p) => return to.reply(Err(p)),
        };
        self.close();
        self.terminal = Some(Terminal::default());
        // What waited for a limit to start again: the user goes on by hand now.
        if self.task.goes_on.take().is_some() {
            let _ = self.publish();
        }
        let mut how = start_of(&self.e, &self.task, &self.extra);
        how.resume = self.extra.session.clone();
        if let Some(one) = &account {
            how.env.extend(agents::account_env(one.agent, &one.folder));
        }
        let (e, task, project) = (self.e.clone(), self.task.clone(), self.project());
        let (left, ground) = (left(&self.leaving), self.ground());
        self.job = Some(tokio::spawn(async move {
            let opened = async {
                left.await?;
                e.updates.over(task.agent).await;
                let (engine, chat) = (e.clone(), task.chat.clone());
                let how = blocking(move || {
                    how.real = how.real && engine.git.programs_allowed(&how.cwd);
                    // Its terminal can show these values, as the chat could.
                    if let Some(project) = project? {
                        hide_env(&engine, &project, &chat)?;
                    }
                    Ok(how)
                })
                .await?;
                let version = e
                    .hub
                    .agents()
                    .into_iter()
                    .find(|a| a.kind == task.agent)
                    .and_then(|a| a.version);
                let ours = agents::Ours {
                    engine: std::env::current_exe().map_err(disk)?,
                    told: e.data.join("in-terminal").join(&task.id),
                    data: e.data.clone(),
                    pretend: pretend(&e),
                };
                let what = agents::in_terminal(task.agent, &how, version.as_deref(), &ours).await?;
                let agent = match task.agent {
                    AgentKind::Fake => AgentKind::Claude,
                    agent => agent,
                };
                let session = how.resume.unwrap_or_default();
                let (home, shown) = (what.home.clone(), folder.to_string_lossy().into_owned());
                let place = blocking(move || find(agent, home, session, shown, ours.told)).await?;
                let (engine, id) = (e.clone(), task.id.clone());
                let files = blocking(move || Ok(ground.snapshot(&engine, &id).ok())).await?;
                let (tells, ears) = unbounded_channel();
                let term = Terms::open_agent(&e, &task, folder, what, size, tells).await?;
                Ok(Box::new(Opened {
                    term,
                    ears,
                    place,
                    files,
                }))
            };
            Done::InTerminal(to, opened.await)
        }));
    }

    pub(super) fn in_terminal(&mut self, to: Asker, opened: Result<Box<Opened>, Problem>) {
        match (opened, &mut self.terminal) {
            (Ok(opened), Some(t)) => {
                let term = opened.term.clone();
                t.open = Some(*opened);
                to.reply(Ok(Reply::Term { term }));
                // It was deleted or put away in the meantime.
                if self.task.deleted.is_some() || self.task.put.archived.is_some() {
                    self.e.terms.close_task(&self.e, &self.task.id);
                }
            }
            (opened, _) => {
                self.terminal = None;
                to.reply(Err(opened.err().unwrap_or_else(gone)));
            }
        }
    }

    pub(super) fn terminal_heard(&mut self, heard: terms::Heard) {
        if let Some(t) = &mut self.terminal {
            match heard {
                terms::Heard::Still => t.look = true,
                terms::Heard::Over(code) => t.over = Some(code),
            }
        }
    }

    /// Reads what was said when it's time for that.
    pub(super) fn follow_terminal(&mut self) {
        let Some(t) = &mut self.terminal else { return };
        let (Some(open), last) = (&t.open, t.over.is_some()) else {
            return;
        };
        if !std::mem::take(&mut t.look) && !last {
            return;
        }
        let (mut place, e, task) = (open.place.clone(), self.e.clone(), self.task.id.clone());
        self.work(
            move || place.look(&e, &task, last),
            move |said| Done::SaidThere(last, said),
        );
    }

    pub(super) fn said_there(&mut self, last: bool, heard: Result<Heard, Problem>) {
        let Some(mut t) = self.terminal.take() else {
            return;
        };
        let name = self.its_name();
        let failed = heard.is_err();
        let mut other = None;
        if let (Ok(heard), Some(open)) = (heard, &mut t.open) {
            let said = heard.said;
            other = heard.other;
            let lines = said.chat.lines.iter();
            let user = |l: &&old::Line| matches!(l.body, Body::User { .. });
            t.talked = lines.filter(user).map(|l| l.at).fold(t.talked, u64::max);
            let same = still_this(&heard.told, &open.place.session, t.talked);
            self.e.terms.same(&self.e, &open.term.id, same);
            open.place.upto = said.upto;
            t.back |= said.back;
            t.misses |= said.chat.broken + said.chat.pictures > 0;
            if !said.chat.lines.is_empty() && !std::mem::replace(&mut t.said, true) {
                let text = format!("From here this chat went on in {name}'s own terminal.");
                self.add(None, Body::Note { text });
                if let Some(commit) = open.files.take() {
                    self.add(None, Body::Snapshot { commit });
                }
            }
            let mut turn = None;
            for l in said.chat.lines {
                if turn.replace(l.turn) != Some(l.turn) {
                    self.extra.turn += 1;
                }
                if !self.brought(l) {
                    break;
                }
            }
        }
        if !last {
            self.terminal = Some(t);
            let _ = self.publish();
            return;
        }
        let mut notes = vec![];
        if failed {
            notes.push(format!(
                "Savrion couldn't read what you said in {name}'s own terminal, so it isn't shown here. {name} still knows it."
            ));
        }
        if t.back {
            notes.push(format!(
                "You went back to an earlier message in {name}'s own terminal. {name} forgot what came after it, and this chat still shows it."
            ));
        }
        match other {
            Some(Other::Sure) => notes.push(format!(
                "You also used another chat in {name}'s own terminal. What you said in that one stayed there."
            )),
            Some(Other::Maybe) => notes.push(format!(
                "{name} was used in another chat in this folder while its own terminal was open. That chat isn't shown here."
            )),
            None => {}
        }
        if t.misses {
            notes.push(format!(
                "Not everything came along from {name}'s own terminal."
            ));
        }
        for text in notes {
            self.add(None, Body::Note { text });
        }
        if let Some(open) = &t.open {
            let _ = std::fs::remove_file(&open.place.told);
        }
        // It left by itself. With an error its words stay on the screen until the user has read them.
        if let (Some(open), Some(Some(0))) = (&t.open, t.over) {
            let _ = self.e.terms.close(&self.e, &open.term.id);
        }
        // Where the agent is in its own chat now isn't known here before it starts again.
        self.extra.at = None;
        if t.said {
            self.read_back = true;
            self.cut_off = false;
            self.task.context = None;
            self.task.since = time::now();
            if matches!(self.task.state, TaskState::Stopped | TaskState::Failed) {
                self.state(self.ended(self.task.lines), None);
            }
        }
        self.checks_old();
        let _ = self.publish();
        self.count_if_copied();
    }

    /// One line from the agent's own file. False: it can't be saved.
    fn brought(&mut self, line: old::Line) -> bool {
        let mut body = line.body;
        if let Body::StepDone {
            step,
            output: Some(text),
            full,
            ..
        } = &mut body
            && text.chars().count() > OUTPUT
        {
            let (store, chat) = (&self.e.store, &self.task.chat);
            // Shortened only after the values of `.env` files are out.
            let saved = store
                .put_output(chat, text)
                .and_then(|name| Ok((worth_showing(step.kind, &store.output(chat, &name)?), name)));
            (*text, *full) = match saved {
                Ok((part, name)) => (part, Some(name)),
                Err(_) => ("Savrion couldn't save this output.".into(), None),
            };
        }
        if body == (Body::Compacted {}) {
            self.e.house.forgot(&self.task);
        }
        self.add_at(None, body, time::text(line.at))
    }
}

/// The agent's own file of this chat. Without one that can be read the terminal doesn't open: what was said in it would
/// never come here.
fn find(
    agent: AgentKind,
    home: PathBuf,
    session: String,
    folder: String,
    told: PathBuf,
) -> Result<Place, Problem> {
    let name = agents::name(agent);
    let cant = || {
        let text = format!(
            "Savrion can't read {name}'s own copy of this chat, so what you say in the terminal couldn't come back here. Go on here."
        );
        problem(&text, None)
    };
    let file = old::file_of(agent, &home, &session).ok_or_else(cant)?;
    let (upto, _) = old::stamp(&file).ok_or_else(cant)?;
    let chat = old::read(agent, &file, &folder, &mut |_, _| None).map_err(|_| cant())?;
    let user = |l: &old::Line| matches!(l.body, Body::User { .. });
    if !chat.lines.iter().any(user) {
        return Err(cant());
    }
    let new = told.parent().map_or(Ok(()), std::fs::create_dir_all);
    new.and_then(|()| std::fs::write(&told, "")).map_err(disk)?;
    Ok(Place {
        agent,
        home,
        session,
        folder,
        file,
        upto,
        told,
        began: time::millis_now(),
    })
}
