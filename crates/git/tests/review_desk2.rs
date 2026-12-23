//! An independent review, second round: two chats and the user in one folder, with renames, folders, restarts and crashes.

mod common;
use common::*;
use git::{Desk, Git};
use protocol::Undo;
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

const A: &str = "task-a";
const B: &str = "task-b";

struct Room {
    w: World,
    desk: Desk,
    /// So all of this also holds for a list that stays in memory.
    _awake: git::Awake,
}

impl Room {
    fn new(w: World) -> Room {
        let desk = Desk { key: "p".into(), top: w.user.clone() };
        for t in [A, B] {
            w.git.sit(&desk, &t.to_string()).unwrap();
        }
        let _awake = w.git.desk_awake(&desk);
        Room { w, desk, _awake }
    }
    fn message(&self, task: &str) -> String {
        self.w.git.desk_look(&self.desk, Some(&task.to_string())).unwrap()
    }
    fn look(&self) {
        self.w.git.desk_look(&self.desk, None).unwrap();
    }
    fn edit(&self, task: &str, path: &str, text: impl AsRef<[u8]>) {
        let (t, p) = (task.to_string(), [path.to_string()]);
        self.w.git.desk_before(&self.desk, &p).unwrap();
        self.w.git.desk_begin(&self.desk, &t, "e", &p).unwrap();
        write(&self.w.user, path, text);
        self.w.git.desk_end(&self.desk, &t, "e", &p).unwrap();
    }
    /// As the engine does it now.
    fn command(&self, task: &str, run: impl FnOnce(&Path)) {
        let t = task.to_string();
        self.w.git.desk_ready(&self.desk, &mut |_, _| true).unwrap();
        self.w.git.desk_begin_command(&self.desk, &t, "c", &[]).unwrap();
        run(&self.w.user);
        self.w.git.desk_end(&self.desk, &t, "c", &[]).unwrap();
        self.look();
    }
    fn undo(&self, task: &str, from: Option<&str>) -> (Undo, String) {
        self.w.git.desk_undo(&self.desk, &task.to_string(), from, None, false).unwrap()
    }
    fn files(&self) -> BTreeMap<String, String> {
        let all = visible(&self.w.user).into_iter().filter(|(k, _)| !k.ends_with('/'));
        all.map(|(k, v)| (k, String::from_utf8_lossy(&v.0).into_owned())).collect()
    }
    fn restart(&mut self) {
        self.w.git = Git::new(self.w.dir.path().join("data")).unwrap();
        self._awake = self.w.git.desk_awake(&self.desk);
        for t in [A, B] {
            self.w.git.desk_over(&self.desk, &t.to_string(), true).unwrap();
        }
    }
    fn log(&self) -> std::path::PathBuf {
        self.w.dir.path().join("data/desks/p/log")
    }
}

/// Every text is written once, so it says who wrote it. What the user wrote and didn't throw away has to be somewhere after
/// both chats are undone, or the Undo has to say that it isn't.
#[test]
fn two_chats_and_the_user() {
    let seeds: u64 = std::env::var("SEEDS").ok().and_then(|s| s.parse().ok()).unwrap_or(3);
    let first: u64 = std::env::var("FIRST").ok().and_then(|s| s.parse().ok()).unwrap_or(1);
    let mut bad = vec![];
    for seed in first..first + seeds {
        let mut n = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
        let mut dice = |max: usize| {
            n ^= n << 13;
            n ^= n >> 7;
            n ^= n << 17;
            (n % max as u64) as usize
        };
        let w = if seed % 2 == 0 { World::new() } else { World::documents() };
        for f in ["one.txt", "Two.txt", "in/three.txt", "in/deep/four.txt", "five/5.txt"] {
            write(&w.user, f, format!("user start {f}\n"));
        }
        let mut r = Room::new(w);
        r.message(A);
        r.message(B);
        let names = [
            "one.txt",
            "Two.txt",
            "two.txt",
            "in",
            "in/three.txt",
            "in/deep",
            "in/deep/four.txt",
            "five",
            "five/5.txt",
            "new",
            "new/6.txt",
        ];
        let mut log = vec![];
        // Texts of the user that nobody but an agent took away.
        let mut mine: Vec<String> = r.files().into_values().collect();
        for round in 0..12 {
            let (who, what) = (dice(3), dice(5));
            let (a, b) = (names[dice(names.len())], names[dice(names.len())]);
            let act = |top: &Path| {
                let (p, q) = (top.join(a), top.join(b));
                match what {
                    0 => drop(if p.is_dir() { fs::remove_dir_all(&p) } else { fs::remove_file(&p) }),
                    1 if !q.exists() || fs::canonicalize(&p).ok() == fs::canonicalize(&q).ok() => {
                        let _ = q.parent().map(fs::create_dir_all).and_then(|_| fs::rename(&p, &q).ok());
                    }
                    1 => {}
                    _ => {
                        if p.parent().is_some_and(|d| fs::create_dir_all(d).is_ok()) {
                            let _ = fs::write(&p, format!("{} {round}\n", ["user", "a", "b"][who]));
                        }
                    }
                }
            };
            log.push(format!("{} {} {a} {b}", ["user", "a", "b"][who], ["rm", "mv", "write", "write", "write"][what]));
            let before = r.files();
            match who {
                0 => {
                    act(&r.w.user);
                    let after = r.files();
                    // What the user took away or wrote over is their own choice, also when an agent had it.
                    let took = before.values().filter(|t| !after.values().any(|n| n == *t)).collect::<Vec<_>>();
                    mine.retain(|t| !took.contains(&t));
                    mine.extend(
                        after.values().filter(|t| t.starts_with("user") && !before.values().any(|b| b == *t)).cloned(),
                    );
                    if dice(2) == 0 {
                        r.look();
                    }
                }
                w => {
                    let t = [A, B][w - 1];
                    if what > 1 && !r.w.user.join(a).is_dir() && dice(2) == 0 && !a.starts_with("new/") {
                        if r.w.user.join(a).parent().is_some_and(|d| d.is_dir()) {
                            r.edit(t, a, format!("{} {round}\n", ["a", "b"][w - 1]));
                        }
                    } else {
                        r.command(t, act);
                    }
                }
            }
            match dice(8) {
                0 => r.restart(),
                1 => drop(r.message([A, B][dice(2)])),
                _ => {}
            }
        }
        let then = r.files();
        let order = if dice(2) == 0 { [A, B] } else { [B, A] };
        let undos: Vec<Undo> = order.iter().map(|t| r.undo(t, None).0).collect();
        let now = r.files();
        let said = undos.iter().map(|u| u.left.len()).sum::<usize>();
        for (path, text) in then.iter().filter(|(_, t)| t.starts_with("user")) {
            if !now.values().any(|n| n == text) {
                bad.push(format!(
                    "seed {seed}: {path} had {text:?} before the Undo, and it's gone.\n  {log:?}\n  {undos:?}"
                ));
            }
        }
        for text in mine.iter().filter(|t| !now.values().any(|n| n == *t)) {
            if said == 0 {
                bad.push(format!(
                    "seed {seed}: {text:?} isn't back, and nothing says so.\n  {log:?}\n  {undos:?}\n  {now:?}"
                ));
            }
        }
    }
    assert!(bad.is_empty(), "{} bad\n{}", bad.len(), bad.join("\n"));
}

/// The computer stops after any number of files of one Undo. Then the user works in one of them before Savrion is open again.
#[test]
fn a_crash_between_two_files_of_an_undo() {
    for done in 0..=4 {
        for user in [None, Some("one.txt"), Some("gone.txt"), Some("made.txt"), Some("in/three.txt")] {
            let w = World::documents();
            for f in ["one.txt", "gone.txt", "in/three.txt"] {
                write(&w.user, f, format!("{f} of the user, with some more text in it\n"));
            }
            let mut r = Room::new(w);
            let begin = r.files();
            r.message(A);
            r.command(A, |top| {
                write(top, "one.txt", "agent\n");
                fs::remove_file(top.join("gone.txt")).unwrap();
                write(top, "made.txt", "agent\n");
                fs::remove_dir_all(top.join("in")).unwrap();
            });
            let agent = r.files();
            r.undo(A, None);
            let undone = r.files();
            assert_eq!(begin, undone);
            let text = fs::read_to_string(r.log()).unwrap();
            let end = text.trim_end().rfind('\n').unwrap() + 1;
            fs::write(r.log(), &text[..end]).unwrap();
            // Only the first `done` files were written: what goes comes first.
            for f in ["made.txt", "gone.txt", "in/three.txt", "one.txt"].iter().skip(done) {
                match agent.get(*f) {
                    Some(t) => write(&r.w.user, f, t),
                    None => drop(fs::remove_file(r.w.user.join(f))),
                }
            }
            let _ = fs::remove_dir(r.w.user.join("in"));
            if let Some(f) = user {
                write(&r.w.user, f, "what the user typed after the crash\n");
            }
            r.restart();
            r.look();
            let now = r.files();
            if let Some(f) = user {
                let is = now.get(f).map(String::as_str);
                assert_eq!(is, Some("what the user typed after the crash\n"), "{done} {f}");
            }
            let (u, _) = r.undo(A, None);
            let now = r.files();
            for (f, t) in begin.iter().filter(|(f, _)| user != Some(f.as_str())) {
                assert_eq!(now.get(f), Some(t), "{done} {user:?} {f} {u:?}");
            }
            if let Some(f) = user {
                let is = now.get(f).map(String::as_str);
                assert_eq!(is, Some("what the user typed after the crash\n"), "{done} {f} after Undo: {u:?}");
            }
        }
    }
}

/// One chat is undone while a command of the other one is busy.
#[test]
fn an_undo_while_the_other_chat_works() {
    let r = Room::new(World::documents());
    for f in ["a.txt", "b.txt", "both.txt"] {
        write(&r.w.user, f, lines(&[]));
    }
    let begin = r.files();
    r.message(A);
    r.message(B);
    r.edit(A, "a.txt", "agent a\n");
    r.edit(A, "both.txt", lines(&[(2, "agent a")]));
    let u = std::cell::RefCell::new(vec![]);
    r.command(B, |top| {
        write(top, "b.txt", "agent b\n");
        write(top, "both.txt", lines(&[(2, "agent a"), (30, "agent b")]));
        u.borrow_mut().push(r.undo(A, None).0);
        write(top, "late.txt", "agent b\n");
    });
    let now = r.files();
    assert_eq!(now["a.txt"], begin["a.txt"], "{u:?}");
    assert_eq!(now["both.txt"], lines(&[(30, "agent b")]), "{u:?}");
    let last = r.undo(B, None).0;
    assert_eq!(r.files(), begin, "{u:?} {last:?}");
}

/// The first thing a chat does is an edit, so nobody looked yet whether Git has the same bytes.
#[test]
fn the_first_step_is_an_edit_of_a_file_that_git_has_in_another_form() {
    let w = World::new();
    sh(&w.user, &["config", "core.autocrlf", "true"]);
    write(&w.user, "mixed.txt", "one\r\ntwo\nthree\r\n");
    commit_all(&w.user, "odd");
    std::thread::sleep(std::time::Duration::from_millis(1100));
    write(&w.user, "z", "z");
    commit_all(&w.user, "later");
    let r = Room::new(w);
    r.message(A);
    // The engine begins with this as soon as a message goes out.
    r.w.git.desk_ready(&r.desk, &mut |_, _| true).unwrap();
    r.edit(A, "mixed.txt", "agent\n");
    r.look();
    let (u, _) = r.undo(A, None);
    assert_eq!(read(&r.w.user, "mixed.txt"), b"one\r\ntwo\nthree\r\n", "{u:?}");
}

/// An agent gives a file of the user another name, and then something else of the user gets the old name.
#[test]
fn undo_of_a_rename_when_the_old_name_is_taken() {
    let mut bad = vec![];
    for (what, taken) in [("a new file", 0), ("a folder", 1), ("another chat", 2)] {
        let w = World::documents();
        write(&w.user, "plan.txt", "a year of work of the user\n");
        let r = Room::new(w);
        r.message(A);
        r.message(B);
        r.command(A, |top| fs::rename(top.join("plan.txt"), top.join("plan-old.txt")).unwrap());
        match taken {
            0 => write(&r.w.user, "plan.txt", "something new of the user\n"),
            1 => write(&r.w.user, "plan.txt/x.txt", "something new of the user\n"),
            _ => r.command(B, |top| write(top, "plan.txt", "agent b\n")),
        }
        r.look();
        let (u, before) = r.undo(A, None);
        let now = r.files();
        if !now.values().any(|t| t.starts_with("a year")) {
            let (again, _) = r.undo(A, Some(&before));
            let there = r.files().values().any(|t| t.starts_with("a year"));
            bad.push(format!("{what}: gone after {u:?}\n  after an Undo of the Undo there: {there} {again:?}"));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// Between an edit and its Undo the folder becomes a junction to somewhere else.
#[test]
fn undo_behind_a_junction() {
    let w = World::documents();
    let away = w.dir.path().join("elsewhere");
    write(&w.user, "in/a.txt", "of the user\n");
    let r = Room::new(w);
    r.message(A);
    r.edit(A, "in/a.txt", "agent\n");
    r.edit(A, "in/new.txt", "made by the agent\n");
    fs::rename(r.w.user.join("in"), &away).unwrap();
    junction(&r.w.user.join("in"), &away);
    let (u, _) = r.undo(A, None);
    assert_eq!(fs::read_to_string(away.join("a.txt")).unwrap(), "agent\n", "{u:?}");
    assert_eq!(fs::read_to_string(away.join("new.txt")).unwrap(), "made by the agent\n", "{u:?}");
    assert!(!u.left.is_empty(), "{u:?}");
}

/// An edit outside the folder, and after it one of the user in the same file.
#[test]
fn an_edit_outside_the_folder() {
    let w = World::documents();
    let out = w.dir.path().join("other");
    write(&out, "a.txt", lines(&[]));
    write(&out, "b.txt", lines(&[]));
    let mut r = Room::new(w);
    let name = |f: &str| out.join(f).to_string_lossy().replace('\\', "/");
    r.message(A);
    r.edit(A, &name("a.txt"), "agent\n");
    r.edit(A, &name("b.txt"), lines(&[(2, "agent")]));
    r.edit(A, &name("new.txt"), "agent\n");
    write(&out, "b.txt", lines(&[(2, "agent"), (30, "user")]));
    r.restart();
    let (u, _) = r.undo(A, None);
    assert_eq!(read(&out, "a.txt"), lines(&[]).as_bytes(), "{u:?}");
    assert_eq!(read(&out, "b.txt"), lines(&[(30, "user")]).as_bytes(), "{u:?}");
    assert!(!out.join("new.txt").exists(), "{u:?}");
}

/// A folder with far more than fits in the first second, and a script that writes over all of it.
#[test]
fn a_script_that_writes_over_2500_letters() {
    let w = World::documents();
    for i in 0..2500 {
        write(
            &w.user,
            &format!("letters/{}/{i}.docx", i % 40),
            [docx((i % 251) as u8), i.to_string().into_bytes()].concat(),
        );
    }
    let r = Room::new(w);
    let begin = r.files();
    r.message(A);
    r.command(A, |top| {
        for i in 0..2500 {
            write(top, &format!("letters/{}/{i}.docx", i % 40), "agent");
        }
    });
    let (u, _) = r.undo(A, None);
    let now = r.files();
    let lost = begin.iter().filter(|(f, t)| now.get(*f) != Some(t)).count();
    assert_eq!(lost, 0, "{:?}", u.left.first());
}

/// Texts of the user that are in none of the files anymore.
fn gone(r: &Room, texts: &[&str]) -> Vec<String> {
    let now = r.files();
    texts.iter().filter(|t| !now.values().any(|n| n.contains(*t))).map(|t| t.to_string()).collect()
}

type Act = fn(&Path);

/// Every way to give files another name, undone at once, after a restart, for one of the files, and after the user took a
/// name. No text of the user may be in none of the files, and without the user everything is as it was.
#[test]
fn other_names_in_every_way() {
    fn mv(top: &Path, a: &str, b: &str) {
        fs::create_dir_all(top.join(b).parent().unwrap()).unwrap();
        fs::rename(top.join(a), top.join(b)).unwrap();
    }
    let ways: Vec<(&str, Act)> = vec![
        ("chain", |t| {
            mv(t, "c.txt", "d.txt");
            mv(t, "b.txt", "c.txt");
            mv(t, "a.txt", "b.txt")
        }),
        ("swap", |t| {
            mv(t, "a.txt", "x");
            mv(t, "b.txt", "a.txt");
            mv(t, "x", "b.txt")
        }),
        ("round of three", |t| {
            mv(t, "a.txt", "x");
            mv(t, "c.txt", "a.txt");
            mv(t, "b.txt", "c.txt");
            mv(t, "x", "b.txt")
        }),
        ("case", |t| mv(t, "a.txt", "A.TXT")),
        ("case of a folder", |t| mv(t, "in", "IN")),
        ("case and edit", |t| {
            mv(t, "a.txt", "A.TXT");
            write(t, "A.TXT", format!("{}agent\n", read_text(t, "A.TXT")))
        }),
        ("edit", |t| {
            mv(t, "a.txt", "new.txt");
            write(t, "new.txt", read_text(t, "new.txt").replace("line 3\n", "agent\n"))
        }),
        ("large edit", |t| {
            mv(t, "a.txt", "new.txt");
            write(t, "new.txt", "agent\n")
        }),
        ("over another", |t| mv(t, "a.txt", "b.txt")),
        ("over another, and edit", |t| {
            mv(t, "a.txt", "b.txt");
            write(t, "b.txt", read_text(t, "b.txt").replace("line 3\n", "agent\n"))
        }),
        ("folder", |t| mv(t, "in", "out")),
        ("into its own name", |t| {
            mv(t, "a.txt", "x");
            mv(t, "x", "a.txt/a.txt")
        }),
        ("folder takes a name", |t| {
            mv(t, "a.txt", "e.txt");
            mv(t, "in", "a.txt")
        }),
        ("copy and delete", |t| {
            fs::copy(t.join("a.txt"), t.join("e.txt")).unwrap();
            fs::remove_file(t.join("a.txt")).unwrap()
        }),
        ("two into one", |t| {
            let s = read_text(t, "a.txt") + &read_text(t, "b.txt");
            write(t, "e.txt", s);
            fs::remove_file(t.join("a.txt")).unwrap();
            fs::remove_file(t.join("b.txt")).unwrap()
        }),
    ];
    let long = |n: &str| "x".repeat(n.bytes().map(usize::from).sum::<usize>() % 97);
    let text = |n: &str| {
        (0..30)
            .map(|i| if i == 0 { format!("only in {n}\n{}\n", long(n)) } else { format!("line {i}\n") })
            .collect::<String>()
    };
    let files = ["a.txt", "b.txt", "c.txt", "in/a.txt", "in/z.txt"];
    let mine: Vec<String> = files.iter().map(|f| format!("only in {f}\n")).collect();
    let mine: Vec<&str> = mine.iter().map(String::as_str).collect();
    let mut bad = vec![];
    for (what, act) in &ways {
        for git in [false, true] {
            for how in ["at once", "restart", "steps", "one by one", "taken", "edited"] {
                let w = if git { World::new() } else { World::documents() };
                files.iter().for_each(|f| write(&w.user, f, text(f)));
                if git {
                    commit_all(&w.user, "all");
                }
                let mut r = Room::new(w);
                let begin = r.files();
                r.message(A);
                r.command(A, act);
                if how == "steps" {
                    r.command(A, |t| fs::write(t.join("late.txt"), "agent").unwrap());
                }
                let after = r.files();
                // The user has nothing to do with it yet, so what isn't there now was the choice of the agent.
                let mut must: Vec<&str> =
                    mine.iter().copied().filter(|t| !gone(&r, &[t]).contains(&t.to_string())).collect();
                match how {
                    "restart" => r.restart(),
                    "taken" => {
                        // In every name that is free now, something new of the user.
                        for f in files.iter().filter(|f| !after.contains_key(**f) && !r.w.user.join(f).exists()) {
                            if r.w.user.join(f).parent().unwrap().is_dir() {
                                write(&r.w.user, f, "typed by the user\n");
                                must.push("typed by the user\n");
                            }
                        }
                    }
                    "edited" => {
                        for f in after.keys().filter(|f| !begin.contains_key(*f)) {
                            let full = r.w.user.join(f);
                            let t = fs::read_to_string(&full).unwrap();
                            fs::write(&full, t + "typed by the user\n").unwrap();
                            must.push("typed by the user\n");
                        }
                    }
                    _ => {}
                }
                let mut said = vec![];
                if how == "one by one" {
                    r.look();
                    let did = r.w.git.desk_did(&r.desk, &A.to_string(), None).unwrap();
                    for f in did.files {
                        let (u, _) =
                            r.w.git
                                .desk_undo(&r.desk, &A.to_string(), None, Some(std::slice::from_ref(&f.path)), false)
                                .unwrap();
                        said.push(u);
                        let lost = gone(&r, &must);
                        if !lost.is_empty() {
                            bad.push(format!("{what}, git {git}, after Undo of {}: {lost:?} {said:?}", f.path));
                        }
                    }
                } else {
                    said.push(r.undo(A, None).0);
                }
                let lost = gone(&r, &must);
                if !lost.is_empty() {
                    bad.push(format!(
                        "{what}, git {git}, {how}: gone {lost:?}\n   {said:?}\n   {:?}",
                        r.files().keys()
                    ));
                }
                // One by one a swap can't go back, and Undo says so.
                if !["taken", "edited", "one by one"].contains(&how) && r.files() != begin {
                    bad.push(format!(
                        "{what}, git {git}, {how}: not as it was\n   {said:?}\n   {:?}",
                        r.files().keys()
                    ));
                }
            }
        }
    }
    assert!(bad.is_empty(), "{} bad\n{}", bad.len(), bad.join("\n"));
}

/// The computer stops after any file of an Undo of names that went around.
#[test]
fn a_crash_in_an_undo_of_names() {
    let mut bad = vec![];
    for what in ["swap", "chain", "case"] {
        for done in 0..4 {
            for user in [false, true] {
                let w = World::documents();
                for f in ["a.txt", "b.txt", "c.txt"] {
                    write(
                        &w.user,
                        f,
                        format!("only in {f}, with more after it{}\n", "x".repeat(usize::from(f.as_bytes()[0]) - 96)),
                    );
                }
                let mut r = Room::new(w);
                let begin = r.files();
                r.message(A);
                r.command(A, |t| {
                    let mv = |a: &str, b: &str| fs::rename(t.join(a), t.join(b)).unwrap();
                    match what {
                        "swap" => {
                            mv("a.txt", "x");
                            mv("b.txt", "a.txt");
                            mv("x", "b.txt")
                        }
                        "chain" => {
                            mv("c.txt", "d.txt");
                            mv("b.txt", "c.txt");
                            mv("a.txt", "b.txt")
                        }
                        _ => mv("a.txt", "A.TXT"),
                    }
                });
                let agent = r.files();
                r.undo(A, None);
                if r.files() != begin {
                    bad.push(format!("{what}: {:?}", r.files().keys()));
                    continue;
                }
                // Back to halfway: the last line of the log goes, and only the first files were written.
                let log = fs::read_to_string(r.log()).unwrap();
                let end = log.trim_end().rfind('\n').unwrap() + 1;
                let plan: serde_json::Value = serde_json::from_str(log[..end].lines().last().unwrap()).unwrap();
                fs::write(r.log(), &log[..end]).unwrap();
                let find = |v: &serde_json::Value| -> Vec<String> {
                    let mut all = vec![];
                    let mut left = vec![v.clone()];
                    while let Some(v) = left.pop() {
                        match v {
                            serde_json::Value::Object(o) => {
                                if let Some(p) = o.get("path").and_then(|p| p.as_str()) {
                                    all.push(p.to_string())
                                }
                                left.extend(o.into_iter().map(|x| x.1));
                            }
                            serde_json::Value::Array(a) => left.extend(a.into_iter().rev()),
                            _ => {}
                        }
                    }
                    all
                };
                let order = find(&plan);
                assert!(!order.is_empty(), "{log}");
                for f in order.iter().skip(done) {
                    let _ = fs::remove_file(r.w.user.join(f));
                }
                for f in order.iter().skip(done) {
                    if let Some(t) = agent.get(f) {
                        write(&r.w.user, f, t)
                    }
                }
                if user {
                    write(&r.w.user, "c.txt", "typed by the user\n");
                }
                r.restart();
                r.look();
                let (u, _) = r.undo(A, None);
                let now = r.files();
                let is = |f: &str| now.get(f).cloned();
                for f in ["a.txt", "b.txt", "c.txt"] {
                    let text = &begin[f];
                    if !now.values().any(|t| t == text) && !(user && f == "c.txt") {
                        bad.push(format!(
                            "{what}, {done} done, user {user}: {text:?} is gone\n   {order:?} {u:?}\n   {:?}",
                            now.keys()
                        ));
                    }
                }
                if user && is("c.txt").as_deref() != Some("typed by the user\n") {
                    bad.push(format!("{what}, {done} done: what the user typed is gone {u:?} {:?}", now.keys()));
                }
                if !user && now != begin {
                    bad.push(format!("{what}, {done} done: not as it was {u:?} {:?}", now.keys()));
                }
            }
        }
    }
    assert!(bad.is_empty(), "{} bad\n{}", bad.len(), bad.join("\n"));
}

/// Files of the same size and time, as from one zip or one checkout, and the agent gives them each other's names.
#[test]
fn names_of_files_that_look_the_same() {
    let mut bad = vec![];
    for what in ["swap", "chain", "over"] {
        let w = World::documents();
        let time = std::time::SystemTime::now() - std::time::Duration::from_secs(90_000);
        for n in 1..=3 {
            let f = w.user.join(format!("page{n}.txt"));
            fs::write(&f, format!("scan {n} of the user\n")).unwrap();
            fs::File::options().write(true).open(&f).unwrap().set_modified(time).unwrap();
        }
        let r = Room::new(w);
        let begin = r.files();
        r.message(A);
        r.command(A, |t| {
            let mv = |a: &str, b: &str| fs::rename(t.join(a), t.join(b)).unwrap();
            match what {
                "swap" => {
                    mv("page1.txt", "x");
                    mv("page2.txt", "page1.txt");
                    mv("x", "page2.txt")
                }
                "chain" => {
                    mv("page3.txt", "page4.txt");
                    mv("page2.txt", "page3.txt");
                    mv("page1.txt", "page2.txt")
                }
                _ => mv("page1.txt", "page2.txt"),
            }
        });
        let listed = r.w.git.desk_did(&r.desk, &A.to_string(), None).unwrap().files.len();
        let (u, _) = r.undo(A, None);
        let now = r.files();
        if now != begin {
            let lost: Vec<_> =
                begin.values().filter(|t| !now.values().any(|n| n == *t)).filter(|t| t.len() < 99).collect();
            bad.push(format!("{what}: {listed} in the list, in no file anymore {lost:?}\n   {u:?}"));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// Another program, such as a virus scanner, has an old file of our store open while Savrion tidies up.
#[cfg(windows)]
#[test]
fn tidying_up_while_a_scanner_reads() {
    use std::os::windows::fs::OpenOptionsExt;
    let r = Room::new(World::documents());
    let text: Vec<String> =
        (0..20_000u64).map(|n| format!("{:x}\n", (n + 7).wrapping_mul(0x9E37_79B9_7F4A_7C15))).collect();
    write(&r.w.user, "long.txt", text.concat());
    let m = r.message(A);
    for n in 0..8 {
        let mut new = text.clone();
        new[n * 1000] = "agent\n".into();
        r.edit(A, "long.txt", new.concat());
    }
    let store = r.w.dir.path().join("data/desks/p/store.git");
    let before = size_of(&store);
    let objects = all(&store).into_keys().filter(|f| f.starts_with("objects/") && !f.ends_with('/'));
    let packs = objects.map(|f| store.join(f));
    // 1: others may read, and not delete.
    let open: Vec<_> = packs.map(|p| fs::OpenOptions::new().read(true).share_mode(1).open(p).unwrap()).collect();
    r.w.git.desk_tidy(&r.desk).unwrap();
    let held = open.len();
    drop(open);
    let during = size_of(&store);
    r.w.git.desk_tidy(&r.desk).unwrap();
    println!("{held} open: {before}, then {during}, and the next time {}", size_of(&store));
    assert!(size_of(&store) * 4 < before);
    r.undo(A, Some(&m));
    assert_eq!(read(&r.w.user, "long.txt"), text.concat().into_bytes());
}

#[cfg(windows)]
fn size_of(store: &Path) -> usize {
    all(store).values().map(|v| v.0.len()).sum()
}
