//! Undo when a time doesn't say what we would think: another clock on the disk, or a clock that goes back. Either it's right,
//! or it says which file it left alone.

use super::Desk;
use super::book::{self, Book};
use super::steps::{self, Step};
use crate::{Git, sys};
use protocol::Undo;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

const A: &str = "task-a";
const SECOND: u64 = 1_000_000_000;

struct Place {
    _dir: tempfile::TempDir,
    top: PathBuf,
    git: Git,
    desk: Desk,
}

fn name(i: usize) -> String {
    format!("file {i}.txt")
}

/// A project of the user in their own Git, with `file 0.txt` to `file 5.txt`.
fn new() -> Place {
    let dir = tempfile::tempdir().unwrap();
    let top = dir.path().join("shop");
    fs::create_dir(&top).unwrap();
    for i in 0..6 {
        fs::write(top.join(name(i)), format!("file {i}\n")).unwrap();
    }
    for args in [
        &["init", "-q", "-b", "main"][..],
        &["config", "core.autocrlf", "false"],
        &["config", "user.name", "Jan"],
        &["config", "user.email", "jan@example.invalid"],
        &["add", "-A"],
        &["commit", "-q", "-m", "files"],
    ] {
        let o = sys::command(Path::new("git")).current_dir(&top).args(args).output().unwrap();
        assert!(o.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&o.stderr));
    }
    let git = Git::new(dir.path().join("data")).unwrap();
    let desk = Desk { key: "p".into(), top: top.clone() };
    git.sit(&desk, &A.to_string()).unwrap();
    git.desk_look(&desk, Some(&A.to_string())).unwrap();
    git.desk_ready(&desk, &mut |_, _| true).unwrap();
    Place { _dir: dir, top, git, desk }
}

fn set_time(file: &Path, at: u64) {
    let time = SystemTime::UNIX_EPOCH + Duration::from_nanos(at);
    File::options().write(true).open(file).unwrap().set_modified(time).unwrap();
}

impl Place {
    fn text(&self, i: usize) -> String {
        fs::read_to_string(self.top.join(name(i))).unwrap()
    }

    /// The agent edits this file, and the disk says that it was `ahead` of our clock.
    fn edit(&self, i: usize, text: &str, ahead: u64) {
        let (files, task) = ([name(i)], A.to_string());
        self.git.desk_before(&self.desk, &files).unwrap();
        self.git.desk_begin(&self.desk, &task, "e", &files).unwrap();
        let full = self.top.join(name(i));
        fs::write(&full, text).unwrap();
        if ahead > 0 {
            set_time(&full, book::now() + ahead);
        }
        self.git.desk_end(&self.desk, &task, "e", &files).unwrap();
    }

    /// A command of the agent, that names no file.
    fn command(&self, run: impl FnOnce()) {
        self.git.desk_begin_command(&self.desk, &A.to_string(), "c", &[]).unwrap();
        run();
        self.git.desk_end(&self.desk, &A.to_string(), "c", &[]).unwrap();
    }

    /// `files`: none is everything.
    fn undo(&self, files: &[String]) -> Undo {
        let only = Some(files).filter(|f| !f.is_empty());
        let (says, _) = self.git.desk_undo(&self.desk, &A.to_string(), None, only, true).unwrap();
        let (undo, _) = self.git.desk_undo(&self.desk, &A.to_string(), None, only, false).unwrap();
        assert_eq!(says, undo, "it did something else than it said before");
        undo
    }
}

fn left(undo: &Undo) -> Vec<&str> {
    undo.left.iter().map(|l| l.path.as_str()).collect()
}

/// A network drive, or a folder of the Linux inside Windows, can have a clock that is ahead.
#[test]
fn an_edit_on_a_disk_with_a_clock_that_is_ahead_comes_back() {
    let p = new();
    p.edit(1, "by the agent\n", 2 * SECOND);
    p.edit(1, "by the agent again\n", 2 * SECOND);
    let undo = p.undo(&[]);
    assert_eq!(undo.back, [name(1)], "{undo:?}");
    assert_eq!(p.text(1), "file 1\n");
}

/// Then a time doesn't say if a command changed a file or the user. We say so, and leave both until the user says which.
#[test]
fn what_a_command_did_there_is_never_missed_without_a_word() {
    let p = new();
    p.edit(1, "by the agent\n", 2 * SECOND);
    p.command(|| {
        fs::write(p.top.join(name(2)), "by the command\n").unwrap();
        set_time(&p.top.join(name(2)), book::now() + 2 * SECOND);
    });
    // The user works on, and time goes by until somebody looks.
    fs::write(p.top.join(name(3)), "by the user\n").unwrap();
    set_time(&p.top.join(name(3)), book::now() + 2 * SECOND);
    std::thread::sleep(Duration::from_millis(2300));
    let undo = p.undo(&[]);
    assert_eq!(undo.back, [name(1)], "{undo:?}");
    assert_eq!(left(&undo), [name(2), name(3)], "{undo:?}");
    assert_eq!((p.text(1).as_str(), p.text(2).as_str()), ("file 1\n", "by the command\n"));
    assert_eq!(p.text(3), "by the user\n");
    // The user knows which one it was.
    let undo = p.undo(&[name(2)]);
    assert_eq!((undo.back, p.text(2).as_str(), p.text(3).as_str()), (vec![name(2)], "file 2\n", "by the user\n"));
}

/// The clock of the computer goes a minute back while a command runs, such as when Windows sets it right after waking up.
#[test]
fn a_command_during_which_the_clock_went_back_is_not_missed_without_a_word() {
    let p = new();
    let dir = p.git.desk_dir(&p.desk.key);
    let last = Book::open(&dir).unwrap().last_look();
    let (task, id) = (A.to_string(), "c".to_string());
    let begin = Step::Begin { at: last + 1, task: task.clone(), id: id.clone(), only: vec![], names: vec![] };
    steps::add(&dir, &begin).unwrap();
    fs::write(p.top.join(name(2)), "by the command\n").unwrap();
    steps::add(&dir, &Step::End { at: last - 60 * SECOND, task, id, guess: false }).unwrap();
    // What the user did at the same time can't be told from it.
    let undo = p.undo(&[]);
    assert_eq!((left(&undo), undo.back.len()), (vec![name(2).as_str()], 0), "{undo:?}");
    assert_eq!(p.text(2), "by the command\n");
    let undo = p.undo(&[name(2)]);
    assert_eq!((undo.back, p.text(2).as_str()), (vec![name(2)], "file 2\n"));
}

/// The same with the real clock of the computer. Needs a computer that nobody uses, and `sudo`.
#[cfg(target_os = "linux")]
#[test]
#[ignore = "sets the clock of the computer"]
fn the_real_clock_goes_back_during_a_command() {
    let set = |by: i64| {
        let to = format!("@{:.3}", (book::now() as i64 + by * SECOND as i64) as f64 / SECOND as f64);
        let o = sys::command(Path::new("sudo")).args(["date", "-s", &to]).output().unwrap();
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    };
    let p = new();
    p.command(|| {
        fs::write(p.top.join(name(2)), "by the command\n").unwrap();
        set(-30);
        fs::write(p.top.join(name(3)), "by the command\n").unwrap();
    });
    let undo = p.undo(&[]);
    set(30);
    assert_eq!((left(&undo), undo.back.len()), (vec![name(2).as_str(), name(3).as_str()], 0), "{undo:?}");
    let undo = p.undo(&[name(2)]);
    assert_eq!((undo.back, p.text(2).as_str()), (vec![name(2)], "file 2\n"));
}

/// The clock was a minute ahead when a command ran, and right again at the next look. A file that the user puts there after
/// that, with an old time, is of the user.
#[test]
fn what_ran_before_a_look_never_gets_what_came_after_it() {
    let p = new();
    let dir = p.git.desk_dir(&p.desk.key);
    let (task, id, at) = (A.to_string(), "c".to_string(), book::now() + 60 * SECOND);
    let begin = Step::Begin { at, task: task.clone(), id: id.clone(), only: vec![], names: vec![] };
    steps::add(&dir, &begin).unwrap();
    steps::add(&dir, &Step::End { at: at + SECOND, task, id, guess: false }).unwrap();
    p.git.desk_look(&p.desk, None).unwrap();
    fs::write(p.top.join(name(2)), "an older version of the user\n").unwrap();
    set_time(&p.top.join(name(2)), book::now() - 3600 * SECOND);
    let undo = p.undo(&[]);
    assert!(undo.back.is_empty() && undo.left.is_empty(), "{undo:?}");
    assert_eq!(p.text(2), "an older version of the user\n");
}
