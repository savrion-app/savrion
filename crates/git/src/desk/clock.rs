//! Whether the times that a disk gives files say when something happened by the clock of this computer.
//!
//! A network drive, and the folders of Linux inside Windows, have a clock of their own. When that one is ahead or behind, a
//! file that a command wrote looks as if nothing ran then. We may not write in the folder of the user to find out, but each
//! edit of an agent tells it: it was written between the begin and the end of that step.
//!
//! And our own clock can go back, when the computer sets it right. [`turns`] sees that while Savrion runs.

use super::book::now;
use super::steps::BEHIND;
use crate::{sys, text_file};
use std::fs;
use std::path::Path;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Clock {
    /// A disk of this computer.
    Ours,
    /// Of another computer, and at the last edit it was the same as ours, or nearly.
    Near,
    /// Of another computer, and no edit told us yet.
    Unknown,
    /// Not the same: a time says nothing.
    Other,
}

/// `dir`: what we keep of this folder. `top`: the folder itself.
pub fn of(dir: &Path, top: &Path) -> Clock {
    match (fs::read_to_string(dir.join("clock")).unwrap_or_default().trim(), sys::on_another_computer(top)) {
        ("other", _) => Clock::Other,
        (_, false) => Clock::Ours,
        ("near", true) => Clock::Near,
        (_, true) => Clock::Unknown,
    }
}

/// An edit wrote a file between `from` and `to`, and the disk says that it was at `time`.
pub fn learn(dir: &Path, top: &Path, time: u64, from: u64, to: u64) {
    let is = of(dir, top);
    let ahead = time > to.saturating_add(BEHIND);
    // On a disk of this computer an old time is of a program that put it back.
    let behind = time < from && is != Clock::Ours;
    let word = if ahead || behind { "other" } else { "near" };
    let known = match is {
        Clock::Ours | Clock::Near => word == "near",
        Clock::Other => word == "other",
        Clock::Unknown => false,
    };
    if !known {
        // When this fails, the next edit tells it again.
        let _ = text_file(&dir.join("clock"), word);
    }
}

/// How often the clock of this computer went back since Savrion started. It counts when it's asked, so ask it with each step.
pub fn turns() -> u64 {
    static LAST: Mutex<(Option<(u64, Instant)>, u64)> = Mutex::new((None, 0));
    let mut last = LAST.lock().unwrap_or_else(PoisonError::into_inner);
    // Around it, so a thread that has to wait between the two never looks like a clock that went back.
    let (before, is, after) = (Instant::now(), now(), Instant::now());
    if let Some((was, then)) = last.0
        && went_back(was, is, before.saturating_duration_since(then))
    {
        last.1 += 1;
    }
    last.0 = Some((is, after));
    last.1
}

/// `passed`: how much time there was between them for sure. A computer sets its clock right a little all the time, by up to
/// two seconds in a thousand; that doesn't count.
fn went_back(was: u64, is: u64, passed: Duration) -> bool {
    const LITTLE: u64 = 5_000_000;
    let passed = passed.as_nanos() as u64;
    is.saturating_add(LITTLE + passed / 500) < was.saturating_add(passed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_clock_that_goes_back_is_seen_and_one_that_waits_is_not() {
        let (second, minute) = (Duration::from_secs(1), Duration::from_secs(60));
        let ago = |d: Duration| d.as_nanos() as u64;
        let is = 1_800_000_000_000_000_000;
        assert!(!went_back(is, is + ago(second), second), "it goes as it should");
        assert!(!went_back(is, is + ago(minute), second), "it was set ahead, or the computer slept");
        assert!(!went_back(is, is + ago(minute) - ago(minute) / 1000, minute), "it's set right little by little");
        assert!(went_back(is, is - ago(second), second), "it was set back");
        assert!(went_back(is, is + ago(second), minute), "it was set back, and already passed where it was");
        assert_eq!(turns(), turns());
    }

    #[test]
    fn an_edit_tells_which_clock_a_disk_has() {
        let tmp = tempfile::tempdir().unwrap();
        let is = || of(tmp.path(), tmp.path());
        const SECOND: u64 = 1_000_000_000;
        let edit = |time| learn(tmp.path(), tmp.path(), time, 100 * SECOND, 101 * SECOND);
        edit(100 * SECOND + 1);
        assert!(is() == Clock::Ours && !tmp.path().join("clock").exists(), "nothing to write down");
        edit(103 * SECOND);
        assert_eq!(is(), Clock::Other);
        edit(104 * SECOND);
        assert_eq!(is(), Clock::Other);
        edit(101 * SECOND + BEHIND / 2);
        assert_eq!(is(), Clock::Ours, "somebody set that clock right");
    }
}
