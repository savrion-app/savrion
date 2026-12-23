//! Whether the times that a disk gives files say when something happened by the clock of this computer.
//!
//! A network drive, and the folders of Linux inside Windows, have a clock of their own. When that one is ahead or behind, a
//! file that a command wrote looks as if nothing ran then. We may not write in the folder of the user to find out, but each
//! edit of an agent tells it: it was written between the begin and the end of that step.

use super::steps::BEHIND;
use crate::{sys, text_file};
use std::fs;
use std::path::Path;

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

#[cfg(test)]
mod tests {
    use super::*;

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
