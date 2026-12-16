//! A task that doesn't fit on the newest code: both versions come into its copy, and one of them comes out. Nothing of
//! either side may get lost, and no mark may ever be in a commit.

mod common;
use common::*;
use git::{Copy, Onto, SIDES};
use protocol::{ClashFile, ClashKind, Kept, ProblemKind};
use std::fs;
use std::path::Path;

const MARK: &str = "<<<<<<< ";

fn id(s: &str) -> String {
    s.to_string()
}

fn user_commit(w: &World, message: &str, files: &[(&str, &str)]) {
    for (name, text) in files {
        write(&w.user, name, text);
    }
    commit_all(&w.user, message);
}

fn solve(w: &World, c: &Copy) -> (Copy, Vec<ClashFile>) {
    let f = w.git.solve(&w.project, &id("t"), &c.start, &Onto::Base).unwrap();
    (Copy { start: f.start, ..c.clone() }, f.files)
}

fn judge(w: &World, c: &Copy) -> Vec<ClashFile> {
    w.git.judge(&w.project, &id("t"), &c.start).unwrap().unwrap().files
}

/// The kind of clash in each file.
fn kinds(files: &[ClashFile]) -> Vec<(&str, ClashKind)> {
    files.iter().map(|f| (f.path.as_str(), f.kind)).collect()
}

/// Keeps both, as an agent would: every line of both sides, without the marks and what it was before.
fn both(text: &str) -> String {
    let (mut out, mut old) = (String::new(), false);
    for l in text.split_inclusive('\n') {
        match &l[..l.len().min(7)] {
            "<<<<<<<" | ">>>>>>>" => {}
            "|||||||" => old = true,
            "=======" => old = false,
            _ if old => {}
            _ => out += l,
        }
    }
    out
}

fn nothing_but_files(a: &All) -> All {
    a.iter().filter(|(n, _)| !n.ends_with('/')).map(|(n, f)| (n.clone(), f.clone())).collect()
}

#[test]
fn both_come_in_the_copy_and_one_goes_to_main() {
    let w = World::new();
    let c = w.copy("t");
    write(&c.folder, "src/a.ts", lines(&[(5, "TASK"), (30, "TASK 30")]));
    write(&c.folder, "src/new.ts", "new\n");
    user_commit(&w, "Say hello\n\nBecause people asked for it.", &[("src/a.ts", &lines(&[(5, "USER")]))]);
    user_commit(&w, "Something else", &[("src/b.ts", &lines(&[(1, "USER b")]))]);
    w.refused("t", &c, ProblemKind::MergeConflict, "src/a.ts");
    // Not committed, and not a concern of the task.
    write(&w.user, "src/c.ts", "busy with this");
    let before = all(&w.user);

    let (files, commits) = w.git.clashes(&w.project, &id("t"), &c.start).unwrap();
    assert_eq!(kinds(&files), [("src/a.ts", ClashKind::Lines)]);
    assert_eq!(commits.len(), 1, "{commits:?}");
    assert_eq!((commits[0].title.as_str(), commits[0].text.as_str()), ("Say hello", "Because people asked for it."));
    assert_eq!((commits[0].by.as_str(), commits[0].files.as_slice()), ("Jan de Tester", &[id("src/a.ts")][..]));

    let (n, files) = solve(&w, &c);
    assert_eq!(kinds(&files), [("src/a.ts", ClashKind::Lines)]);
    let text = read_text(&n.folder, "src/a.ts");
    assert!(text.contains(MARK) && text.contains("\nUSER\n") && text.contains("\nTASK\n"), "{text}");
    assert!(text.contains("\n||||||| ") && text.contains("\nline 5\n") && text.contains("\nTASK 30\n"), "{text}");
    // The rest of main is there, and it isn't a change of the task.
    assert_eq!(read_text(&n.folder, "src/b.ts"), lines(&[(1, "USER b")]));
    let names: Vec<String> = w.files("t", &n).into_iter().map(|f| f.path).collect();
    assert_eq!(names, ["src/a.ts", "src/new.ts"]);
    // Each side whole, for the agent to read. Git in the copy starts at the newest commit and doesn't see them.
    for (side, line) in [("project", "USER"), ("task", "TASK"), ("before", "line 5")] {
        let text = read_text(&n.folder, &format!("{SIDES}/{side}/src/a.ts"));
        assert!(text.contains(&format!("\n{line}\n")) && !text.contains(MARK), "{side}: {text}");
    }
    assert_eq!(sh(&n.folder, &["log", "-1", "--format=%s"]), "Something else");
    assert_eq!(sh(&n.folder, &["status", "--porcelain"]), " M src/a.ts\n?? src/new.ts");

    // With the marks in it, it can't go anywhere.
    assert!(judge(&w, &n)[0].left.is_some());
    w.refused("t", &n, ProblemKind::MergeConflict, "src/a.ts");
    // Also not with a part of them, or with the numbers taken away.
    write(&n.folder, "src/a.ts", text.replace(MARK, "").replace("|||||||", ""));
    w.refused("t", &n, ProblemKind::MergeConflict, "src/a.ts");
    write(&n.folder, "src/a.ts", "a\n<<<<<<< mine\nb\n");
    w.refused("t", &n, ProblemKind::MergeConflict, "src/a.ts");

    write(&n.folder, "src/a.ts", both(&text));
    let f = &judge(&w, &n)[0];
    assert_eq!((f.kept, &f.left), (Some(Kept::Both), &None));
    assert_same(&before, &all(&w.user));
    w.merge("t", &n).unwrap();
    assert_eq!(sh(&w.user, &["log", "--format=%s"]), "Made by a task\nSomething else\nSay hello\nbase");
    assert_eq!(sh(&w.user, &["show", "HEAD:src/a.ts"]) + "\n", both(&text));
    assert_eq!(sh(&w.user, &["status", "--porcelain"]), " M src/c.ts");
    assert_eq!(read_text(&w.user, "src/c.ts"), "busy with this");
}

#[test]
fn everything_comes_back_and_nothing_of_the_agent_is_lost() {
    let w = World::new();
    let c = w.copy("t");
    write(&c.folder, "src/a.ts", lines(&[(5, "TASK")]));
    commit_all(&c.folder, "The agent made a commit of its own");
    write(&c.folder, "src/b.ts", lines(&[(9, "TASK b")]));
    fs::remove_file(c.folder.join("src/dead.ts")).unwrap();
    let before = all(&c.folder);
    user_commit(&w, "by the user", &[("src/a.ts", &lines(&[(5, "USER")])), ("src/more.ts", "more")]);
    let (n, _) = solve(&w, &c);
    write(&n.folder, "src/a.ts", "half of it");
    let half = w.git.snapshot(&id("t")).unwrap();

    assert!(w.git.before_solving(&id("t"), &c.start).unwrap());
    assert!(!w.git.before_solving(&id("t"), &half).unwrap());
    assert_eq!(w.git.solve_back(&id("t")).unwrap(), Some(c.start.clone()));
    let files = |a: &All| -> All {
        // Git looked at its list of files in the meantime.
        nothing_but_files(a).into_iter().filter(|(n, _)| !n.ends_with(".git/index")).collect()
    };
    assert_same_bytes(&files(&before), &files(&all(&c.folder)));
    assert_eq!(sh(&c.folder, &["log", "-1", "--format=%s"]), "The agent made a commit of its own");
    assert_eq!(w.git.solve_back(&id("t")).unwrap(), None, "only once");
    w.refused("t", &c, ProblemKind::MergeConflict, "src/a.ts");
    // What it was doing is still there.
    w.git.restore(&id("t"), &half).unwrap();
    assert_eq!(read_text(&c.folder, "src/a.ts"), "half of it");
}

#[test]
fn gone_on_one_side_and_new_on_both() {
    let w = World::new();
    let c = w.copy("t");
    write(&c.folder, "src/a.ts", lines(&[(5, "TASK")]));
    fs::remove_file(c.folder.join("src/b.ts")).unwrap();
    write(&c.folder, "src/both.ts", "task\n");
    fs::remove_file(w.user.join("src/a.ts")).unwrap();
    user_commit(&w, "u", &[("src/b.ts", &lines(&[(7, "USER")])), ("src/both.ts", "user\n")]);
    let (n, files) = solve(&w, &c);
    use ClashKind::*;
    assert_eq!(kinds(&files), [("src/a.ts", GoneThere), ("src/b.ts", GoneHere), ("src/both.ts", BothNew)]);
    // The one that was changed is there, so nothing is lost when nobody looks.
    assert_eq!(read_text(&n.folder, "src/a.ts"), lines(&[(5, "TASK")]));
    assert_eq!(read_text(&n.folder, "src/b.ts"), lines(&[(7, "USER")]));
    assert!(!n.folder.join(SIDES).join("project/src/a.ts").exists());
    fs::remove_file(n.folder.join("src/b.ts")).unwrap();
    write(&n.folder, "src/both.ts", "user\ntask\n");
    let kept: Vec<_> = judge(&w, &n).into_iter().map(|f| f.kept.unwrap()).collect();
    assert_eq!(kept, [Kept::Task, Kept::Gone, Kept::Both]);
    w.merge("t", &n).unwrap();
    assert!(w.user.join("src/a.ts").exists() && !w.user.join("src/b.ts").exists());
}

#[test]
fn another_name_on_both_sides_and_a_folder_in_the_way() {
    let w = World::new();
    write(&w.user, "place/x.ts", "x\n");
    commit_all(&w.user, "a folder");
    let c = w.copy("t");
    fs::rename(c.folder.join("src/a.ts"), c.folder.join("src/task-name.ts")).unwrap();
    fs::remove_dir_all(c.folder.join("place")).unwrap();
    write(&c.folder, "place", "now a file\n");
    fs::rename(w.user.join("src/a.ts"), w.user.join("src/user-name.ts")).unwrap();
    user_commit(&w, "u", &[("place/x.ts", "x\ny\n")]);
    let (n, files) = solve(&w, &c);
    let found = kinds(&files);
    for (name, kind) in [
        ("place", ClashKind::Names),
        ("place/x.ts", ClashKind::GoneHere),
        ("src/task-name.ts", ClashKind::Names),
        ("src/user-name.ts", ClashKind::Names),
    ] {
        assert!(found.contains(&(name, kind)), "{name}: {found:?}");
    }
    assert_eq!(files.iter().find(|f| f.path == "src/task-name.ts").unwrap().from.as_deref(), Some("src/a.ts"));
    // The file that has no place yet can't go into a commit under its made-up name.
    w.refused("t", &n, ProblemKind::MergeConflict, "place");
    let odd =
        fs::read_dir(&n.folder).unwrap().flatten().find(|e| e.file_name().to_string_lossy().starts_with("place~"));
    fs::remove_dir_all(n.folder.join("place")).unwrap();
    fs::rename(odd.unwrap().path(), n.folder.join("place")).unwrap();
    fs::remove_file(n.folder.join("src/task-name.ts")).unwrap();
    assert!(judge(&w, &n).iter().all(|f| f.left.is_none()));
    w.merge("t", &n).unwrap();
    assert_eq!(read_text(&w.user, "place"), "now a file\n");
    assert!(w.user.join("src/user-name.ts").exists() && !w.user.join("src/task-name.ts").exists());
}

#[test]
fn capitals_that_windows_doesnt_know() {
    if !cfg!(windows) {
        return;
    }
    let w = World::new();
    let c = w.copy("t");
    write(&c.folder, "Readme.md", "task");
    user_commit(&w, "u", &[("README.md", "user")]);
    let (n, files) = solve(&w, &c);
    assert_eq!(kinds(&files), [("Readme.md", ClashKind::Names)]);
    let mut texts: Vec<String> = fs::read_dir(&n.folder)
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().to_lowercase().starts_with("readme"))
        .map(|e| fs::read_to_string(e.path()).unwrap())
        .collect();
    texts.sort();
    assert_eq!(texts, ["task", "user"], "both are there");
    w.refused("t", &n, ProblemKind::MergeConflict, "Readme.md");
}

#[test]
fn pictures_and_lists_of_packages_are_never_mixed() {
    let w = World::new();
    let lock = |name: &str| format!("{{\n  \"a\": 1,\n  \"b\": 2,\n  \"c\": 3,\n  \"d\": 4,\n  \"{name}\": 5\n}}\n");
    write(&w.user, "logo.png", docx(1));
    write(&w.user, "package-lock.json", lock("x"));
    write(&w.user, "web/Cargo.lock", lines(&[]));
    commit_all(&w.user, "more");
    let c = w.copy("t");
    write(&c.folder, "logo.png", docx(2));
    write(&c.folder, "package-lock.json", lock("task"));
    write(&c.folder, "web/Cargo.lock", lines(&[(2, "task")]));
    write(&w.user, "logo.png", docx(3));
    // Far from each other, so Git would mix this one without a word.
    user_commit(&w, "u", &[("package-lock.json", &lock("user")), ("web/Cargo.lock", &lines(&[(38, "user")]))]);
    let (n, files) = solve(&w, &c);
    use ClashKind::*;
    assert_eq!(kinds(&files), [("logo.png", Binary), ("package-lock.json", Lock), ("web/Cargo.lock", Lock)]);
    assert_eq!(read(&n.folder, "logo.png"), docx(3));
    assert_eq!(read(&n.folder, &format!("{SIDES}/task/logo.png")), docx(2));
    assert_eq!(read_text(&n.folder, "package-lock.json"), lock("user"));
    assert_eq!(read_text(&n.folder, "web/Cargo.lock"), lines(&[(38, "user")]));
    write(&n.folder, "logo.png", docx(2));
    let kept: Vec<_> = judge(&w, &n).into_iter().map(|f| (f.kept.unwrap(), f.left)).collect();
    assert_eq!(kept, [(Kept::Task, None), (Kept::Project, None), (Kept::Project, None)]);
    w.merge("t", &n).unwrap();
    assert_eq!(read(&w.user, "logo.png"), docx(2));
}

#[test]
fn line_ends_alone_are_no_clash_and_marks_have_those_of_the_file() {
    let w = World::new();
    let windows = |t: String| t.replace('\n', "\r\n");
    let c = w.copy("t");
    write(&c.folder, "src/a.ts", lines(&[(5, "TASK")]));
    write(&c.folder, "src/b.ts", lines(&[(5, "TASK")]));
    // The whole file got the line ends of Windows there.
    write(&w.user, "src/a.ts", windows(lines(&[(30, "USER")])));
    write(&w.user, "src/b.ts", windows(lines(&[(5, "USER")])));
    commit_all(&w.user, "u");
    let (n, files) = solve(&w, &c);
    assert_eq!(kinds(&files), [("src/b.ts", ClashKind::Lines)]);
    let text = read_text(&n.folder, "src/b.ts");
    assert!(text.contains(MARK));
    assert_eq!(text.matches('\n').count(), text.matches("\r\n").count(), "{text:?}");
    let a = read_text(&n.folder, "src/a.ts");
    assert!(a.contains("TASK") && a.contains("USER"));
}

#[test]
fn the_version_of_a_submodule_stays_the_one_of_the_project() {
    let w = World::new();
    let one = sh(&w.user, &["rev-parse", "HEAD"]);
    let link = |dir: &Path, commit: &str| {
        sh(dir, &["update-index", "--add", "--cacheinfo", &format!("160000,{commit},lib/part")]);
    };
    write(&w.user, ".gitmodules", "[submodule \"lib/part\"]\n\tpath = lib/part\n\turl = ./part\n");
    sh(&w.user, &["add", ".gitmodules"]);
    link(&w.user, &one);
    sh(&w.user, &["commit", "-qm", "with a part"]);
    let c = w.copy("t");
    // The agent got the part and went to another commit of it.
    let part = c.folder.join("lib/part");
    fs::create_dir_all(&part).unwrap();
    sh(&part, &["init", "-q", "-b", "main"]);
    write(&part, "x", "x");
    commit_all(&part, "other");
    write(&c.folder, "src/a.ts", lines(&[(5, "TASK")]));
    write(&w.user, "src/a.ts", lines(&[(5, "USER")]));
    sh(&w.user, &["add", "src/a.ts"]);
    link(&w.user, &"2".repeat(40));
    sh(&w.user, &["commit", "-qm", "u"]);
    let (n, files) = solve(&w, &c);
    assert_eq!(kinds(&files), [("src/a.ts", ClashKind::Lines)]);
    write(&n.folder, "src/a.ts", "both\n");
    w.merge("t", &n).unwrap();
    let at = sh(&w.user, &["ls-tree", "main", "lib/part"]);
    assert!(at.contains(&"2".repeat(40)), "{at}");
}

#[test]
fn main_moves_again_and_the_user_types_along() {
    let w = World::new();
    let c = w.copy("t");
    write(&c.folder, "src/a.ts", lines(&[(5, "TASK")]));
    user_commit(&w, "one", &[("src/a.ts", &lines(&[(5, "USER")]))]);
    let (n, _) = solve(&w, &c);
    // In the copy, at the same time as the agent.
    write(&n.folder, "src/c.ts", lines(&[(1, "typed by the user")]));
    write(&n.folder, "src/a.ts", lines(&[(5, "USER and TASK")]));
    // Something else: that fits.
    user_commit(&w, "two", &[("src/b.ts", &lines(&[(1, "two")]))]);
    assert!(w.git.judge(&w.project, &id("t"), &n.start).unwrap().unwrap().again.is_empty());
    // And now the same lines.
    user_commit(&w, "three", &[("src/a.ts", &lines(&[(5, "USER again")]))]);
    let again = w.git.judge(&w.project, &id("t"), &n.start).unwrap().unwrap().again;
    assert_eq!(kinds(&again), [("src/a.ts", ClashKind::Lines)]);
    w.refused("t", &n, ProblemKind::MergeConflict, "src/a.ts");

    let (m, _) = solve(&w, &n);
    let text = read_text(&m.folder, "src/a.ts");
    assert!(text.contains("\nUSER again\n") && text.contains("\nUSER and TASK\n"), "{text}");
    // Back goes one at a time.
    assert_eq!(w.git.solve_back(&id("t")).unwrap(), Some(n.start.clone()));
    assert_eq!(read_text(&n.folder, "src/a.ts"), lines(&[(5, "USER and TASK")]));
    assert_eq!(w.git.solve_back(&id("t")).unwrap(), Some(c.start.clone()));
    assert_eq!(read_text(&c.folder, "src/a.ts"), lines(&[(5, "TASK")]));
    assert_eq!(read_text(&c.folder, "src/c.ts"), lines(&[]), "from before that");

    let (n, _) = solve(&w, &c);
    write(&n.folder, "src/a.ts", lines(&[(5, "all three")]));
    w.merge("t", &n).unwrap();
    // The task goes on after it as after every merge.
    let r = w.git.renew(&w.project, &id("t")).unwrap();
    assert!(r.newest && w.files("t", &r.copy).is_empty());
    assert!(w.git.judge(&w.project, &id("t"), &r.copy.start).unwrap().is_none());
}

#[test]
fn marks_of_a_merge_that_the_agent_began_itself() {
    let w = World::new();
    let c = w.copy("t");
    write(&c.folder, "src/a.ts", "a\n<<<<<<< HEAD\nb\n=======\nc\n>>>>>>> other\n");
    w.refused("t", &c, ProblemKind::MergeConflict, "src/a.ts");
    write(&c.folder, "src/a.ts", "a\n");
    write(&c.folder, "docs/git.md", "An example:\n\n<<<<<<< HEAD\nb\n=======\nc\n>>>>>>> other\n");
    w.merge("t", &c).unwrap();
}

#[test]
fn a_folder_without_git() {
    let w = World::documents();
    let c = w.copy("t");
    write(&c.folder, "unix.txt", lines(&[(5, "TASK")]));
    write(&c.folder, "Brief aan oma.docx", docx(7));
    write(&w.user, "unix.txt", lines(&[(30, "USER")]));
    write(&w.user, "Brief aan oma.docx", docx(8));
    let before = all(&w.user);
    let (files, _) = w.git.clashes(&w.project, &id("t"), &c.start).unwrap();
    assert_eq!(kinds(&files), [("Brief aan oma.docx", ClashKind::Binary), ("unix.txt", ClashKind::Lines)]);
    let (n, _) = solve(&w, &c);
    let text = read_text(&n.folder, "unix.txt");
    assert!(text.contains("TASK") && text.contains("USER") && !text.contains(MARK));
    assert_eq!(read(&n.folder, "Brief aan oma.docx"), docx(8), "the user's, until somebody chooses");
    assert_same(&before, &all(&w.user));
    w.merge("t", &n).unwrap();
    assert_eq!(read_text(&w.user, "unix.txt"), text);
}

#[test]
fn two_tasks_at_the_same_lines() {
    let w = World::new();
    let (a, b) = (w.copy("a"), w.copy("b"));
    let ask = || {
        let one = w.git.clash_of_two(&w.project, (&id("a"), &a.start), (&id("b"), &b.start)).unwrap();
        let two = w.git.clash_of_two(&w.project, (&id("b"), &b.start), (&id("a"), &a.start)).unwrap();
        assert_eq!(one, two);
        one
    };
    write(&a.folder, "src/a.ts", lines(&[(5, "A")]));
    write(&b.folder, "src/b.ts", lines(&[(5, "B")]));
    assert!(ask().is_empty(), "other files");
    write(&b.folder, "src/a.ts", lines(&[(30, "B")]));
    assert!(ask().is_empty(), "other lines");
    write(&b.folder, "src/a.ts", lines(&[(5, "B")]));
    assert_eq!(ask(), ["src/a.ts"]);
    // The same change in both fits.
    write(&b.folder, "src/a.ts", lines(&[(5, "A")]));
    assert!(ask().is_empty());
    // One gives it another name, the other takes it away.
    fs::rename(a.folder.join("src/a.ts"), a.folder.join("src/z.ts")).unwrap();
    fs::remove_file(b.folder.join("src/a.ts")).unwrap();
    assert!(!ask().is_empty());
    let user = all(&w.user);
    assert!(user.contains_key("src/a.ts"));
}

#[test]
fn killed_while_both_come_in_the_copy() {
    let w = World::new();
    for i in 0..400 {
        write(&w.user, &format!("lib/{}/f{i}.ts", i % 20), lines(&[(1, &i.to_string())]).repeat(8));
    }
    commit_all(&w.user, "many");
    let c = w.copy("t");
    write(&c.folder, "src/a.ts", lines(&[(5, "TASK")]));
    write(&c.folder, "lib/0/f0.ts", "task\n");
    let before = nothing_but_files(&visible(&c.folder));
    for i in 1..400 {
        write(&w.user, &format!("lib/{}/f{i}.ts", i % 20), lines(&[(2, &i.to_string())]).repeat(9));
    }
    user_commit(&w, "u", &[("src/a.ts", &lines(&[(5, "USER")]))]);
    let file = w.dir.path().join("data/tasks/t.solve");
    let (mut half, mut done) = (0, 0);
    for round in 0..14u64 {
        let mut k = child("child_solves", w.dir.path()).env("SAVRION_START", &c.start).spawn().unwrap();
        while !file.exists() && k.try_wait().unwrap().is_none() {
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        if round < 2 {
            // Catch real writes on fast and slow disks. The history is rebuilt after these files change.
            let name = if round == 0 { "lib/0/f100.ts" } else { "src/a.ts" };
            let path = c.folder.join(name);
            while !fs::read(&path).is_ok_and(|bytes| !bytes.is_empty() && bytes != before[name].0)
                && k.try_wait().unwrap().is_none()
            {
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
        } else {
            // Also cover the instant the journal appears and the later changes to the history.
            std::thread::sleep(std::time::Duration::from_millis((round - 2) * 60));
        }
        let _ = k.kill();
        k.wait().unwrap();
        let ready = fs::read_to_string(&file).is_ok_and(|t| t.contains("\"ready\":true"));
        let changed = bytes(&nothing_but_files(&visible(&c.folder))) != bytes(&before);
        half += u32::from(!ready && changed);
        done += u32::from(ready);
        // While it's half done nothing can be merged.
        if !ready {
            let seen = w.git.files(&id("t"), &c.start).unwrap().1;
            assert!(w.git.can_merge(&w.project, &id("t"), &c.start, &seen).is_err());
        }
        assert_eq!(w.git.solve_back(&id("t")).unwrap(), Some(c.start.clone()));
        assert_same_bytes(&before, &nothing_but_files(&visible(&c.folder)));
        assert_eq!(sh(&c.folder, &["log", "-1", "--format=%s"]), "many");
        if done == 2 {
            break;
        }
    }
    println!("killed in the middle: {half}, after it: {done}");
    assert!(half >= 2, "too few kills in the middle: {half}");
    let (n, _) = solve(&w, &c);
    assert!(read_text(&n.folder, "src/a.ts").contains(MARK));
}

#[test]
#[ignore = "only runs as a child of the test above"]
fn child_solves() {
    let dir = std::env::var("SAVRION_DIR").unwrap();
    let dir = Path::new(&dir);
    let git = git::Git::new(dir.join("data")).unwrap();
    let project = protocol::Project {
        id: "p".into(),
        name: "P".into(),
        folder: dir.join("Mijn projéct 文件").to_string_lossy().into_owned(),
        base: Some("main".into()),
        tasks: 0,
        used: String::new(),
        works: None,
    };
    git.solve(&project, &id("t"), &std::env::var("SAVRION_START").unwrap(), &Onto::Base).unwrap();
}
