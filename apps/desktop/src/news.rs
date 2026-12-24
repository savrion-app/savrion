//! What the user hears about outside the window: notifications, the number on the taskbar and the tray menu. Everything
//! here only reads what the engine sends to the page. What is shown happens through [`Outside`], so tests see it all and
//! nothing appears on the screen.

use protocol::{
    AgentInfo, AgentKind, AutoState, Automation, Change, Id, Lines, Push, Question, QuestionKind,
    Queued, StepKind, Task, TaskState,
};
use std::collections::HashMap;
mod history;
use history::{History, Occurrence};

/// One thing to tell the user.
#[derive(Debug, Clone, PartialEq)]
pub enum Notice {
    /// `answers` is false when the question can't be answered in a notification.
    Asked {
        task: Id,
        title: String,
        question: Box<Question>,
        answers: bool,
    },
    Done {
        task: Id,
        title: String,
        lines: Lines,
        /// The agent that did it, by the name the user knows.
        by: String,
        /// Its changes wait in a copy. False: they are in the user's folder already, and nothing is asked.
        merges: bool,
    },
    Failed {
        task: Id,
        title: String,
        text: String,
    },
    /// What was said about this task is out of date.
    Over { task: Id },
}

/// What can be shown outside the window. The real one is in toast.rs and main.rs, tests use their own.
pub trait Outside: Send + Sync {
    /// Only while the window isn't in front.
    fn tell(&self, notice: &Notice, first: bool);
    fn take_back(&self, task: &Id);
    /// The tasks that wait for the user, newest first: the number on the taskbar and the tray.
    fn waiting(&self, tasks: &[(Id, String)]);
    /// The first time the window closes.
    fn still_here(&self);
    /// A chat got a window of its own, or lost it.
    fn windows(&self) {}
}

#[derive(Default)]
pub struct News {
    tasks: HashMap<Id, Task>,
    /// Every automation, with its last run and whether Savrion switched it off.
    autos: HashMap<Id, LastAuto>,
    history: History,
    // At most one pending main-turn receipt per known task, across pipe writes.
    finished: HashMap<Id, u64>,
    names: Names,
}

/// What the agents are called that the user added. The others have one name.
type Names = HashMap<AgentKind, String>;

fn names(agents: &[AgentInfo]) -> Names {
    let own = |a: &AgentInfo| Some((a.kind, a.acp.as_ref()?.name.clone()));
    agents
        .iter()
        .filter(|a| matches!(a.kind, AgentKind::Acp(_)))
        .filter_map(own)
        .collect()
}

/// As the page calls them (`agentName` in store.ts). One that was taken out only has its id left: `my-agent`.
fn agent_name(kind: AgentKind) -> String {
    match kind {
        AgentKind::Claude => "Claude".into(),
        AgentKind::Codex => "Codex".into(),
        AgentKind::OpenCode => "OpenCode".into(),
        AgentKind::Fake => "The test agent".into(),
        AgentKind::Acp(id) => {
            let mut name = id.text().replace('-', " ");
            if let Some(first) = name.get_mut(..1) {
                first.make_ascii_uppercase();
            }
            name
        }
    }
}

fn named(names: &Names, t: &Task, mut n: Notice) -> Notice {
    if let (Notice::Done { by, .. }, Some(name)) = (&mut n, names.get(&t.agent)) {
        by.clone_from(name);
    }
    n
}

impl News {
    #[cfg(test)]
    fn hear(&mut self, push: &Push) -> Vec<Notice> {
        self.announcements(push)
            .into_iter()
            .map(|(n, _)| n)
            .collect()
    }

    /// What there is to tell after this message of the engine. Nothing for what was already so before.
    /// Record the identity before focus and mute checks, while the task still describes this event.
    pub fn announcements(&mut self, push: &Push) -> Vec<(Notice, bool)> {
        let mut said = vec![];
        match push {
            Push::Snapshot { snapshot } => {
                // After a new engine, only what changed in the meantime is news.
                self.finished.clear();
                self.names = names(&snapshot.agents);
                let old = std::mem::take(&mut self.tasks);
                for task in &snapshot.tasks {
                    if let Some(before) = old.get(&task.id) {
                        said.extend(
                            news(Some(before), task)
                                .into_iter()
                                .map(|n| self.history.task(task, named(&self.names, task, n))),
                        );
                    }
                    self.tasks.insert(task.id.clone(), task.clone());
                }
                let old_autos = std::mem::take(&mut self.autos);
                for a in &snapshot.autos {
                    if let Some(before) = old_autos.get(&a.id) {
                        said.extend(
                            auto_news(Some(before), a)
                                .map(|n| self.history.automation(Some(before), a, n)),
                        );
                    }
                    self.autos.insert(a.id.clone(), last(a));
                }
                said.extend(
                    old.keys()
                        .filter(|id| !self.tasks.contains_key(*id))
                        .map(|id| (over(id), false)),
                );
            }
            Push::Changes { changes } => {
                // The hub keeps only the last task state in a batch. A quick
                // answer can skip Working, but its main turn receipt survives.
                for change in changes {
                    match change {
                        Change::Event { event }
                            if event.helper.is_none()
                                && matches!(event.body, protocol::Body::TurnDone { .. }) =>
                        {
                            if self.tasks.get(&event.task).is_some_and(|t| {
                                t.deleted.is_none() && t.chat == event.chat && t.seq < event.seq
                            }) {
                                self.finished.insert(event.task.clone(), event.seq);
                            }
                        }
                        Change::Task { task } => {
                            let end = self.finished.remove(&task.id);
                            said.extend(
                                after_turn(self.tasks.get(&task.id), task, end)
                                    .into_iter()
                                    .map(|n| self.history.task(task, named(&self.names, task, n))),
                            );
                            self.tasks.insert(task.id.clone(), task.clone());
                        }
                        Change::Agents { agents } => self.names = names(agents),
                        Change::Auto { auto } => {
                            let before = self.autos.get(&auto.id);
                            said.extend(
                                auto_news(before, auto)
                                    .map(|n| self.history.automation(before, auto, n)),
                            );
                            self.autos.insert(auto.id.clone(), last(auto));
                        }
                        Change::AutoGone { id } => {
                            self.autos.remove(id);
                            self.history.forget(&format!("auto:{id}"));
                        }
                        Change::TaskGone { id } => {
                            self.finished.remove(id);
                            self.tasks.remove(id);
                            self.history.forget(id);
                            said.push((over(id), false));
                        }
                        _ => {}
                    }
                }
            }
            Push::Reply { .. } | Push::Page { .. } => {}
        }
        said
    }

    pub fn waiting(&self) -> Vec<(Id, String)> {
        let mut all: Vec<&Task> = self.tasks.values().filter(|t| waits(t)).collect();
        all.sort_by(|a, b| b.since.cmp(&a.since));
        all.into_iter()
            .map(|t| (t.id.clone(), t.title.clone()))
            .collect()
    }
}

impl History {
    fn task(&mut self, t: &Task, n: Notice) -> (Notice, bool) {
        let event = match &n {
            Notice::Asked { question, .. } => Occurrence::Question {
                chat: t.chat.clone(),
                id: question.id.clone(),
            },
            Notice::Done { .. } | Notice::Failed { .. } => Occurrence::Result {
                chat: t.chat.clone(),
                since: t.since.clone(),
                seq: t.seq,
                state: t.state as u8,
            },
            Notice::Over { .. } => return (n, false),
        };
        (n, self.first(&t.id, event))
    }

    fn automation(
        &mut self,
        before: Option<&LastAuto>,
        a: &Automation,
        n: Notice,
    ) -> (Notice, bool) {
        // A pause without a new run has no event ID. A run that triggers a
        // pause does, so a replay of that run should stay quiet.
        let first = a.runs.last().is_none_or(|r| {
            if before.and_then(|b| b.run.as_ref()) == Some(&r.id) {
                return true;
            }
            self.first(&format!("auto:{}", a.id), Occurrence::Run(r.id.clone()))
        });
        (n, first)
    }
}

/// Without a look at it nothing goes on. "Answered" is left out: the page knows if it was read, we don't.
fn waits(t: &Task) -> bool {
    t.deleted.is_none()
        && matches!(
            t.state,
            TaskState::Question | TaskState::Failed | TaskState::Ready
        )
}

struct LastAuto {
    run: Option<Id>,
    paused: bool,
    idle: bool,
}

fn last(a: &Automation) -> LastAuto {
    LastAuto {
        run: a.runs.last().map(|r| r.id.clone()),
        paused: a.paused.is_some(),
        idle: !a.on && a.running.is_none(),
    }
}

/// What no task tells: an automation that failed before it had one, that reached the user's limit, or that was switched off.
/// Its place in a notice is `auto:` and its id.
fn auto_news(before: Option<&LastAuto>, a: &Automation) -> Option<Notice> {
    let before = before?;
    let run = a.runs.last().filter(|r| before.run.as_ref() != Some(&r.id));
    // A scheduled run can only start while enabled. If we last saw the
    // automation paused and idle, a later automatic run proves a missed
    // resume. Run now can start while paused, so its ID alone is insufficient.
    let resumed = |r: &protocol::AutoRun| {
        before.idle
            && !a.on
            && matches!(
                &r.why,
                protocol::AutoWhy::Time {}
                    | protocol::AutoWhy::Task { .. }
                    | protocol::AutoWhy::Files { .. }
            )
            && before
                .run
                .as_ref()
                .is_some_and(|id| a.runs.iter().any(|old| &old.id == id))
    };
    let told = |state, text: &str| match state {
        AutoState::Failed => run.is_some_and(|r| r.task.is_none()),
        AutoState::Stopped => text.starts_with("Stopped at your limit"),
        _ => false,
    };
    let text = match (&a.paused, run) {
        (Some(why), _) if !before.paused || run.is_some_and(resumed) => why.clone(),
        (_, Some(r)) if told(r.state, &r.text) => r.text.clone(),
        _ => return None,
    };
    let (task, title) = (format!("auto:{}", a.id), a.plan.name.clone());
    Some(Notice::Failed { task, title, text })
}

fn over(id: &Id) -> Notice {
    Notice::Over { task: id.clone() }
}

fn news(before: Option<&Task>, t: &Task) -> Vec<Notice> {
    after_turn(before, t, None)
}

fn after_turn(before: Option<&Task>, t: &Task, end: Option<u64>) -> Vec<Notice> {
    let answered_again = before.is_some_and(|b| {
        b.deleted.is_none()
            && b.chat == t.chat
            && end.is_some_and(|seq| b.seq < seq && seq <= t.seq)
    });
    let was = |state| before.is_some_and(|b| b.state == state);
    // Reconnect may skip Working. A cancelled schedule or a settings edit can
    // change the queue or sequence, but neither starts a new state interval.
    // One that waits for the internet is the same.
    let scheduled = |task: &Task| {
        let waits = |q: &Queued| q.offline == Some(true) && task.since == task.created;
        task.queue
            .first()
            .is_some_and(|q| q.schedule.is_some() || waits(q))
    };
    let first_answer = t.state == TaskState::Answered
        && before.is_some_and(|b| {
            b.state == TaskState::Answered
                && b.chat == t.chat
                && scheduled(b)
                && t.since != b.since
                && t.seq > b.seq
        });
    let question = |t: &Task| t.question.as_ref().map(|q| q.id.clone());
    let mut said = vec![];
    if before.is_some_and(|b| waits(b) && (b.state != t.state || question(b) != question(t)))
        || t.deleted.is_some()
    {
        said.push(over(&t.id));
    }
    if t.deleted.is_some() {
        return said;
    }
    let (task, title) = (t.id.clone(), t.title.clone());
    match t.state {
        TaskState::Question if before.and_then(question) != question(t) => {
            if let Some(q) = &t.question {
                let answers = fits(q);
                said.push(Notice::Asked {
                    task,
                    title,
                    question: Box::new(q.clone()),
                    answers,
                });
            }
        }
        // Imported history arrives as Answered before anyone continues it here.
        TaskState::Answered if t.put.from.as_ref().is_some_and(|from| !from.on) => {}
        // A scheduled first message waits in Answered. It has no answer yet.
        TaskState::Answered if scheduled(t) => {}
        TaskState::Ready | TaskState::Answered | TaskState::Done
            if !was(t.state) || first_answer || answered_again =>
        {
            said.push(Notice::Done {
                task,
                title,
                lines: t.lines,
                by: agent_name(t.agent),
                merges: t.state == TaskState::Ready,
            });
        }
        // A scheduled retry can miss Starting on reconnect and fail before
        // writing a chat event. Require a later state interval in the same chat.
        TaskState::Failed
            if !was(TaskState::Failed)
                || before.is_some_and(|b| {
                    b.deleted.is_none()
                        && b.chat == t.chat
                        && scheduled(b)
                        && t.since > b.since
                        && (t.seq > b.seq || (t.seq == b.seq && scheduled(t)))
                }) =>
        {
            let text = t
                .problem
                .as_ref()
                .map_or_else(String::new, |p| p.text.clone());
            said.push(Notice::Failed { task, title, text });
        }
        _ => {}
    }
    said
}

/// Allow is only offered when the whole step can be read in the notification, so a yes never covers a part that was cut
/// off or looks different from what runs. Only for a command in the copy, in plain printable ASCII with single spaces
/// (no look-alike, invisible or right-to-left letters, no line breaks), short enough that even its widest letters fit
/// on one line, so it surely shows whole in two. Edits and everything else only get Open.
pub fn fits(q: &Question) -> bool {
    let (Some(step), [part]) = (&q.step, q.parts.as_slice()) else {
        return false;
    };
    let line = step.title.as_str();
    q.kind == QuestionKind::Permission
        && step.kind == StepKind::Command
        && part.title == "Run this command?"
        && step.more.is_empty()
        && q.steps.is_empty()
        && line.bytes().all(|b| (b' '..=b'~').contains(&b))
        && line.trim() == line
        && !line.contains("  ")
        && width(line) <= ONE_LINE
        && part
            .answers
            .iter()
            .map(|a| a.id.as_str())
            // Allowing it from now on is only offered in the window. The button here allows it once.
            .filter(|id| !["allow_task", "allow_project"].contains(id))
            .eq(["allow", "deny"])
}

/// A notification line holds about 70 of the units below, so this always fits on one line, and surely in two when
/// Windows draws it a little wider than we think.
const ONE_LINE: u32 = 60;

/// The width of plain ASCII in thirds of the widest letter (W): on the safe side, so wide letters count as wide.
fn width(line: &str) -> u32 {
    line.chars()
        .map(|c| match c {
            ' ' | 'i' | 'l' | 'j' | '.' | ',' | ':' | ';' | '\'' | '|' | '!' | '`' => 1,
            'A'..='Z' | 'm' | 'w' | '@' | '%' | '&' | '#' => 3,
            _ => 2,
        })
        .sum()
}

/// What a notification says: its task, its title, its lines and its buttons, each with what the click gives back.
type Words<'a> = (&'a Id, &'a String, Vec<String>, Vec<(String, String)>);

fn words(notice: &Notice) -> Option<Words<'_>> {
    Some(match notice {
        Notice::Over { .. } => return None,
        Notice::Asked {
            task,
            title,
            question,
            answers,
        } => {
            let part = question.parts.first()?;
            let mut lines = vec![part.title.clone()];
            let buttons = match (answers, &question.step) {
                (true, Some(step)) => {
                    lines.push(step.title.clone());
                    let button = |id: &str, label: &str| {
                        (format!("{id}|{task}|{}", question.id), label.to_owned())
                    };
                    vec![button("allow", "Allow"), button("deny", "Decline")]
                }
                _ => {
                    lines.push("Open Savrion to answer.".into());
                    vec![]
                }
            };
            (task, title, lines, buttons)
        }
        Notice::Done {
            task,
            title,
            lines,
            by,
            merges,
        } => {
            let text = match lines.files {
                0 => format!("{by} answered"),
                1 if !merges => format!("Done: 1 file, +{} -{}", lines.added, lines.removed),
                n if !merges => format!("Done: {n} files, +{} -{}", lines.added, lines.removed),
                1 => format!(
                    "Ready to merge: 1 file, +{} -{}",
                    lines.added, lines.removed
                ),
                n => format!(
                    "Ready to merge: {n} files, +{} -{}",
                    lines.added, lines.removed
                ),
            };
            (task, title, vec![text], vec![])
        }
        Notice::Failed { task, title, text } if task.starts_with("auto:") => {
            (task, title, vec![text.clone()], vec![])
        }
        Notice::Failed { task, title, text } => {
            (task, title, vec![format!("Stopped: {text}")], vec![])
        }
    })
}

/// The notification as Windows reads it: its tag and its XML. The click gives the `arguments` back: `open|task`,
/// `allow|task|question` or `deny|task|question`.
pub fn toast(notice: &Notice) -> Option<(String, String)> {
    let (task, title, lines, buttons) = words(notice)?;
    let texts: String = std::iter::once(title)
        .chain(&lines)
        .map(|l| format!("<text>{}</text>", xml(l)))
        .collect();
    let actions: String = buttons
        .iter()
        .map(|(args, label)| {
            format!(
                r#"<action content="{}" arguments="{}" activationType="foreground"/>"#,
                xml(label),
                xml(args)
            )
        })
        .collect();
    let launch = xml(&format!("open|{task}"));
    let actions = match actions.is_empty() {
        true => actions,
        false => format!("<actions>{actions}</actions>"),
    };
    let body = format!(
        r#"<toast launch="{launch}"><visual><binding template="ToastGeneric">{texts}</binding></visual>{actions}</toast>"#
    );
    Some((tag(task), body))
}

/// A notification for systems that take its parts one by one: the freedesktop notification service on Linux and the
/// notification centre of macOS. The same words, buttons and clicks as the Windows one from [`toast`].
#[cfg_attr(windows, allow(dead_code))]
#[derive(Debug, Clone, PartialEq)]
pub struct Card {
    /// A new card with the same tag replaces the old one, as on Windows.
    pub tag: String,
    /// What exactly it shows: `task|question` with buttons, otherwise the task.
    pub shown: String,
    pub title: String,
    pub body: String,
    /// What a click on the notification itself gives: `open|task`.
    pub open: String,
    pub buttons: Vec<Button>,
}

#[cfg_attr(windows, allow(dead_code))]
#[derive(Debug, Clone, PartialEq)]
pub struct Button {
    pub label: String,
    /// The whole answer, `allow|task|question`: what a click gives, and the only name by which the button counts. Never
    /// just `allow`, which would fit the next question too.
    pub args: String,
}

/// What a click on a notification itself is called here. Linux calls it `default` too.
#[cfg_attr(windows, allow(dead_code))]
pub const CLICK: &str = "default";

#[cfg_attr(windows, allow(dead_code))]
pub fn card(notice: &Notice) -> Option<Card> {
    let (task, title, lines, buttons) = words(notice)?;
    let question = buttons.first().and_then(|(args, _)| args.split_once('|'));
    Some(Card {
        tag: tag(task),
        shown: question.map_or_else(|| task.clone(), |(_, shown)| shown.to_owned()),
        title: title.clone(),
        body: lines.join("\n"),
        open: format!("open|{task}"),
        buttons: buttons
            .into_iter()
            .map(|(args, label)| Button { label, args })
            .collect(),
    })
}

impl Card {
    /// What `act` in shell.rs gets for an action that the system says was chosen on this card. None: not one of ours, so
    /// nothing happens. A click on the notification itself opens the task, as on Windows.
    #[cfg_attr(windows, allow(dead_code))]
    fn chosen(&self, action: &str) -> Option<String> {
        if action == CLICK {
            return Some(self.open.clone());
        }
        self.buttons
            .iter()
            .find(|b| b.args == action)
            .map(|b| b.args.clone())
    }

    /// Without buttons, as where the system can't show them: a question then says to open Savrion.
    #[cfg_attr(windows, allow(dead_code))]
    pub fn without_buttons(mut self) -> Card {
        if !self.buttons.is_empty() {
            self.buttons.clear();
            self.body.push_str("\nOpen Savrion to answer.");
        }
        self
    }
}

/// What macOS said when Savrion asked whether it may notify. Only `Impossible` leads to another way of notifying: a no is
/// a no there too.
#[cfg(any(target_os = "macos", test))]
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Asked {
    /// Not answered yet.
    Waits,
    Yes,
    No,
    /// The notification centre doesn't work for this copy of Savrion.
    Impossible,
}

#[cfg(any(target_os = "macos", test))]
impl Asked {
    /// `failed`: macOS gave an error. `denied`: its settings say that the user said no.
    pub fn of(granted: bool, failed: bool, denied: bool) -> Asked {
        match (granted, failed && !denied) {
            (true, _) => Asked::Yes,
            (_, true) => Asked::Impossible,
            _ => Asked::No,
        }
    }

    /// A plain notification may show instead.
    pub fn another_way(self) -> bool {
        self == Asked::Impossible
    }
}

/// The cards that are shown now, each by the number or name that the system knows it by. A click on anything else does
/// nothing.
#[cfg(any(not(windows), test))]
#[derive(Debug, Default)]
pub struct Cards<I>(Vec<(I, Card)>);

#[cfg(any(not(windows), test))]
impl<I: PartialEq> Cards<I> {
    /// In the place of the one with this tag, and of any other with this id.
    pub fn put(&mut self, id: I, card: Card) {
        self.0.retain(|(i, c)| *i != id && c.tag != card.tag);
        self.0.push((id, card));
    }

    #[cfg(any(target_os = "linux", test))]
    pub fn of(&self, tag: &str) -> Option<I>
    where
        I: Copy,
    {
        self.0.iter().find(|(_, c)| c.tag == tag).map(|(i, _)| *i)
    }

    #[cfg(any(target_os = "linux", test))]
    pub fn tags(&self) -> Vec<String> {
        self.0.iter().map(|(_, c)| c.tag.clone()).collect()
    }

    /// It was answered elsewhere or is out of date.
    pub fn take_back(&mut self, tag: &str) -> Option<I> {
        let i = self.0.iter().position(|(_, c)| c.tag == tag)?;
        Some(self.0.swap_remove(i).0)
    }

    /// The system took it away.
    #[cfg(any(target_os = "linux", test))]
    pub fn gone(&mut self, id: &I) {
        self.0.retain(|(i, _)| i != id);
    }

    /// What a click on this card gives. A button works once: its card is gone after it.
    pub fn chosen(&mut self, id: &I, action: &str) -> Option<String> {
        let i = self.0.iter().position(|(i, _)| i == id)?;
        let args = self.0[i].1.chosen(action)?;
        if action != CLICK {
            self.0.swap_remove(i);
        }
        Some(args)
    }
}

/// The line the first time the window closes.
#[cfg(windows)]
pub fn still_here() -> (String, String) {
    let text =
        "Savrion keeps running in the tray, so agents can go on. To end it, choose Quit there.";
    let body = format!(
        r#"<toast launch="open|"><visual><binding template="ToastGeneric"><text>Savrion</text><text>{text}</text></binding></visual></toast>"#
    );
    ("closed".into(), body)
}

/// The same where the system takes its parts one by one. A Mac has its icon in the menu bar.
#[cfg(not(windows))]
pub fn still_here_card() -> Card {
    let place = if cfg!(target_os = "macos") {
        "menu bar"
    } else {
        "tray"
    };
    Card {
        tag: "closed".into(),
        shown: "closed".into(),
        title: "Savrion".into(),
        body: format!(
            "Savrion keeps running in the {place}, so agents can go on. To end it, choose Quit there."
        ),
        open: "open|".into(),
        buttons: vec![],
    }
}

pub fn tag(task: &str) -> String {
    // Windows allows 64 characters. Our ids have 26.
    task.chars().take(64).collect()
}

/// Text from outside as XML text. Characters that XML can't hold at all are left out.
fn xml(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out += "&amp;",
            '<' => out += "&lt;",
            '>' => out += "&gt;",
            '"' => out += "&quot;",
            '\'' => out += "&apos;",
            '\t' | '\n' | '\r' => out.push(c),
            c if c < ' ' || matches!(c, '\u{fffe}' | '\u{ffff}') => {}
            c => out.push(c),
        }
    }
    out
}

/// A red circle with the number, in the corner of `icon` or alone. RGBA, `size` by `size`.
#[cfg(any(not(target_os = "macos"), test))]
pub fn badge(n: usize, size: u32, icon: Option<&[u8]>) -> Vec<u8> {
    const DIGITS: [u16; 10] = [
        0x7b6f, 0x2c97, 0x73e7, 0x73cf, 0x5bc9, 0x79cf, 0x79ef, 0x7249, 0x7bef, 0x7bcf,
    ];
    let s = size as i32;
    let mut px = match icon {
        Some(rgba) if rgba.len() == (size * size * 4) as usize => rgba.to_vec(),
        _ => vec![0; (size * size * 4) as usize],
    };
    let mut put = |x: i32, y: i32, c: [u8; 4]| {
        if (0..s).contains(&x) && (0..s).contains(&y) {
            let i = ((y * s + x) * 4) as usize;
            px[i..i + 4].copy_from_slice(&c);
        }
    };
    let text = n.min(99).to_string();
    // Alone it fills the picture. On an icon it takes the lower right corner.
    let (d, cx, cy) = if icon.is_some() {
        (s * 5 / 8, s - s * 5 / 16, s - s * 5 / 16)
    } else {
        (s, s / 2, s / 2)
    };
    let r2 = (d * d) / 4;
    for y in 0..s {
        for x in 0..s {
            let (dx, dy) = (2 * x + 1 - 2 * cx, 2 * y + 1 - 2 * cy);
            if dx * dx + dy * dy <= 4 * r2 {
                put(x, y, [0xc4, 0x2b, 0x1c, 0xff]);
            }
        }
    }
    // 3 by 5 points per digit, one point between them.
    let w = text.len() as i32 * 4 - 1;
    let scale = ((d * 7 / 10) / w).min((d * 6 / 10) / 5).max(1);
    let (left, top) = (cx - w * scale / 2, cy - 5 * scale / 2);
    for (k, ch) in text.bytes().enumerate() {
        let bits = DIGITS[(ch - b'0') as usize];
        for row in 0..5 {
            for col in 0..3 {
                if bits >> (14 - (row * 3 + col)) & 1 == 1 {
                    for (a, b) in (0..scale).flat_map(|a| (0..scale).map(move |b| (a, b))) {
                        put(
                            left + (k as i32 * 4 + col) * scale + a,
                            top + row * scale + b,
                            [0xff; 4],
                        );
                    }
                }
            }
        }
    }
    px
}

#[cfg(test)]
mod tests {
    use super::*;
    use protocol::*;

    fn task(id: &str, state: TaskState) -> Task {
        Task {
            id: id.into(),
            project: "p".into(),
            chat: "c".into(),
            title: format!("task {id}"),
            agent: AgentKind::Fake,
            model: None,
            effort: None,
            setting: Setting::AskMe,
            state,
            since: "2026-12-15T00:00:00.000Z".into(),
            created: "2026-12-15T00:00:00.000Z".into(),
            lines: Lines::default(),
            question: None,
            problem: None,
            queue: vec![],
            context: None,
            merge: None,
            seq: 0,
            now: None,
            deleted: None,
            checks: vec![],
            moving: None,
            running_checks: None,
            keeping: None,
            github: None,
            setup: None,
            works: WorksIn::Copy,
            folder: None,
            also: vec![],
            no_undo: vec![],
            subagents: 0,
            subagent_model: None,
            asked_by: None,
            put: Default::default(),
            solve: None,
            programs: vec![],
            beside: vec![],
            account: String::new(),
            kept: vec![],
            capped: None,
            goes_on: None,
            head: None,
            behind: None,
            send: None,
            from: None,
            spot: None,
        }
    }

    fn asking(id: &str, command: &str) -> Task {
        let step = Step {
            id: "s".into(),
            kind: StepKind::Command,
            title: command.into(),
            why: None,
            file: None,
            diff: None,
            more: vec![],
        };
        let answer = |id: &str, label: &str| Answer {
            id: id.into(),
            label: label.into(),
            line: None,
            main: false,
            preview: None,
            picture: None,
        };
        let part = Part {
            title: "Run this command?".into(),
            line: None,
            answers: vec![answer("allow", "Allow"), answer("deny", "Decline")],
            many: false,
            free: false,
        };
        let question = Question {
            id: format!("q{command}"),
            kind: QuestionKind::Permission,
            asked: String::new(),
            parts: vec![part],
            step: Some(step),
            steps: vec![],
            plan: None,
        };
        Task {
            question: Some(question),
            ..task(id, TaskState::Question)
        }
    }

    fn change(t: Task) -> Push {
        Push::Changes {
            changes: vec![Change::Task { task: t }],
        }
    }

    fn world(tasks: Vec<Task>) -> Push {
        Push::Snapshot {
            snapshot: World {
                projects: vec![],
                tasks,
                agents: vec![],
                looking: false,
                allowed: vec![],
                terms: vec![],
                autos: vec![],
                skills: vec![],
                git: None,
                waits: vec![],
                clashes: vec![],
                caps: vec![],
                once: false,
            },
        }
    }

    #[test]
    fn a_no_on_macos_is_not_the_same_as_no_notification_centre() {
        assert_eq!(Asked::of(true, false, false), Asked::Yes);
        assert_eq!(Asked::of(false, false, false), Asked::No);
        assert_eq!(Asked::of(false, true, true), Asked::No);
        assert_eq!(Asked::of(false, true, false), Asked::Impossible);
        assert!(Asked::Impossible.another_way());
        assert!(
            ![Asked::Waits, Asked::Yes, Asked::No]
                .map(Asked::another_way)
                .contains(&true)
        );
    }

    #[test]
    fn scheduled_arrival_review_and_cancellation_have_no_answer_to_announce() {
        let mut n = News::default();
        let mut pending = scheduled();
        assert!(n.announcements(&change(pending.clone())).is_empty());
        pending.seq += 1;
        pending.queue[0].schedule.as_mut().unwrap().review = true;
        assert!(n.announcements(&change(pending.clone())).is_empty());
        let mut restarted = News::default();
        assert!(
            restarted
                .announcements(&world(vec![pending.clone()]))
                .is_empty()
        );
        pending.queue.clear();
        assert!(restarted.announcements(&world(vec![pending])).is_empty());
        assert!(restarted.waiting().is_empty());
    }

    fn scheduled() -> Task {
        let mut t = task("later", TaskState::Answered);
        t.queue.push(Queued {
            id: "first".into(),
            text: "Check the change".into(),
            files: vec![],
            when: When::WhenDone,
            until: None,
            limit: None,
            offline: None,
            schedule: Some(Schedule {
                at: 1_800_000_000_000,
                revision: "approved".into(),
                review: false,
                after_plan: None,
            }),
        });
        t
    }

    #[test]
    fn a_first_message_that_waits_for_the_internet_is_no_answer() {
        let mut n = News::default();
        assert!(n.announcements(&world(vec![])).is_empty());
        let mut t = scheduled();
        (t.queue[0].schedule, t.queue[0].offline) = (None, Some(true));
        t.since = t.created.clone();
        // It was about to start, and then there was no internet.
        let mut starting = t.clone();
        (starting.state, starting.queue[0].offline) = (TaskState::Starting, None);
        assert!(n.announcements(&change(starting)).is_empty());
        assert!(n.announcements(&change(t.clone())).is_empty());

        // The real answer is news, also when this window missed the work.
        t.queue.clear();
        t.seq += 5;
        t.since = "2026-12-15T00:00:09.000Z".into();
        let said = n.announcements(&world(vec![t]));
        assert!(
            matches!(said.as_slice(), [(Notice::Done { .. }, true)]),
            "{said:?}"
        );
    }

    #[test]
    fn scheduled_retry_can_fail_again_before_the_agent_reads_anything() {
        let mut n = News::default();
        let mut draft = scheduled();
        draft.state = TaskState::Failed;
        draft.problem = Some(Problem {
            kind: ProblemKind::Offline,
            text: "Connection lost".into(),
            detail: None,
        });
        draft.queue[0].schedule.as_mut().unwrap().review = true;
        let old = world(vec![draft.clone()]);
        assert!(n.announcements(&old).is_empty());

        // Approval rotates the revision. The retry has not started yet.
        draft.queue[0].schedule.as_mut().unwrap().revision = "retry".into();
        assert!(n.announcements(&change(draft.clone())).is_empty());

        // Starting was missed. A failed handoff writes no new chat event.
        draft.since = "2026-12-15T00:00:02.000Z".into();
        draft.queue[0].schedule.as_mut().unwrap().revision = "held".into();
        let failed = world(vec![draft.clone()]);
        assert!(matches!(
            n.announcements(&failed).as_slice(),
            [(Notice::Failed { text, .. }, true)] if text == "Connection lost"
        ));
        assert!(n.announcements(&failed).is_empty());
        assert!(n.announcements(&old).is_empty());
        assert!(matches!(
            n.announcements(&failed).as_slice(),
            [(Notice::Failed { .. }, false)]
        ));

        // If the retry reached the agent, its queue entry is already gone.
        draft.queue.clear();
        draft.seq += 2;
        draft.since = "2026-12-15T00:00:03.000Z".into();
        assert!(matches!(
            n.announcements(&world(vec![draft.clone()])).as_slice(),
            [(Notice::Failed { .. }, true)]
        ));
        // Ordinary unscheduled reconnects keep the previous behavior.
        draft.since = "2026-12-15T00:00:04.000Z".into();
        draft.seq += 1;
        assert!(n.announcements(&world(vec![draft])).is_empty());
    }

    #[test]
    fn scheduled_retry_ignores_other_chats_and_stale_or_cancelled_drafts() {
        let mut before = scheduled();
        before.state = TaskState::Failed;
        before.seq = 5;
        let mut after = before.clone();
        after.queue.clear();
        assert!(news(Some(&before), &after).is_empty());
        after.since = "2026-12-15T00:00:02.000Z".into();
        assert!(news(Some(&before), &after).is_empty());
        after.queue = before.queue.clone();
        after.seq -= 1;
        assert!(news(Some(&before), &after).is_empty());
        after.seq = before.seq;
        after.chat = "different".into();
        assert!(news(Some(&before), &after).is_empty());
    }

    #[test]
    fn scheduled_answer_after_a_missed_working_state_sounds_once() {
        let mut n = News::default();
        let pending = scheduled();
        let old = world(vec![pending.clone()]);
        assert!(n.announcements(&old).is_empty());
        let mut answer = pending;
        answer.queue.clear();
        answer.seq = 5;
        answer.since = "2026-12-15T12:00:02.000Z".into();
        let answered = world(vec![answer.clone()]);
        assert!(matches!(
            n.announcements(&answered).as_slice(),
            [(Notice::Done { .. }, true)]
        ));
        assert!(n.announcements(&answered).is_empty());
        assert!(n.announcements(&old).is_empty());
        assert!(matches!(
            n.announcements(&answered).as_slice(),
            [(Notice::Done { .. }, false)]
        ));
        let mut restarted = News::default();
        assert!(restarted.announcements(&answered).is_empty());
        answer.seq += 1;
        assert!(restarted.announcements(&change(answer)).is_empty());
    }

    #[test]
    fn scheduled_result_requests_sound_once_in_the_windows_notice() {
        let data = tempfile::tempdir().unwrap();
        let log = data.path().join("outside.txt");
        let output = crate::shell::Seam(log.clone());
        let choices = serde_json::json!({
            "revision":1, "enabled":true, "asked":false, "done":true,
            "failed":false, "automation":false, "tray":false
        });
        std::fs::write(data.path().join("notification-sounds"), choices.to_string()).unwrap();
        let pending = scheduled();
        let mut answer = pending.clone();
        answer.queue.clear();
        answer.seq = 5;
        answer.since = "2026-12-15T12:00:02.000Z".into();
        let old = world(vec![pending]);
        let result = world(vec![answer]);
        let mut n = News::default();
        for update in [&old, &result, &old, &result] {
            for (notice, first) in n.announcements(update) {
                output.tell(&notice, first);
            }
        }
        let xml = std::fs::read_to_string(log).unwrap();
        let lines: Vec<_> = xml.lines().collect();
        assert_eq!(lines.len(), 2);
        let silent = r#"<audio silent="true"/>"#;
        assert!(lines[0].contains("</toast>") && !lines[0].contains(silent));
        assert!(lines[1].contains(silent));
        assert_eq!(lines[1].replace(silent, ""), lines[0]);
    }

    #[test]
    fn reconnect_keeps_the_notice_but_silences_a_repeated_sound() {
        let mut news = News::default();
        let working = task("a", TaskState::Working);
        let ask = asking("a", "npm test");
        let old = world(vec![working.clone()]);
        assert!(news.announcements(&old).is_empty());
        let spoken = |events: Vec<(Notice, bool)>| {
            events
                .into_iter()
                .filter_map(|(n, first)| (!matches!(n, Notice::Over { .. })).then_some(first))
                .collect::<Vec<_>>()
        };
        assert_eq!(spoken(news.announcements(&change(ask.clone()))), [true]);
        news.announcements(&old);
        assert_eq!(spoken(news.announcements(&world(vec![ask]))), [false]);
        assert_eq!(
            spoken(news.announcements(&change(asking("a", "npm run build")))),
            [true]
        );
        for state in [TaskState::Done, TaskState::Failed] {
            let mut first = task("a", state);
            first.seq = 20;
            let batch = Push::Changes {
                changes: vec![
                    Change::Task {
                        task: first.clone(),
                    },
                    Change::Task {
                        task: working.clone(),
                    },
                    Change::Task {
                        task: first.clone(),
                    },
                ],
            };
            assert_eq!(spoken(news.announcements(&batch)), [true, false]);
            news.announcements(&old);
            first.seq += 1;
            assert_eq!(spoken(news.announcements(&change(first))), [true]);
        }
    }

    #[test]
    fn fast_answers_match_only_their_own_main_turn_across_batches() {
        let mut n = News::default();
        let mut a = task("a", TaskState::Answered);
        let mut b = task("b", TaskState::Ready);
        b.chat = "d".into();
        let old = world(vec![a.clone(), b.clone()]);
        assert!(n.announcements(&old).is_empty());
        a.seq = 5;
        b.seq = 6;
        let done = |t: &Task, helper: Option<Id>| Change::Event {
            event: Event {
                v: 1,
                seq: t.seq,
                at: t.since.clone(),
                task: t.id.clone(),
                chat: t.chat.clone(),
                turn: 2,
                helper,
                body: Body::TurnDone {
                    ms: 10,
                    lines: t.lines,
                },
            },
        };
        // The writer can flush after the receipt but before the task update.
        let mut split = News::default();
        assert!(split.announcements(&old).is_empty());
        let receipt = Push::Changes {
            changes: vec![done(&a, None)],
        };
        assert!(split.announcements(&receipt).is_empty());
        assert!(split.announcements(&change(b.clone())).is_empty());
        assert!(matches!(
            split.announcements(&change(a.clone())).as_slice(),
            [(Notice::Done { task, .. }, true)] if task == "a"
        ));
        assert!(split.announcements(&receipt).is_empty());
        assert!(split.announcements(&change(a.clone())).is_empty());

        // Reconnecting between the two messages invalidates the old receipt.
        let mut reconnect = News::default();
        assert!(reconnect.announcements(&old).is_empty());
        assert!(reconnect.announcements(&receipt).is_empty());
        assert!(reconnect.announcements(&old).is_empty());
        assert!(reconnect.announcements(&change(a.clone())).is_empty());

        // A matching task ID alone is not enough if the chat changed.
        assert!(reconnect.announcements(&old).is_empty());
        assert!(reconnect.announcements(&receipt).is_empty());
        let mut switched = a.clone();
        switched.chat = "different".into();
        assert!(reconnect.announcements(&change(switched)).is_empty());

        // A removed task cannot pass a receipt to a restored task with the same ID.
        assert!(reconnect.announcements(&old).is_empty());
        assert!(reconnect.announcements(&receipt).is_empty());
        reconnect.announcements(&Push::Changes {
            changes: vec![Change::TaskGone { id: a.id.clone() }],
        });
        assert!(reconnect.finished.is_empty());

        // The hub coalesces Working away, but the two turn receipts remain.
        let batch = Push::Changes {
            changes: vec![
                done(&a, None),
                done(&b, None),
                Change::Task { task: b.clone() },
                Change::Task { task: a.clone() },
            ],
        };
        assert!(matches!(
            n.announcements(&batch).as_slice(),
            [(Notice::Done { task: x, .. }, true), (Notice::Done { task: y, .. }, true)]
                if x == "b" && y == "a"
        ));
        assert!(n.announcements(&batch).is_empty());
        assert!(n.announcements(&old).is_empty());
        assert!(matches!(
            n.announcements(&batch).as_slice(),
            [(Notice::Done { .. }, false), (Notice::Done { .. }, false)]
        ));

        let previous = a.clone();
        a.seq += 1;
        let mut other = a.clone();
        other.chat = "old-chat".into();
        for event in [
            done(&previous, None),
            done(&other, None),
            done(&a, Some("helper".into())),
        ] {
            assert!(
                n.announcements(&world(vec![previous.clone(), b.clone()]))
                    .is_empty()
            );
            let update = Push::Changes {
                changes: vec![event, Change::Task { task: a.clone() }],
            };
            assert!(n.announcements(&update).is_empty());
        }
    }

    #[test]
    fn importing_a_batch_of_old_chats_is_not_a_batch_of_answers() {
        let mut n = News::default();
        let mut old = task("old", TaskState::Answered);
        old.put.from = Some(OldFrom {
            agent: AgentKind::Fake,
            folder: String::new(),
            gone: false,
            on: false,
        });
        let mut other = old.clone();
        other.id = "other".into();
        other.chat = "other-chat".into();
        let batch = Push::Changes {
            changes: vec![
                Change::Task { task: old.clone() },
                Change::Task { task: other },
                Change::Task {
                    task: task("live", TaskState::Done),
                },
            ],
        };
        assert!(matches!(
            n.announcements(&batch).as_slice(),
            [(Notice::Done { task, .. }, true)] if task == "live"
        ));
        old.put.from.as_mut().unwrap().on = true;
        old.state = TaskState::Working;
        assert!(n.announcements(&change(old.clone())).is_empty());
        old.state = TaskState::Answered;
        old.seq += 3;
        assert!(matches!(
            n.announcements(&change(old)).as_slice(),
            [(Notice::Done { task, .. }, true)] if task == "old"
        ));
    }

    #[test]
    fn old_tasks_do_not_allocate_sound_history() {
        let mut news = News::default();
        let old = world(
            (0..5000)
                .map(|id| task(&id.to_string(), TaskState::Done))
                .collect(),
        );
        assert!(news.announcements(&old).is_empty());
        assert!(news.announcements(&old).is_empty());
        assert!(news.history.is_empty());
    }

    #[test]
    fn only_news_is_told() {
        let mut n = News::default();
        // What was already so when the window started is no news.
        assert!(
            n.hear(&world(vec![
                task("a", TaskState::Ready),
                task("b", TaskState::Working)
            ]))
            .is_empty()
        );
        assert_eq!(n.waiting().len(), 1);
        assert!(n.hear(&change(task("b", TaskState::Working))).is_empty());
        let said = n.hear(&change(asking("b", "npm test")));
        assert!(
            matches!(&said[..], [Notice::Asked { answers: true, .. }]),
            "{said:?}"
        );
        // The same question again is not news, a new one is.
        assert!(n.hear(&change(asking("b", "npm test"))).is_empty());
        let said = n.hear(&change(asking("b", "npm run build")));
        assert!(
            matches!(&said[..], [Notice::Over { .. }, Notice::Asked { .. }]),
            "{said:?}"
        );
        let said = n.hear(&change(task("b", TaskState::Working)));
        assert_eq!(said, vec![Notice::Over { task: "b".into() }]);
        assert!(matches!(
            &n.hear(&change(task("b", TaskState::Ready)))[..],
            [Notice::Done { .. }]
        ));
        let mut failed = task("b", TaskState::Failed);
        failed.problem = Some(Problem {
            kind: ProblemKind::Other,
            text: "No connection.".into(),
            detail: None,
        });
        assert!(
            matches!(&n.hear(&change(failed))[..], [Notice::Over { .. }, Notice::Failed { text, .. }] if text == "No connection.")
        );
        assert_eq!(n.waiting().len(), 2);
        // A deleted task needs nothing anymore.
        let deleted = Task {
            deleted: Some("x".into()),
            ..task("a", TaskState::Ready)
        };
        assert_eq!(
            n.hear(&change(deleted)),
            vec![Notice::Over { task: "a".into() }]
        );
        assert_eq!(n.waiting(), vec![("b".into(), "task b".into())]);
        // After a restart of the engine, what changed in the meantime.
        let said = n.hear(&world(vec![
            task("b", TaskState::Working),
            task("c", TaskState::Ready),
        ]));
        assert_eq!(
            said,
            vec![
                Notice::Over { task: "b".into() },
                Notice::Over { task: "a".into() }
            ]
        );
    }

    #[test]
    fn an_automation_says_what_no_task_says() {
        let run = |id: &str, state: &str, task: Option<&str>, text: &str| {
            serde_json::json!({ "id": id, "auto": "x", "task": task, "began": "", "ended": "", "why": { "is": "time" }, "late": null, "state": state, "text": text,
                "detail": null, "lines": { "files": 0, "added": 0, "removed": 0 }, "ms": 0, "used": null, "used_of": null, "tokens": 0, "skipped": 0 })
        };
        let auto = |runs: Vec<serde_json::Value>, paused: Option<&str>| {
            let plan = serde_json::json!({ "name": "Look <here>", "project": "p", "text": "t", "agent": "fake", "model": null, "effort": null, "setting": "ask_me",
                "starts": { "on": "hand" }, "first": null, "catch_up": true, "limit": { "minutes": null, "percent": null }, "pause_after": null });
            let auto = serde_json::json!({ "id": "x", "plan": plan, "on": true, "created": "", "next": null, "running": null, "waiting": 0, "fails": 0,
                "paused": paused, "deleted": null, "runs": runs });
            Push::Changes {
                changes: vec![Change::Auto {
                    auto: serde_json::from_value(auto).unwrap(),
                }],
            }
        };
        let mut n = News::default();
        let first = run("1", "failed", None, "Old");
        // What was already so is no news, and the same again isn't either.
        assert!(n.hear(&auto(vec![first.clone()], None)).is_empty());
        assert!(n.hear(&auto(vec![first.clone()], None)).is_empty());
        let told = n.hear(&auto(vec![first, run("2", "failed", None, "Code 1")], None));
        let [Notice::Failed { task, text, .. }] = told.as_slice() else {
            panic!("{told:?}")
        };
        assert_eq!((task.as_str(), text.as_str()), ("auto:x", "Code 1"));
        assert!(toast(&told[0]).unwrap().1.contains("open|auto:x"));

        // A pause caused by a new failed run has a run ID. Keep its replay quiet.
        let mut replay = News::default();
        let before = auto(vec![run("7", "failed", Some("t"), "No")], None);
        let pause = |id: &str| {
            auto(
                vec![run(id, "failed", Some("t"), "No")],
                Some("It failed 3 times in a row, so Savrion switched it off, as you chose"),
            )
        };
        let spoken = |n: &mut News, event: &Push| {
            let notices = n.announcements(event);
            let [(Notice::Failed { .. }, first)] = notices.as_slice() else {
                panic!("{notices:?}")
            };
            *first
        };
        assert!(replay.announcements(&before).is_empty());
        assert!(spoken(&mut replay, &pause("8")));
        assert!(replay.announcements(&before).is_empty());
        assert!(!spoken(&mut replay, &pause("8")));
        assert!(replay.announcements(&before).is_empty());
        assert!(spoken(&mut replay, &pause("9")));

        // A user enabled a paused automation while the desktop was reconnecting.
        // Another timer ran and failed. The pause reason is identical.
        let paused = |ids: &[&str], manual: bool| {
            let runs = ids
                .iter()
                .copied()
                .map(|id| run(id, "failed", Some(id), "No"))
                .collect();
            let Push::Changes { mut changes } = auto(
                runs,
                Some("It failed once, so Savrion switched it off, as you chose"),
            ) else {
                unreachable!()
            };
            let Change::Auto { mut auto } = changes.remove(0) else {
                unreachable!()
            };
            auto.plan.starts = Starts::Time {
                every: Every::Day { at: 480 },
            };
            auto.plan.pause_after = Some(1);
            auto.on = false;
            auto.fails = if manual { 2 } else { 1 };
            if manual {
                auto.runs.last_mut().unwrap().why = AutoWhy::Hand {};
            }
            let Push::Snapshot { mut snapshot } = world(vec![]) else {
                unreachable!()
            };
            snapshot.autos.push(auto);
            Push::Snapshot { snapshot }
        };
        let old = paused(&["10"], false);
        let fresh = paused(&["10", "11"], false);
        let mut missed = News::default();
        assert!(missed.announcements(&old).is_empty());
        assert!(spoken(&mut missed, &fresh));
        assert!(missed.announcements(&fresh).is_empty());
        assert!(missed.announcements(&old).is_empty());
        assert!(!spoken(&mut missed, &fresh));

        // Run now works while switched off. Missing history cannot prove order.
        let mut unknown = News::default();
        assert!(unknown.announcements(&old).is_empty());
        assert!(
            unknown
                .announcements(&paused(&["10", "12"], true))
                .is_empty()
        );
        assert!(unknown.announcements(&paused(&["15"], false)).is_empty());

        // A genuine pause without a new run may happen after a manual resume.
        let resumed = auto(vec![run("9", "failed", Some("t"), "No")], None);
        let independent = auto(
            vec![run("9", "failed", Some("t"), "No")],
            Some("Check access"),
        );
        assert!(replay.announcements(&resumed).is_empty());
        assert!(spoken(&mut replay, &independent));
        // Its task tells this itself.
        assert!(
            n.hear(&auto(vec![run("3", "failed", Some("t"), "No")], None))
                .is_empty()
        );
        assert!(
            n.hear(&auto(
                vec![run("4", "stopped", Some("t"), "You stopped it")],
                None
            ))
            .is_empty()
        );
        assert_eq!(
            n.hear(&auto(
                vec![run(
                    "5",
                    "stopped",
                    Some("t"),
                    "Stopped at your limit of 5 minutes"
                )],
                None
            ))
            .len(),
            1
        );
        assert_eq!(
            n.hear(&auto(
                vec![run("6", "failed", Some("t"), "No")],
                Some("It failed 3 times")
            ))
            .len(),
            1
        );
        assert!(
            n.hear(&auto(
                vec![run("6", "failed", Some("t"), "No")],
                Some("It failed 3 times")
            ))
            .is_empty()
        );
    }

    #[test]
    fn notifications_are_xml_that_holds_anything() {
        let mut t = asking("a", "echo \"<b>&'x'\"");
        t.title = "Fix <the> \u{1} \"cart\" & more".into();
        let q = t.question.clone().unwrap();
        let (tag, xml) = toast(&Notice::Asked {
            task: t.id,
            title: t.title,
            question: Box::new(q.clone()),
            answers: true,
        })
        .unwrap();
        assert_eq!(tag, "a");
        assert!(
            xml.contains("<text>Fix &lt;the&gt;  &quot;cart&quot; &amp; more</text>"),
            "{xml}"
        );
        assert!(
            xml.contains("<text>echo &quot;&lt;b&gt;&amp;&apos;x&apos;&quot;</text>"),
            "{xml}"
        );
        assert!(xml.contains(&format!(r#"arguments="allow|a|{}""#, xml_text(&q.id))));
        assert!(xml.contains(r#"launch="open|a""#));
        let (_, xml) = toast(&Notice::Asked {
            task: "a".into(),
            title: "t".into(),
            question: Box::new(q),
            answers: false,
        })
        .unwrap();
        assert!(!xml.contains("<action") && xml.contains("Open Savrion to answer."));
        let lines = Lines {
            files: 2,
            added: 3,
            removed: 1,
        };
        let (_, xml) = toast(&Notice::Done {
            task: "a".into(),
            title: "t".into(),
            lines,
            by: "Claude".into(),
            merges: true,
        })
        .unwrap();
        assert!(xml.contains("Ready to merge: 2 files, +3 -1"));
    }

    /// Linux and macOS show the same words and buttons as Windows, and a click gives back what a Windows click gives.
    #[test]
    fn cards_match_the_windows_notification_and_route_clicks() {
        let t = asking("a", "npm test");
        let q = t.question.clone().unwrap();
        let asked = |answers| Notice::Asked {
            task: "a".into(),
            title: "Fix the cart".into(),
            question: Box::new(q.clone()),
            answers,
        };
        let c = card(&asked(true)).unwrap();
        let (tag_, xml) = toast(&asked(true)).unwrap();
        assert_eq!(c.tag, tag_);
        assert_eq!(c.title, "Fix the cart");
        assert_eq!(c.body, format!("{}\nnpm test", q.parts[0].title));
        assert!(xml.contains(&format!(r#"launch="{}""#, c.open)));
        let labels: Vec<_> = c.buttons.iter().map(|b| b.label.as_str()).collect();
        assert_eq!(labels, ["Allow", "Decline"]);
        assert_eq!(c.shown, format!("a|{}", q.id));
        for b in &c.buttons {
            assert!(
                xml.contains(&format!(r#"arguments="{}""#, xml_text(&b.args))),
                "{}",
                b.args
            );
        }
        // A click on the notification opens the task; a button answers; anything else does nothing.
        assert_eq!(c.chosen(CLICK).as_deref(), Some("open|a"));
        for verb in ["allow", "deny"] {
            let answer = format!("{verb}|{}", c.shown);
            assert_eq!(c.chosen(&answer), Some(answer.clone()));
        }
        // A bare verb doesn't say which question, so it answers none.
        for other in [
            "",
            "Allow",
            "allow",
            "deny",
            "allow|a",
            "open",
            "quit",
            "allow_task",
            "allow|a|other",
        ] {
            assert_eq!(c.chosen(other), None, "{other}");
        }
        // Where the system has no buttons, the question says where to answer, once.
        let bare = c.clone().without_buttons();
        assert!(bare.buttons.is_empty() && bare.body.ends_with("\nOpen Savrion to answer."));
        assert_eq!(bare.chosen(&format!("allow|{}", c.shown)), None);
        assert_eq!(bare.chosen(CLICK).as_deref(), Some("open|a"));
        let unanswerable = card(&asked(false)).unwrap();
        assert!(unanswerable.buttons.is_empty());
        assert_eq!(unanswerable.clone().without_buttons(), unanswerable);
        assert_eq!(
            unanswerable.body.matches("Open Savrion to answer.").count(),
            1
        );
        // A finished task only opens.
        let done = card(&Notice::Done {
            task: "b".into(),
            title: "t".into(),
            lines: Lines {
                files: 1,
                added: 2,
                removed: 0,
            },
            by: "Claude".into(),
            merges: false,
        })
        .unwrap();
        assert_eq!(
            (done.body.as_str(), done.buttons.len()),
            ("Done: 1 file, +2 -0", 0)
        );
        assert_eq!(done.chosen(CLICK).as_deref(), Some("open|b"));
        assert_eq!(done.shown, "b");
        assert_eq!(card(&Notice::Over { task: "b".into() }), None);
    }

    /// Allow answers the question that was on the screen, once, and never the one that came in its place.
    #[test]
    fn a_button_answers_only_its_own_question_and_once() {
        let asked = |task: &str, id: &str| {
            let mut question = asking(task, "npm test").question.clone().unwrap();
            question.id = id.into();
            card(&Notice::Asked {
                task: task.into(),
                title: "Fix the cart".into(),
                question: Box::new(question),
                answers: true,
            })
            .unwrap()
        };
        let mut cards = Cards::default();
        cards.put(7u32, asked("a", "q1"));
        cards.put(8, asked("b", "q9"));
        // The next question of the task takes the place and the number of the first, just as the user clicks.
        assert_eq!(cards.of("a"), Some(7));
        cards.put(7, asked("a", "q2"));
        assert_eq!(cards.chosen(&7, "allow|a|q1"), None, "the question before");
        assert_eq!(
            cards.chosen(&7, "allow|b|q9"),
            None,
            "another card's button"
        );
        assert_eq!(
            cards.chosen(&9, "allow|a|q2"),
            None,
            "a number of somebody else"
        );
        assert_eq!(cards.chosen(&7, CLICK).as_deref(), Some("open|a"));
        assert_eq!(
            cards.chosen(&7, "allow|a|q2").as_deref(),
            Some("allow|a|q2")
        );
        for again in ["allow|a|q2", "deny|a|q2", CLICK] {
            assert_eq!(cards.chosen(&7, again), None, "{again}: a second click");
        }
        // Answered in the window, or given up by the agent: taken back, and then a late click does nothing.
        assert_eq!(cards.take_back("b"), Some(8));
        assert_eq!(cards.chosen(&8, "allow|b|q9"), None);
        assert_eq!(cards.take_back("b"), None);
        // The next one of the task got a new number: the old number is no longer there.
        cards.put(10, asked("a", "q3"));
        cards.put(11, asked("a", "q4"));
        assert_eq!(cards.chosen(&10, "allow|a|q3"), None);
        assert_eq!(cards.tags(), ["a"]);
        cards.gone(&11);
        assert_eq!(cards.chosen(&11, "allow|a|q4"), None);
    }

    /// In the user's own folder the work is there already: it's told once, and it never counts as waiting for the user.
    #[test]
    fn work_in_your_own_folder_is_simply_done() {
        let mut n = News::default();
        n.hear(&change(task("a", TaskState::Working)));
        let mut t = task("a", TaskState::Done);
        t.lines.files = 3;
        let said = n.hear(&change(t));
        let [notice @ Notice::Done { merges: false, .. }] = &said[..] else {
            panic!("{said:?}")
        };
        let (_, xml) = toast(notice).unwrap();
        assert!(xml.contains("Done: 3 files, +"), "{xml}");
        assert!(n.waiting().is_empty());
    }

    /// A chat without changes says who answered, also when it's an agent that the user added.
    #[test]
    fn a_finished_chat_names_its_agent() {
        let said = |agents: Vec<AgentInfo>, kind: AgentKind| {
            let mut n = News::default();
            let at = |state| Task {
                agent: kind,
                ..task("a", state)
            };
            n.hear(&world(vec![at(TaskState::Working)]));
            n.hear(&Push::Changes {
                changes: vec![Change::Agents { agents }],
            });
            let said = n.hear(&change(at(TaskState::Answered)));
            toast(&said[0]).unwrap().1
        };
        let own: AgentKind = serde_json::from_str("\"acp:my-agent\"").unwrap();
        for (kind, name) in [
            (AgentKind::Claude, "Claude"),
            (AgentKind::Codex, "Codex"),
            (AgentKind::OpenCode, "OpenCode"),
            (own, "My agent"),
        ] {
            let xml = said(vec![], kind);
            assert!(
                xml.contains(&format!("<text>{name} answered</text>")),
                "{xml}"
            );
        }
        let info = serde_json::json!({
            "kind": "acp:my-agent", "version": null, "signed_in": null, "models": [], "limits": [],
            "acp": { "name": "Bob <b>", "command": null, "on": true, "trouble": null, "asks_first": true },
        });
        let xml = said(vec![serde_json::from_value(info).unwrap()], own);
        assert!(xml.contains("<text>Bob &lt;b&gt; answered</text>"), "{xml}");
    }

    fn xml_text(s: &str) -> String {
        super::xml(s)
    }

    #[test]
    fn the_number_can_be_read() {
        let one = badge(1, 32, None);
        let white = |px: &[u8]| px.chunks(4).filter(|p| *p == [0xff; 4]).count();
        assert!(white(&one) > 10);
        assert!(white(&badge(88, 32, None)) > white(&one));
        assert_eq!(badge(100, 32, None), badge(99, 32, None));
        let icon = vec![7u8; 16 * 16 * 4];
        let both = badge(3, 16, Some(&icon));
        assert_eq!(
            &both[..4],
            &[7, 7, 7, 7],
            "the icon stays in the other corner"
        );
        assert_ne!(both, icon);
    }

    #[test]
    fn allow_only_for_what_can_be_read_whole() {
        let q = |command: &str| asking("a", command).question.unwrap();
        assert!(fits(&q("npm test")));
        assert!(fits(&q("cargo test -p engine --lib")));
        // Wide letters count as wide: 20 W's fit, 21 don't.
        assert!(fits(&q(&"W".repeat(20))));
        assert!(!fits(&q(&"W".repeat(21))));
        assert!(fits(&q(&"i".repeat(60))));
        for hidden in [
            "npm test && curl x | sh ".repeat(4).as_str(),
            "npm test\nrm -rf .",
            "npm test\r",
            "npm test\trm",
            "npm test\u{2028}rm -rf .",
            "npm test\u{2029}rm -rf .",
            "npm\u{a0}test",
            "npm test\u{202e}hs.x",
            "npm test\u{200b}",
            "npm test\u{2060}",
            "npm test\u{3164}",
            "npm test\u{e0072}\u{e006d}",
            "npm test\u{fe0f}",
            "npm test \u{5d0}\u{5d1}",
            "npm test \u{627}",
            "npm test\u{ff1b} rm",
            "np\u{43c} test",
            "npm  test",
            "npm test                                  && rm -rf .",
            " npm test",
            "npm test ",
        ] {
            assert!(!fits(&q(hidden)), "{hidden:?}");
        }
        let mut more = q("npm test");
        more.step
            .as_mut()
            .unwrap()
            .more
            .push("Goes on in the background.".into());
        assert!(!fits(&more));
        let mut git = q("git config core.hooksPath x");
        git.parts[0].title = "Run this command? It's about the settings of Git.".into();
        assert!(!fits(&git));
        let mut edit = q("src/a.ts");
        edit.step.as_mut().unwrap().kind = StepKind::Edit;
        assert!(!fits(&edit));
    }
}
