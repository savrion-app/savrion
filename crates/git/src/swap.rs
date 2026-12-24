//! Taking an Undo in a copy back, and the Undo itself so that a crash can't leave half of it.
//!
//! Both go from one snapshot to another, and only touch a file that is still as the first one says. What anybody changed since
//! then stays as it is, and `Undo::left` says so.

use crate::merge::link_before;
use crate::scan::Mode;
use crate::tree::{Entry, Tree, within};
use crate::{Git, State, Task, other};
use protocol::{FileChange, FileState, Id, LeftAlone, Problem, Undo};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;

const CHANGED: &str = "It changed again afterwards, so it stays as it is now.";

/// From one snapshot to another.
#[derive(Default)]
pub struct Swap<'a> {
    pub was: &'a str,
    pub goal: &'a str,
    /// Only these files. A file with a new name counts for both of its names.
    pub only: Option<&'a [String]>,
    /// This takes an Undo back, and these are the files that it put back.
    pub back: Option<&'a [String]>,
    /// Savrion stopped halfway, so a file can be cut off or not there at all.
    pub again: bool,
}

/// What stands in the way of the files that have to change.
struct Way<'a> {
    top: &'a Path,
    /// All names in the copy now, and all folders of them.
    names: HashSet<String>,
    folders: HashSet<String>,
}

impl Git {
    /// A snapshot that no message and no other Undo has, also when nothing changed since the last one.
    pub fn mark(&self, task: &Id) -> Result<String, Problem> {
        let t = self.task(task)?;
        let now = self.now(&t)?;
        self.save(&t, &now.state, Some(&now.snapshots[0].0))
    }

    /// Makes the files what they are in the snapshot `goal`, as far as they are still as in `was`. `look`: only says what would
    /// happen. Doing it once more changes nothing.
    pub fn swap(&self, task: &Id, how: Swap, look: bool) -> Result<Undo, Problem> {
        let t = self.task(task)?;
        let now = self.now(&t)?;
        let (was, goal) = (now.state_of(how.was)?.clone(), now.state_of(how.goal)?.clone());
        let tree = self.tree(&t);
        // For the user the newer state is the one that names a file. An Undo goes away from it, and taking it back goes there.
        let changes = match how.back {
            None => tree.changes(&goal.clean, &was.clean)?,
            Some(_) => tree.changes(&was.clean, &goal.clean)?,
        };
        let both = |list: &[String]| -> HashSet<String> {
            let old = changes.iter().filter(|c| c.state == FileState::Renamed && list.contains(&c.path));
            list.iter().cloned().chain(old.filter_map(|c| c.from.clone())).collect()
        };
        let (only, put_back) = (how.only.map(both), how.back.map(both));
        let mut all = tree.between(&was.raw, &goal.raw)?;
        all.retain(|e| only.as_ref().is_none_or(|o| o.contains(&e.path)));
        // Git left this one out before the Undo, and shows it since. It was there all the time, so it stays.
        all.retain(|e| e.state != 'D' || put_back.as_ref().is_none_or(|b| b.contains(&e.path)));

        let differs = |from: &str| -> Result<HashMap<String, Entry>, Problem> {
            Ok(tree.between(&now.state.raw, from)?.into_iter().map(|e| (e.path.clone(), e)).collect())
        };
        let (from_was, from_goal) = (differs(&was.raw)?, differs(&goal.raw)?);
        let (mut goes, mut stays, mut done) = (vec![], HashSet::new(), HashSet::new());
        for e in all {
            let there = !from_was.contains_key(&e.path);
            if !from_goal.contains_key(&e.path) {
                done.insert(e.path);
            } else if there || how.again && half(&tree, &t.copy, &e)? {
                goes.push(e);
            } else {
                stays.insert(e.path);
            }
        }
        let names = tree.run().args(["ls-tree", "-r", "-z", "--name-only", &now.state.raw]).list()?;
        let way = Way::new(&t.copy, names);
        // One that stays can be in the way of another.
        loop {
            let before = stays.len();
            for c in changes.iter().filter(|c| c.state == FileState::Renamed) {
                let old = c.from.clone().unwrap_or_default();
                if stays.contains(&c.path) != stays.contains(&old) {
                    stays.extend([c.path.clone(), old]);
                }
            }
            let gone: HashSet<&str> =
                goes.iter().filter(|e| e.state == 'D' && !stays.contains(&e.path)).map(|e| e.path.as_str()).collect();
            let mut more = vec![];
            for e in goes.iter().filter(|e| e.state != 'D' && !stays.contains(&e.path)) {
                if way.blocks(&tree, e, &gone, how.again)? {
                    let near = |g: &&&str| within(g, &e.path) || within(&e.path, g);
                    more.extend(gone.iter().filter(near).map(|g| g.to_string()));
                    more.push(e.path.clone());
                }
            }
            stays.extend(more);
            if stays.len() == before {
                break;
            }
        }
        goes.retain(|e| !stays.contains(&e.path));

        let undo = said(&changes, &goes, &done, &stays);
        if !look && !goes.is_empty() {
            let sure = match how.back {
                Some(_) => goes.iter().filter(|e| e.state == 'D').map(|e| e.path.clone()).collect(),
                None => HashSet::new(),
            };
            let made = self.with(&t, &now.state, &goes)?;
            self.put_surely(&t, &now.state, &made, &sure)?;
        }
        Ok(undo)
    }

    /// The tree of now, with these files as they have to be.
    fn with(&self, t: &Task, now: &State, goes: &[Entry]) -> Result<String, Problem> {
        let tree = self.tree(t);
        let list = t.snaps.join("some.index");
        let _ = fs::remove_file(&list);
        let git = || tree.run().env("GIT_INDEX_FILE", &list);
        let none = "0".repeat(now.raw.len());
        // First what goes, because a file can come where a folder was.
        let (gone, comes): (Vec<_>, Vec<_>) = goes.iter().partition(|e| e.state == 'D');
        let lines = gone.iter().map(|e| format!("0 {none}\t{}", e.path));
        let lines = lines.chain(comes.iter().map(|e| format!("{} {}\t{}", e.new_mode, e.new, e.path)));
        let made = git()
            .args(["read-tree", &now.raw])
            .ok()
            .and_then(|_| git().args(["update-index", "--add", "--replace", "-z", "--index-info"]).names(lines).ok())
            .and_then(|_| git().args(["write-tree"]).text());
        let _ = fs::remove_file(&list);
        made.and_then(
            |m| if m.is_empty() { Err(other("Savrion can't put these files back.", "no tree")) } else { Ok(m) },
        )
    }
}

impl<'a> Way<'a> {
    fn new(top: &'a Path, names: Vec<String>) -> Self {
        let mut folders = HashSet::new();
        for n in &names {
            for f in above(n) {
                if !folders.insert(f.to_string()) {
                    break;
                }
            }
        }
        Way { top, names: names.into_iter().collect(), folders }
    }

    /// Something of the user is where this file has to come. `gone`: these make room.
    fn blocks(&self, tree: &Tree, e: &Entry, gone: &HashSet<&str>, again: bool) -> Result<bool, Problem> {
        let name = e.path.as_str();
        for f in above(name) {
            // A link too: nothing is written through it.
            let real = fs::symlink_metadata(self.top.join(f)).is_ok_and(|m| !m.is_dir());
            if (real || self.names.contains(f)) && !gone.contains(f) {
                return Ok(true);
            }
        }
        if self.folders.contains(name)
            && self.names.iter().any(|n| n != name && within(n, name) && !gone.contains(n.as_str()))
        {
            return Ok(true);
        }
        // Git says that it's there as it was.
        if self.names.contains(name) {
            return Ok(false);
        }
        let full = self.top.join(name);
        let Ok(m) = fs::symlink_metadata(&full) else {
            return Ok(false);
        };
        if m.is_dir() {
            return Ok(holds_more(&full, name, gone));
        }
        // On Windows and a Mac this can be the same file, with other capitals in its name.
        let small = name.to_lowercase();
        if gone.iter().any(|g| g.to_lowercase() == small) {
            return Ok(false);
        }
        // Git leaves it out, so only the file itself says what it is.
        Ok(!m.is_file() || !(same(tree, &full, &e.new)? || again && half(tree, self.top, e)?))
    }
}

/// The folders that a name is in, the nearest first.
fn above(name: &str) -> impl Iterator<Item = &str> {
    name.rmatch_indices('/').map(|(i, _)| &name[..i])
}

/// Folders that have to make room for a file, and have something in them that no snapshot has.
pub(crate) fn unsaved(top: &Path, changed: &[Entry]) -> Vec<String> {
    let sub = |mode: &str| Mode::of(mode) == Mode::Submodule;
    // Without submodules.
    let gone = changed.iter().filter(|e| e.state == 'D' && !sub(&e.old_mode));
    let gone: HashSet<&str> = gone.map(|e| e.path.as_str()).collect();
    let lost = |e: &&Entry| {
        let full = top.join(&e.path);
        e.state != 'D'
            && !sub(&e.new_mode)
            && fs::symlink_metadata(&full).is_ok_and(|m| m.is_dir())
            // A link on the way there goes first, and what it leads to stays.
            && link_before(top, &e.path).is_none()
            && holds_more(&full, &e.path, &gone)
    };
    changed.iter().filter(lost).map(|e| e.path.clone()).collect()
}

/// A file in this folder that doesn't make room.
pub(crate) fn holds_more(folder: &Path, name: &str, gone: &HashSet<&str>) -> bool {
    let Ok(all) = fs::read_dir(folder) else {
        return true;
    };
    all.into_iter().any(|e| {
        // What can't be read is there.
        let Ok(e) = e else { return true };
        let name = format!("{name}/{}", e.file_name().to_string_lossy());
        match e.file_type() {
            Ok(t) if t.is_dir() => holds_more(&e.path(), &name, gone),
            _ if gone.contains(name.as_str()) => false,
            // The same file, with other capitals in its name.
            _ => {
                !cfg!(any(windows, target_os = "macos")) || {
                    let small = name.to_lowercase();
                    !gone.iter().any(|g| g.to_lowercase() == small)
                }
            }
        }
    })
}

fn same(tree: &Tree, file: &Path, hash: &str) -> Result<bool, Problem> {
    let ask = tree.look().args(["hash-object", "--no-filters", "--stdin-paths"]);
    Ok(ask.input(format!("{}\n", file.to_string_lossy())).text()? == hash)
}

/// Savrion was writing this file when it stopped: it's gone, or it has only the first part of what it has to be.
fn half(tree: &Tree, top: &Path, e: &Entry) -> Result<bool, Problem> {
    let full = top.join(&e.path);
    let Ok(m) = fs::symlink_metadata(&full) else {
        return Ok(true);
    };
    if e.state == 'D' || Mode::of(&e.new_mode) != Mode::File || !m.is_file() {
        return Ok(false);
    }
    let Ok(is) = fs::read(&full) else {
        return Ok(false);
    };
    Ok(tree.look().args(["cat-file", "blob", &e.new]).ok()?.starts_with(&is))
}

/// The same in the words of the user: a new name is one change.
fn said(changes: &[FileChange], goes: &[Entry], done: &HashSet<String>, stays: &HashSet<String>) -> Undo {
    let went: HashSet<&String> = goes.iter().map(|e| &e.path).chain(done).collect();
    let (mut back, mut left, mut told) = (vec![], vec![], HashSet::new());
    let leave = |path: &String| LeftAlone { path: path.clone(), why: CHANGED.into() };
    for c in changes {
        let mut names = std::iter::once(&c.path).chain(&c.from);
        if names.clone().any(|n| stays.contains(n)) {
            left.push(leave(&c.path));
        } else if names.any(|n| went.contains(n)) {
            back.push(c.path.clone());
        }
        told.extend(std::iter::once(&c.path).chain(&c.from));
    }
    // Only its line endings are other ones.
    left.extend(stays.iter().filter(|s| !told.contains(s)).map(leave));
    back.sort();
    left.sort_by(|a, b| a.path.cmp(&b.path));
    Undo { back, part: vec![], left, maybe: vec![] }
}
