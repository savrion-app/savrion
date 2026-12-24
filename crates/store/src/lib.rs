//! Chat files and their index. See docs/PARTS.md.
//!
//! In the folder of the store:
//! - `list.jsonl`: projects and tasks. The last line about a thing counts. Written again without the old lines when those
//!   can hold a secret: when the values of `.env` files come in, and when a message leaves the queue.
//! - `chats/<chat>/events.jsonl`: one event per line. Only grows.
//! - `chats/<chat>/out/*.zst`: long output, compressed.
//! - `index.db`: where each event stands in its file. Throw it away and it's made again.
//! - `words.db`: which words were said where. Throw it away and it's made again. See `words.rs`.
//! - `lock`: open in the one engine that uses this folder.
//!
//! A saved line is with Windows before `append` returns, so a crash of the engine loses nothing. Against a power cut the
//! file also has to be flushed to the disk, which takes milliseconds. That happens for lines nobody can make again: what
//! the user and the agent said, answers, snapshots, merges and the end of a turn. Steps in between go along with the next
//! of those, because a flush covers the whole file.

mod hide;
mod lines;
mod words;

use anyhow::{Context, Result, anyhow, bail};
use lines::Lines;
use protocol::{Body, Event, Id, Project, Setting, Task, Time};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::Value;
use std::collections::{BTreeSet, HashMap, VecDeque};
use std::fs::{self, File, TryLockError};
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
pub use words::Said;
use words::Words;

/// Of the lines in the files.
const V: u32 = 1;
/// Of the tables in the index. Another number means: make it again.
const INDEX: i64 = 1;
/// Chat files that stay open at most, apart from those in use at that moment. The one used longest ago is closed first;
/// opening it again is cheap. Without this, every chat that was opened kept its file open until the engine ended.
pub const OPEN_CHATS: usize = 64;

/// What the engine knows of a task and the window doesn't see.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Extra {
    /// The agent's own number of the chat.
    pub session: Option<String>,
    pub copy: PathBuf,
    /// The commit the task began with.
    pub start: String,
    pub turn: u32,
    /// Requests to remove messages that may already have reached the agent.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub removing: Vec<Id>,
    /// After a worker panic, only an explicit retry can replay this chat's message.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interrupted_chat: Option<Id>,
    /// After a move to another agent: the handover and the file with notes, sent along with the next message.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub handover: Option<(String, PathBuf)>,
    /// Old route until the matching agent.moved line is durable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pending_handoff: Option<Box<PendingHandoff>>,
    /// Its work is in the project. The next message begins with the newest code, and what changes is counted from there.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub merged: bool,
    /// How much it might decide before Plan first. An approved plan goes on with that.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before_plan: Option<Setting>,
    /// It was brought over from a file of Claude Code or Codex.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub old: Option<Old>,
    /// How to start the programs in `Task::programs` again.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub programs: Vec<Recipe>,
    /// The agent goes on from this place in its own chat and forgets the rest, as soon as it starts: the chat, and its own
    /// number of the place.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cut: Option<(String, String)>,
    /// The newest place that the agent told of in its own chat, and if all that it said is in there. See `Body::Point`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<(String, bool)>,
    /// What belongs to `Task::kept`, in the same order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub kept: Vec<Kept>,
    /// The chat is back already, and the files aren't yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub going: Option<Going>,
    /// A few bits of a hash of the words and files that `Task::send` came with. None: an older version, or a hidden value was
    /// in the words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub said: Option<u16>,
    /// Messages of the last 30 days that the user took out of the queue. Their numbers never send them again.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub gone: Vec<Id>,
}

/// Only the destination. The handover text itself lives in the masked chat line.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PendingHandoff {
    pub seq: u64,
    pub agent: protocol::AgentKind,
    pub account: Id,
    pub model: Option<String>,
    pub effort: Option<protocol::Effort>,
    pub file: PathBuf,
}

/// How a task was when the user went back from there.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Kept {
    /// Its chat.
    pub id: Id,
    pub session: Option<String>,
    pub cut: Option<(String, String)>,
    #[serde(default)]
    pub at: Option<(String, bool)>,
    pub turn: u32,
    pub handover: Option<(String, PathBuf)>,
    pub old: Option<Old>,
    pub agent: protocol::AgentKind,
    #[serde(default)]
    pub account: Id,
    pub model: Option<String>,
    pub effort: Option<protocol::Effort>,
    pub context: Option<protocol::Context>,
    pub queue: Vec<protocol::Queued>,
    /// The files just before they went back. None: they stayed.
    pub commit: Option<String>,
}

/// Files that still have to go back. After a crash that goes on.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Going {
    /// The moment they go back to. None: only the line is left to write.
    pub from: Option<String>,
    /// The line that the chat gets after it.
    pub line: Body,
    /// Only these files go back. None: all of them.
    #[serde(default)]
    pub files: Option<Vec<String>>,
}

/// How a program was started that an agent left running.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Recipe {
    /// Its `Program::id`.
    pub id: String,
    pub ports: Vec<u16>,
    pub exe: PathBuf,
    /// The whole command line.
    pub line: String,
    pub folder: PathBuf,
    pub env: Vec<(String, String)>,
}

impl Extra {
    /// It came from another program, and didn't go on here yet. Then that program still has the chat itself.
    pub fn is_old(&self) -> bool {
        self.old.as_ref().is_some_and(|o| self.session.as_ref() == Some(&o.session))
    }
}

/// A text without the values of `env`. See [`Store::hide`].
pub fn without(text: &str, env: &str) -> String {
    hide::text(text, &hide::values(env))
}

/// The file of another program that a chat came from. Only ever read.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Old {
    pub file: PathBuf,
    /// What its program calls it. `Extra::session` becomes another one as soon as the chat goes on here.
    pub session: String,
    /// The folder it worked in.
    pub cwd: String,
    /// Its size and last change when it was listed.
    pub size: u64,
    pub modified: u64,
    /// The size and last change of what is in our own file. None: only its title is here until now.
    #[serde(default)]
    pub read: Option<(u64, u64)>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[allow(clippy::large_enum_variant)] // lives for one line at a time
enum Item {
    Project(Project),
    Task {
        task: Task,
        extra: Extra,
        // Older engines treat a queued first message as ready when the user types again.
        // Store a scheduled draft separately, after the usual masking of text and paths.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        scheduled: Vec<protocol::Queued>,
    },
    DropProject(Id),
    DropTask(Id),
    /// A task that `placed` is about. Savrion 0.1.1 would drop what makes it one and then merge into the wrong branch. It
    /// doesn't know this row, so it keeps it as it is and doesn't show the task.
    Placed {
        task: Task,
        extra: Extra,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        scheduled: Vec<protocol::Queued>,
    },
    /// Only for such a row, and `DropTask` only for the other kind. Savrion 0.1.1 writes the rows that it doesn't know
    /// first, so an old one needs its own end or it would come back.
    DropPlaced(Id),
}

/// It runs on another computer, or it began at another branch than usual. Savrion 0.1.1 doesn't have these in its list.
pub fn placed(task: &Task) -> bool {
    task.spot.is_some() || task.from.is_some()
}

#[derive(Serialize, Deserialize)]
struct Row {
    v: u32,
    #[serde(flatten)]
    item: Item,
}

struct List {
    path: PathBuf,
    /// None: something went wrong, and it has to be opened again.
    lines: Option<Lines>,
    /// Lines of a newer version, or broken ones. We leave them alone.
    strange: Vec<u8>,
    projects: Vec<Project>,
    tasks: Vec<(Task, Extra)>,
    /// Tasks for `Item::Placed` whose last row is still an ordinary one, from before that kind was there.
    before: Vec<Id>,
}

#[derive(Default)]
struct Chat {
    /// None: not opened yet, or something went wrong and it has to be opened again.
    lines: Option<Lines>,
    seq: u64,
    hidden: Vec<(String, String)>,
    masks_ready: bool,
}

pub struct Store {
    dir: PathBuf,
    list: Mutex<List>,
    chats: Mutex<HashMap<Id, Arc<Mutex<Chat>>>>,
    /// The chats whose file is open, the one used longest ago first. Locked after a chat, never before one.
    open: Mutex<VecDeque<Id>>,
    index: Mutex<Connection>,
    words: Mutex<Words>,
    /// Chats with something new that was said.
    said: Mutex<BTreeSet<Id>>,
    /// Chats whose last number `tasks_now` took from the index or the list, without a look at their file. With the
    /// length and number the index had for it then: while its file stays closed, only the length needs a look.
    unchecked: Mutex<HashMap<Id, Option<(u64, u64)>>>,
    _lock: File,
}

// Small lists are quicker to read directly. Only large Windows rebuilds
// benefit from extra concurrent file opens. The queue stays at four files.
fn index_readers(count: usize) -> usize {
    if count < 128 {
        1
    } else if cfg!(windows) && count >= 1024 {
        8
    } else {
        4
    }
}

/// Threads for `check_all`. Fewer than for a rebuild at the start: the window starts at the same time, and an opened
/// chat must not wait long for the index.
fn check_threads(count: usize) -> usize {
    if count < 128 { 1 } else { 4 }
}

impl Store {
    /// Only one engine can have a folder open. A second one gets an error.
    pub fn open(dir: &Path) -> Result<Store> {
        fs::create_dir_all(dir.join("chats")).with_context(|| format!("can't make {}", dir.display()))?;
        let lock = File::create(dir.join("lock"))?;
        // Windows can take a moment to let go of the lock of an engine that was just killed.
        let began = Instant::now();
        while let Err(e) = lock.try_lock() {
            match e {
                TryLockError::WouldBlock if began.elapsed() < Duration::from_secs(3) => {
                    std::thread::sleep(Duration::from_millis(20))
                }
                TryLockError::WouldBlock => bail!("another engine already uses {}", dir.display()),
                TryLockError::Error(e) => return Err(e.into()),
            }
        }
        Ok(Store {
            dir: dir.to_path_buf(),
            list: Mutex::new(List::open(&dir.join("list.jsonl"))?),
            chats: Mutex::default(),
            open: Mutex::default(),
            index: Mutex::new(open_index(dir).or_else(|_| new_index(dir))?),
            words: Mutex::new(Words::open(dir)?),
            said: Mutex::default(),
            unchecked: Mutex::default(),
            _lock: lock,
        })
    }

    /// Adds `seq` and `at`, writes the line, and only then returns. Never rewrites a line.
    pub fn append(&self, task: &Id, chat: &Id, turn: u32, helper: Option<Id>, body: Body) -> Result<Event> {
        self.append_at(task, chat, turn, helper, body, now())
    }

    /// For what happened at another moment than now.
    pub fn append_at(
        &self,
        task: &Id,
        chat: &Id,
        turn: u32,
        helper: Option<Id>,
        body: Body,
        at: Time,
    ) -> Result<Event> {
        let cell = self.chat(chat)?;
        let mut c = held(&cell);
        self.load(chat, &mut c, true)?;
        let flush = matters(&body);
        let body = hidden(&body, &c.hidden).unwrap_or_else(|| left_out(&body));
        let event = Event { v: V, seq: c.seq + 1, at, task: task.clone(), chat: chat.clone(), turn, helper, body };
        let line = serde_json::to_vec(&event)?;
        let lines = c.lines.as_mut().context("the chat file isn't open")?;
        let from = lines.len;
        if let Err(e) = lines.append(line, flush) {
            c.lines = None;
            return Err(e.context("can't save to the chat file"));
        }
        let to = lines.len;
        c.seq = event.seq;
        // The file is what counts. If this fails, the next read brings the index up to date.
        let _ = add_to_index(&mut held(&self.index), chat, event.seq, from, to);
        if matches!(event.body, Body::User { .. } | Body::Agent { .. }) {
            held(&self.said).insert(chat.clone());
        }
        Ok(event)
    }

    /// Puts a whole chat in the place of what is there, all of it or nothing, with the times that it has. `env`: as in
    /// [`Store::hide`], only for these lines. `cut` gives the part of an output that is worth showing when it's long.
    /// The reply is the number of the last event.
    pub fn fill(
        &self,
        task: &Id,
        chat: &Id,
        env: &str,
        all: Vec<(Time, u32, Body)>,
        cut: impl Fn(&protocol::Step, &str) -> Option<String>,
    ) -> Result<u64> {
        let cell = self.chat(chat)?;
        let mut c = held(&cell);
        self.written(chat);
        let values = hide::values(env);
        let path = self.events(chat);
        let dir = path.parent().context("no folder")?;
        let out = dir.join("out");
        if out.exists() {
            fs::remove_dir_all(&out)?;
        }
        fs::create_dir_all(dir)?;
        let new = path.with_extension("new");
        let mut to = std::io::BufWriter::new(File::create(&new)?);
        let mut seq = 0;
        for (at, turn, mut body) in all {
            seq += 1;
            if let Body::StepDone { step, output: Some(text), full, .. } = &mut body
                && let Some(part) = cut(step, text)
            {
                // Without a flush: what is lost in a power cut is read again from the file it came from.
                let name = format!("{seq}-0.zst");
                fs::create_dir_all(&out)?;
                fs::write(out.join(&name), zstd::encode_all(hide::text(text, &values).as_bytes(), 3)?)?;
                (*text, *full) = (part, Some(name));
            }
            let body = hidden(&body, &values).unwrap_or_else(|| left_out(&body));
            let event = Event { v: V, seq, at, task: task.clone(), chat: chat.clone(), turn, helper: None, body };
            serde_json::to_writer(&mut to, &event)?;
            to.write_all(b"\n")?;
        }
        to.into_inner().map_err(|e| e.into_error())?.sync_data()?;
        c.lines = None;
        computer::rename(&new, &path)?;
        {
            // The old places are wrong now, and a file of the same length would hide that. Read here, because the next
            // start would read all of them at once.
            let mut index = held(&self.index);
            index.execute("DELETE FROM lines WHERE n = (SELECT n FROM chats WHERE chat = ?)", [chat])?;
            index.execute("DELETE FROM chats WHERE chat = ?", [chat])?;
            catch_up(&mut index, chat, &mut Lines::open(&path)?, false)?;
        }
        let mut words = held(&self.words);
        words.forget(chat)?;
        words.learn(chat)?;
        c.seq = seq;
        Ok(seq)
    }

    /// Brings what Search knows of this chat up to date.
    pub fn learn(&self, chat: &Id) -> Result<()> {
        file_name(chat)?;
        held(&self.words).learn(chat)
    }

    /// A new chat with the first events of another one, until and with `upto`. That one stays as it is. All of it or
    /// nothing. The reply is the last number.
    pub fn branch(&self, from: &Id, to: &Id, upto: u64) -> Result<u64> {
        let cell = self.chat(from)?;
        let mut c = held(&cell);
        let dir = self.events(to).parent().context("no folder")?.to_path_buf();
        self.written(to);
        if dir.exists() {
            fs::remove_dir_all(&dir)?;
        }
        fs::create_dir_all(dir.join("out"))?;
        let (mut end, mut last) = (0, 0);
        if upto > 0 && self.load(from, &mut c, false)? {
            let lines = c.lines.as_mut().context("the chat file isn't open")?;
            let mut index = held(&self.index);
            catch_up(&mut index, from, lines, false)?;
            let (n, ..) = known(&index, from)?.context("the index lost a chat")?;
            let place = "SELECT seq, end FROM lines WHERE n = ? AND seq <= ? ORDER BY seq DESC LIMIT 1";
            let found = index.query_row(place, params![n, upto], |r| Ok((r.get::<_, u64>(0)?, r.get::<_, u64>(1)?)));
            (last, end) = found.optional()?.unwrap_or_default();
        }
        let path = self.events(to);
        let new = path.with_extension("new");
        let mut f = File::create(&new)?;
        if end > 0 {
            std::io::copy(&mut File::open(self.events(from))?.take(end), &mut f)?;
        }
        f.sync_data()?;
        drop(f);
        // Long output never changes, so both chats can have the same file. Where that can't be it's copied.
        for f in fs::read_dir(self.events(from).with_file_name("out")).into_iter().flatten().flatten() {
            let name = f.file_name();
            // It's named after the event that it belongs to.
            let of = name.to_string_lossy().split('-').next().and_then(|n| n.parse::<u64>().ok());
            if of.is_some_and(|n| n <= last) {
                let goal = dir.join("out").join(&name);
                fs::hard_link(f.path(), &goal).or_else(|_| fs::copy(f.path(), &goal).map(drop))?;
            }
        }
        computer::rename(&new, &path)?;
        let hidden = c.hidden.clone();
        drop(c);
        held(&*self.chat(to)?).hidden = hidden;
        held(&self.said).insert(to.clone());
        Ok(last)
    }

    /// What was said with these words, the newest first. See [`Words::search`].
    pub fn search(&self, text: &str, limit: usize, each: usize, wanted: impl Fn(&Id) -> bool) -> Result<Vec<Said>> {
        let new = std::mem::take(&mut *held(&self.said));
        let mut words = held(&self.words);
        for chat in new {
            words.learn(&chat)?;
        }
        words.search(text, limit, each, wanted)
    }

    /// At most `limit` events before `before` (none: the newest), oldest first, and if there are older ones.
    pub fn read(&self, chat: &Id, before: Option<u64>, limit: u32) -> Result<(Vec<Event>, bool)> {
        let cell = self.chat(chat)?;
        let mut c = held(&cell);
        if !self.load(chat, &mut c, false)? {
            return Ok((Vec::new(), false));
        }
        let lines = c.lines.as_mut().context("the chat file isn't open")?;
        let mut index = held(&self.index);
        match page(&mut index, chat, lines, before, limit) {
            Ok(page) => Ok(page),
            Err(_) => {
                renew(&mut index, &self.dir)?;
                page(&mut index, chat, lines, before, limit)
            }
        }
    }

    /// Long output. Gives back the name for `StepDone::full`.
    pub fn put_output(&self, chat: &Id, text: &str) -> Result<String> {
        let cell = self.chat(chat)?;
        let mut c = held(&cell);
        self.load(chat, &mut c, true)?;
        let packed = zstd::encode_all(hide::text(text, &c.hidden).as_bytes(), 3)?;
        let dir = self.dir.join("chats").join(chat).join("out");
        fs::create_dir_all(&dir)?;
        let mut n = 0;
        loop {
            let name = format!("{}-{n}.zst", c.seq + 1);
            match File::create_new(dir.join(&name)) {
                Ok(mut f) => {
                    f.write_all(&packed)?;
                    f.sync_data()?;
                    return Ok(name);
                }
                Err(e) if e.kind() == ErrorKind::AlreadyExists => n += 1,
                Err(e) => return Err(e.into()),
            }
        }
    }

    pub fn output(&self, chat: &Id, name: &str) -> Result<String> {
        file_name(chat)?;
        // The name comes from the window, so it must not lead anywhere else.
        file_name(name.strip_suffix(".zst").unwrap_or(""))?;
        let packed = fs::read(self.dir.join("chats").join(chat).join("out").join(name))?;
        Ok(String::from_utf8_lossy(&zstd::decode_all(&packed[..])?).into_owned())
    }

    /// From now on the values in `env`, the text of one or more `.env` files, are taken out of everything this chat
    /// saves, and out of what the list of tasks already has of it. Call it again after a restart: the values themselves
    /// are never saved. `hide.rs` says which values count.
    pub fn hide(&self, chat: &Id, env: &str) -> Result<()> {
        let values = hide::values(env);
        {
            let cell = self.chat(chat)?;
            let mut c = held(&cell);
            c.hidden = values.clone();
            c.masks_ready = true;
        }
        if values.is_empty() {
            return Ok(());
        }
        let mut list = held(&self.list);
        // A new task has nothing on disk to rewrite yet.
        if !list.tasks.iter().any(|(t, _)| t.chat == *chat) {
            return Ok(());
        }
        list.tasks.iter_mut().filter(|(t, _)| t.chat == *chat).for_each(|(t, _)| hide_task(t, &values));
        list.write_again()
    }

    /// False after a restart, until the project's values have been checked, even if none are found.
    pub fn masks_ready(&self, chat: &Id) -> bool {
        self.chat(chat).is_ok_and(|c| held(&c).masks_ready)
    }

    /// A text without the values of [`Store::hide`], for what is shown but not saved.
    pub fn hidden(&self, chat: &Id, text: &str) -> String {
        self.chat(chat).map_or_else(|_| String::new(), |c| hide::text(text, &held(&c).hidden))
    }

    /// Takes out of `text`, which is still being written, what can be shown now, without those values. What stays in there
    /// could be the beginning of one.
    pub fn hidden_live(&self, chat: &Id, text: &mut String) -> String {
        let Ok(cell) = self.chat(chat) else { return String::new() };
        let c = held(&cell);
        let rest = text.split_off(hide::sure(text, &c.hidden));
        hide::text(&std::mem::replace(text, rest), &c.hidden)
    }

    pub fn projects(&self) -> Result<Vec<Project>> {
        Ok(held(&self.list).projects.clone())
    }

    pub fn put_project(&self, p: &Project) -> Result<()> {
        let mut list = held(&self.list);
        if list.projects.contains(p) {
            return Ok(());
        }
        list.put(Item::Project(p.clone()))
    }

    /// Only takes it out of the list. Its tasks and chats stay.
    pub fn drop_project(&self, id: &Id) -> Result<()> {
        held(&self.list).put(Item::DropProject(id.clone()))
    }

    /// `Task::seq` is always the last event that is really in the chat file, also when the engine crashed before it could
    /// save the task. That can mean reading every chat, and before any chat is open it holds all of them meanwhile: the
    /// engine uses `tasks_now` and `listed`.
    pub fn tasks(&self) -> Result<Vec<(Task, Extra)>> {
        let mut tasks = held(&self.list).tasks.clone();
        // Rebuild only before any chat has been handed out. Keep the map closed
        // to writers while reading files, then use normal per-chat checks below.
        if tasks.len() > 1 {
            let chats = held(&self.chats);
            if chats.is_empty() {
                let _ = self.rebuild_empty_index(&tasks);
            }
        }
        for (t, _) in &mut tasks {
            // One broken chat must not take the other tasks along.
            if let Ok(seq) = self.seq(&t.chat) {
                t.seq = seq;
            }
        }
        Ok(tasks)
    }

    /// Like `tasks`, without opening or even looking at a chat file, so it takes the same time for 5 or 5,000 chats.
    /// `Task::seq` comes from the index, or from the list for a chat the index doesn't know, as when it was thrown away.
    /// That is right unless the engine stopped between saving an event and the index or the list. Until `check` or
    /// `check_all` has looked at the file of a chat, use its number only to show it.
    pub fn tasks_now(&self) -> Result<Vec<(Task, Extra)>> {
        let mut tasks = self.listed();
        // A broken index only means that all numbers come from the list.
        let known = last_numbers(&held(&self.index)).unwrap_or_default();
        let mut unchecked = held(&self.unchecked);
        for (t, _) in &mut tasks {
            let known = known.get(&t.chat).copied();
            if let Some((_, seq)) = known {
                t.seq = t.seq.max(seq);
            }
            unchecked.insert(t.chat.clone(), known);
        }
        Ok(tasks)
    }

    /// The tasks as the list has them, for what needs neither the chats nor `Task::seq`. Reads no file.
    pub fn listed(&self) -> Vec<(Task, Extra)> {
        held(&self.list).tasks.clone()
    }

    /// Brings the index of a chat from `tasks_now` up to date with its file. `found` gets the number of the last event
    /// while nothing else can write to the chat, so a number given out there stays true until the next event. False: the
    /// chat was checked already, and `found` isn't called; the `found` of that check has returned by then, so what it
    /// changed can be read.
    pub fn check(&self, chat: &Id, found: impl FnOnce(u64)) -> Result<bool> {
        if !held(&self.unchecked).contains_key(chat) {
            return Ok(false);
        }
        let cell = self.chat(chat)?;
        let mut c = held(&cell);
        // Another thread may have checked it while this one waited.
        let Some(known) = held(&self.unchecked).get(chat).copied() else {
            return Ok(false);
        };
        // Its file wasn't opened since `tasks_now`, so it is as the index said if the length is: no wait for the index,
        // which an opened chat needs.
        let seq = match known {
            Some((len, seq)) if c.lines.is_none() && fs::metadata(self.events(chat)).is_ok_and(|m| m.len() == len) => {
                Ok(seq)
            }
            _ => self.seq_of(chat, &mut c),
        };
        // Only after `found`, or a check that waits for nothing could read what `found` hasn't changed yet. Also after
        // an error: the next try is when the chat opens, as before.
        if let Ok(seq) = seq {
            found(seq);
        }
        held(&self.unchecked).remove(chat);
        seq.map(|_| true)
    }

    /// `check` for each of these chats, in this order, on a few threads of their own: opening a file can take
    /// milliseconds on Windows. The engine works on while this goes on, and opening one of these chats checks it first.
    /// `begin` runs first on each thread, as to give it a low priority.
    pub fn check_all(&self, chats: &[Id], found: impl Fn(&Id, u64) + Sync, begin: impl Fn() + Sync) {
        let next = AtomicUsize::new(0);
        let work = || {
            begin();
            while let Some(chat) = chats.get(next.fetch_add(1, Ordering::Relaxed)) {
                // One broken chat must not stop the others.
                let _ = self.check(chat, |seq| found(chat, seq));
            }
        };
        std::thread::scope(|scope| {
            for _ in 0..check_threads(chats.len()) {
                // Without a thread there is nothing to do but wait for the next start, or the chat to open.
                let _ = std::thread::Builder::new().spawn_scoped(scope, work);
            }
        });
    }

    /// Chats that `check` didn't look at yet.
    pub fn unchecked(&self) -> usize {
        held(&self.unchecked).len()
    }

    pub fn unchecked_chat(&self, chat: &Id) -> bool {
        held(&self.unchecked).contains_key(chat)
    }

    // The index is disposable. If a batch fails, the regular seq path retries
    // each chat independently, including any interrupted last writes.
    fn rebuild_empty_index(&self, tasks: &[(Task, Extra)]) -> Result<()> {
        let mut db = held(&self.index);
        if db.query_row("SELECT EXISTS(SELECT 1 FROM chats)", [], |r| r.get::<_, bool>(0))? {
            return Ok(());
        }
        // File opens can block for several milliseconds apiece on Windows.
        // Overlap those waits on large rebuilds, keeping just one database writer.
        let open = |(task, _): &(Task, Extra)| {
            file_name(&task.chat).ok()?;
            Lines::complete(&self.events(&task.chat)).ok().flatten().map(|lines| (task.chat.clone(), lines))
        };
        let mut write = |files: &mut dyn Iterator<Item = (Id, Lines)>| -> Result<()> {
            let mut files = files.peekable();
            while files.peek().is_some() {
                let tx = db.transaction()?;
                for (chat, mut lines) in files.by_ref().take(128) {
                    index_lines(&tx, &chat, &mut lines, false)?;
                }
                tx.commit()?;
            }
            Ok(())
        };
        let readers = index_readers(tasks.len());
        if readers == 1 {
            return write(&mut tasks.iter().filter_map(open));
        }
        std::thread::scope(|scope| {
            let (send, receive) = std::sync::mpsc::sync_channel(4);
            for group in tasks.chunks(tasks.len().div_ceil(readers)) {
                let send = send.clone();
                std::thread::Builder::new().spawn_scoped(scope, move || {
                    for file in group.iter().filter_map(open) {
                        if send.send(file).is_err() {
                            break;
                        }
                    }
                })?;
            }
            drop(send);
            write(&mut receive.into_iter())
        })
    }

    /// Cheap when nothing but `seq` changed: then nothing is written.
    ///
    /// Values of `.env` files are also hidden in the queue. So after a restart a message that still waits has
    /// `[hidden: NAME]` in their place. Until then the engine has the real text in memory.
    pub fn put_task(&self, t: &Task, x: &Extra) -> Result<()> {
        let mut task = shown_only(t);
        // A chat id that can't be a folder name, as from a damaged list, has no chat and no values to hide. Its task can
        // still be saved: one such row must not stop the engine.
        let cell = self.chat(&t.chat).ok();
        // First the list and then the values, or `hide` could write the list just before this old text gets in.
        let mut list = held(&self.list);
        if let Some(cell) = &cell {
            hide_task(&mut task, &held(cell).hidden);
        }
        let mut read = false;
        if let Some((old, extra)) = list.tasks.iter_mut().find(|(o, _)| o.id == t.id) {
            old.seq = t.seq;
            if *old == task && extra == x {
                return Ok(());
            }
            read = old.queue.iter().any(|q| !task.queue.iter().any(|n| n.id == q.id));
        }
        list.put_tasks(vec![(task, x.clone())])?;
        if read {
            // The task itself is safe already. If this fails, the next message tries it again.
            let _ = list.write_again();
        }
        Ok(())
    }

    /// Many tasks at once, with one flush for all of them.
    pub fn put_tasks(&self, tasks: &[(Task, Extra)]) -> Result<()> {
        let mut list = held(&self.list);
        list.put_tasks(tasks.iter().map(|(task, extra)| (shown_only(task), extra.clone())).collect())
    }

    /// Only takes it out of the list. The chat stays on disk, so a deleted task can come back.
    pub fn drop_task(&self, id: &Id) -> Result<()> {
        let mut list = held(&self.list);
        let drop = if list.has_placed(id) == Some(true) { Item::DropPlaced } else { Item::DropTask };
        list.put(drop(id.clone()))
    }

    /// The chat and its output, for good.
    pub fn drop_chat(&self, chat: &Id) -> Result<()> {
        let cell = self.chat(chat)?;
        // The file has to be closed first. An empty chat also clears its lines in the index.
        held(&cell).lines = None;
        held(&self.open).retain(|c| c != chat);
        held(&self.chats).remove(chat);
        held(&self.unchecked).remove(chat);
        let dir = self.dir.join("chats").join(chat);
        if dir.exists() {
            fs::remove_dir_all(dir)?;
        }
        let index = held(&self.index);
        index.execute("DELETE FROM lines WHERE n = (SELECT n FROM chats WHERE chat = ?)", [chat])?;
        index.execute("DELETE FROM chats WHERE chat = ?", [chat])?;
        held(&self.words).forget(chat)
    }

    /// Closes the file of a chat, as for a task that was deleted or archived. What it knows stays, and the next read or
    /// write opens the file again.
    pub fn close(&self, chat: &Id) {
        let Ok(cell) = self.chat(chat) else { return };
        held(&cell).lines = None;
        held(&self.open).retain(|c| c != chat);
    }

    /// How many chat files are open now.
    pub fn open_chats(&self) -> usize {
        let cells: Vec<_> = held(&self.chats).values().cloned().collect();
        cells.iter().filter(|c| held(c).lines.is_some()).count()
    }

    /// This chat, whose file is open, was used now. Closes the files of others that are over [`OPEN_CHATS`]. Call it
    /// with the chat locked: a chat that is locked by someone else is in use and stays open.
    fn used(&self, chat: &Id) {
        let mut open = held(&self.open);
        match open.iter().rposition(|c| c == chat) {
            Some(i) if i + 1 == open.len() => return,
            Some(i) => drop(open.remove(i)),
            None => {}
        }
        open.push_back(chat.clone());
        let mut i = 0;
        // The last one is this chat itself.
        while open.len() > OPEN_CHATS && i + 1 < open.len() {
            let cell = held(&self.chats).get(&open[i]).cloned();
            let closed = match cell.as_deref().map(Mutex::try_lock) {
                None => true,
                Some(Ok(mut c)) => {
                    c.lines = None;
                    true
                }
                Some(Err(std::sync::TryLockError::Poisoned(p))) => {
                    p.into_inner().lines = None;
                    true
                }
                Some(Err(std::sync::TryLockError::WouldBlock)) => false,
            };
            if closed {
                open.remove(i);
            } else {
                i += 1;
            }
        }
    }

    fn chat(&self, chat: &Id) -> Result<Arc<Mutex<Chat>>> {
        file_name(chat)?;
        Ok(held(&self.chats).entry(chat.clone()).or_default().clone())
    }

    fn events(&self, chat: &Id) -> PathBuf {
        self.dir.join("chats").join(chat).join("events.jsonl")
    }

    /// Opens the file, repairs its end and brings the index up to date. False: there is no such chat yet.
    fn load(&self, chat: &Id, c: &mut Chat, make: bool) -> Result<bool> {
        if c.lines.is_some() {
            self.used(chat);
            return Ok(true);
        }
        let path = self.events(chat);
        if !make && !path.exists() {
            return Ok(false);
        }
        fs::create_dir_all(path.parent().context("no folder")?)?;
        self.written(chat);
        let mut lines = Lines::open(&path)?;
        let mut index = held(&self.index);
        c.seq = match catch_up(&mut index, chat, &mut lines, true) {
            Ok(seq) => seq,
            Err(_) => {
                renew(&mut index, &self.dir)?;
                catch_up(&mut index, chat, &mut lines, true)?
            }
        };
        c.lines = Some(lines);
        self.used(chat);
        Ok(true)
    }

    /// What the index said of this chat at the start doesn't count any more: its file is opened or written. Call it with
    /// the chat locked.
    fn written(&self, chat: &Id) {
        if let Some(known) = held(&self.unchecked).get_mut(chat) {
            *known = None;
        }
    }

    /// The last event of a chat, without opening its file when the index already knows all of it.
    fn seq(&self, chat: &Id) -> Result<u64> {
        let cell = self.chat(chat)?;
        let mut c = held(&cell);
        self.seq_of(chat, &mut c)
    }

    fn seq_of(&self, chat: &Id, c: &mut Chat) -> Result<u64> {
        if c.lines.is_none() {
            let len = fs::metadata(self.events(chat)).map_or(0, |m| m.len());
            if let Ok(Some((_, known, seq))) = known(&held(&self.index), chat)
                && known == len
            {
                return Ok(seq);
            }
            // Keep the chat lock while indexing, but do not keep thousands of writers
            // open after a rebuild. A torn tail or damaged index takes the repair path.
            if let Some(mut lines) = Lines::complete(&self.events(chat))?
                && let Ok(seq) = catch_up(&mut held(&self.index), chat, &mut lines, true)
            {
                return Ok(seq);
            }
            self.load(chat, c, false)?;
        }
        Ok(c.seq)
    }
}

impl Item {
    fn task(mut task: Task, extra: Extra) -> Self {
        let scheduled = task.queue.extract_if(.., |q| q.schedule.is_some()).collect();
        if placed(&task) { Self::Placed { task, extra, scheduled } } else { Self::Task { task, extra, scheduled } }
    }
}

impl List {
    fn open(path: &Path) -> Result<List> {
        let mut lines = Lines::open(path)?;
        // Apply each row as it arrives. Keeping old versions until the end of
        // the scan costs memory, and searching the list per row is quadratic.
        let mut positions = HashMap::new();
        let mut list = List {
            path: path.into(),
            lines: None,
            strange: Vec::new(),
            projects: Vec::new(),
            tasks: Vec::new(),
            before: Vec::new(),
        };
        let (mut all, mut strange) = (0, 0);
        lines.scan(0, |_, line| {
            all += 1;
            match serde_json::from_slice::<Row>(line) {
                Ok(row) => list.take(row.item, Some(&mut positions)),
                Err(_) => {
                    strange += 1;
                    list.strange.extend_from_slice(line)
                }
            }
            Ok(())
        })?;
        let len = lines.len;
        list.lines = Some(lines);
        drop(positions);
        // Most lines are old states by now. Without success we simply go on with the long file. Counted in lines: writing
        // all tasks only to measure them took longer than reading them.
        let fresh = list.projects.len() + list.tasks.len() + strange;
        if !list.before.is_empty() || (len > 1 << 20 && all > 4 * fresh) {
            let _ = list.write_again();
        }
        Ok(list)
    }

    /// The file without the lines that don't count any more.
    fn fresh(&self) -> Result<Vec<u8>> {
        let mut fresh = self.strange.clone();
        let projects = self.projects.iter().cloned().map(Item::Project);
        let tasks = self.tasks.iter().cloned().map(|(task, extra)| Item::task(task, extra));
        for item in projects.chain(tasks) {
            serde_json::to_writer(&mut fresh, &Row { v: V, item })?;
            fresh.push(b'\n');
        }
        Ok(fresh)
    }

    /// The old file stays until the new one is safe on disk.
    fn write_again(&mut self) -> Result<()> {
        let new = self.path.with_extension("new");
        let mut f = File::create(&new)?;
        f.write_all(&self.fresh()?)?;
        f.sync_all()?;
        drop(f);
        // Windows doesn't replace a file that is open.
        self.lines = None;
        computer::rename(&new, &self.path).context("can't write the list of tasks again")?;
        self.before.clear();
        Ok(())
    }

    /// Flushed every time: there are few of these, and they hold queued messages and the number to go on with.
    fn put(&mut self, item: Item) -> Result<()> {
        self.put_all(vec![item])
    }

    fn put_tasks(&mut self, tasks: Vec<(Task, Extra)>) -> Result<()> {
        let mut items = vec![];
        for (task, extra) in tasks {
            // The old row of the other kind ends after the new one is there, so a crash in between loses nothing.
            let (id, was, is) = (task.id.clone(), self.has_placed(&task.id), placed(&task));
            items.push(Item::task(task, extra));
            match (was, is) {
                (Some(false), true) => items.push(Item::DropTask(id)),
                (Some(true), false) => items.push(Item::DropPlaced(id)),
                _ => {}
            }
        }
        self.put_all(items)
    }

    /// Whether the last row of this task is an `Item::Placed`. None: there is no such task.
    fn has_placed(&self, id: &Id) -> Option<bool> {
        let (task, _) = self.tasks.iter().find(|(t, _)| t.id == *id)?;
        Some(placed(task) && !self.before.contains(id))
    }

    fn put_all(&mut self, items: Vec<Item>) -> Result<()> {
        let rows: Vec<Row> = items.into_iter().map(|item| Row { v: V, item }).collect();
        let mut lines = match self.lines.take() {
            Some(lines) => lines,
            None => Lines::open(&self.path)?,
        };
        for (i, row) in rows.iter().enumerate() {
            let last = i + 1 == rows.len();
            lines.append(serde_json::to_vec(row)?, last).context("can't save the list of tasks")?;
        }
        self.lines = Some(lines);
        rows.into_iter().for_each(|row| self.take(row.item, None));
        Ok(())
    }

    fn take(&mut self, item: Item, positions: Option<&mut HashMap<Id, usize>>) {
        let own_row = matches!(item, Item::Placed { .. } | Item::DropPlaced(_));
        match item {
            Item::Project(p) => match self.projects.iter_mut().find(|o| o.id == p.id) {
                Some(old) => *old = p,
                None => self.projects.push(p),
            },
            Item::Task { mut task, extra, scheduled } | Item::Placed { mut task, extra, scheduled } => {
                self.before.retain(|id| *id != task.id);
                if !own_row && placed(&task) {
                    self.before.push(task.id.clone());
                }
                if !scheduled.is_empty() {
                    task.queue.splice(..0, scheduled);
                }
                let old = match positions {
                    Some(by_id) => {
                        let next = self.tasks.len();
                        let index = *by_id.entry(task.id.clone()).or_insert(next);
                        self.tasks.get_mut(index)
                    }
                    None => self.tasks.iter_mut().find(|(o, _)| o.id == task.id),
                };
                match old {
                    Some(slot) => *slot = (task, extra),
                    None => self.tasks.push((task, extra)),
                }
            }
            Item::DropProject(id) => self.projects.retain(|p| p.id != id),
            Item::DropTask(id) | Item::DropPlaced(id) => {
                if self.has_placed(&id) != Some(own_row) {
                    return;
                }
                self.tasks.retain(|(t, _)| t.id != id);
                self.before.retain(|b| *b != id);
                if let Some(by_id) = positions
                    && let Some(removed) = by_id.remove(&id)
                {
                    for index in by_id.values_mut() {
                        if *index > removed {
                            *index -= 1;
                        }
                    }
                }
            }
        }
    }
}

// ---------- the index

fn open_index(dir: &Path) -> Result<Connection> {
    let db = Connection::open(dir.join("index.db"))?;
    db.pragma_update(None, "journal_mode", "wal")?;
    // After a power cut the index can lag behind the files, and then it catches up. It can't break.
    db.pragma_update(None, "synchronous", "normal")?;
    match db.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))? {
        INDEX => Ok(db),
        0 => make_tables(db),
        v => bail!("index of version {v}"),
    }
}

fn make_tables(db: Connection) -> Result<Connection> {
    db.execute_batch(&format!(
        "BEGIN;
         CREATE TABLE chats(n INTEGER PRIMARY KEY, chat TEXT UNIQUE NOT NULL, len INTEGER NOT NULL, seq INTEGER NOT NULL);
         CREATE TABLE lines(n INTEGER, seq INTEGER, pos INTEGER NOT NULL, end INTEGER NOT NULL, PRIMARY KEY(n, seq)) WITHOUT ROWID;
         PRAGMA user_version = {INDEX};
         COMMIT;"
    ))?;
    Ok(db)
}

/// Throws the index away. If even that fails it lives in memory: slower to start, but every chat still works.
fn new_index(dir: &Path) -> Result<Connection> {
    for name in ["index.db", "index.db-wal", "index.db-shm"] {
        let _ = fs::remove_file(dir.join(name));
    }
    if !dir.join("index.db").exists()
        && let Ok(db) = open_index(dir)
    {
        return Ok(db);
    }
    make_tables(Connection::open_in_memory()?)
}

fn renew(index: &mut Connection, dir: &Path) -> Result<()> {
    // Windows can't delete a file that is still open.
    *index = Connection::open_in_memory()?;
    *index = new_index(dir)?;
    Ok(())
}

/// The last number of each chat the index knows. One query instead of one for each chat.
/// Length and last number of each chat in the index.
fn last_numbers(db: &Connection) -> Result<HashMap<Id, (u64, u64)>> {
    let mut q = db.prepare("SELECT chat, len, seq FROM chats")?;
    let rows = q.query_map([], |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?))))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

fn known(db: &Connection, chat: &Id) -> Result<Option<(i64, u64, u64)>> {
    let mut q = db.prepare_cached("SELECT n, len, seq FROM chats WHERE chat = ?")?;
    Ok(q.query_row([chat], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).optional()?)
}

fn add_to_index(db: &mut Connection, chat: &Id, seq: u64, from: u64, to: u64) -> Result<()> {
    let tx = db.transaction()?;
    let same = tx
        .prepare_cached("UPDATE chats SET len = ?, seq = ? WHERE chat = ? AND len = ?")?
        .execute(params![to, seq, chat, from])?;
    if same == 1 {
        tx.prepare_cached("INSERT INTO lines SELECT n, ?, ?, ? FROM chats WHERE chat = ?")?
            .execute(params![seq, from, to, chat])?;
    }
    Ok(tx.commit()?)
}

/// Reads the lines the index doesn't know yet. With `check` it first looks if the index is really about this file.
/// Gives back the last `seq`.
fn catch_up(db: &mut Connection, chat: &Id, lines: &mut Lines, check: bool) -> Result<u64> {
    let tx = db.transaction()?;
    let seq = index_lines(&tx, chat, lines, check)?;
    tx.commit()?;
    Ok(seq)
}

fn index_lines(tx: &Connection, chat: &Id, lines: &mut Lines, check: bool) -> Result<u64> {
    tx.execute("INSERT OR IGNORE INTO chats(chat, len, seq) VALUES(?, 0, 0)", [chat])?;
    let (n, mut len, mut seq) = known(tx, chat)?.context("the index lost a chat")?;
    if len > lines.len || (check && len > 0 && !last_line_fits(tx, n, len, lines)?) {
        tx.execute("DELETE FROM lines WHERE n = ?", [n])?;
        (len, seq) = (0, 0);
    }
    if len < lines.len {
        #[derive(Deserialize)]
        struct Seq {
            seq: u64,
        }
        {
            let mut add = tx.prepare_cached("INSERT INTO lines VALUES(?, ?, ?, ?)")?;
            lines.scan(len, |pos, line| {
                // A broken line still gets a number, so that the ones around it can be read.
                let own = serde_json::from_slice::<Seq>(line).map_or(0, |s| s.seq);
                seq = if (seq + 1..1 << 53).contains(&own) { own } else { seq + 1 };
                add.execute(params![n, seq, pos, pos + line.len() as u64])?;
                Ok(())
            })?;
        }
        tx.execute("UPDATE chats SET len = ?, seq = ? WHERE n = ?", params![lines.len, seq, n])?;
    }
    Ok(seq)
}

fn last_line_fits(db: &Connection, n: i64, len: u64, lines: &mut Lines) -> Result<bool> {
    let last = db
        .query_row("SELECT seq, pos, end FROM lines WHERE n = ? ORDER BY seq DESC LIMIT 1", [n], |r| {
            Ok((r.get::<_, u64>(0)?, r.get::<_, u64>(1)?, r.get::<_, u64>(2)?))
        })
        .optional()?;
    let Some((seq, pos, end)) = last.filter(|l| l.2 == len && l.1 < l.2) else {
        return Ok(false);
    };
    // With the byte before it, to see that a line really starts there.
    let from = pos.saturating_sub(1);
    let bytes = lines.read(from, end)?;
    let line = if pos == 0 { Some(&bytes[..]) } else { bytes.strip_prefix(b"\n") };
    Ok(line.is_some_and(|l| one_line(l) && serde_json::from_slice::<Value>(l).is_ok_and(|v| v["seq"] == seq)))
}

fn one_line(bytes: &[u8]) -> bool {
    bytes.iter().position(|b| *b == b'\n') == Some(bytes.len().wrapping_sub(1))
}

fn page(
    db: &mut Connection,
    chat: &Id,
    lines: &mut Lines,
    before: Option<u64>,
    limit: u32,
) -> Result<(Vec<Event>, bool)> {
    catch_up(db, chat, lines, false)?;
    let Some((n, ..)) = known(db, chat)? else {
        return Ok((Vec::new(), false));
    };
    let before = before.map_or(i64::MAX, |b| i64::try_from(b).unwrap_or(i64::MAX));
    let mut q =
        db.prepare_cached("SELECT seq, pos, end FROM lines WHERE n = ? AND seq < ? ORDER BY seq DESC LIMIT ?")?;
    let rows = q.query_map(params![n, before, i64::from(limit) + 1], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
    let mut rows: Vec<(u64, u64, u64)> = rows.collect::<rusqlite::Result<_>>()?;
    let more = rows.len() > limit as usize;
    rows.truncate(limit as usize);
    rows.reverse();
    let (Some(first), Some(last)) = (rows.first(), rows.last()) else {
        return Ok((Vec::new(), more));
    };
    let start = first.1;
    let bytes = lines.read(start, last.2)?;
    let events = rows.iter().map(|(seq, pos, end)| {
        let line = bytes.get((pos - start) as usize..(end - start) as usize).filter(|l| one_line(l));
        Ok(event(line.ok_or_else(|| anyhow!("the index doesn't fit the file"))?, *seq, chat))
    });
    Ok((events.collect::<Result<_>>()?, more))
}

/// A line of a newer version, or a broken one, becomes `unknown`. It never stops the chat from opening.
fn event(line: &[u8], seq: u64, chat: &Id) -> Event {
    if let Ok(e) = serde_json::from_slice::<Event>(line) {
        // A chat that began as a part of another one has the lines of that one.
        return Event { seq, chat: chat.clone(), ..e };
    }
    let raw =
        serde_json::from_slice(line).unwrap_or_else(|_| Value::String(String::from_utf8_lossy(line).into_owned()));
    let text = |key: &str| raw[key].as_str().map(String::from);
    Event {
        v: raw["v"].as_u64().unwrap_or(0) as u32,
        seq,
        at: text("at").unwrap_or_default(),
        task: text("task").unwrap_or_default(),
        chat: chat.clone(),
        turn: raw["turn"].as_u64().unwrap_or(0) as u32,
        helper: text("helper"),
        body: Body::Unknown { raw },
    }
}

// ---------- small things

/// See the top of this file.
fn matters(body: &Body) -> bool {
    match body {
        Body::TurnStarted {}
        | Body::Thinking { .. }
        | Body::StepStarted { .. }
        | Body::StepAllowed { .. }
        | Body::Waits { .. }
        | Body::StepDone { .. }
        | Body::Pictures { step: Some(_), .. }
        | Body::CheckStarted { .. }
        | Body::SetupStarted { .. }
        | Body::SetupDone { .. }
        | Body::HelperStarted { .. }
        | Body::HelperInfo { .. }
        | Body::HelperDone { .. }
        | Body::Usage { .. }
        | Body::PlanLimit { .. }
        | Body::ContextSize { .. }
        | Body::Compacted {}
        | Body::Compacting {}
        | Body::ConnectionWaiting { .. }
        | Body::Todo { .. }
        | Body::Point { .. }
        | Body::Unknown { .. } => false,
        Body::TurnDone { .. }
        | Body::TurnStopped { .. }
        | Body::TurnFailed { .. }
        | Body::User { .. }
        | Body::Agent { .. }
        | Body::Asked { .. }
        | Body::Answered { .. }
        | Body::StepRescued { .. }
        | Body::Made { .. }
        | Body::StepUnkept { .. }
        | Body::Expired { .. }
        | Body::Unsent { .. }
        | Body::Pictures { step: None, .. }
        | Body::Note { .. }
        | Body::Reopened { .. }
        | Body::Snapshot { .. }
        | Body::SettingChanged { .. }
        | Body::Moved { .. }
        | Body::Back { .. }
        | Body::Branched { .. }
        | Body::WentOn {}
        | Body::Placed { .. }
        | Body::Undone { .. }
        | Body::Committed { .. }
        | Body::CheckDone { .. }
        | Body::MergeWaiting { .. }
        | Body::MergeUndone {}
        | Body::MergeStopped { .. }
        | Body::MergeDone { .. } => true,
    }
}

/// None: it can't be read back without its secrets. Then it must not be saved as it was.
fn hidden<T: Clone + Serialize + DeserializeOwned>(thing: &T, values: &[(String, String)]) -> Option<T> {
    if values.is_empty() {
        return Some(thing.clone());
    }
    let mut json = serde_json::to_value(thing).ok()?;
    hide::json(&mut json, values, true);
    serde_json::from_value(json).ok()
}

/// Stands in the chat for an event that can't be saved without its secrets. Only its type is ours for sure.
fn left_out(body: &Body) -> Body {
    let kind = serde_json::to_value(body).ok().and_then(|v| v.get("type").cloned());
    let why = "Left out, because Savrion couldn't take the secrets of your .env files out of it.";
    Body::Unknown { raw: serde_json::json!({ "type": kind, "text": why }) }
}

/// Without what is only shown and looked at again after a start: what is open in the user's folder, and how far a copy is
/// behind. A stale branch name after a restart would say something that isn't true.
fn shown_only(t: &Task) -> Task {
    Task { head: None, behind: None, ..t.clone() }
}

fn hide_task(t: &mut Task, values: &[(String, String)]) {
    t.title = hide::text(&t.title, values);
    // Without it the task still works, and the chat has the same question.
    t.question = t.question.take().and_then(|q| hidden(&q, values));
    if let Some(p) = &mut t.problem {
        p.text = hide::text(&p.text, values);
        p.detail = p.detail.take().map(|d| hide::text(&d, values));
    }
    for q in &mut t.queue {
        q.text = hide::text(&q.text, values);
        q.files.iter_mut().for_each(|f| *f = hide::text(f, values));
    }
}

/// Ids become names of folders, so nothing in them may lead somewhere else.
fn file_name(id: &str) -> Result<()> {
    let fine = |b: u8| b.is_ascii_alphanumeric() || b == b'-' || b == b'_';
    if id.is_empty() || id.len() > 64 || !id.bytes().all(fine) {
        bail!("not a valid id: {id:?}");
    }
    Ok(())
}

/// A thread that panicked doesn't make the data wrong: every change is written first and remembered after.
fn held<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The time of this moment, as the protocol wants it.
pub fn now() -> Time {
    let t = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    let (s, ms) = (t.as_secs(), t.subsec_millis());
    // Days to a date, from Howard Hinnant's "chrono-Compatible Low-Level Date Algorithms".
    let z = s / 86400 + 719_468;
    let (era, doe) = (z / 146_097, z % 146_097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (d, m) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
    let y = yoe + era * 400 + u64::from(m <= 2);
    let (h, min, sec) = (s / 3600 % 24, s / 60 % 60, s % 60);
    format!("{y:04}-{m:02}-{d:02}T{h:02}:{min:02}:{sec:02}.{ms:03}Z")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn index_readers_are_bounded_and_only_scale_for_large_rebuilds() {
        for n in [0, 1, 127] {
            assert_eq!(index_readers(n), 1);
        }
        for n in [128, 256, 1023] {
            assert_eq!(index_readers(n), 4);
        }
        for n in [1024, 5000, usize::MAX] {
            assert_eq!(index_readers(n), if cfg!(windows) { 8 } else { 4 });
        }
    }

    /// No type of today gets here. A new one with a fixed word in a field that `hide::OURS` doesn't know would.
    #[test]
    fn what_cannot_be_hidden_is_not_saved_as_it_was() {
        #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
        enum Word {
            Abcdefgh1,
        }
        #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
        struct New {
            word: Word,
            text: String,
        }
        let thing = New { word: Word::Abcdefgh1, text: "sk_live_REVIEW0002".into() };
        assert_eq!(hidden(&thing, &hide::values("A_KEY=Abcdefgh1\nB_KEY=sk_live_REVIEW0002")), None);
        let body = Body::Agent { id: "m".into(), text: thing.text };
        let Body::Unknown { raw } = left_out(&body) else { panic!() };
        assert_eq!(raw["type"], "message.agent");
        assert!(!raw.to_string().contains("sk_live"));
    }
}
