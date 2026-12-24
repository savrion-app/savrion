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

/// The user did that, and just after it an agent edits the file. Only the words of the user count here, so nothing else can
/// make this test fail before it shows that they are gone.
#[test]
fn an_undo_never_takes_what_the_user_wrote_with_an_old_time() {
    let p = new();
    write_unseen(&p.top.join(name(1)), "USER 1\n");
    p.edit(1, "by the agent\n", 0);
    let undo = p.undo(&[]);
    assert_eq!(p.text(1), "USER 1\n", "the words of the user are gone: {undo:?}");
}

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

/// The file of the store with this text in it, as Git calls it.
fn copy_of(p: &Place, text: &str) -> PathBuf {
    let store = p.git.desk_dir(&p.desk.key).join("store.git");
    let ask = p.top.join("ask");
    fs::write(&ask, text).unwrap();
    let o = sys::command(Path::new("git")).args(["hash-object", "--no-filters"]).arg(&ask).output().unwrap();
    fs::remove_file(&ask).unwrap();
    let id = String::from_utf8(o.stdout).unwrap();
    let copy = store.join("objects").join(&id[..2]).join(id[2..].trim());
    assert!(copy.exists(), "the store has {text:?} in another way, so this test says nothing");
    copy
}

/// As a fault of the disk does it. `gone`: the whole copy is away.
fn damage(p: &Place, text: &str, gone: bool) {
    let copy = copy_of(p, text);
    let size = fs::metadata(&copy).unwrap().len() as usize;
    put_over(&copy, (!gone).then(|| vec![7; size]));
}

#[allow(clippy::permissions_set_readonly_false)]
fn put_over(copy: &Path, bytes: Option<Vec<u8>>) {
    if cfg!(windows) {
        let mut may = fs::metadata(copy).unwrap().permissions();
        may.set_readonly(false);
        fs::set_permissions(copy, may).unwrap();
    }
    fs::remove_file(copy).unwrap();
    if let Some(bytes) = bytes {
        fs::write(copy, bytes).unwrap();
    }
}

#[test]
fn one_damaged_copy_keeps_only_that_file_from_an_undo() {
    for gone in [false, true] {
        let p = new();
        for i in 1..5 {
            p.edit(i, &format!("by the agent {i}\n"), 0);
        }
        damage(&p, "file 2\n", gone);
        damage(&p, "by the agent 4\n", gone);
        let did = p.git.desk_did(&p.desk, &A.to_string(), None).unwrap();
        assert_eq!(did.files.iter().map(|f| f.path.clone()).collect::<Vec<_>>(), [1, 2, 3, 4].map(name), "{gone}");
        let undo = p.undo(&[]);
        // The text of the fourth was still in the folder, so that copy could be made again.
        assert_eq!(undo.back, [name(1), name(3), name(4)], "{gone}: {undo:?}");
        assert_eq!(left(&undo), [name(2)], "{gone}: {undo:?}");
        assert_eq!([1, 2, 3, 4].map(|i| p.text(i)), ["file 1\n", "by the agent 2\n", "file 3\n", "file 4\n"]);
        // By itself it can't come back either, and the next edit just goes on.
        let undo = p.undo(&[name(2)]);
        assert_eq!((undo.back.len(), left(&undo)), (0, vec![name(2).as_str()]), "{gone}: {undo:?}");
        p.edit(1, "by the agent again\n", 0);
        assert_eq!(p.undo(&[name(1)]).back, [name(1)], "{gone}");
    }
}

/// The agent gave a file another name and changed it. What was in it before can't be read, so its new name stays too: that
/// is the only text that is left of it.
#[test]
fn a_file_with_another_name_stays_when_its_old_text_is_damaged() {
    let p = new();
    let (old, new) = (name(1), "other name.txt".to_string());
    let (files, task) = ([old.clone(), new.clone()], A.to_string());
    p.git.desk_before(&p.desk, &files).unwrap();
    p.git.desk_begin(&p.desk, &task, "e", &files).unwrap();
    fs::remove_file(p.top.join(&old)).unwrap();
    fs::write(p.top.join(&new), "file 1\nand more\n").unwrap();
    p.git.desk_end(&p.desk, &task, "e", &files).unwrap();
    damage(&p, "file 1\n", false);
    let undo = p.undo(&[]);
    assert_eq!((undo.back.len(), left(&undo)), (0, vec![old.as_str(), new.as_str()]), "{undo:?}");
    assert_eq!(fs::read_to_string(p.top.join(&new)).unwrap(), "file 1\nand more\n");
}

/// Savrion stopped in the middle of an Undo, and one of its copies is damaged. The other files go back to how they were, and
/// this one is named once. After that the work goes on.
#[test]
fn an_undo_that_was_cut_off_doesnt_wait_for_a_damaged_copy() {
    use super::book::{Line, One, Side};
    let p = new();
    for i in 1..5 {
        p.edit(i, &format!("by the agent {i}\n"), 0);
    }
    let dir = p.git.desk_dir(&p.desk.key);
    p.git.desk_look(&p.desk, None).unwrap();
    let mut book = Book::open(&dir).unwrap();
    // One by one: written, not yet written, written, and written halfway.
    let one = |i: usize| {
        let o = book.ones(0).filter(|o| o.path == name(i)).last().unwrap();
        One { before: o.after.clone(), after: o.before.clone(), ..o.clone() }
    };
    let files: Vec<One> = (1..5).map(one).collect();
    assert!(files.iter().all(|o| matches!((&o.before, &o.after), (Side::Blob(_), Side::Blob(_)))));
    book.add(Line::Undo { at: book::now(), files }, true).unwrap();
    drop(book);
    for (i, text) in [(1, "file 1\n"), (3, "file 3\n"), (4, "file 4\n agent 4\n")] {
        fs::write(p.top.join(name(i)), text).unwrap();
    }
    for i in 2..5 {
        damage(&p, &format!("by the agent {i}\n"), false);
    }
    let said = p.git.desk_look(&p.desk, None).unwrap_err();
    assert!(said.text.contains(&name(4)) && ![1, 2, 3].iter().any(|i| said.text.contains(&name(*i))), "{said:?}");
    p.git.desk_look(&p.desk, None).unwrap();
    let is = [1, 2, 3, 4].map(|i| p.text(i));
    assert_eq!(is, ["by the agent 1\n", "by the agent 2\n", "file 3\n", "file 4\n agent 4\n"]);
    // What came back by that Undo isn't a change of the task anymore.
    let did = p.git.desk_did(&p.desk, &A.to_string(), None).unwrap();
    assert!(!did.files.iter().any(|f| f.path == name(3)), "{:?}", did.no_undo);
}

/// Git can still unpack it, so only the number of the copy says that it isn't what it was.
#[test]
fn a_copy_with_other_bytes_is_never_put_back() {
    let p = new();
    p.edit(1, "by the agent 1\n", 0);
    p.edit(3, "by the agent 3\n", 0);
    let other = fs::read(copy_of(&p, "by the agent 3\n")).unwrap();
    put_over(&copy_of(&p, "file 1\n"), Some(other));
    let undo = p.undo(&[]);
    assert_eq!((undo.back.clone(), left(&undo)), (vec![name(3)], vec![name(1).as_str()]), "{undo:?}");
    assert_eq!((p.text(1).as_str(), p.text(3).as_str()), ("by the agent 1\n", "file 3\n"));
}

/// As if Savrion stopped just before it wrote down that the Undo was over.
fn cut_off(p: &Place) {
    let log = p.git.desk_dir(&p.desk.key).join("log");
    let text = fs::read_to_string(&log).unwrap();
    let end = text.trim_end().rfind('\n').unwrap() + 1;
    assert!(text[end..].contains("undone"), "{}", &text[end..]);
    fs::write(&log, &text[..end]).unwrap();
}

/// The only good text of the user is in the folder, because our copy of it is damaged.
#[test]
fn a_cut_off_undo_keeps_the_last_good_text_of_an_edit() {
    let p = new();
    p.edit(1, "by the agent\n", 0);
    assert_eq!(p.undo(&[]).back, [name(1)]);
    cut_off(&p);
    damage(&p, "file 1\n", false);
    let _ = p.git.desk_look(&p.desk, None);
    assert_eq!(p.text(1), "file 1\n");
}

/// The agent gave a file of the user another name, and maybe changed it. One of the two texts can't be read anymore.
#[test]
fn a_cut_off_undo_keeps_the_last_good_text_of_a_new_name() {
    for (text, damaged) in
        [("file 2\n", "file 2\n"), ("file 2\nand more\n", "file 2\n"), ("file 2\nand more\n", "file 2\nand more\n")]
    {
        let p = new();
        let (old, new) = (name(2), "other name.txt".to_string());
        let (files, task) = ([old.clone(), new.clone()], A.to_string());
        p.git.desk_before(&p.desk, &files).unwrap();
        p.git.desk_begin(&p.desk, &task, "e", &files).unwrap();
        fs::remove_file(p.top.join(&old)).unwrap();
        fs::write(p.top.join(&new), text).unwrap();
        p.git.desk_end(&p.desk, &task, "e", &files).unwrap();
        p.undo(&[]);
        assert_eq!((p.text(2).as_str(), p.top.join(&new).exists()), ("file 2\n", false));
        cut_off(&p);
        damage(&p, damaged, false);
        let _ = p.git.desk_look(&p.desk, None);
        let is = fs::read_to_string(p.top.join(&old)).unwrap_or_default();
        assert_eq!(is, "file 2\n", "the text of the user is gone: {text:?}, {damaged:?}");
    }
}

/// The first one who hears it can be something that nobody sees, such as the daily clean-up. So it stays in the list.
#[test]
fn what_a_cut_off_undo_left_behind_is_said_until_somebody_sees_it() {
    let p = new();
    p.edit(1, "by the agent\n", 0);
    p.undo(&[]);
    cut_off(&p);
    fs::write(p.top.join(name(1)), "file 1\nagent\n").unwrap();
    damage(&p, "by the agent\n", false);
    assert!(p.git.desk_tidy(&p.desk).is_err());
    // Savrion starts again, and the user works on.
    let git = Git::new(p.top.parent().unwrap().join("data")).unwrap();
    for _ in 0..2 {
        git.desk_look(&p.desk, None).unwrap();
        let did = git.desk_did(&p.desk, &A.to_string(), None).unwrap();
        let says: Vec<_> = did.no_undo.iter().map(|l| (l.path.as_str(), l.why.contains("cut off"))).collect();
        assert_eq!(says, [(name(1).as_str(), true)], "{:?}", did.no_undo);
    }
    let undo = p.undo(&[]);
    assert_eq!((undo.back.len(), left(&undo)), (0, vec![name(1).as_str()]), "{undo:?}");
    assert_eq!(p.text(1), "file 1\nagent\n");
}

/// The good text is in the folder. So our damaged copy of it is made again, before the next edit takes that one away.
#[test]
fn a_damaged_copy_is_made_again_from_the_folder() {
    for gone in [false, true] {
        let p = new();
        p.edit(1, "by the agent\n", 0);
        p.undo(&[]);
        cut_off(&p);
        damage(&p, "file 1\n", gone);
        let _ = p.git.desk_look(&p.desk, None);
        assert_eq!(p.text(1), "file 1\n");
        p.edit(1, "by the agent again\n", 0);
        let undo = p.undo(&[]);
        assert_eq!((undo.back.clone(), p.text(1).as_str()), (vec![name(1)], "file 1\n"), "{gone}: {undo:?}");
    }
}

/// The agent made a folder in the place of a file, and another copy is damaged.
#[test]
fn a_file_in_the_place_of_a_folder_never_stops_the_work() {
    let p = new();
    let (inside, task) = (format!("{}/in.txt", name(1)), A.to_string());
    let files = [name(1), inside.clone(), name(3)];
    p.git.desk_before(&p.desk, &files).unwrap();
    p.git.desk_begin(&p.desk, &task, "e", &files).unwrap();
    fs::remove_file(p.top.join(name(1))).unwrap();
    fs::create_dir(p.top.join(name(1))).unwrap();
    fs::write(p.top.join(&inside), "by the agent 1\n").unwrap();
    fs::write(p.top.join(name(3)), "by the agent 3\n").unwrap();
    p.git.desk_end(&p.desk, &task, "e", &files).unwrap();
    p.undo(&[]);
    assert_eq!((p.text(1).as_str(), p.text(3).as_str()), ("file 1\n", "file 3\n"));
    cut_off(&p);
    damage(&p, "by the agent 3\n", false);
    let _ = p.git.desk_look(&p.desk, None);
    p.git.desk_look(&p.desk, None).unwrap();
    assert_eq!((p.text(1).as_str(), p.text(3).as_str()), ("file 1\n", "file 3\n"));
}

/// Only the copy of what the agent wrote is damaged. An Undo of everything leaves the file, but by its name it comes back.
#[test]
fn a_file_that_was_cut_off_comes_back_by_its_name() {
    let p = new();
    p.edit(1, "by the agent\n", 0);
    p.undo(&[]);
    cut_off(&p);
    fs::write(p.top.join(name(1)), "file 1\nagent\n").unwrap();
    damage(&p, "by the agent\n", false);
    assert!(p.git.desk_look(&p.desk, None).is_err());
    let undo = p.undo(&[]);
    assert!(undo.back.is_empty() && undo.left[0].why.contains("by itself"), "{undo:?}");
    let undo = p.undo(&[name(1)]);
    assert_eq!((undo.back.clone(), p.text(1).as_str()), (vec![name(1)], "file 1\n"), "{undo:?}");
    let did = p.git.desk_did(&p.desk, &A.to_string(), None).unwrap();
    assert!(did.files.is_empty() && did.no_undo.is_empty(), "{:?} {:?}", did.files, did.no_undo);
}

/// It went, as asked. That our copy of it is damaged doesn't matter anymore.
#[test]
fn a_new_file_that_an_undo_removed_is_over() {
    let p = new();
    p.edit(7, "by the agent\n", 0);
    p.undo(&[]);
    assert!(!p.top.join(name(7)).exists());
    cut_off(&p);
    damage(&p, "by the agent\n", false);
    p.git.desk_look(&p.desk, None).unwrap();
    let did = p.git.desk_did(&p.desk, &A.to_string(), None).unwrap();
    assert!(did.files.is_empty() && did.no_undo.is_empty(), "{:?} {:?}", did.files, did.no_undo);
}

/// On a Mac and Linux no program can keep us from a file for a moment, so this never gets better by itself.
#[cfg(unix)]
#[test]
fn a_copy_that_may_not_be_read_stops_nothing() {
    use std::os::unix::fs::PermissionsExt;
    let p = new();
    p.edit(1, "by the agent\n", 0);
    p.undo(&[]);
    cut_off(&p);
    fs::set_permissions(copy_of(&p, "by the agent\n"), fs::Permissions::from_mode(0o000)).unwrap();
    p.git.desk_look(&p.desk, None).unwrap();
    assert_eq!(p.text(1), "file 1\n");
}

/// The same on Windows, where only the time says that it isn't for a moment.
#[cfg(windows)]
#[test]
fn a_copy_that_is_locked_for_more_than_a_day_stops_nothing() {
    use std::os::windows::fs::OpenOptionsExt;
    let p = new();
    p.edit(1, "by the agent\n", 0);
    p.undo(&[]);
    cut_off(&p);
    let _held = File::options().read(true).share_mode(0).open(copy_of(&p, "by the agent\n")).unwrap();
    assert!(p.git.desk_look(&p.desk, None).is_err());
    let log = p.git.desk_dir(&p.desk.key).join("log");
    let text = fs::read_to_string(&log).unwrap();
    let start = text.trim_end().rfind('\n').unwrap() + 1;
    let mut line: serde_json::Value = serde_json::from_str(&text[start..]).unwrap();
    line["at"] = (book::now() - 25 * 3600 * SECOND).into();
    fs::write(&log, format!("{}{line}\n", &text[..start])).unwrap();
    p.git.desk_look(&p.desk, None).unwrap();
    assert_eq!(p.text(1), "file 1\n");
}

/// Another program has our copy open for a moment. That isn't damage, so it has to be tried again.
#[cfg(windows)]
#[test]
fn a_copy_that_is_locked_for_a_moment_is_not_damaged() {
    use std::os::windows::fs::OpenOptionsExt;
    let p = new();
    p.edit(1, "by the agent\n", 0);
    let hold = |text| File::options().read(true).share_mode(0).open(copy_of(&p, text)).unwrap();
    let held = hold("file 1\n");
    let undo = p.undo(&[]);
    assert!(undo.back.is_empty() && undo.left[0].why.contains("Try again"), "{undo:?}");
    drop(held);
    assert_eq!(p.undo(&[]).back, [name(1)]);
    cut_off(&p);
    fs::write(p.top.join(name(1)), "fil").unwrap();
    let held = hold("by the agent\n");
    assert!(p.git.desk_look(&p.desk, None).is_err());
    drop(held);
    p.git.desk_look(&p.desk, None).unwrap();
    assert_eq!(p.text(1), "by the agent\n");
}

/// Git LFS has the file, and the user's Git only a note about it. Somebody touches it, such as a backup.
#[test]
fn a_file_of_lfs_that_is_only_touched_did_not_change() {
    let mut p = new();
    let git = |args: &[&str]| {
        let o = sys::command(Path::new("git")).current_dir(&p.top).args(args).output().unwrap();
        assert!(o.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&o.stderr));
    };
    fs::write(p.top.join(".gitattributes"), "*.bin filter=lfs\n").unwrap();
    fs::write(p.top.join("film.bin"), "the film itself, that is not in Git\n").unwrap();
    std::thread::sleep(Duration::from_millis(50));
    git(&["config", "filter.lfs.clean", "cat >/dev/null; echo version https://git-lfs.github.com/spec/v1"]);
    git(&["add", "-A"]);
    git(&["commit", "-q", "-m", "film"]);
    // A desk that begins now, so it takes the film from the list of Git.
    p.desk = Desk { key: "q".into(), top: p.top.clone() };
    p.git.sit(&p.desk, &A.to_string()).unwrap();
    p.git.desk_look(&p.desk, Some(&A.to_string())).unwrap();
    p.git.desk_ready(&p.desk, &mut |_, _| true).unwrap();
    let film = p.top.join("film.bin");
    p.command(|| set_time(&film, time_of(&film)));
    // Also when a command names it.
    p.git.desk_begin_command(&p.desk, &A.to_string(), "n", &["film.bin".to_string()]).unwrap();
    set_time(&film, time_of(&film));
    p.git.desk_end(&p.desk, &A.to_string(), "n", &[]).unwrap();
    p.git.desk_look(&p.desk, None).unwrap();
    let did = p.git.desk_did(&p.desk, &A.to_string(), None).unwrap();
    assert!(did.files.is_empty() && did.no_undo.is_empty(), "{:?} {:?}", did.files, did.no_undo);
}

/// A command ran, and something touched every file. Measured, not judged.
#[test]
#[ignore = "takes long"]
fn how_long_a_look_takes_after_a_command_and_a_touch() {
    let p = new();
    let file = |i: usize| p.top.join(format!("in/{}", i / 200)).join(name(i));
    for i in 0..20_000 {
        fs::create_dir_all(file(i).parent().unwrap()).unwrap();
        fs::write(file(i), format!("file {i}\n").repeat(500)).unwrap();
    }
    p.git.desk_ready(&p.desk, &mut |_, _| true).unwrap();
    p.command(|| {});
    (0..20_000).for_each(|i| set_time(&file(i), time_of(&file(i))));
    for turn in 1..4 {
        let begin = std::time::Instant::now();
        p.git.desk_look(&p.desk, Some(&A.to_string())).unwrap();
        println!("MEASURED look {turn} after a command and a touch of all: {} ms", begin.elapsed().as_millis());
    }
}

/// An Undo of many files, with the question before it. Measured, not judged.
#[test]
#[ignore = "takes long"]
fn how_long_an_undo_takes() {
    for files in [10, 1000] {
        let p = new();
        let file = |i: usize| p.top.join("in").join(name(i));
        fs::create_dir(p.top.join("in")).unwrap();
        (0..files).for_each(|i| fs::write(file(i), format!("file {i}\n").repeat(500)).unwrap());
        p.git.desk_ready(&p.desk, &mut |_, _| true).unwrap();
        p.command(|| (0..files).for_each(|i| fs::write(file(i), format!("agent {i}\n").repeat(500)).unwrap()));
        for (what, look) in [("the question before an Undo", true), ("an Undo", false)] {
            let begin = std::time::Instant::now();
            let (undo, _) = p.git.desk_undo(&p.desk, &A.to_string(), None, None, look).unwrap();
            println!("MEASURED {what} of {files} files: {} ms", begin.elapsed().as_millis());
            assert_eq!(undo.back.len(), files);
        }
    }
}

/// Before an Undo our copies are compared with their number, so a large file takes the longest. Measured, not judged.
#[test]
#[ignore = "takes long"]
fn how_long_an_undo_of_a_large_file_takes() {
    let p = new();
    let text = "a line of a large file\n".repeat(3_900_000);
    fs::write(p.top.join(name(7)), &text).unwrap();
    let begin = std::time::Instant::now();
    assert_eq!(super::sum::of(text.as_bytes()).len(), 40);
    println!("MEASURED only the number of 90 MB: {} ms", begin.elapsed().as_millis());
    p.git.desk_ready(&p.desk, &mut |_, _| true).unwrap();
    let time = |what: &str, run: &dyn Fn()| {
        let begin = std::time::Instant::now();
        run();
        println!("MEASURED {what} of 90 MB: {} ms", begin.elapsed().as_millis());
    };
    time("an edit", &|| p.edit(7, "by the agent\n", 0));
    for (what, look) in [("the question before an Undo", true), ("an Undo", false)] {
        time(what, &|| {
            let (undo, _) = p.git.desk_undo(&p.desk, &A.to_string(), None, None, look).unwrap();
            assert_eq!(undo.back, [name(7)], "{undo:?}");
        });
    }
}

/// What writing one file back is made of, for 1000 files, and what several at a time would do. The same steps as in
/// `Room::write_one`: each file is on the disk before the next one of that thread. Measured, not judged.
#[test]
#[ignore = "takes long"]
fn where_the_time_of_an_undo_goes() {
    use std::io::{Read, Seek, Write};
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};
    let dir = tempfile::tempdir().unwrap();
    let file = |i: usize| dir.path().join(name(i));
    let steps = ["open", "read", "length", "write", "to the disk", "close"];
    for (threads, turn) in [(1, 1), (1, 2), (4, 1), (4, 2), (8, 1), (8, 2), (16, 1), (16, 2)] {
        (0..1000).for_each(|i| fs::write(file(i), format!("agent {i}\n").repeat(500)).unwrap());
        let (next, all) = (AtomicUsize::new(0), Mutex::new([Duration::ZERO; 6]));
        let work = || {
            let mut took = [Duration::ZERO; 6];
            loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                if i >= 1000 {
                    break;
                }
                let new = format!("file {i}\n").repeat(500);
                let (mut n, mut last) = (0, std::time::Instant::now());
                let mut step = || {
                    took[n] += last.elapsed();
                    (n, last) = (n + 1, std::time::Instant::now());
                };
                let mut f = sys::open_alone(&file(i)).unwrap();
                step();
                f.read_to_end(&mut vec![]).unwrap();
                step();
                f.set_len(new.len() as u64).unwrap();
                f.rewind().unwrap();
                step();
                f.write_all(new.as_bytes()).unwrap();
                step();
                f.sync_all().unwrap();
                step();
                drop(f);
                step();
            }
            let mut all = all.lock().unwrap();
            all.iter_mut().zip(took).for_each(|(a, t)| *a += t);
        };
        let begin = std::time::Instant::now();
        std::thread::scope(|s| {
            for _ in 0..threads {
                s.spawn(work);
            }
        });
        let whole = begin.elapsed().as_millis();
        let all = all.lock().unwrap();
        let each: Vec<String> = steps.iter().zip(all.iter()).map(|(s, t)| format!("{s} {}", t.as_millis())).collect();
        println!("MEASURED 1000 files, {threads} at a time, turn {turn}: {whole} ms. Together: {}", each.join(", "));
    }
}

/// Ways to have 1000 files on the disk of Windows: now each file waits until the disk itself says that it's there. Measured,
/// not judged. It says nothing about a sudden stop.
#[cfg(windows)]
#[test]
#[ignore = "takes long"]
fn ways_to_wait_for_the_disk() {
    use std::io::{Read, Seek, Write};
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Wdk::Storage::FileSystem::NtFlushBuffersFileEx;
    use windows_sys::Win32::System::IO::IO_STATUS_BLOCK;
    // As the documentation of Windows has them for this function.
    const ALL: u32 = 0;
    const ONLY_DATA_NO_WAIT: u32 = 1;
    const NO_WAIT: u32 = 2;
    const DATA_AND_WAIT: u32 = 4;
    let flush = |f: &File, how: u32| {
        let mut said = IO_STATUS_BLOCK::default();
        // SAFETY: the file is open for as long as this takes, and `said` is ours.
        let code = unsafe { NtFlushBuffersFileEx(f.as_raw_handle(), how, std::ptr::null(), 0, &mut said) };
        assert!(code >= 0, "way {how} isn't possible here: {code:#x}");
    };
    let dir = tempfile::tempdir().unwrap();
    let file = |i: usize| dir.path().join(name(i));
    let ways = [
        ("wait for each, as now", ALL, 0),
        ("wait for each, only what is in it", DATA_AND_WAIT, 0),
        ("no wait, then one for all", NO_WAIT, 1),
        ("no wait and only what is in it, then one for all", ONLY_DATA_NO_WAIT, 1),
        ("no wait at all, so not safe", NO_WAIT, 0),
    ];
    for turn in 1..4 {
        for (what, how, waits) in ways {
            (0..1000).for_each(|i| fs::write(file(i), format!("agent {i}\n").repeat(500)).unwrap());
            // Nothing of before may count.
            let last = File::create(dir.path().join("last")).unwrap();
            last.sync_all().unwrap();
            let begin = std::time::Instant::now();
            for i in 0..1000 {
                let new = format!("file {i}\n").repeat(500);
                let mut f = sys::open_alone(&file(i)).unwrap();
                f.read_to_end(&mut vec![]).unwrap();
                f.set_len(new.len() as u64).unwrap();
                f.rewind().unwrap();
                f.write_all(new.as_bytes()).unwrap();
                flush(&f, how);
            }
            for _ in 0..waits {
                (&last).write_all(b"x").unwrap();
                last.sync_all().unwrap();
            }
            println!("MEASURED turn {turn}, {what}: {} ms", begin.elapsed().as_millis());
        }
    }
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
