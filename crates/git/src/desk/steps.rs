//! When each task did something that can change files. A line is only added at the end, so a step never waits for a look
//! that is going on, and that look still knows of it.

use super::book::{failed, now};
use protocol::{Id, Problem};
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::sync::{Mutex, PoisonError};

/// Times are nanoseconds since 1970, as Windows gives them for files.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "is", rename_all = "snake_case")]
pub enum Step {
    /// `only`: the files it named. Empty: any. `names`: what a command that can change any file names itself. With a `/` at
    /// the end that is everything in there.
    Begin {
        at: u64,
        task: Id,
        id: String,
        only: Vec<String>,
        #[serde(default)]
        names: Vec<String>,
    },
    /// `guess`: it ended somewhere between the line before this one and `at`.
    End {
        at: u64,
        task: Id,
        id: String,
        #[serde(default)]
        guess: bool,
    },
}

/// A step in which a task could change files.
pub struct Busy<'a> {
    pub task: &'a Id,
    pub only: &'a [String],
    pub names: &'a [String],
    pub from: u64,
    pub to: u64,
    /// After this we aren't sure that it still went on.
    pub sure: u64,
}

/// Windows can be this far behind when it writes down when a file changed.
pub const BEHIND: u64 = 50_000_000;
/// From this size on, old lines go out.
const LONG: u64 = 1 << 18;

static WRITING: Mutex<()> = Mutex::new(());

pub fn add(dir: &Path, step: &Step) -> Result<(), Problem> {
    let mut text = serde_json::to_vec(step).map_err(failed)?;
    text.push(b'\n');
    let _one = WRITING.lock().unwrap_or_else(PoisonError::into_inner);
    fs::create_dir_all(dir).map_err(failed)?;
    let mut f = File::options().create(true).read(true).append(true).open(dir.join("steps")).map_err(failed)?;
    if f.metadata().map_err(failed)?.len() > 0 {
        let mut last = [0];
        f.seek(SeekFrom::End(-1)).and_then(|_| f.read_exact(&mut last)).map_err(failed)?;
        if last != *b"\n" {
            // Half a line, from a crash. It stays a line of its own that says nothing.
            text.insert(0, b'\n');
        }
    }
    f.write_all(&text).map_err(failed)
}

pub fn read(dir: &Path) -> Vec<Step> {
    let text = fs::read(dir.join("steps")).unwrap_or_default();
    text.split(|b| *b == b'\n').filter_map(|l| serde_json::from_slice(l).ok()).collect()
}

/// The steps of this task that didn't end.
pub fn open(steps: &[Step], task: &Id) -> Vec<String> {
    let mut open = vec![];
    for step in steps {
        match step {
            Step::Begin { task: t, id, .. } if t == task => open.push(id.clone()),
            Step::End { task: t, id, .. } if t == task => open.retain(|o| o != id),
            _ => {}
        }
    }
    open
}

/// What this command named itself, when it began.
pub fn names(steps: &[Step], task: &Id, step: &str) -> Vec<String> {
    let of = |s: &Step| match s {
        Step::Begin { task: t, id, names, .. } if t == task && id == step => Some(names.clone()),
        _ => None,
    };
    steps.iter().rev().find_map(of).unwrap_or_default()
}

/// The steps that went on at some moment after `since`, when the last look was.
pub fn busy(steps: &[Step], since: u64) -> Vec<Busy<'_>> {
    let mut all: Vec<(Busy, &str, bool)> = vec![];
    let mut before = since;
    for step in steps {
        let at = match step {
            Step::Begin { at, task, id, only, names } => {
                let busy = Busy { task, only, names, from: at.saturating_sub(BEHIND), to: u64::MAX, sure: u64::MAX };
                all.push((busy, id, true));
                at
            }
            Step::End { at, task, id, guess } => {
                for (b, _, open) in all.iter_mut().filter(|(b, i, open)| *open && b.task == task && *i == id) {
                    (b.to, b.sure, *open) = (*at, if *guess { before } else { *at }, false);
                }
                at
            }
        };
        before = before.max(*at);
    }
    all.into_iter().map(|a| a.0).filter(|b| b.to >= since).collect()
}

/// After a look at `since`, what was over before that says nothing anymore.
pub fn shorten(dir: &Path, since: u64) {
    let path = dir.join("steps");
    if fs::metadata(&path).map_or(0, |m| m.len()) < LONG {
        return;
    }
    let _one = WRITING.lock().unwrap_or_else(PoisonError::into_inner);
    let steps = read(dir);
    let over = |task: &Id, id: &str| {
        steps.iter().any(|s| matches!(s, Step::End { at, task: t, id: i, .. } if t == task && i == id && *at < since))
    };
    let mut text = vec![];
    for step in &steps {
        let (Step::Begin { task, id, .. } | Step::End { task, id, .. }) = step;
        if !over(task, id) && serde_json::to_writer(&mut text, step).is_ok() {
            text.push(b'\n');
        }
    }
    // When this fails the old list is still right.
    let new = dir.join("steps.new");
    let _ = fs::write(&new, text).and_then(|()| computer::rename(&new, &path));
}

pub fn begin(task: &Id, id: &str, only: &[String], names: &[String]) -> Step {
    Step::Begin { at: now(), task: task.clone(), id: id.into(), only: only.to_vec(), names: names.to_vec() }
}

pub fn end(task: &Id, id: &str, guess: bool) -> Step {
    Step::End { at: now(), task: task.clone(), id: id.into(), guess }
}
