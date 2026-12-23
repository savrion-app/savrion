//! The list that stays in memory is the same as the one on the disk: after every kind of step, with two engines, when time
//! and size say nothing, and after a crash at any moment. And it's let go in time.

use super::Desk;
use super::book::{self, Book, Line, Side};
use super::shelf::MOST;
use super::store::From;
use super::sum;
use crate::{Git, sys};
use protocol::Id;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, SystemTime};

const A: &str = "task-a";
const B: &str = "task-b";
const FILES: usize = 12;

struct Place {
    _dir: tempfile::TempDir,
    data: PathBuf,
    top: PathBuf,
    git: Git,
    desk: Desk,
}

fn name(i: usize) -> String {
    format!("src/part {}/file {i}.txt", i % 3)
}

fn write(top: &Path, name: &str, text: &str) {
    let to = top.join(name);
    fs::create_dir_all(to.parent().unwrap()).unwrap();
    fs::write(to, text).unwrap();
}

/// A project of the user in their own Git.
fn new() -> Place {
    let dir = tempfile::tempdir().unwrap();
    let (data, top) = (dir.path().join("data"), dir.path().join("shop"));
    for i in 0..FILES {
        write(&top, &name(i), &format!("file {i}\n"));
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
    let git = Git::new(data.clone()).unwrap();
    let desk = Desk { key: "p".into(), top: top.clone() };
    for task in [A, B] {
        git.sit(&desk, &task.to_string()).unwrap();
    }
    Place { _dir: dir, data, top, git, desk }
}

fn before(git: &Git, desk: &Desk, file: &str) {
    git.desk_before(desk, &[file.to_string()]).unwrap();
}

/// What the engine does around an edit of an agent.
fn edit(git: &Git, desk: &Desk, task: &str, file: &str, text: &str) {
    let (task, files) = (task.to_string(), [file.to_string()]);
    before(git, desk, file);
    git.desk_begin(desk, &task, "e", &files).unwrap();
    write(&desk.top, file, text);
    git.desk_end(desk, &task, "e", &files).unwrap();
    git.desk_shared(desk, &task, &files).unwrap();
}

fn same(is: &Book, read: &Book, what: &str) {
    assert!(is.lines() == read.lines(), "{what}: other lines, {} and {}", is.lines().len(), read.lines().len());
    assert!(is.table() == read.table(), "{what}: another table, {} and {}", is.table().len(), read.table().len());
    assert_eq!(is.fresh(), read.fresh(), "{what}");
}

/// What the next one who comes here works with is what is on the disk.
fn check(git: &Git, desk: &Desk, what: &str) {
    let room = git.room(desk).unwrap();
    same(&room.book, &Book::open(&git.desk_dir(&desk.key)).unwrap(), what);
}

/// The same, and nothing had to be read for it.
fn check_kept(git: &Git, desk: &Desk, what: &str) {
    let _hold = git.hold("desk", &desk.key).unwrap();
    let book = git.shelf.take(&desk.key).unwrap_or_else(|| panic!("{what}: it wasn't kept"));
    assert!(book.is_current(), "{what}: it isn't current");
    same(&book, &Book::open(&git.desk_dir(&desk.key)).unwrap(), what);
    git.shelf.put(&desk.key, book);
}

/// Numbers that look random and are the same in every run.
struct Dice(u64);

impl Dice {
    fn next(&mut self, most: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as usize % most
    }
}

#[test]
fn after_every_step_it_is_what_the_disk_says() {
    for seed in [0x9e37_79b9_7f4a_7c15, 0x1234_5678_9abc_def1] {
        let (p, mut dice) = (new(), Dice(seed));
        let (git, desk) = (&p.git, &p.desk);
        let _awake = git.desk_awake(desk);
        git.desk_look(desk, Some(&A.to_string())).unwrap();
        check_kept(git, desk, "the first look");
        for n in 0..90 {
            let (task, file) = ([A, B][dice.next(2)], name(dice.next(FILES + 4)));
            let full = p.top.join(&file);
            // Often as long as what was there.
            let text = format!("{:04} of {}\n", dice.next(10_000), dice.next(2) * 1000);
            let step = dice.next(12);
            match step {
                0..4 => edit(git, desk, task, &file, &text),
                4 => write(&p.top, &file, &text),
                5 => drop(fs::remove_file(&full)),
                6 => drop(fs::rename(&full, p.top.join(name(dice.next(FILES + 4))))),
                7 | 8 => drop(git.desk_look(desk, (step == 7).then(|| task.to_string()).as_ref()).unwrap()),
                9 | 10 => {
                    git.desk_ready(desk, &mut |_, _| true).unwrap();
                    git.desk_begin_command(desk, &task.to_string(), "c", std::slice::from_ref(&file)).unwrap();
                    write(&p.top, &file, &text);
                    git.desk_end(desk, &task.to_string(), "c", &[]).unwrap();
                }
                _ => drop(git.desk_undo(desk, &task.to_string(), None, None, false).unwrap()),
            }
            check_kept(git, desk, &format!("step {n} of {seed:x}, kind {step}"));
        }
    }
}

#[test]
fn two_engines_see_what_the_other_wrote_also_with_the_same_time() {
    let p = new();
    let (one, two) = (&p.git, &Git::new(p.data.join("..").join("data")).unwrap());
    let _awake = (one.desk_awake(&p.desk), two.desk_awake(&p.desk));
    one.desk_look(&p.desk, None).unwrap();
    let files = ["log", "table"].map(|f| one.desk_dir(&p.desk.key).join(f));
    for n in 0..24 {
        let (git, other) = if n % 2 == 0 { (one, two) } else { (two, one) };
        // The other one has it in memory now.
        check(other, &p.desk, "before");
        let times = files.each_ref().map(|f| fs::metadata(f).unwrap().modified().unwrap());
        edit(git, &p.desk, [A, B][n % 2], &name(n % 3), &format!("text {n:04}\n"));
        if n % 5 == 4 {
            git.desk_look(&p.desk, None).unwrap();
        }
        for (file, time) in files.iter().zip(times) {
            File::options().write(true).open(file).unwrap().set_modified(time).unwrap();
        }
        check(other, &p.desk, &format!("{n}, by the other engine"));
        check(git, &p.desk, &format!("{n}, by this engine"));
    }
}

/// The project twice in Savrion, once through a link, and an engine that reaches its own data through a link.
#[cfg(unix)]
#[test]
fn one_folder_with_two_names() {
    let p = new();
    let link = p.data.parent().unwrap().join("link");
    std::os::unix::fs::symlink(p.data.parent().unwrap(), &link).unwrap();
    let (one, two) = (&p.git, &Git::new(link.join("data")).unwrap());
    let other = Desk { key: "q".into(), top: link.join("shop") };
    one.sit(&other, &B.to_string()).unwrap();
    let desks = [&p.desk, &other];
    let _awake = desks.map(|d| (one.desk_awake(d), two.desk_awake(d)));
    for desk in desks {
        one.desk_look(desk, None).unwrap();
    }
    for n in 0..16 {
        let (git, desk) = ([one, two][n % 2], desks[n / 2 % 2]);
        edit(git, desk, [A, B][n / 2 % 2], &name(1), &format!("text {n:04}\n"));
        if n % 5 == 4 {
            git.desk_look(desk, None).unwrap();
        }
        for desk in desks {
            check(one, desk, &format!("{n}, the first engine"));
            check(two, desk, &format!("{n}, the engine through a link"));
        }
    }
}

#[test]
fn it_has_when_each_file_changed_last() {
    let p = new();
    let _awake = p.git.desk_awake(&p.desk);
    p.git.desk_look(&p.desk, None).unwrap();
    check_kept(&p.git, &p.desk, "after a look");
    let book = p.git.shelf.take(&p.desk.key).unwrap();
    assert!(book.table().len() == FILES && book.table().values().all(|k| k.change > 0));
    p.git.shelf.put(&p.desk.key, book);
    // Only that says that the user wrote in this file, and the list from memory sees it.
    let full = p.top.join(name(1));
    let time = fs::metadata(&full).unwrap().modified().unwrap();
    fs::write(&full, "FILE 1\n").unwrap();
    File::options().write(true).open(&full).unwrap().set_modified(time).unwrap();
    edit(&p.git, &p.desk, A, &name(1), "by the agent\n");
    p.git.desk_undo(&p.desk, &A.to_string(), None, None, false).unwrap();
    assert_eq!(fs::read_to_string(&full).unwrap(), "FILE 1\n");
}

/// Nobody of Savrion does this. A backup that is put back, or a hand, can.
#[test]
fn other_bytes_with_the_same_size_and_time_are_seen() {
    let p = new();
    let _awake = p.git.desk_awake(&p.desk);
    p.git.desk_look(&p.desk, None).unwrap();
    edit(&p.git, &p.desk, A, &name(1), "by the agent\n");
    let dir = p.git.desk_dir(&p.desk.key);
    for (file, before) in [("log", "\"at\":".to_string()), ("table", format!("{}\0", name(2)))] {
        check_kept(&p.git, &p.desk, file);
        let path = dir.join(file);
        let time = fs::metadata(&path).unwrap().modified().unwrap();
        let mut bytes = fs::read(&path).unwrap();
        let at = bytes.windows(before.len()).rposition(|w| w == before.as_bytes()).unwrap() + before.len();
        bytes[at] = if bytes[at] == b'1' { b'2' } else { b'1' };
        fs::write(&path, &bytes).unwrap();
        File::options().write(true).open(&path).unwrap().set_modified(time).unwrap();
        check(&p.git, &p.desk, file);
    }
}

#[test]
fn a_crash_at_any_byte_of_the_last_line() {
    let p = new();
    let (git, desk) = (&p.git, &p.desk);
    let _awake = git.desk_awake(desk);
    git.desk_look(desk, Some(&A.to_string())).unwrap();
    edit(git, desk, A, &name(1), "one\n");
    let dir = git.desk_dir(&desk.key);
    let at = |file: &str| dir.join(file);
    let is = || (fs::read(at("log")).unwrap(), fs::read(at("table")).unwrap());

    // In the middle of a line of an edit.
    let short = is().0;
    edit(git, desk, A, &name(2), "two\n");
    let (long, _) = is();
    assert!(long.starts_with(&short) && long.len() > short.len());
    for cut in short.len()..=long.len() {
        fs::write(at("log"), &long).unwrap();
        check(git, desk, "all of it");
        fs::write(at("log"), &long[..cut]).unwrap();
        check(git, desk, &format!("cut at {cut} of {}", long.len()));
        let lines = git.room(desk).unwrap().book.lines().len();
        let whole = |b: &[u8]| b.iter().filter(|b| **b == b'\n').count();
        assert_eq!(lines, whole(&long[..cut]), "cut at {cut}");
    }

    // In the middle of a look that saves the table: that one is there already, with a name of its own.
    fs::write(at("log"), &long).unwrap();
    let old = is();
    write(&p.top, &name(3), "by the user\n");
    git.desk_look(desk, None).unwrap();
    let new = is();
    assert!(new.0.starts_with(&old.0) && new.1 != old.1);
    for cut in old.0.len()..=new.0.len() {
        fs::write(at("log"), &old.0).unwrap();
        fs::write(at("table"), &old.1).unwrap();
        check(git, desk, "before the look");
        fs::write(at("table.new"), &new.1).unwrap();
        fs::write(at("log"), &new.0[..cut]).unwrap();
        check(git, desk, &format!("a look cut at {cut}"));
        assert!(!at("table.new").exists());
        assert_eq!(is().1 == new.1, cut == new.0.len(), "a look cut at {cut}");
    }
}

const CHILD: &str = "SAVRION_TEST_EDITS_IN";

/// The engine that is ended halfway, started by the test below.
#[test]
#[ignore = "another test starts it"]
fn an_engine_that_edits_until_it_is_ended() {
    let Some(dir) = std::env::var_os(CHILD).map(PathBuf::from) else { return };
    let git = Git::new(dir.join("data")).unwrap();
    let desk = Desk { key: "p".into(), top: dir.join("shop") };
    let _awake = git.desk_awake(&desk);
    let begun = book::now();
    for n in 0.. {
        let text = format!("{begun} {n}\n");
        edit(&git, &desk, A, &name(n % 2), &text);
        // From here on it may never be lost.
        println!("\nKEPT {}", sum::of(text.as_bytes()));
        std::io::stdout().flush().unwrap();
        if n % 4 == 3 {
            write(&desk.top, &name(5), &text);
            git.desk_look(&desk, None).unwrap();
        }
    }
}

#[test]
fn an_engine_that_is_ended_at_any_moment_loses_nothing() {
    let (p, mut dice) = (new(), Dice(0x5bd1_e995_1234_5677));
    let _awake = p.git.desk_awake(&p.desk);
    p.git.desk_look(&p.desk, None).unwrap();
    let mut all = 0;
    for round in 0..25 {
        check(&p.git, &p.desk, "before it");
        let mut child = sys::command(&std::env::current_exe().unwrap())
            .args(["--exact", "desk::book_tests::an_engine_that_edits_until_it_is_ended", "--ignored", "--nocapture"])
            .env(CHILD, p.data.parent().unwrap())
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        std::thread::sleep(Duration::from_millis(250 + dice.next(700) as u64));
        child.kill().unwrap();
        child.wait().unwrap();
        let mut said = String::new();
        child.stdout.take().unwrap().read_to_string(&mut said).unwrap();
        // The engine that was here all the time goes on.
        let what = format!("round {round}");
        check(&p.git, &p.desk, &what);
        // The first one put right what was left halfway, and only what is whole stays.
        check(&p.git, &p.desk, &what);
        check_kept(&p.git, &p.desk, &what);
        let room = p.git.room(&p.desk).unwrap();
        for id in said.lines().filter_map(|l| l.strip_prefix("KEPT ")).filter(|id| id.len() == 40) {
            all += 1;
            let side = Side::Blob(id.to_string());
            assert!(room.book.ones(0).any(|o| o.after == side && o.tasks == [A]), "{what}: {id} isn't in the log");
            assert_eq!(room.bytes(&[id]).unwrap().len(), 1, "{what}: {id} has no bytes");
        }
    }
    assert!(all > 10, "only {all} edits, so this says little");
}

#[test]
fn it_is_let_go_when_the_last_agent_sleeps() {
    let p = new();
    let key = p.desk.key.as_str();
    let look = || drop(p.git.desk_look(&p.desk, None).unwrap());
    look();
    assert!(!p.git.shelf.has(key), "nobody is awake");
    let (one, two) = (p.git.desk_awake(&p.desk), p.git.desk_awake(&p.desk));
    look();
    assert!(p.git.shelf.has(key) && p.git.shelf.weight() > 0);
    drop(one);
    assert!(p.git.shelf.has(key), "another agent still works there");
    drop(two);
    assert!(!p.git.shelf.has(key) && p.git.shelf.weight() == 0);
    look();
    assert!(!p.git.shelf.has(key));
    // The chats go, and with them the folder of its list.
    let _awake = p.git.desk_awake(&p.desk);
    look();
    for task in [A, B] {
        p.git.leave_desk(&task.to_string()).unwrap();
    }
    assert!(!p.git.shelf.has(key));
    p.git.sit(&p.desk, &A.to_string()).unwrap();
    look();
    check_kept(&p.git, &p.desk, "a new list with the same name");
}

#[test]
fn all_lists_together_have_a_limit() {
    let tmp = tempfile::tempdir().unwrap();
    let git = Git::new(tmp.path().join("data")).unwrap();
    let list = |key: &str, files: usize| -> (Id, Book) {
        let dir = tmp.path().join(key);
        fs::create_dir(&dir).unwrap();
        let mut text = b"0\0".to_vec();
        for i in 0..files {
            write!(text, "packages/area-{:02}/src/component-{i:07}.ts\0{i}\0{i}\0t{i:040x}\0", i % 25).unwrap();
        }
        text.push(0);
        fs::write(dir.join("table"), text).unwrap();
        (key.to_string(), Book::open(&dir).unwrap())
    };
    let awake = ["a", "b", "c", "large", "other"].map(|k| git.desk_awake(&Desk { key: k.into(), top: "x".into() }));
    let put = |(key, book): (Id, Book)| git.shelf.put(&key, book);
    for key in ["a", "b", "c"] {
        put(list(key, 60_000));
        assert!(git.shelf.has(key) && git.shelf.weight() <= MOST, "{key}: {}", git.shelf.weight());
    }
    assert!(!git.shelf.has("a"), "the one that was used longest ago goes first");
    put(list("large", 100_000));
    assert!(git.shelf.has("large") && git.shelf.weight() <= MOST, "{}", git.shelf.weight());
    put(list("other", 250_000));
    assert!(!git.shelf.has("other") && git.shelf.has("large"));
    drop(awake);
    assert_eq!(git.shelf.weight(), 0);
}

#[test]
fn a_book_that_broke_halfway_does_not_stay() {
    let p = new();
    p.git.desk_look(&p.desk, None).unwrap();
    let dir = p.git.desk_dir(&p.desk.key);
    let mut book = Book::open(&dir).unwrap();
    assert!(book.can_stay() && book.is_current());
    let table = book.take_table();
    assert!(!book.can_stay());
    book.give_table(table);
    assert!(book.can_stay());
    // There is a folder with that name, so the line can't be written.
    fs::rename(dir.join("log"), dir.join("away")).unwrap();
    fs::create_dir(dir.join("log")).unwrap();
    assert!(book.add(Line::Look { at: 1, snap: None, full: true, dids: vec![] }, true).is_err());
    assert!(!book.can_stay());
}

#[test]
fn the_next_edit_of_a_file_starts_no_git_and_still_sees_what_the_user_typed() {
    let p = new();
    let (git, desk, file) = (&p.git, &p.desk, name(1));
    let _awake = git.desk_awake(desk);
    git.desk_look(desk, None).unwrap();
    edit(git, desk, A, &file, "by the agent\n");
    // Git writes this file each time that it keeps something.
    let marks = git.desk_dir(&desk.key).join("marks");
    fs::remove_file(&marks).unwrap();
    let lines = || git.room(desk).unwrap().book.lines().len();
    let had = lines();
    before(git, desk, &file);
    assert!(!marks.exists() && lines() == had);

    // As long as it was, and at the same moment as far as the disk knows.
    let full = p.top.join(&file);
    let time = fs::metadata(&full).unwrap().modified().unwrap();
    fs::write(&full, "by the owner\n").unwrap();
    File::options().write(true).open(&full).unwrap().set_modified(time).unwrap();
    before(git, desk, &file);
    assert!(marks.exists() && lines() == had + 1);
    let room = git.room(desk).unwrap();
    let last = room.book.ones(had).last().unwrap();
    assert_eq!((&last.before, &last.after), (&side("by the agent\n"), &side("by the owner\n")));
    drop(room);

    // Our copy is lost: then Git keeps it again, as before.
    let id = sum::of(b"by the owner\n");
    let object = git.desk_dir(&desk.key).join("store.git").join("objects").join(&id[..2]).join(&id[2..]);
    fs::remove_file(&marks).unwrap();
    let mut open = fs::metadata(&object).unwrap().permissions();
    #[allow(clippy::permissions_set_readonly_false)]
    open.set_readonly(false);
    fs::set_permissions(&object, open).unwrap();
    fs::remove_file(&object).unwrap();
    before(git, desk, &file);
    assert!(object.exists() && marks.exists());
}

fn side(text: &str) -> Side {
    Side::Blob(sum::of(text.as_bytes()))
}

#[test]
fn our_sums_are_those_of_git() {
    let p = new();
    let room = p.git.room(&p.desk).unwrap();
    let all: Vec<Vec<u8>> =
        (0..=130).chain([4095, 70_000]).map(|n| (0..n).map(|i| (i * 7 + n) as u8).collect()).collect();
    let kept = room.keep(all.iter().cloned().map(From::Bytes).collect()).unwrap();
    for (bytes, kept) in all.iter().zip(kept) {
        assert_eq!(kept.has.unwrap(), sum::of(bytes), "{} bytes", bytes.len());
    }
}

/// How fast this disk writes down that a file changed. Only for the notes: nothing depends on it.
#[test]
#[ignore = "measures"]
fn how_long_one_tick_is() {
    let tmp = tempfile::tempdir().unwrap();
    let (file, mut times) = (tmp.path().join("a"), std::collections::BTreeSet::<SystemTime>::new());
    for _ in 0..300 {
        fs::write(&file, "x").unwrap();
        times.insert(fs::metadata(&file).unwrap().modified().unwrap());
    }
    println!("300 times written, {} different times", times.len());
}

/// Twenty lines, some of them written by somebody. `tail`: so many bytes after them that nobody touches.
fn twenty(with: &[(usize, &str)], tail: usize) -> String {
    let line = |i: usize| with.iter().find(|w| w.0 == i).map_or(format!("line {i}"), |w| w.1.to_string());
    let mut text = (0..20).map(|i| line(i) + "\n").collect::<String>();
    text += &"the same text again and again\n".repeat(tail / 30);
    text
}

fn users_git(top: &Path, args: &[&str]) {
    let who = ["-c", "user.name=Jan", "-c", "user.email=jan@example.invalid", "-c", "core.autocrlf=false"];
    let o = sys::command(Path::new("git")).current_dir(top).args(who).args(args).output().unwrap();
    assert!(o.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&o.stderr));
}

/// The agent edits, something happens, the agent edits again. Undo takes out both edits and nothing else. Small files go past
/// Git before the second edit, files above 1 MB don't.
#[test]
fn whatever_happens_between_two_edits() {
    type Between = fn(&Place, &str, usize);
    let user = |p: &Place, f: &str, tail| write(&p.top, f, &twenty(&[(2, "agent"), (10, "user")], tail));
    // What happens, and what has to be there after the Undo: with the line of the user or not.
    let ways: [(&str, Between, bool); 8] = [
        ("nothing", |_, _, _| {}, false),
        ("clean-up", |p, _, _| p.git.desk_tidy(&p.desk).unwrap(), false),
        ("the list is dropped", |p, _, _| p.git.shelf.forget(&p.desk.key), false),
        (
            "stash and pop",
            |p, _, _| ["stash", "stash pop"].iter().for_each(|c| users_git(&p.top, &c.split(' ').collect::<Vec<_>>())),
            false,
        ),
        ("checkout", |p, f, _| users_git(&p.top, &["checkout", "--", f]), false),
        (
            "commit, other branch and back",
            |p, _, _| {
                users_git(&p.top, &["switch", "-q", "-c", "side"]);
                users_git(&p.top, &["commit", "-q", "-a", "-m", "side"]);
                users_git(&p.top, &["switch", "-q", "main"]);
                users_git(&p.top, &["merge", "-q", "side"]);
            },
            false,
        ),
        ("the user saves", |_, _, _| {}, true),
        ("clean-up, and the user saves", |p, _, _| p.git.desk_tidy(&p.desk).unwrap(), true),
    ];
    for tail in [0, 2 << 20] {
        for (what, between, saves) in ways {
            let (p, file) = (new(), name(1));
            write(&p.top, &file, &twenty(&[], tail));
            users_git(&p.top, &["commit", "-q", "-a", "-m", "twenty lines"]);
            let _awake = p.git.desk_awake(&p.desk);
            p.git.desk_look(&p.desk, Some(&A.to_string())).unwrap();
            edit(&p.git, &p.desk, A, &file, &twenty(&[(2, "agent")], tail));
            between(&p, &file, tail);
            if saves {
                // The time of a file can be a moment behind the time of the step that just ended.
                std::thread::sleep(Duration::from_millis(100));
                user(&p, &file, tail);
            }
            let now = fs::read_to_string(p.top.join(&file)).unwrap();
            edit(&p.git, &p.desk, A, &file, &now.replace("line 18\n", "agent again\n"));
            check(&p.git, &p.desk, what);
            let (undo, _) = p.git.desk_undo(&p.desk, &A.to_string(), None, None, false).unwrap();
            let want = twenty(if saves { &[(10, "user")] } else { &[] }, tail);
            let is = fs::read_to_string(p.top.join(&file)).unwrap();
            assert!(is == want, "{what}, {tail} more bytes: {undo:?}\n{}", &is[..is.len().min(300)]);
        }
    }
}

/// Really at the same time, each with its own list in memory.
#[test]
fn two_engines_at_the_same_time() {
    let p = new();
    let (one, two) = (&p.git, &Git::new(p.data.clone()).unwrap());
    let _awake = (one.desk_awake(&p.desk), two.desk_awake(&p.desk));
    one.desk_look(&p.desk, None).unwrap();
    std::thread::scope(|s| {
        for (git, task, from) in [(one, A, 0), (two, B, 6)] {
            let desk = &p.desk;
            s.spawn(move || {
                for n in 0..30 {
                    edit(git, desk, task, &name(from + n % 6), &format!("{task} {n}\n"));
                    if n % 7 == 6 {
                        git.desk_look(desk, None).unwrap();
                    }
                }
            });
        }
    });
    check(one, &p.desk, "the first engine");
    check(two, &p.desk, "the second engine");
    for (git, task) in [(two, A), (one, B)] {
        git.desk_undo(&p.desk, &task.to_string(), None, None, false).unwrap();
    }
    for i in 0..FILES {
        assert_eq!(fs::read_to_string(p.top.join(name(i))).unwrap(), format!("file {i}\n"), "{}", name(i));
    }
}

/// Needs a real small disk that is named in SAVRION_SMALL_DISK.
#[cfg(target_os = "linux")]
#[test]
#[ignore = "needs a small disk"]
fn a_disk_that_is_full_halfway_a_line() {
    let small = PathBuf::from(std::env::var_os("SAVRION_SMALL_DISK").unwrap());
    let dir = small.join("desk");
    fs::create_dir(&dir).unwrap();
    let line = |n: usize| {
        let one = super::book::One { path: "x".repeat(n), ..Default::default() };
        Line::Look { at: book::now(), snap: None, full: false, dids: vec![one] }
    };
    let mut book = Book::open(&dir).unwrap();
    book.add(line(10), true).unwrap();
    let (had, size) = (book.lines().to_vec(), fs::metadata(dir.join("log")).unwrap().len());
    let mut fill = File::create(small.join("fill")).unwrap();
    while fill.write_all(&[7; 4096]).is_ok() {}
    drop(fill);
    assert!(book.add(line(20_000), true).is_err() && !book.can_stay());
    assert!(fs::metadata(dir.join("log")).unwrap().len() > size, "nothing was written, so this says little");
    // Also with the disk still full.
    assert!(Book::open(&dir).unwrap().lines() == had);
    fs::remove_file(small.join("fill")).unwrap();
    let mut again = Book::open(&dir).unwrap();
    again.add(line(20_000), true).unwrap();
    assert_eq!(Book::open(&dir).unwrap().lines().len(), 2);
}
