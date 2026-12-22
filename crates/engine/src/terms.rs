//! Terminals for the user in the copy of a task. They run without a sandbox, like the user's own checks: only a window
//! opens them and types in them. Nothing of them goes to an agent, the chat or the disk, until the agent of the task asks to
//! read them and may (`read`). Each one is the user's shell on a pseudo console, so no window shows, in a job that ends all
//! of it.
//!
//! One can also hold the chat of the task itself, in the agent's own program: see `task/in_terminal.rs`.

mod text;
pub use text::plain;

use crate::engine::{Asker, Engine, blocking};
use crate::hub::{Window, lock};
use crate::tree::{Trees, copy_of};
use crate::{problem, task, time};
use agents::InTerminal;
use agents::pty::{self, Pty};
use protocol::{Change, Id, Problem, Reply, Task, TermInfo, WorksIn};
use std::collections::{HashMap, HashSet};
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::Notify;
use tokio::sync::mpsc::{UnboundedSender, channel, unbounded_channel};
use tokio::time::timeout;

/// What a terminal keeps of its output, for a window that comes back.
const KEEP: usize = 1 << 20;
/// This much output can be on its way to a window that hasn't drawn it yet.
const UNDRAWN: u64 = 256 << 10;
/// This much of the output an agent can read, and this much text comes of it at most, for all terminals of the task.
const READ: usize = 256 << 10;
const TOLD: usize = 18_000;
/// The program of an agent gets this long to save its chat, after its terminal closed.
const SAVES: Duration = Duration::from_secs(3);
/// When the program of an agent shows nothing new for this long, its turn can be over.
const STILL: Duration = Duration::from_millis(1500);
/// The shell waits this long for a window that draws nothing. Then it goes on without it.
const PATIENCE: Duration = Duration::from_secs(2);

#[derive(Default)]
pub struct Terms {
    all: Mutex<HashMap<Id, Arc<Term>>>,
    /// Tasks whose files a terminal may have changed since somebody asked.
    wrote: Mutex<HashSet<Id>>,
}

/// What the worker of a task hears of the terminal where its chat goes on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Heard {
    /// It showed something, and now nothing new for a moment.
    Still,
    /// The program is gone.
    Over(Option<i32>),
}

struct Term {
    info: Mutex<TermInfo>,
    chat: Id,
    /// The chat itself goes on in it.
    agent: Option<UnboundedSender<Heard>>,
    pty: Arc<Pty>,
    /// What the user types, and who waits until the shell has it.
    input: UnboundedSender<(Vec<u8>, Asker)>,
    shown: Mutex<Shown>,
    acked: Notify,
}

#[derive(Default)]
struct Shown {
    /// The end of the output.
    text: String,
    /// Bytes of output since it began.
    at: u64,
    watching: Vec<Watching>,
}

/// A window that shows the terminal.
struct Watching {
    window: Arc<Window>,
    sent: u64,
    drawn: u64,
    /// When it last drew something, or got something after it had drawn everything.
    heard: Instant,
}

enum Says {
    Out(String),
    Exit(Option<i32>),
}

fn gone() -> Problem {
    problem("This terminal is closed.", None)
}

impl Terms {
    fn get(&self, term: &Id) -> Result<Arc<Term>, Problem> {
        lock(&self.all).get(term).cloned().ok_or_else(gone)
    }

    /// `runs`: it begins with a command of the project.
    pub async fn open(
        e: &Arc<Engine>,
        task: &Id,
        (cols, rows): (u16, u16),
        runs: bool,
    ) -> Result<Reply, Problem> {
        let there = |e: &Engine| e.hub.task(task).filter(|t| t.deleted.is_none());
        let task_gone = || problem("This task is gone.", None);
        let t = there(e).ok_or_else(task_gone)?;
        let project = e.hub.project(&t.project);
        // A chat without a project has a folder too, as soon as it made a file.
        if project.is_none() && !t.project.is_empty() {
            return Err(problem("This project is gone.", None));
        }
        let copy = copy_of(e, task)?;
        let (engine, folder) = (e.clone(), copy.clone());
        let restricted = t.works == WorksIn::Copy
            || blocking(move || Ok(!engine.git.programs_allowed(&folder))).await?;
        let mut env = if restricted {
            agents::git_guard(&copy, false).await
        } else {
            vec![]
        };
        let own = [
            // Otherwise cmd looks for a program in the copy first, where an agent could have put one.
            ("NoDefaultCurrentDirectoryInExePath", "1"),
            ("COLORTERM", "truecolor"),
            ("TERM_PROGRAM", "Savrion"),
        ];
        env.extend(own.map(|(k, v)| (k.into(), v.into())));
        let wanted = match std::env::var("SAVRION_SHELL") {
            // Its commands work there as they do in a check.
            _ if runs && cfg!(windows) => "cmd".into(),
            Ok(wanted) => wanted,
            Err(_) => String::new(),
        };
        let (cols, rows) = (cols.clamp(1, pty::MOST), rows.clamp(1, pty::MOST));
        let (hider, chat) = (e.clone(), t.chat.clone());
        let (pty, output, input) = blocking(move || {
            if let Some(project) = &project {
                task::hide_env(&hider, project, &chat)?;
            }
            pty::open(&copy, &env, (cols, rows), &wanted).map_err(|e| {
                let text = agents::or_too_long("Savrion can't start a terminal.", &copy);
                problem(&text, Some(e.to_string()))
            })
        })
        .await?;
        let term = Self::begins(e, &t, (cols, rows), (pty, output, input), None);
        // It may have been deleted while the shell started.
        if there(e).is_none() {
            e.terms.close_task(e, task);
            return Err(task_gone());
        }
        Ok(Reply::Term { term })
    }

    /// The chat of this task goes on in the agent's own program. Only the worker of the task calls this, with nothing else of
    /// the agent alive.
    pub async fn open_agent(
        e: &Arc<Engine>,
        task: &Task,
        folder: PathBuf,
        mut what: InTerminal,
        (cols, rows): (u16, u16),
        tells: UnboundedSender<Heard>,
    ) -> Result<TermInfo, Problem> {
        let own = [("COLORTERM", "truecolor"), ("TERM_PROGRAM", "Savrion")];
        what.env.extend(own.map(|(k, v)| (k.into(), v.into())));
        let size = (cols.clamp(1, pty::MOST), rows.clamp(1, pty::MOST));
        let opened = blocking(move || {
            pty::start(&folder, &what, size).map_err(|e| {
                let text = format!("{} didn't start in the terminal.", what.name);
                problem(&agents::or_too_long(&text, &folder), Some(e.to_string()))
            })
        })
        .await?;
        Ok(Self::begins(e, task, size, opened, Some(tells)))
    }

    fn begins(
        e: &Arc<Engine>,
        task: &Task,
        (cols, rows): (u16, u16),
        (pty, output, input): (Pty, pty::Reader, pty::Writer),
        agent: Option<UnboundedSender<Heard>>,
    ) -> TermInfo {
        let info = TermInfo {
            id: time::new_id(),
            task: task.id.clone(),
            shell: pty.shell.into(),
            cols,
            rows,
            alive: true,
            code: None,
            began: time::now(),
            agent: agent.is_some(),
            same: None,
        };
        let (typed, types) = unbounded_channel();
        let term = Arc::new(Term {
            info: Mutex::new(info.clone()),
            chat: task.chat.clone(),
            agent,
            pty: Arc::new(pty),
            input: typed,
            shown: Mutex::default(),
            acked: Notify::new(),
        });
        {
            let mut all = lock(&e.terms.all);
            all.insert(info.id.clone(), term.clone());
            e.hub.change(Change::Term { term: info.clone() });
        }
        term.run(e, output, input, types);
        info
    }

    /// Whether the chat of the task is still the one that is open in this terminal of an agent. None: nobody knows.
    pub fn same(&self, e: &Engine, term: &Id, same: Option<bool>) {
        let all = lock(&self.all);
        let Some(t) = all.get(term) else { return };
        let mut i = lock(&t.info);
        if i.same != same {
            i.same = same;
            e.hub.change(Change::Term { term: i.clone() });
        }
    }

    pub fn has(&self, term: &Id) -> bool {
        lock(&self.all).contains_key(term)
    }

    /// The end of the output, and from then on this window gets the rest.
    pub fn attach(&self, window: &Arc<Window>, term: &Id) -> Result<Reply, Problem> {
        let t = self.get(term)?;
        let mut s = lock(&t.shown);
        let mut from = s.text.len().saturating_sub(KEEP);
        if s.at > (s.text.len() - from) as u64 {
            // It begins somewhere in the middle, maybe halfway a colour. So at a new line, if there is one nearby.
            while !s.text.is_char_boundary(from) {
                from += 1;
            }
            let line = s.text[from..].find('\n').filter(|i| *i < 16 << 10);
            from += line.map_or(0, |i| i + 1);
        }
        let (at, data) = (s.at, s.text[from..].to_string());
        s.watching.retain(|w| !Arc::ptr_eq(&w.window, window));
        s.watching.push(Watching {
            window: window.clone(),
            sent: at,
            drawn: at,
            heard: Instant::now(),
        });
        // What still waits for it is in the text already.
        window.forget(|c| matches!(c, Change::TermOutput { term: t, .. } if t == term));
        Ok(Reply::TermText {
            at: at - data.len() as u64,
            data,
        })
    }

    /// What the terminals of this task show, for its agent. Only called for a step that was allowed.
    pub fn read(e: &Engine, task: &Id) -> Result<String, Problem> {
        let t = e.hub.task(task).ok_or_else(gone)?;
        // The keys can be others than when the terminal opened.
        if let Some(project) = &e.hub.project(&t.project) {
            task::hide_env(e, project, &t.chat)?;
        }
        let mut all: Vec<Arc<Term>> = lock(&e.terms.all).values().cloned().collect();
        all.retain(|t| t.is_of(task) && t.agent.is_none());
        all.sort_by_key(|t| {
            let i = lock(&t.info);
            (i.began.clone(), i.id.clone())
        });
        if all.is_empty() {
            return Err(problem(
                "No terminal is open in this chat. Only the user can open one.",
                None,
            ));
        }
        let (each, several) = (TOLD / all.len(), all.len() > 1);
        let one = |(n, t): (usize, &Arc<Term>)| {
            let info = lock(&t.info).clone();
            let output = {
                let s = lock(&t.shown);
                let mut from = s.text.len().saturating_sub(READ);
                while !s.text.is_char_boundary(from) {
                    from += 1;
                }
                // Never halfway a colour.
                let line = s.text[from..].find('\n').filter(|_| from > 0);
                s.text[from + line.map_or(0, |i| i + 1)..].to_string()
            };
            // Once more for a value that colours stood in, or that is new since it was written.
            let output = e.store.hidden(&t.chat, &output);
            let shows = plain(&output, (info.cols, info.rows));
            let shows = e.store.hidden(&t.chat, &shows);
            let state = match (info.alive, info.code) {
                (true, _) => String::new(),
                (false, Some(code)) => format!(", ended with code {code}"),
                (false, None) => ", ended".into(),
            };
            let name = match several {
                true => format!("Terminal {}, {}{state}", n + 1, info.shell),
                false => format!("{}{state}", info.shell),
            };
            format!("[{name}]\n{}", end(&shows, each))
        };
        let all: Vec<String> = all.iter().enumerate().map(one).collect();
        Ok(all.join("\n\n"))
    }

    pub fn ack(&self, window: &Arc<Window>, term: &Id, at: u64) -> Result<Reply, Problem> {
        let t = self.get(term)?;
        {
            let mut s = lock(&t.shown);
            let same = |w: &&mut Watching| Arc::ptr_eq(&w.window, window);
            let Some(w) = s.watching.iter_mut().find(same) else {
                return Err(problem("This window doesn't show the terminal.", None));
            };
            (w.drawn, w.heard) = (w.drawn.max(at.min(w.sent)), Instant::now());
            s.send(term);
        }
        t.acked.notify_one();
        Ok(Reply::Done)
    }

    /// The reply comes once the shell has it. What comes first goes first.
    pub fn input(&self, term: &Id, data: String, to: Asker) {
        let t = match self.get(term) {
            Ok(t) => t,
            Err(p) => return to.reply(Err(p)),
        };
        if !lock(&t.info).alive {
            return to.reply(Err(problem("This terminal has ended.", None)));
        }
        if let Err(back) = t.input.send((data.into_bytes(), to)) {
            back.0.1.reply(Err(gone()));
        }
    }

    pub fn resize(&self, e: &Engine, term: &Id, cols: u16, rows: u16) -> Result<Reply, Problem> {
        let size = (cols.clamp(1, pty::MOST), rows.clamp(1, pty::MOST));
        let all = lock(&self.all);
        let t = all.get(term).ok_or_else(gone)?;
        let mut i = lock(&t.info);
        if (i.cols, i.rows) != size {
            t.pty.resize(size.0, size.1);
            (i.cols, i.rows) = size;
            e.hub.change(Change::Term { term: i.clone() });
        }
        Ok(Reply::Done)
    }

    pub fn close(&self, e: &Engine, term: &Id) -> Result<Reply, Problem> {
        match self.end(e, |i| i.id == *term) {
            0 => Err(gone()),
            _ => Ok(Reply::Done),
        }
    }

    /// The task is deleted or its project was taken out, so its terminals end.
    pub fn close_task(&self, e: &Engine, task: &Id) {
        self.end(e, |i| i.task == *task);
    }

    pub fn close_all(&self, e: &Engine) {
        self.end(e, |_| true);
    }

    /// Ends these shells with everything they started, and says how many there were.
    fn end(&self, e: &Engine, which: impl Fn(&TermInfo) -> bool) -> usize {
        let mut all = lock(&self.all);
        let ids: Vec<Id> = all
            .iter()
            .filter(|(_, t)| which(&lock(&t.info)))
            .map(|(id, _)| id.clone())
            .collect();
        for t in ids.iter().filter_map(|id| all.remove(id)) {
            // The thread that waits for the shell closes the console after this.
            match t.agent {
                Some(_) => leaves(t.pty.clone()),
                None => t.pty.end(),
            }
            lock(&t.shown).watching.clear();
            t.acked.notify_one();
            let i = lock(&t.info).clone();
            lock(&self.wrote).insert(i.task);
            e.hub.change(Change::TermGone { id: i.id });
        }
        ids.len()
    }

    pub fn window_gone(&self, window: &Arc<Window>) {
        for t in lock(&self.all).values() {
            let mut s = lock(&t.shown);
            s.watching.retain(|w| !Arc::ptr_eq(&w.window, window));
            t.acked.notify_one();
        }
    }

    /// A shell lives, so the engine stays, also when no window looks.
    pub fn alive(&self) -> bool {
        lock(&self.all).values().any(|t| lock(&t.info).alive)
    }

    /// The task of a terminal in which a program runs, not only a shell that waits for the user, and whether it's the agent's.
    pub fn working(&self) -> Option<(Id, bool)> {
        let all = lock(&self.all);
        let t = all.values().find(|t| t.works())?;
        Some((lock(&t.info).task.clone(), t.agent.is_some()))
    }

    /// If a terminal can have changed files of this task since the last time somebody asked.
    pub fn may_have_written(&self, task: &Id) -> bool {
        let wrote = lock(&self.wrote).remove(task);
        wrote || lock(&self.all).values().any(|t| t.is_of(task) && t.works())
    }
}

impl Term {
    fn is_of(&self, task: &Id) -> bool {
        lock(&self.info).task == *task
    }

    fn works(&self) -> bool {
        lock(&self.info).alive && (self.agent.is_some() || self.pty.programs().len() > 1)
    }

    /// Reads, writes and waits, each on a thread of its own because they block, until the shell is gone.
    fn run(
        self: Arc<Self>,
        e: &Arc<Engine>,
        mut output: pty::Reader,
        mut input: pty::Writer,
        mut types: tokio::sync::mpsc::UnboundedReceiver<(Vec<u8>, Asker)>,
    ) {
        // Small, so a shell that writes a lot waits here and nothing piles up.
        let (says, mut heard) = channel::<Says>(4);
        std::thread::spawn(move || {
            while let Some((bytes, to)) = types.blocking_recv() {
                to.reply(match input.write_all(&bytes) {
                    Ok(()) => Ok(Reply::Done),
                    Err(_) => Err(gone()),
                });
            }
        });
        let reads = says.clone();
        std::thread::spawn(move || {
            let (mut room, mut carry) = (vec![0u8; 16 << 10], Vec::new());
            while let Ok(n @ 1..) = output.read(&mut room) {
                carry.extend_from_slice(&room[..n]);
                let text = utf8(&mut carry);
                if !text.is_empty() && reads.blocking_send(Says::Out(text)).is_err() {
                    break;
                }
            }
        });
        let (pty, agents) = (self.pty.clone(), self.agent.is_some());
        std::thread::spawn(move || {
            let code = pty.wait();
            // What it left running has no terminal anymore.
            pty.end();
            // Windows says that they end before they are gone, and our agent may only begin after the last one.
            let began = Instant::now();
            while agents && began.elapsed() < SAVES && !pty.programs().is_empty() {
                std::thread::sleep(Duration::from_millis(10));
            }
            let _ = says.blocking_send(Says::Exit(code));
            // What it wrote last still comes, and then the output ends.
            pty.hang_up();
        });
        let e = e.clone();
        tokio::spawn(async move {
            let (id, task) = {
                let i = lock(&self.info);
                (i.id.clone(), i.task.clone())
            };
            // The end of the output that can be the beginning of a value from `.env`.
            let mut unsure = String::new();
            let (mut new, mut ended) = (false, None);
            loop {
                // One or two characters are nearly always just typing, which has to show at once.
                let wait = match unsure.len() {
                    0 if new => STILL,
                    0 => Duration::MAX,
                    1..3 => Duration::from_millis(20),
                    _ => Duration::from_millis(150),
                };
                let text = match timeout(wait, heard.recv()).await {
                    Ok(Some(Says::Out(text))) => {
                        new = self.agent.is_some();
                        unsure.push_str(&text);
                        e.store.hidden_live(&self.chat, &mut unsure)
                    }
                    Ok(Some(Says::Exit(code))) => {
                        ended = code;
                        self.ended(&e, &id, code);
                        String::new()
                    }
                    Ok(None) => break,
                    Err(_) if unsure.is_empty() => {
                        new = false;
                        self.tell(Heard::Still);
                        continue;
                    }
                    Err(_) => e.store.hidden(&self.chat, &std::mem::take(&mut unsure)),
                };
                lock(&e.terms.wrote).insert(task.clone());
                Trees::touched(&e, &task);
                self.show(&id, text).await;
            }
            let last = e.store.hidden(&self.chat, &unsure);
            self.show(&id, last).await;
            self.tell(Heard::Over(ended));
        });
    }

    fn tell(&self, what: Heard) {
        if let Some(to) = &self.agent {
            let _ = to.send(what);
        }
    }

    fn ended(&self, e: &Engine, id: &Id, code: Option<i32>) {
        // Held until the windows know it, or one that is just closed would come back.
        let all = lock(&e.terms.all);
        let mut i = lock(&self.info);
        (i.alive, i.code) = (false, code);
        if all.contains_key(id) {
            e.hub.change(Change::Term { term: i.clone() });
        }
    }

    /// Keeps it, sends it to the windows, and waits while one that draws is far behind. Then the shell waits too.
    async fn show(&self, id: &Id, text: String) {
        if text.is_empty() {
            return;
        }
        lock(&self.shown).add(id, &text);
        loop {
            let left = lock(&self.shown).behind();
            let Some(left) = left else { return };
            let _ = timeout(left, self.acked.notified()).await;
        }
    }
}

impl Shown {
    fn add(&mut self, id: &Id, text: &str) {
        for w in &mut self.watching {
            if w.drawn == self.at {
                w.heard = Instant::now();
            }
        }
        self.at += text.len() as u64;
        self.text.push_str(text);
        // Not every time: it moves the whole text.
        if self.text.len() > 2 * KEEP {
            let mut cut = self.text.len() - KEEP;
            while !self.text.is_char_boundary(cut) {
                cut += 1;
            }
            self.text.drain(..cut);
        }
        self.send(id);
    }

    /// Each window gets what it lacks, as far as it draws.
    fn send(&mut self, id: &Id) {
        let first = self.at - self.text.len() as u64;
        for w in &mut self.watching {
            if w.sent < first {
                // What isn't kept anymore is lost for it, and the next `at` says so. First it draws what it has.
                if w.drawn < w.sent {
                    continue;
                }
                (w.sent, w.drawn) = (first, first);
            }
            let room = UNDRAWN.saturating_sub(w.sent - w.drawn);
            if w.sent == self.at || room == 0 {
                continue;
            }
            let from = (w.sent - first) as usize;
            let mut to = self.text.len().min(from + room as usize);
            while !self.text.is_char_boundary(to) {
                to -= 1;
            }
            if to == from {
                continue;
            }
            w.sent = first + to as u64;
            w.window.change(Change::TermOutput {
                term: id.clone(),
                at: first + from as u64,
                data: self.text[from..to].into(),
            });
        }
    }

    /// How long to wait for a window that doesn't have everything yet. None: go on.
    fn behind(&self) -> Option<Duration> {
        let waits = self.watching.iter().filter(|w| w.sent < self.at);
        waits
            .filter_map(|w| PATIENCE.checked_sub(w.heard.elapsed()))
            .filter(|left| !left.is_zero())
            .max()
    }
}

/// Its terminal closes, as when the user closes the window of one, and it saves what it has. What is still there after a
/// moment ends by force.
fn leaves(pty: Arc<Pty>) {
    let closes = pty.clone();
    // Windows can wait here until the program is gone.
    std::thread::spawn(move || closes.leave());
    std::thread::spawn(move || {
        let began = Instant::now();
        while began.elapsed() < SAVES && !pty.programs().is_empty() {
            std::thread::sleep(Duration::from_millis(50));
        }
        pty.end();
    });
}

/// The last lines, at most this many signs of them.
fn end(text: &str, most: usize) -> String {
    let count = text.chars().count();
    if count <= most {
        return match text.is_empty() {
            true => "It shows nothing.".into(),
            false => text.into(),
        };
    }
    let from = text.char_indices().nth(count - most).map_or(0, |(i, _)| i);
    let from = text[from..].find('\n').map_or(from, |i| from + i + 1);
    format!("(What came before this is left out.)\n{}", &text[from..])
}

/// The text of the bytes so far. A character that isn't whole yet waits for the rest.
fn utf8(carry: &mut Vec<u8>) -> String {
    let good = match std::str::from_utf8(carry) {
        Err(e) if e.error_len().is_none() => e.valid_up_to(),
        _ => carry.len(),
    };
    String::from_utf8_lossy(&carry.drain(..good).collect::<Vec<_>>()).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_character_cut_in_two_waits_for_its_rest() {
        let mut carry = "aé".as_bytes()[..2].to_vec();
        assert_eq!(utf8(&mut carry), "a");
        carry.extend_from_slice(&"é".as_bytes()[1..]);
        assert_eq!(utf8(&mut carry), "é");
        carry.extend_from_slice(b"a\xffb\xc3");
        assert_eq!(utf8(&mut carry), "a\u{fffd}b\u{fffd}");
        assert!(carry.is_empty());
    }

    #[test]
    fn an_agent_gets_the_last_whole_lines() {
        assert_eq!(end("a\nb", 3), "a\nb");
        assert_eq!(end("", 3), "It shows nothing.");
        assert_eq!(
            end("first\nsecond\nlast", 8),
            "(What came before this is left out.)\nlast"
        );
        assert!(end(&"é".repeat(9), 4).ends_with("\néééé"));
    }

    #[test]
    fn output_is_kept_and_sent_only_as_far_as_a_window_draws() {
        let (id, window) = (Id::from("t"), Arc::new(Window::default()));
        let mut s = Shown::default();
        s.watching.push(Watching {
            window: window.clone(),
            sent: 0,
            drawn: 0,
            heard: Instant::now(),
        });
        let line = "é".repeat(8 << 10);
        for _ in 0..1000 {
            s.add(&id, &line);
        }
        assert_eq!(s.at, 16_384_000);
        assert!((KEEP..=2 * KEEP).contains(&s.text.len()));
        assert_eq!(s.watching[0].sent, UNDRAWN);
        assert!(s.behind().is_some(), "the shell waits for it");
        s.watching[0].heard -= PATIENCE;
        assert!(s.behind().is_none(), "but not forever");
        // It draws again: the rest begins where the kept text begins.
        s.watching[0].drawn = UNDRAWN;
        s.send(&id);
        let first = s.at - s.text.len() as u64;
        assert_eq!(s.watching[0].sent, first + UNDRAWN);
    }
}
