//! The changes of all files with one Git are the same, byte for byte, as with a Git for each file.
//! `GITONCE_SEED` and `GITONCE_ROUNDS`: other random projects, and how many.

mod common;
use common::*;
use git::Desk;
use protocol::Problem;
use std::fs;
use std::path::Path;

const TASK: &str = "task-a";

struct Dice(u64);

impl Dice {
    fn roll(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 33) as usize) % n
    }
}

type Ask<'a> = &'a (dyn Fn(&str) -> Result<String, Problem> + Sync);

/// Asks for each name in the old and in the new way, one by one and many at once.
fn compare(w: &World, names: &[String], ask: Ask, what: &str) {
    let said = |r: Result<String, Problem>| r.map_err(|p| format!("{p:?}"));
    w.git.all_at_once(false);
    let old: Vec<_> = names.iter().map(|n| said(ask(n))).collect();
    let check = |i: usize, how: &str| {
        let new = said(ask(&names[i]));
        assert!(new == old[i], "{what}, {how}, {:?}\n--- old\n{:?}\n--- new\n{new:?}", names[i], old[i]);
    };
    // Each file is the first one once: there the order of Git is another one.
    for i in (0..names.len()).step_by(1 + names.len() / 12) {
        w.git.all_at_once(true);
        check(i, "asked first");
    }
    w.git.all_at_once(true);
    (0..names.len()).for_each(|i| check(i, "one by one"));
    (0..names.len()).rev().for_each(|i| check(i, "once more"));
    w.git.all_at_once(true);
    std::thread::scope(|s| {
        for part in 0..6 {
            let check = &check;
            s.spawn(move || (part..names.len()).step_by(6).for_each(|i| check(i, "at once")));
        }
    });
}

/// The files of the list, and names that aren't in it: old names, folders and nonsense.
fn names(files: &[protocol::FileChange]) -> Vec<String> {
    let mut all: Vec<String> = files.iter().map(|f| f.path.clone()).collect();
    all.extend(files.iter().filter_map(|f| f.from.clone()));
    all.extend(files.iter().filter_map(|f| Some(f.path.rsplit_once('/')?.0.to_string())));
    all.extend(["", ".", "nothing here", "-p", "*", ":(top)src", "src/", "../x"].map(String::from));
    all.sort();
    all.dedup();
    all
}

/// On a slow computer nobody waits for the one Git, and the count would say so.
fn settle() {
    std::thread::sleep(std::time::Duration::from_millis(300));
}

fn desk(w: &World) -> Desk {
    let desk = Desk { key: "p".into(), top: w.user.clone() };
    w.git.sit(&desk, &TASK.to_string()).unwrap();
    desk
}

/// A command of the task in the user's own folder. Gives the files and the state after it.
fn command(w: &World, desk: &Desk, run: impl FnOnce(&Path)) -> git::Did {
    let t = TASK.to_string();
    w.git.desk_look(desk, Some(&t)).unwrap();
    w.git.desk_ready(desk, &mut |_, _| true).unwrap();
    w.git.desk_begin(desk, &t, "c", &[]).unwrap();
    run(&desk.top);
    w.git.desk_end(desk, &t, "c", &[]).unwrap();
    w.git.desk_look(desk, None).unwrap();
    w.git.desk_did(desk, &t, None).unwrap()
}

/// Runs the same changes in a copy and in the user's own folder, and compares both. Gives how many files changed there.
fn both(w: &World, what: &str, run: impl Fn(&Path)) -> [usize; 2] {
    let (t, c) = (TASK.to_string(), w.copy(TASK));
    run(&c.folder);
    let (files, state) = w.git.files(&t, &c.start).unwrap();
    compare(w, &names(&files), &|f| w.git.diff_in(&t, &c.start, &state, f), &format!("{what}, copy"));
    let desk = desk(w);
    let did = command(w, &desk, &run);
    compare(w, &names(&did.files), &|f| w.git.desk_diff(&desk, &did.state, f), &format!("{what}, folder"));
    [files.len(), did.files.len()]
}

fn text(d: &mut Dice) -> Vec<u8> {
    let n = d.roll(60);
    let end = ["\n", "\r\n"][usize::from(d.roll(4) == 0)];
    let words =
        ["let a = 1", "", "diff --git a/x b/x", "@@ -1 +1 @@", "--- a/x", "é 文件 \u{fffd}", "\tfn b() {", "x\ry"];
    let mut all = String::new();
    for i in 0..n {
        all +=
            &if d.roll(3) == 0 { words[d.roll(words.len())].to_string() } else { format!("line {i} {}", d.roll(500)) };
        all += end;
    }
    let mut all = all.into_bytes();
    match d.roll(8) {
        0 => all.truncate(all.len().saturating_sub(1)),
        1 => all.push(0),
        2 => all.extend([0xff, 0xfe, b'\n']),
        _ => {}
    }
    all
}

fn new_name(d: &mut Dice) -> String {
    let mut parts =
        vec!["a", "b", "map met spatie", "é文件", "e\u{301}", "it's", "#1", "[x]*", "-r", "a.b", "~", "a+b,c;d"];
    parts.retain(|p| !cfg!(windows) || !p.contains('*'));
    if cfg!(unix) {
        parts.extend([
            "q\"q",
            "back\\slash",
            "new\nline",
            "tab\t",
            " lead",
            "end ",
            "bell\u{7}\u{1}\u{7f}",
            ":(glob)*",
            "?",
        ]);
    }
    let depth = 1 + d.roll(3);
    let mut name: Vec<String> = (0..depth).map(|_| parts[d.roll(parts.len())].to_string()).collect();
    if d.roll(12) == 0 {
        name.extend((0..5).map(|i| format!("{i}{}", "long".repeat(14))));
    }
    name.push(format!("{}{}", parts[d.roll(parts.len())], d.roll(30)));
    name.join("/")
}

/// Every file, also in new folders, without what Git keeps.
fn there(top: &Path) -> Vec<String> {
    visible(top).into_keys().filter(|n| !n.ends_with('/') && !n.contains(".git")).collect()
}

/// Something can stand in the way, such as a file where a folder has to be. Then nothing happens.
fn put(top: &Path, name: &str, bytes: &[u8]) {
    let path = top.join(name);
    let _ = fs::create_dir_all(path.parent().unwrap());
    let _ = fs::write(path, bytes);
}

/// The folders of this file, and the file itself, can become something else.
fn random_change(d: &mut Dice, top: &Path) {
    let all = there(top);
    let one = |d: &mut Dice| all.get(d.roll(all.len().max(1))).cloned().unwrap_or_else(|| "a".into());
    let name = one(d);
    let path = top.join(&name);
    let bytes = fs::read(&path).unwrap_or_default();
    match d.roll(16) {
        0..=3 => {
            let mut lines: Vec<Vec<u8>> = bytes.split_inclusive(|b| *b == b'\n').map(Vec::from).collect();
            for _ in 0..1 + d.roll(3) {
                let at = d.roll(lines.len() + 1);
                lines.insert(at, format!("changed {}\n", d.roll(1000)).into_bytes());
            }
            put(top, &name, &lines.concat());
        }
        4 | 5 => put(top, &new_name(d), &text(d)),
        6 => drop(fs::remove_file(&path)),
        7 | 8 => {
            let to = new_name(d);
            put(top, &to, &if d.roll(2) == 0 { bytes } else { [&bytes[..], b"moved\n"].concat() });
            if top.join(&to).is_file() && to != name {
                let _ = fs::remove_file(&path);
            }
        }
        // The same bytes at two places more.
        9 => (0..2).for_each(|_| put(top, &new_name(d), &bytes)),
        10 => {
            let plain = String::from_utf8_lossy(&bytes).replace("\r\n", "\n");
            put(top, &name, plain.replace('\n', "\r\n").as_bytes());
        }
        11 => put(top, &name, &docx(d.roll(9) as u8)),
        12 => {
            // A folder in the place of the file, or the file in the place of its folder.
            if d.roll(2) == 0 {
                let _ = fs::remove_file(&path);
                put(top, &format!("{name}/in"), &bytes);
                put(top, &format!("{name}/more"), &text(d));
            } else if let Some((folder, _)) = name.rsplit_once('/') {
                let _ = fs::remove_dir_all(top.join(folder));
                put(top, folder, &bytes);
            }
        }
        13 => put(top, &name, b""),
        #[cfg(unix)]
        14 => {
            use std::os::unix::fs::PermissionsExt;
            let mode = if d.roll(2) == 0 { 0o755 } else { 0o644 };
            let _ = fs::set_permissions(&path, fs::Permissions::from_mode(mode));
        }
        #[cfg(unix)]
        15 => {
            let _ = fs::remove_file(&path);
            let _ = std::os::unix::fs::symlink(["a", "nowhere/é", "/nowhere"][d.roll(3)], &path);
        }
        _ => {}
    }
}

fn number(name: &str, or: u64) -> u64 {
    std::env::var(name).ok().and_then(|s| s.parse().ok()).unwrap_or(or)
}

#[test]
fn random_projects_give_the_same_bytes() {
    let (seed, rounds) = (number("GITONCE_SEED", 1), number("GITONCE_ROUNDS", 6));
    let (mut here, mut alone, mut files) = (0, 0, 0);
    for round in seed..seed + rounds {
        let mut d = Dice(round.wrapping_mul(0x9e37_79b9_7f4a_7c15));
        let mut w = World::new();
        for _ in 0..40 {
            put(&w.user, &new_name(&mut d), &text(&mut d));
        }
        if d.roll(2) == 0 {
            put(&w.user, ".gitattributes", b"* text=auto\n*.ts diff=evil filter=evil\na* -diff\nb* binary\n");
        }
        commit_all(&w.user, "more");
        w.project.base = w.git.look(&w.user).unwrap().base;
        let (many, start) = (1 + d.roll(50), d.0);
        let found = both(&w, &format!("seed {round}"), |top| {
            let mut d = Dice(start);
            (0..many).for_each(|_| random_change(&mut d, top));
        });
        files += found[0] + found[1];
        let came = w.git.came();
        (here, alone) = (here + came.0, alone + came.1);
    }
    println!("{rounds} projects, {files} changed files: {here} answers from one Git, {alone} from a Git of their own");
    // Each file of a list is asked for at least three times.
    assert!(files > 0 && here > files, "the one Git has to give most of them: {here} and {alone}");
}

#[test]
fn nearly_every_name_comes_from_the_one_git() {
    let w = World::new();
    let mut odd = vec!["met spatie é.txt", "文件/[x].txt", "it's/-r", "src/a.ts"];
    if cfg!(unix) {
        odd.extend(["q\"q", "back\\slash", "new\nline/x", "tab\t", "bell\u{7}\u{8}\u{b}\u{c}\r\u{1}\u{7f}é"]);
    }
    let (t, c) = (TASK.to_string(), w.copy(TASK));
    odd.iter().for_each(|n| write(&c.folder, n, format!("{n}\nnew\n")));
    let (files, state) = w.git.files(&t, &c.start).unwrap();
    assert_eq!(files.len(), odd.len());
    w.git.all_at_once(true);
    let before = w.git.came();
    for f in &files {
        assert!(!w.git.diff_in(&t, &c.start, &state, &f.path).unwrap().is_empty());
        settle();
    }
    let after = w.git.came();
    assert_eq!((after.0 - before.0, after.1 - before.1), (odd.len(), 0));
}

#[test]
fn a_file_in_the_place_of_a_folder() {
    let w = World::new();
    write(&w.user, "deep/er/one.txt", lines(&[]));
    write(&w.user, "deep/er/two.txt", "two\n");
    commit_all(&w.user, "deep");
    both(&w, "file for folder and back", |top| {
        fs::remove_dir_all(top.join("deep/er")).unwrap();
        write(top, "deep/er", lines(&[(3, "x")]));
        fs::remove_file(top.join("src/a.ts")).unwrap();
        write(top, "src/a.ts/inside.ts", lines(&[]));
        write(top, "src/a.ts/other.ts", "other\n");
    });
}

#[test]
fn a_repository_inside_the_project() {
    let w = World::new();
    let inner = w.dir.path().join("inner");
    fs::create_dir(&inner).unwrap();
    sh(&inner, &["init", "-q", "-b", "main"]);
    write(&inner, "in.txt", "one\n");
    commit_all(&inner, "one");
    sh(&w.user, &["-c", "protocol.file.allow=always", "submodule", "add", "-q", inner.to_str().unwrap(), "sub"]);
    commit_all(&w.user, "with sub");
    both(&w, "submodule", |top| {
        write(top, "src/b.ts", lines(&[(2, "x")]));
        write(top, "sub/in.txt", "two\n");
        let own = top.join("own");
        fs::create_dir_all(&own).unwrap();
        sh(&own, &["init", "-q", "-b", "main"]);
        write(&own, "mine.txt", "mine\n");
        commit_all(&own, "mine");
    });
}

#[test]
fn a_merge_that_is_not_finished() {
    let w = World::new();
    sh(&w.user, &["checkout", "-qb", "side"]);
    write(&w.user, "src/a.ts", lines(&[(5, "side")]));
    commit_all(&w.user, "side");
    sh(&w.user, &["checkout", "-q", "main"]);
    write(&w.user, "src/a.ts", lines(&[(5, "main")]));
    commit_all(&w.user, "main");
    assert!(!sh_out(&w.user, &["merge", "side"]).status.success());
    let desk = desk(&w);
    let did = command(&w, &desk, |top| {
        write(top, "src/a.ts", lines(&[(5, "both")]));
        write(top, "src/new.ts", "new\n");
    });
    assert_eq!(did.files.len(), 2);
    compare(&w, &names(&did.files), &|f| w.git.desk_diff(&desk, &did.state, f), "merge");
}

#[test]
fn an_empty_repository_and_a_folder_without_git() {
    let empty = World::empty();
    sh(&empty.user, &["init", "-q", "-b", "main"]);
    let plain = World::documents();
    for (w, what) in [(&empty, "empty"), (&plain, "without Git")] {
        let desk = desk(w);
        let did = command(w, &desk, |top| {
            write(top, "notes.txt", "one\r\ntwo\r\n");
            write(top, "map/new.txt", lines(&[]));
        });
        assert_eq!(did.files.len(), 2, "{what}");
        compare(w, &names(&did.files), &|f| w.git.desk_diff(&desk, &did.state, f), what);
    }
    both(&plain, "documents", |top| {
        write(top, "Brief aan oma.docx", docx(7));
        write(top, "unix.txt", lines(&[(1, "x")]));
    });
}

#[test]
fn a_file_outside_the_project() {
    let w = World::new();
    let desk = desk(&w);
    let file = w.dir.path().canonicalize().unwrap().join("outside.txt");
    let file = file.to_string_lossy().trim_start_matches(r"\\?\").replace('\\', "/");
    fs::write(&file, "one\n").unwrap();
    let (t, only) = (TASK.to_string(), [file.clone()]);
    w.git.desk_look(&desk, Some(&t)).unwrap();
    w.git.desk_before(&desk, &only).unwrap();
    w.git.desk_begin(&desk, &t, "e", &only).unwrap();
    fs::write(&file, "one\ntwo\n").unwrap();
    write(&w.user, "src/a.ts", lines(&[(1, "x")]));
    w.git.desk_end(&desk, &t, "e", &only).unwrap();
    w.git.desk_look(&desk, None).unwrap();
    let did = w.git.desk_did(&desk, &t, None).unwrap();
    assert!(did.files.iter().any(|f| f.path == file), "{:?}", did.files);
    compare(&w, &names(&did.files), &|f| w.git.desk_diff(&desk, &did.state, f), "outside");
}

#[test]
fn very_large_changes() {
    let w = World::new();
    let large =
        |n: usize| (0..230_000).map(|i| format!("{n} is a line with the number {i} in it\n")).collect::<String>();
    let count = both(&w, "large", |top| {
        (0..4).for_each(|n| write(top, &format!("large/{n}.txt"), large(n)));
        write(top, "large/film.bin", vec![0u8; 30_000_000]);
        write(top, "zz.txt", "last\n");
    });
    assert_eq!(count, [6, 6]);
    // More than what is kept, so some of them had a Git of their own.
    assert!(w.git.came().1 > 0);
}

/// Of all changes 20 MB is kept. A larger one is only for who asks for it, also when it's one long line.
#[test]
fn a_very_large_change_is_not_kept() {
    let many = "a line of a log\n".repeat(4_000_000);
    let one = "x".repeat(60_000_000);
    for (what, large) in [("many lines", many), ("one line", one)] {
        let (w, t) = (World::new(), TASK.to_string());
        let c = w.copy(TASK);
        write(&c.folder, "a.txt", "small\n");
        write(&c.folder, "b.log", large);
        write(&c.folder, "c.txt", "small too\n");
        let (_, state) = w.git.files(&t, &c.start).unwrap();
        let ask = |f: &str| w.git.diff_in(&t, &c.start, &state, f).unwrap().len();
        for (first, came) in [("a.txt", (1, 1)), ("b.log", (1, 0))] {
            w.git.all_at_once(true);
            let before = w.git.came();
            assert!(ask(first) > 0);
            let kept = w.git.bytes_kept();
            println!("{what}, {first} first: {kept} bytes are kept");
            assert!(kept < 20_000_000, "{what}, {first} first: {kept} bytes are kept");
            if first == "a.txt" {
                assert!(ask("b.log") > 60_000_000);
                assert!(w.git.bytes_kept() < 20_000_000);
            }
            let now = w.git.came();
            assert_eq!((now.0 - before.0, now.1 - before.1), came, "{what}, {first} first");
            assert!(ask("c.txt") > 0);
        }
    }
}

#[cfg(target_os = "linux")]
#[test]
fn names_that_are_no_text() {
    use std::os::unix::ffi::OsStrExt;
    let w = World::new();
    both(&w, "no text", |top| {
        for name in [&b"bad\xff.txt"[..], b"bad\xfe.txt", "bad\u{fffd}.txt".as_bytes()] {
            fs::write(top.join(std::ffi::OsStr::from_bytes(name)), name).unwrap();
        }
        fs::rename(top.join("src/a.ts"), top.join(std::ffi::OsStr::from_bytes(b"src/\xff.ts"))).unwrap();
        write(top, "src/b.ts", lines(&[(2, "x")]));
    });
}

#[test]
fn a_removed_task_gives_the_same_error() {
    let w = World::new();
    let (t, c) = (TASK.to_string(), w.copy(TASK));
    write(&c.folder, "src/a.ts", lines(&[(1, "x")]));
    let (_, state) = w.git.files(&t, &c.start).unwrap();
    w.git.all_at_once(true);
    let ask = |from: &str| w.git.diff_in(&t, from, &state, "src/a.ts").map_err(|p| format!("{p:?}"));
    assert!(ask(&c.start).unwrap().contains("+x"));
    let none = "0".repeat(40);
    let new = ask(&none).unwrap_err();
    w.git.all_at_once(false);
    assert_eq!(new, ask(&none).unwrap_err());
    w.git.all_at_once(true);
    ask(&c.start).unwrap();
    w.git.remove(&t).unwrap();
    let new = ask(&c.start).unwrap_err();
    w.git.all_at_once(false);
    assert_eq!(new, ask(&c.start).unwrap_err());
}

/// The settings of a project name programs at every place where Git can start one. None of them runs, and `git diff` as
/// someone types it does start them, so the trap works.
#[test]
fn no_program_of_the_project_runs() {
    let w = World::new();
    let marks = w.dir.path().join("marks");
    fs::create_dir(&marks).unwrap();
    let slashes = |p: &Path| p.to_string_lossy().replace('\\', "/");
    let trap = |name: &str| format!("sh -c 'echo ran >> \"{}/{name}\"; cat \"$1\" 2>/dev/null' x", slashes(&marks));
    let set = |top: &Path| {
        for (key, name) in [
            ("diff.external", "external"),
            ("diff.evil.command", "command"),
            ("diff.evil.textconv", "textconv"),
            ("filter.evil.clean", "clean"),
            ("filter.evil.smudge", "smudge"),
            ("core.fsmonitor", "fsmonitor"),
            ("core.pager", "pager"),
            ("pager.diff-tree", "pager-tree"),
        ] {
            sh(top, &["config", key, &trap(name)]);
        }
        for hook in ["post-index-change", "post-checkout", "fsmonitor-watchman", "reference-transaction"] {
            write(
                top,
                &format!(".git/hooks/{hook}"),
                format!("#!/bin/sh\necho ran >> \"{}/{hook}\"\n", slashes(&marks)),
            );
        }
    };
    let ran = || fs::read_dir(&marks).unwrap().map(|e| e.unwrap().file_name()).collect::<Vec<_>>();
    let clean = || ran().iter().for_each(|n| fs::remove_file(marks.join(n)).unwrap());
    let change = |top: &Path| {
        write(top, "src/a.ts", lines(&[(1, "x")]));
        write(top, "src/new.ts", "new\n");
        write(top, ".gitattributes", "*.ts diff=evil filter=evil\n");
    };
    let (t, c) = (TASK.to_string(), w.copy(TASK));
    let desk = desk(&w);
    change(&c.folder);
    let (files, state) = w.git.files(&t, &c.start).unwrap();
    let did = command(&w, &desk, change);
    set(&c.folder);
    set(&w.user);
    clean();
    w.git.all_at_once(true);
    let before = w.git.came();
    for f in &files {
        assert!(!w.git.diff_in(&t, &c.start, &state, &f.path).unwrap().is_empty());
        settle();
    }
    for f in &did.files {
        assert!(!w.git.desk_diff(&desk, &did.state, &f.path).unwrap().is_empty());
        settle();
    }
    let came = w.git.came();
    assert_eq!((came.0 - before.0, came.1 - before.1), (files.len() + did.files.len(), 0));
    assert!(ran().is_empty(), "{:?}", ran());
    // Git itself, in the same folder.
    sh_out(&w.user, &["diff"]);
    assert!(!ran().is_empty(), "the trap doesn't work");
}

/// While Git still reads many changes, the chat isn't locked, and it can be removed.
#[test]
fn nobody_waits_for_a_git_that_still_reads() {
    let w = World::new();
    let large =
        |n: usize| (0..150_000).map(|i| format!("{n} is a line with the number {i} in it\n")).collect::<String>();
    let change = |top: &Path| {
        write(top, "a first.txt", "first\n");
        (0..2).for_each(|n| write(top, &format!("large/{n}.txt"), large(n)));
    };
    let (t, c) = (TASK.to_string(), w.copy(TASK));
    change(&c.folder);
    let (_, state) = w.git.files(&t, &c.start).unwrap();
    let desk = desk(&w);
    let did = command(&w, &desk, change);
    for _ in 0..3 {
        w.git.all_at_once(true);
        assert!(w.git.desk_diff(&desk, &did.state, "a first.txt").unwrap().contains("+first"));
        w.git.desk_before(&desk, &["src/a.ts".to_string()]).unwrap();
        assert!(w.git.diff_in(&t, &c.start, &state, "a first.txt").unwrap().contains("+first"));
    }
    w.git.all_at_once(true);
    assert!(w.git.diff_in(&t, &c.start, &state, "a first.txt").unwrap().contains("+first"));
    assert!(w.git.desk_diff(&desk, &did.state, "a first.txt").unwrap().contains("+first"));
    // Right away: both Gits are still busy.
    w.git.remove(&t).unwrap();
    let data = w.dir.path().join("data");
    assert!(!data.join("snaps").join(TASK).exists());
    assert!(!data.join("desks").join("p").exists(), "the folder of the last task goes with it");
}
