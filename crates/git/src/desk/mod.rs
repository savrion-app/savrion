//! Tasks that work in the user's own folder, with nothing in between. Here Savrion knows what was in every file, and which
//! task changed what. In the folder of the engine:
//!
//! - `desks/<key>/store.git`: the bytes of files. Never the user's own Git. `worth.rs` says what is kept.
//! - `desks/<key>/table`: every file of the folder as it was at the last look.
//! - `desks/<key>/log`: one line for each thing that happened. A line is there or it isn't, also after a crash.
//! - `desks/<key>/steps`: when each task did something that can change files.
//! - `tasks/<task>.desk`: the folder a task works in.
//! - `aside/<task>`, or `.savrion-aside` on another drive: what a task was about to delete and nobody had a copy of.
//!
//! The only writing in the user's folder is an Undo, in `undo.rs` and `aside.rs`. The user's list of staged files is only touched by
//! `commit.rs`, when they ask for a commit. Their stash, branches and history never are.

mod aside;
mod blend;
pub(crate) mod book;
#[cfg(test)]
mod book_speed;
#[cfg(test)]
mod book_tests;
mod cleans;
mod clock;
#[cfg(test)]
mod clock_tests;
mod commit;
#[cfg(test)]
mod crash_tests;
mod homes;
mod look;
mod names;
mod ready;
mod send;
mod shelf;
mod steps;
mod store;
mod sum;
mod undo;
mod worth;

use crate::run::Hold;
use crate::tree::{self, Tree};
use crate::{Git, file_name, other, plain_path, text_file};
use book::{Book, Line, One, Side, Why};
use names::{Stamp, stamp};
use protocol::{AlsoChanged, FileChange, FileState, Id, LeftAlone, Problem};
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

pub use aside::{Held, held_delete_in, held_in};
pub use commit::{Committed, Draft};
pub(crate) use look::online;
use look::outside;
pub use shelf::Awake;
pub(crate) use shelf::Shelf;
pub use undo::Put;
pub use worth::{Rescued, matching};

/// A folder where tasks work directly. `key`: the project, or the task itself for a chat without one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Desk {
    pub key: Id,
    pub top: PathBuf,
}

/// What one task did in the folder.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Did {
    pub files: Vec<FileChange>,
    /// Names exactly these changes. For [`Git::desk_diff`] and [`Git::desk_commit`].
    pub state: String,
    pub no_undo: Vec<LeftAlone>,
    pub also: Vec<AlsoChanged>,
}

/// One folder, while nobody else in Savrion can work on it.
struct Room<'a> {
    git: &'a Git,
    top: PathBuf,
    dir: PathBuf,
    hold: Hold,
    book: Book,
    excludes: Option<String>,
    /// What differs now is what we did ourselves.
    ours: bool,
    /// How long a look may read files that nobody touched. None: as `store.rs` says.
    part: Option<std::time::Duration>,
    /// A look found something to read or to write down.
    read: bool,
    /// Copies in our store that can't be used now, as far as we looked, and why.
    bad: RefCell<HashMap<String, &'static str>>,
    key: Id,
    #[cfg(test)]
    pretend: crash_tests::Pretend,
}

/// Its list goes back to memory while the room is still ours, so the next one finds what is on the disk.
impl Drop for Room<'_> {
    fn drop(&mut self) {
        self.git.shelf.put(&self.key, std::mem::take(&mut self.book));
    }
}

/// What one task did to one file, oldest first. Pieces that follow on each other are one.
#[derive(Default)]
struct Net {
    parts: Vec<(Side, Side)>,
    /// As in [`One`].
    maybe: bool,
    ran: bool,
    out: bool,
    program: bool,
    cut: bool,
}

impl Git {
    /// From now on this task works in that folder. Changes nothing there.
    pub fn sit(&self, desk: &Desk, task: &Id) -> Result<(), Problem> {
        file_name(task)?;
        let top = plain_path(&desk.top)?;
        if self.data.starts_with(&top) {
            let text = "Savrion keeps its own files somewhere in this folder. Choose a smaller folder.";
            return Err(other(text, self.data.display()));
        }
        let json = serde_json::to_string(desk).map_err(|e| other("Savrion can't save the task.", e))?;
        text_file(&self.desk_file(task), &json)
    }

    /// The task doesn't work there anymore. What it did stays in the log, so it still isn't taken for someone else's.
    pub fn stand(&self, task: &Id) -> Result<(), Problem> {
        file_name(task)?;
        match std::fs::remove_file(self.desk_file(task)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(other("The task can't leave its folder.", e)),
            _ => Ok(()),
        }
    }

    /// Where a task works directly. None: it has a copy, or nothing yet.
    pub fn desk(&self, task: &Id) -> Option<Desk> {
        file_name(task).ok()?;
        serde_json::from_slice(&std::fs::read(self.desk_file(task)).ok()?).ok()
    }

    /// A step of a task begins that can change files. `only`: the files it named, from the top with `/`. Empty: any. Call it
    /// before the step can do anything. It's quick and waits for nobody.
    pub fn desk_begin(&self, desk: &Desk, task: &Id, step: &str, only: &[String]) -> Result<(), Problem> {
        file_name(&desk.key)?;
        steps::add(&self.desk_dir(&desk.key), &steps::begin(task, step, only, &[]))
    }

    /// The same for a command, which can change any file. `names`: the ones it names itself, with a `/` at the end for all in
    /// a folder. What else changes while it runs can be the user's, and then [`Did`] says `maybe`.
    pub fn desk_begin_command(&self, desk: &Desk, task: &Id, step: &str, names: &[String]) -> Result<(), Problem> {
        file_name(&desk.key)?;
        steps::add(&self.desk_dir(&desk.key), &steps::begin(task, step, &[], names))
    }

    /// Before [`Git::desk_begin`] of an edit: keeps what is in these files now, so that the last thing the user typed in them
    /// is never taken for the task's.
    pub fn desk_before(&self, desk: &Desk, files: &[String]) -> Result<(), Problem> {
        self.room(desk)?.note(None, files)
    }

    /// That step is over. What is in the files it named is written down at once, before anyone else changes them.
    pub fn desk_end(&self, desk: &Desk, task: &Id, step: &str, files: &[String]) -> Result<(), Problem> {
        file_name(&desk.key)?;
        let dir = self.desk_dir(&desk.key);
        // Before anything here waits: how the step left its files. What is different later is of somebody else.
        let left: Vec<Option<Stamp>> = files.iter().map(|f| stamp(&desk.top.join(f)).ok().flatten()).collect();
        steps::add(&dir, &steps::end(task, step, false))?;
        let at = book::now();
        if !files.is_empty() {
            return self.room(desk)?.note(Some(look::Ended { task, left: &left, at }), files);
        }
        // Of a command only the files it names: a look at the whole folder after each one takes too long in a large project.
        let mut names = steps::names(&steps::read(&dir), task, step);
        names.retain(|n| !outside(n) && desk.top.join(n).is_file());
        match names.is_empty() {
            true => Ok(()),
            false => self.room(desk)?.note_named(&names),
        }
    }

    /// The agent of this task is gone, so none of its steps goes on. `crashed`: nobody knows since when.
    pub fn desk_over(&self, desk: &Desk, task: &Id, crashed: bool) -> Result<(), Problem> {
        file_name(&desk.key)?;
        let dir = self.desk_dir(&desk.key);
        for id in steps::open(&steps::read(&dir), task) {
            steps::add(&dir, &steps::end(task, &id, crashed))?;
        }
        Ok(())
    }

    /// Looks at the whole folder, and writes down what changed and by whom. `task`: a moment this task can go back to; the
    /// answer names it. Reads only files that changed, and never one that is only online.
    pub fn desk_look(&self, desk: &Desk, task: Option<&Id>) -> Result<String, Problem> {
        let mut room = self.room(desk)?;
        room.look(task)
    }

    /// What this task changed since `from`, one of its moments. None: since it began. Call [`Git::desk_look`] first.
    pub fn desk_did(&self, desk: &Desk, task: &Id, from: Option<&str>) -> Result<Did, Problem> {
        let room = self.room(desk)?;
        room.did(task, from)
    }

    /// The change of one file as `git diff` shows it. `state` comes from [`Git::desk_did`].
    pub fn desk_diff(&self, desk: &Desk, state: &str, file: &str) -> Result<String, Problem> {
        let hex = state.len() == 80 && state.bytes().all(|b| b.is_ascii_hexdigit());
        if !hex {
            return Err(other("These changes don't exist.", state));
        }
        let room = self.room(desk)?;
        let (was, now) = state.split_at(40);
        let (tree, names) = (room.tree(), [file.to_string()]);
        let renamed = ["diff-tree", "-r", "-z", "-M", "--diff-filter=R", "--raw", was, now];
        let renamed = tree.look().args(renamed).list()?;
        let names = names.map(|n| to_tree(&n));
        let old = renamed.chunks_exact(3).find(|c| c[2] == names[0]).map(|c| c[1].clone());
        let show = ["diff-tree", "-p", "-r", "-M", "--no-color", "--no-ext-diff", "--no-textconv", was, now, "--"];
        let run = tree.run().env("GIT_LITERAL_PATHSPECS", "1").set("core.quotePath", "false");
        let text = run.args(show).args(names.into_iter().chain(old)).ok()?;
        // The bytes of the folder, so on Windows often with the line ends of Windows.
        Ok(String::from_utf8_lossy(&text).replace("\r\n", "\n"))
    }

    /// If another task changed one of these files too.
    pub fn desk_shared(&self, desk: &Desk, task: &Id, files: &[String]) -> Result<bool, Problem> {
        if files.is_empty() {
            return Ok(false);
        }
        let room = self.room(desk)?;
        let others = |o: &One| files.contains(&o.path) && o.tasks.iter().any(|t| t != task);
        Ok(room.book.ones(0).any(others))
    }

    fn desk_file(&self, task: &Id) -> PathBuf {
        self.data.join("tasks").join(format!("{task}.desk"))
    }

    /// For [`Git::remove`]. What was kept of the folder goes with its last task; the folder itself is the user's.
    pub(crate) fn leave_desk(&self, task: &Id) -> Result<(), Problem> {
        let Some(desk) = self.desk(task) else {
            // It worked in a copy, and this says what it moved away outside of that.
            let _ = self.desk_anew(task);
            return Ok(());
        };
        self.stand(task)?;
        // It can have had a folder of its own before this one.
        if desk.key != *task {
            let _ = self.desk_anew(task);
        }
        let tasks = std::fs::read_dir(self.data.join("tasks")).into_iter().flatten().flatten();
        let mut names = tasks.filter_map(|e| Some(e.file_name().to_str()?.strip_suffix(".desk")?.to_string()));
        if names.all(|t| self.desk(&t).is_none_or(|d| d.key != desk.key)) {
            let _hold = self.hold("desk", &desk.key)?;
            let gone = self.data.join("trash").join(format!("desks-{}-{}", desk.key, book::now()));
            // Still there when something is open: then the next one that leaves takes it along.
            self.shelf.forget(&desk.key);
            let _ = computer::rename(self.desk_dir(&desk.key), gone);
        }
        Ok(())
    }

    /// A task gets a folder of its own again, and that is another one than before. What Savrion knows of the old one says
    /// nothing about the new one. What was moved away stays: see [`Git::held`].
    pub fn desk_anew(&self, task: &Id) -> Result<(), Problem> {
        file_name(task)?;
        if !self.desk_dir(task).exists() {
            return Ok(());
        }
        let _hold = self.hold("desk", task)?;
        self.shelf.forget(task);
        let gone = self.data.join("trash").join(format!("desks-{task}-{}", book::now()));
        computer::rename(self.desk_dir(task), gone).map_err(|e| other("The chat can't go to a new folder.", e))
    }

    pub(crate) fn desk_dir(&self, key: &Id) -> PathBuf {
        self.data.join("desks").join(key)
    }

    /// For `@` and the Files tab: the Git folder that answers for this folder, and the names it knows. Doesn't wait.
    pub(crate) fn desk_names(&self, desk: &Desk) -> (PathBuf, PathBuf, Option<String>, HashSet<String>) {
        let dir = self.desk_dir(&desk.key);
        let known = book::table(&dir)
            .map(|(_, t)| t.into_iter().filter(|(p, k)| !k.out && !outside(p)).map(|(p, _)| p).collect());
        let known = known.unwrap_or_default();
        (dir.join("store.git"), desk.top.clone(), excludes(&dir), known)
    }

    fn room(&self, desk: &Desk) -> Result<Room<'_>, Problem> {
        file_name(&desk.key)?;
        let hold = self.hold("desk", &desk.key)?;
        let (dir, top) = (self.desk_dir(&desk.key), plain_path(&desk.top)?);
        // A folder that became a link leads to files that aren't the user's project.
        if !std::fs::symlink_metadata(&top).is_ok_and(|m| m.is_dir()) {
            return Err(crate::gone("The folder is gone.", &top));
        }
        if !dir.join("made").exists() {
            tree::new_dir(&dir.join("store.git"), "sha1", None)?;
            text_file(&dir.join("store.git").join("info").join("attributes"), tree::EXACT)?;
            let settings = self.settings(&top)?;
            if let Some(e) = settings.get("core.excludesfile") {
                text_file(&dir.join("excludes"), e)?;
            }
            text_file(&dir.join("made"), "1")?;
        }
        tree::unlock(&dir.join("store.git"));
        let book = match self.shelf.take(&desk.key).filter(Book::is_current) {
            Some(book) => book,
            None => Book::open(&dir)?,
        };
        let excludes = excludes(&dir);
        let mut room = Room {
            git: self,
            top,
            hold,
            book,
            excludes,
            dir,
            ours: false,
            part: None,
            read: false,
            bad: RefCell::default(),
            key: desk.key.clone(),
            #[cfg(test)]
            pretend: crash_tests::Pretend::default(),
        };
        room.finish()?;
        Ok(room)
    }
}

fn excludes(dir: &Path) -> Option<String> {
    std::fs::read_to_string(dir.join("excludes")).ok().filter(|e| !e.is_empty())
}

impl Room<'_> {
    fn tree(&self) -> Tree<'_> {
        Tree {
            git: &self.git.git,
            hold: &self.hold,
            dir: self.dir.join("store.git"),
            top: self.top.clone(),
            excludes: self.excludes.clone(),
            odd: vec![],
            out: vec![],
        }
    }

    /// Where in the log a moment of this task is. It comes from the window in the end, so it has to be one.
    fn moment(&self, task: &Id, from: Option<&str>) -> Result<usize, Problem> {
        let Some(from) = from else { return Ok(0) };
        let gone = || other("This snapshot doesn't exist.", from);
        let (folder, n) = from.split_at_checked(24).ok_or_else(gone)?;
        let number = |s: &str| u64::from_str_radix(s, 16).map_err(|_| gone());
        if number(folder)? != self.number_of_folder() {
            let text = "This moment is from another folder, where this chat worked before.";
            return Err(other(text, from));
        }
        let n = number(n)? as usize;
        match n.checked_sub(1).and_then(|i| self.book.lines().get(i)) {
            Some(Some(Line::Look { snap: Some(t), .. })) if t == task => Ok(n),
            _ => Err(gone()),
        }
    }

    /// What this task did since a moment, per file.
    fn nets(&self, task: &Id, from: usize) -> BTreeMap<String, Net> {
        let mut all: BTreeMap<String, Net> = BTreeMap::new();
        for one in self.book.ones(from).filter(|o| o.tasks.contains(task)) {
            let net = all.entry(one.path.clone()).or_default();
            net.maybe |= one.maybe;
            net.ran |= one.ran;
            net.out |= one.out;
            net.program |= one.program;
            net.cut |= one.cut;
            // It's as it was before all of this again, so what was cut off doesn't matter anymore.
            let first = net.parts.first().map(|p| &p.0);
            if net.cut && matches!(one.after, Side::Blob(_)) && first == Some(&one.after) {
                (net.parts, net.cut) = (vec![], false);
                continue;
            }
            match net.parts.last_mut() {
                Some(last) if last.1 == one.before => last.1 = one.after.clone(),
                _ => net.parts.push((one.before.clone(), one.after.clone())),
            }
            net.parts.retain(|(a, b)| a != b || matches!(a, Side::Not(_)));
        }
        // We have no copy of these, and they were moved away instead of deleted. Once they're back nothing happened.
        let aside = |l: &&Line| matches!(l, Line::Aside { task: t, .. } if t == task);
        for line in self.book.lines().iter().flatten().filter(aside) {
            let Line::Aside { path, .. } = line else { continue };
            let under = |p: &str| p.strip_prefix(path.as_str()).is_some_and(|r| r.is_empty() || r.starts_with('/'));
            for (path, net) in all.iter_mut().filter(|(p, _)| under(p)) {
                let gone = net.parts.last().is_some_and(|(a, b)| matches!(a, Side::Not(_)) && *b == Side::Gone);
                if gone && self.top.join(path).exists() {
                    net.parts.pop();
                }
            }
        }
        all.retain(|_, n| !n.parts.is_empty());
        all
    }

    fn did(&self, task: &Id, from: Option<&str>) -> Result<Did, Problem> {
        let nets = self.nets(task, self.moment(task, from)?);
        let done = self.did_of(task, from, &nets);
        if done.is_ok() || !self.check(nets.values().flat_map(Net::sides))? {
            return done;
        }
        // One damaged copy doesn't take the rest along.
        self.did_of(task, from, &nets)
    }

    /// Looks if our copies of these can be used, and makes them again when a file still has the same in it. True: one couldn't,
    /// and we didn't know that yet.
    fn check<'s>(&self, sides: impl Iterator<Item = &'s Side>) -> Result<bool, Problem> {
        let new = self.find_bad(sides)?;
        if new {
            self.heal(&[]);
        }
        Ok(new)
    }

    fn find_bad<'s>(&self, sides: impl Iterator<Item = &'s Side>) -> Result<bool, Problem> {
        let ids = sides.filter_map(|s| if let Side::Blob(id) = s { Some(id.as_str()) } else { None });
        let (more, mut all) = (self.damaged(ids)?, self.bad.borrow_mut());
        let had = all.len();
        all.extend(more);
        Ok(all.len() > had)
    }

    /// Why our copy of this can't be used, as [`Room::check`] found.
    fn wrong(&self, side: &Side) -> Option<&'static str> {
        let Side::Blob(id) = side else { return None };
        self.bad.borrow().get(id).copied()
    }

    /// Then [`Room::ends`] can't say what this task did in it.
    fn wrong_in(&self, net: &Net) -> Option<&'static str> {
        net.sides().find_map(|s| self.wrong(s))
    }

    fn did_of(&self, task: &Id, from: Option<&str>, nets: &BTreeMap<String, Net>) -> Result<Did, Problem> {
        let (mut was, mut now) = (vec![], vec![]);
        let (mut did, mut lost) = (Did::default(), vec![]);
        for (path, net) in nets {
            if let Some(why) = net.why().or_else(|| self.wrong_in(net)) {
                let after = net.parts.last().map_or(Side::Gone, |p| p.1.clone());
                did.no_undo.push(LeftAlone { path: path.clone(), why: why.into() });
                lost.push((path, net, after));
                continue;
            }
            let (before, after) = self.ends(net)?;
            if before == after {
                continue;
            }
            was.push((path, before));
            now.push((path, after));
        }
        let (was, now) = (self.tree_of(&was)?, self.tree_of(&now)?);
        if was != now {
            did.files = self.tree().changes(&was, &now)?;
        }
        for f in &mut did.files {
            let there = |p: &mut String| *p = from_tree(p);
            there(&mut f.path);
            f.from.iter_mut().for_each(there);
            f.maybe = nets.get(&f.path).is_some_and(|n| n.maybe || n.ran);
        }
        for (path, net, after) in self.few(lost, &mut did) {
            let state = match (&net.parts[0].0, &after) {
                (Side::Gone, _) => FileState::Added,
                (_, Side::Gone) => FileState::Removed,
                _ => FileState::Changed,
            };
            let (path, maybe) = (path.clone(), net.maybe || net.ran);
            let none = FileChange { path, from: None, state, added: 0, removed: 0, binary: true, why: None, maybe };
            did.files.push(none);
        }
        let since = self.moment(task, from)?;
        for path in self.away(task, since).into_keys() {
            // Moved away before it could be deleted.
            if !did.files.iter().any(|f| f.path == path) {
                let state = FileState::Removed;
                let maybe = false;
                did.files.push(FileChange {
                    path,
                    from: None,
                    state,
                    added: 0,
                    removed: 0,
                    binary: true,
                    why: None,
                    maybe,
                });
            }
        }
        did.files.sort_by(|a, b| a.path.cmp(&b.path));
        did.state = format!("{was}{now}");
        did.also = self.also(task, nets);
        Ok(did)
    }

    /// Of files that the project leaves out a program can change thousands at once. Those are one line then, for the folder
    /// they're in. Gives the files that keep a line of their own.
    fn few<'n>(&self, lost: Vec<(&'n String, &'n Net, Side)>, did: &mut Did) -> Vec<(&'n String, &'n Net, Side)> {
        let left = |l: &(&String, &Net, Side)| l.1.out && l.1.lost() == Some(Why::Ignored) && l.0.contains('/');
        if lost.iter().filter(|l| left(l)).count() <= MANY {
            return lost;
        }
        let (many, lost): (Vec<_>, Vec<_>) = lost.into_iter().partition(left);
        let mut folders: BTreeMap<&str, (String, usize)> = BTreeMap::new();
        for (path, ..) in &many {
            let folder = &path[..=path.rfind('/').unwrap_or(0)];
            let top = path.split('/').next().unwrap_or_default();
            let (shared, count) = folders.entry(top).or_insert((folder.to_string(), 0));
            while !folder.starts_with(shared.as_str()) {
                let up = shared.trim_end_matches('/').rfind('/').map_or(0, |i| i + 1);
                shared.truncate(up);
            }
            *count += 1;
        }
        did.no_undo.retain(|l| !many.iter().any(|m| *m.0 == l.path));
        for (path, count) in folders.into_values() {
            let why = format!(
                "{count} files changed in here. The project leaves them out (.gitignore), and Savrion had no earlier versions yet."
            );
            did.no_undo.push(LeftAlone { path: path.clone(), why });
            let none = FileChange {
                path,
                from: None,
                state: FileState::Changed,
                added: 0,
                removed: 0,
                binary: true,
                why: None,
                maybe: true,
            };
            did.files.push(none);
        }
        did.no_undo.sort_by(|a, b| a.path.cmp(&b.path));
        lost
    }

    /// Other tasks that changed these files too.
    fn also(&self, task: &Id, nets: &BTreeMap<String, Net>) -> Vec<AlsoChanged> {
        let mine: HashSet<String> = nets.keys().map(|p| p.to_lowercase()).collect();
        let mut also = vec![];
        for One { path, tasks, .. } in self.book.ones(0) {
            for other in tasks.iter().filter(|t| *t != task && mine.contains(&path.to_lowercase())) {
                let one = AlsoChanged { path: path.clone(), task: other.clone() };
                if !also.contains(&one) {
                    also.push(one);
                }
            }
        }
        also.sort_by(|a, b| a.path.cmp(&b.path));
        also
    }

    /// A Git tree with only these files.
    fn tree_of(&self, files: &[(&String, Side)]) -> Result<String, Problem> {
        let list = self.dir.join("tree.index");
        let _ = std::fs::remove_file(&list);
        let lines = files.iter().filter_map(|(path, side)| match side {
            Side::Blob(id) => Some(format!("100644 {id}\t{}", to_tree(path))),
            _ => None,
        });
        let lines: Vec<String> = lines.collect();
        let tree = self.tree();
        let git = || tree.run().env("GIT_INDEX_FILE", &list);
        git().args(["update-index", "--add", "--replace", "-z", "--index-info"]).names(&lines).ok()?;
        git().args(["write-tree"]).text()
    }
}

/// Why a file has no Undo when our own copy of it is no good anymore.
const DAMAGED: &str = "Savrion's own copy of this file is damaged.";
/// Or only for a moment, such as when a virus scanner looks at it.
const HELD: &str = "Savrion can't open its own copy of this file now. Try again in a moment.";
const CUT: &str = "An Undo of it was cut off, and Savrion's own copy is damaged. Look if it's still right: it can be written halfway.";
/// The same, when we do have the version from before.
const CUT_ALONE: &str =
    "An Undo of it was cut off, so it can be written halfway. Undo it by itself for the version from before this task.";
/// More files than this that nobody has a copy of are one line for their folder.
const MANY: usize = 100;
/// In a Git tree every name is from the top, so a file somewhere else is in a folder with this name there.
const ELSEWHERE: &str = ".somewhere else/";

fn to_tree(path: &str) -> String {
    match outside(path) {
        // `C:/Users` and `//server/share`
        true => format!("{ELSEWHERE}{}", path.replacen("//", "-/", 1).replacen(':', "", 1).trim_start_matches('/')),
        false => path.into(),
    }
}

fn from_tree(path: &str) -> String {
    match path.strip_prefix(ELSEWHERE) {
        Some(rest) if !cfg!(windows) => format!("/{rest}"),
        Some(rest) if rest.starts_with("-/") => rest.replacen("-/", "//", 1),
        Some(rest) => rest.replacen('/', ":/", 1),
        None => path.into(),
    }
}

impl Why {
    pub fn words(self) -> &'static str {
        match self {
            Why::Ignored | Why::Env => {
                "The project leaves this file out (.gitignore), and Savrion had no earlier version yet."
            }
            Why::Online => "It was only online, and Savrion didn't download it.",
            Why::Locked => "Another program had it open, so Savrion couldn't read the earlier version.",
            Why::Big => "It's larger than 100 MB, so Savrion keeps no copy of it.",
            Why::Later => "Savrion keeps no more than a small part of the disk, so it has no copy of this file.",
            Why::Name => "Git can't have a file with this name, so Savrion has no copy of it.",
            Why::Keys => "It can hold keys or passwords, so Savrion keeps no copy of it.",
            Why::Full => "There was too little room on the disk to keep a copy of it.",
            Why::Lost => "Savrion doesn't have the exact earlier version, for example because Git LFS keeps it.",
        }
    }
}
