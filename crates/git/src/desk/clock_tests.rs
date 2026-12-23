//! Undo when a time doesn't say what we would think: another clock on the disk, a clock that goes back, an old time that is
//! put back. And when a copy is damaged. Either it's right, or it says which file it left alone. It never says that a file is
//! back when it isn't, and it never touches what the user did.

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

fn time_of(file: &Path) -> u64 {
    book::nanos(fs::metadata(file).unwrap().modified().unwrap())
}

/// Writes as many bytes as there were, and puts the time of the file back.
fn write_unseen(file: &Path, text: &str) {
    let (time, size) = (time_of(file), fs::metadata(file).unwrap().len());
    fs::write(file, text).unwrap();
    set_time(file, time);
    assert_eq!((time_of(file), fs::metadata(file).unwrap().len()), (time, size), "this says little");
}

#[test]
fn a_command_that_puts_the_old_time_back_is_undone() {
    let p = new();
    p.command(|| write_unseen(&p.top.join(name(1)), "FILE 1\n"));
    let undo = p.undo(&[]);
    assert_eq!((undo.back, undo.maybe), (vec![name(1)], vec![name(1)]));
    assert_eq!(p.text(1), "file 1\n");
}

/// And when the user did that just before an edit, it's still there after an Undo.
#[test]
fn what_the_user_did_with_an_old_time_is_not_lost() {
    let p = new();
    write_unseen(&p.top.join(name(1)), "USER 1\n");
    p.edit(1, "by the agent\n", 0);
    // After a command nobody knows who it was. An Undo of everything leaves it, and says so.
    p.command(|| {});
    std::thread::sleep(Duration::from_millis(200));
    write_unseen(&p.top.join(name(2)), "USER 2\n");
    let undo = p.undo(&[]);
    assert_eq!((undo.back.clone(), left(&undo)), (vec![name(1)], vec![name(2).as_str()]), "{undo:?}");
    assert_eq!((p.text(1).as_str(), p.text(2).as_str()), ("USER 1\n", "USER 2\n"));
}

/// Something of a file changes, but not what is in it. That's no change of anybody.
#[test]
fn a_file_that_is_only_touched_did_not_change() {
    let p = new();
    p.command(|| (0..6).for_each(|i| set_time(&p.top.join(name(i)), time_of(&p.top.join(name(i))))));
    p.edit(1, "by the agent\n", 0);
    let undo = p.undo(&[]);
    assert_eq!((undo.back, undo.left.len(), undo.maybe.len()), (vec![name(1)], 0, 0));
    assert_eq!(p.git.desk_did(&p.desk, &A.to_string(), None).unwrap().files.len(), 0);
}

/// Says how long a look takes with many files, to compare two versions. Measured, not judged.
#[test]
#[ignore = "takes long"]
fn how_long_a_look_takes() {
    let p = new();
    for i in 0..20_000 {
        let folder = p.top.join(format!("in/{}", i / 200));
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join(name(i)), format!("file {i}\n")).unwrap();
    }
    let look = || p.git.desk_look(&p.desk, Some(&A.to_string())).unwrap();
    let time = |what: &str, times: usize, before: &dyn Fn()| {
        let mut all: Vec<f64> = (0..times)
            .map(|_| {
                before();
                let begin = std::time::Instant::now();
                look();
                begin.elapsed().as_secs_f64() * 1000.0
            })
            .collect();
        let first = all[0];
        all.sort_by(f64::total_cmp);
        println!("MEASURED {what}: middle {:.1} ms, first {first:.1} ms, of {times}", all[times / 2]);
    };
    look();
    p.git.desk_ready(&p.desk, &mut |_, _| true).unwrap();
    time("a look with nothing new", 31, &|| {});
    let edited = p.top.join("in/0").join(name(0));
    let n = std::cell::Cell::new(0);
    time("a look after one change", 31, &|| {
        n.set(n.get() + 1);
        fs::write(&edited, format!("change {}\n", n.get())).unwrap();
    });
    // Such as a backup program that puts its mark on every file.
    for i in 0..20_000 {
        let file = p.top.join(format!("in/{}", i / 200)).join(name(i));
        set_time(&file, time_of(&file));
    }
    time("looks after all files were touched", 9, &|| {});
    println!("MEASURED the table: {} bytes", fs::metadata(p.git.desk_dir(&p.desk.key).join("table")).unwrap().len());
}
