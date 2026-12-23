//! When each task did something that can change files. A line is only added at the end, so a step never waits for a look
//! that is going on, and that look still knows of it.
//!
//! The order of the lines counts, and not only their times: the clock of the computer can go back. So each look has a line
//! here too, and when the clock went back that has one. An older Savrion skips those two.

use super::book::{failed, now};
use super::clock;
use protocol::{Id, Problem};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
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
    /// A look at the whole folder began, with this time in the log.
    Look { at: u64 },
    /// Somewhere between the line before this one and `at` the clock went back.
    Back { at: u64 },
}

impl Step {
    fn at(&self) -> u64 {
        let (Step::Begin { at, .. } | Step::End { at, .. } | Step::Look { at } | Step::Back { at }) = self;
        *at
    }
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

/// How often the clock had gone back when we last wrote in each of these folders.
static WRITING: Mutex<BTreeMap<PathBuf, u64>> = Mutex::new(BTreeMap::new());

pub fn add(dir: &Path, step: &Step) -> Result<(), Problem> {
    let line = |step: &Step| -> Result<Vec<u8>, Problem> {
        let mut text = serde_json::to_vec(step).map_err(failed)?;
        text.push(b'\n');
        Ok(text)
    };
    let mut text = line(step)?;
    let mut one = WRITING.lock().unwrap_or_else(PoisonError::into_inner);
    let turns = clock::turns();
    if one.get(dir).is_some_and(|had| *had != turns) {
        text = [line(&Step::Back { at: now() })?, text].concat();
    }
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
    f.write_all(&text).map_err(failed)?;
    one.insert(dir.into(), turns);
    Ok(())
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

/// Where the look of that time is in here. None: from before looks were in here, or their lines are gone.
fn look_of(steps: &[Step], since: u64) -> Option<usize> {
    steps.iter().rposition(|s| matches!(s, Step::Look { at } if *at == since))
}

/// The steps that went on at some moment after `since`, when the last look was. True: the clock went back after that, so no
/// time says which of them it was.
pub fn busy(steps: &[Step], since: u64) -> (Vec<Busy<'_>>, bool) {
    let look = look_of(steps, since);
    let mut all: Vec<(Busy, &str, bool)> = vec![];
    // The last line that says something about each of them.
    let mut last: Vec<usize> = vec![];
    let mut before = since;
    for (n, step) in steps.iter().enumerate() {
        let at = match step {
            Step::Begin { at, task, id, only, names } => {
                let busy = Busy { task, only, names, from: at.saturating_sub(BEHIND), to: u64::MAX, sure: u64::MAX };
                all.push((busy, id, true));
                last.push(usize::MAX);
                at
            }
            Step::End { at, task, id, guess } => {
                let ends = all.iter_mut().zip(&mut last);
                for ((b, _, open), last) in ends.filter(|((b, i, open), _)| *open && b.task == task && *i == id) {
                    (b.to, b.sure, *open, *last) = (*at, if *guess { before } else { *at }, false, n);
                }
                at
            }
            // They say nothing about a step that still went on.
            Step::Look { .. } | Step::Back { .. } => continue,
        };
        before = before.max(*at);
    }
    // By their place, when that is known: a clock that went back doesn't change it.
    let after = |(b, last): &(Busy, usize)| look.map_or(b.to >= since, |look| *last > look);
    let all = all.into_iter().map(|a| a.0).zip(last).filter(after).map(|a| a.0).collect();
    (all, look.is_some_and(|look| went_back(&steps[look..], now())))
}

/// On a busy computer a line can come this much later than its time, and then after a line of another task that is newer.
const LATE: u64 = 1_000_000_000;

/// If a later line has an earlier time, or says it itself.
fn went_back(steps: &[Step], now: u64) -> bool {
    let mut newest = 0;
    let mut earlier = |at: u64| {
        newest = newest.max(at);
        at.saturating_add(LATE) < newest
    };
    steps.iter().any(|s| matches!(s, Step::Back { .. }) || earlier(s.at())) || earlier(now)
}

/// After the look of `since`, what was over before that says nothing anymore.
pub fn shorten(dir: &Path, since: u64) {
    let path = dir.join("steps");
    if fs::metadata(&path).map_or(0, |m| m.len()) < LONG {
        return;
    }
    let _one = WRITING.lock().unwrap_or_else(PoisonError::into_inner);
    let steps = read(dir);
    let look = look_of(&steps, since);
    let over = |task: &Id, id: &str| {
        steps.iter().enumerate().any(|(n, s)| match s {
            Step::End { at, task: t, id: i, .. } => t == task && i == id && look.map_or(*at < since, |look| n < look),
            _ => false,
        })
    };
    let mut text = vec![];
    for (n, step) in steps.iter().enumerate() {
        let goes = match step {
            Step::Begin { task, id, .. } | Step::End { task, id, .. } => over(task, id),
            Step::Look { .. } | Step::Back { .. } => look.is_none_or(|look| n < look),
        };
        if !goes && serde_json::to_writer(&mut text, step).is_ok() {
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

#[cfg(test)]
mod tests {
    use super::*;

    const SECOND: u64 = 1_000_000_000;

    fn begin_at(at: u64, id: &str) -> Step {
        Step::Begin { at: at * SECOND, task: "a".into(), id: id.into(), only: vec![], names: vec![] }
    }

    fn end_at(at: u64, id: &str) -> Step {
        Step::End { at: at * SECOND, task: "a".into(), id: id.into(), guess: false }
    }

    fn look_at(at: u64) -> Step {
        Step::Look { at: at * SECOND }
    }

    /// When each of them began, and if the clock went back.
    fn since(steps: &[Step], look: u64) -> (Vec<u64>, bool) {
        let (all, back) = busy(steps, look * SECOND);
        (all.iter().map(|b| (b.from + BEHIND) / SECOND).collect(), back)
    }

    #[test]
    fn the_order_says_what_ran_since_a_look() {
        // It goes on during the look at 20. Then the clock goes back from 32 to 5.
        let steps = [begin_at(10, "x"), end_at(12, "x"), begin_at(15, "y"), look_at(20), begin_at(30, "z")];
        assert_eq!(since(&steps, 20), (vec![15, 30], false));
        let later = [end_at(32, "z"), look_at(5), end_at(6, "y"), begin_at(7, "w")];
        let steps: Vec<Step> = steps.into_iter().chain(later).collect();
        assert_eq!(since(&steps, 20), (vec![15, 30, 7], true));
        assert_eq!(since(&steps, 5), (vec![15, 7], false), "z was over, although its time is later");
        // As an older Savrion wrote it: only by time.
        let old: Vec<Step> = steps.iter().filter(|s| !matches!(s, Step::Look { .. })).cloned().collect();
        assert_eq!(since(&old, 20), (vec![30, 7], false));
        // Savrion saw it, and by then the clock was past where it was.
        let steps = [look_at(20), begin_at(30, "x"), Step::Back { at: 34 * SECOND }, end_at(35, "x")];
        assert_eq!(since(&steps, 20), (vec![30], true));
        // Two that began at the same moment, written down in the other order.
        let steps = [look_at(20), begin_at(30, "x"), Step::Look { at: 30 * SECOND - LATE / 2 }];
        assert_eq!(since(&steps, 20), (vec![30], false));
    }

    #[test]
    fn a_long_list_gets_shorter_by_order_too() {
        let tmp = tempfile::tempdir().unwrap();
        let mut steps = vec![begin_at(1, "open"), look_at(90)];
        for n in 0..3000 {
            steps.extend([begin_at(100 + n, &format!("old {n}")), end_at(101 + n, &format!("old {n}"))]);
        }
        // The clock went back.
        steps.extend([Step::Back { at: 50 * SECOND }, look_at(50), begin_at(51, "new"), end_at(52, "new")]);
        let text: Vec<String> = steps.iter().map(|s| serde_json::to_string(s).unwrap() + "\n").collect();
        fs::write(tmp.path().join("steps"), text.concat()).unwrap();
        let before = since(&read(tmp.path()), 50);
        assert_eq!(before, (vec![1, 51], false));
        shorten(tmp.path(), 50 * SECOND);
        let left = read(tmp.path());
        assert_eq!((left.len(), since(&left, 50)), (4, before));
    }
}
