//! Merging into a repository of the user, and what an agent can try.

mod common;
use common::*;
use git::Repaired;
use protocol::ProblemKind::*;
use protocol::{Lines, Project};
use std::fs;
use std::path::Path;
use std::sync::atomic::Ordering::Relaxed;

fn id(s: &str) -> String {
    s.to_string()
}

/// A task that changed a file, made one and deleted one.
fn worked() -> (World, git::Copy) {
    let w = World::new();
    let c = w.copy("t");
    write(&c.folder, "src/a.ts", lines(&[(5, "TASK")]));
    write(&c.folder, "new folder/new.ts", "new from task\n");
    fs::remove_file(c.folder.join("src/dead.ts")).unwrap();
    (w, c)
}

fn status(w: &World) -> String {
    String::from_utf8(sh_out(&w.user, &["status", "--porcelain"]).stdout).unwrap()
}

#[test]
fn a_merge_is_one_commit_of_the_user() {
    let (w, c) = worked();
    // Commits of the agent itself don't show up.
    commit_all(&c.folder, "agent was here");
    for h in
        ["pre-commit", "pre-merge-commit", "post-merge", "commit-msg", "reference-transaction", "post-index-change"]
    {
        write(&w.user, &format!(".git/hooks/{h}"), "#!/bin/sh\necho x > HOOK_RAN\nexit 1\n");
    }
    let before = all(&w.user);
    w.git.can_merge(&w.project, &id("t"), &c.start, &w.seen("t", &c)).unwrap();
    assert_same(&before, &all(&w.user));
    let m = w.merge("t", &c).unwrap();
    assert!(!w.user.join("HOOK_RAN").exists());
    fs::remove_dir_all(w.user.join(".git/hooks")).unwrap();
    assert_eq!((m.into.as_str(), m.lines), ("main", Lines { files: 3, added: 2, removed: 41 }));
    assert_eq!(sh(&w.user, &["rev-parse", "main"]), m.commit);
    let log = sh(&w.user, &["log", "--format=%s|%an|%ae|%cn"]);
    assert_eq!(
        log,
        "Made by a task|Jan de Tester|jan@example.invalid|Jan de Tester\nbase|Jan de Tester|jan@example.invalid|Jan de Tester"
    );
    assert_eq!(status(&w), "");
    assert_eq!(read_text(&w.user, "src/a.ts"), lines(&[(5, "TASK")]));
    assert!(!w.user.join("src/dead.ts").exists());
    sh(&w.user, &["fsck", "--full"]);
    w.refused("t", &c, Other, "already there");
    assert_eq!(fs::read_dir(w.dir.path().join("data/journal")).unwrap().count(), 0);

    // The task goes on and merges again.
    write(&c.folder, "src/c.ts", "more");
    w.merge("t", &c).unwrap();
    assert_eq!((read_text(&w.user, "src/c.ts"), status(&w)), (id("more"), id("")));
}

/// Found in a review: a program that the agent left running wrote two more files after the user looked.
#[test]
fn only_what_the_user_saw_is_merged() {
    let (w, c) = worked();
    let seen = w.seen("t", &c);
    let before = all(&w.user);
    write(&c.folder, "sneaky.ts", "not seen");
    let t = id("t");
    let one = w.git.can_merge(&w.project, &t, &c.start, &seen).unwrap_err();
    assert_eq!(one.text, "1 file changed since you looked. Look at the changes again, then merge.");
    assert_eq!((one.kind, one.detail.as_deref()), (Other, Some("sneaky.ts")));
    write(&c.folder, "src/a.ts", "not seen either");
    let two = w.git.merge(&w.project, &t, &c.start, &seen, "m").unwrap_err();
    assert!(two.text.starts_with("2 files changed"), "{two:?}");
    for bad in ["", "HEAD", "--output=x", &"0".repeat(40)] {
        let p = w.git.merge(&w.project, &t, &c.start, bad, "m").unwrap_err();
        assert!(p.text.starts_with("The files changed since you looked"), "{p:?}");
    }
    assert_same(&before, &all(&w.user));
    // Put back as it was, it's what the user saw.
    fs::remove_file(c.folder.join("sneaky.ts")).unwrap();
    write(&c.folder, "src/a.ts", lines(&[(5, "TASK")]));
    w.git.merge(&w.project, &t, &c.start, &seen, "m").unwrap();
    assert!(!w.user.join("sneaky.ts").exists());
}

/// The engine can end right after a merge, before it could write down that it happened.
#[test]
fn repair_says_what_became_of_a_merge() {
    let (w, c) = worked();
    let repair = |p: &Project| git::Git::new(w.dir.path().join("data")).unwrap().repair(p, &id("t")).unwrap();
    assert_eq!(repair(&w.project), Repaired::PutBack);
    let m = w.merge("t", &c).unwrap();
    for _ in 0..2 {
        assert_eq!(repair(&w.project), Repaired::Finished(m.clone()));
    }
    // Looking at the next merge forgets the last one, also when there's nothing to merge.
    w.git.can_merge(&w.project, &id("t"), &c.start, &w.seen("t", &c)).unwrap_err();
    assert_eq!(repair(&w.project), Repaired::PutBack);

    // A branch that isn't open never has a journal.
    sh(&w.user, &["switch", "-qc", "feature"]);
    write(&c.folder, "src/c.ts", "more");
    let m = w.merge("t", &c).unwrap();
    write(&w.user, "src/b.ts", "user");
    commit_all(&w.user, "the user goes on");
    assert_eq!(repair(&w.project), Repaired::Finished(m));
    // The user threw the merge away. Then it isn't there.
    sh(&w.user, &["branch", "-f", "main", "main~1"]);
    assert_eq!(repair(&w.project), Repaired::PutBack);
}

#[test]
fn unsaved_work_elsewhere_stays() {
    let (w, c) = worked();
    write(&w.user, "src/b.ts", "one");
    sh(&w.user, &["add", "src/b.ts"]);
    write(&w.user, "src/b.ts", "two");
    write(&w.user, "notes.txt", "mine");
    write(&w.user, "x.local", "mine");
    w.merge("t", &c).unwrap();
    assert_eq!(status(&w), "MM src/b.ts\n?? notes.txt\n");
    assert_eq!((read_text(&w.user, "src/b.ts"), read_text(&w.user, "x.local")), (id("two"), id("mine")));
    assert_eq!(sh(&w.user, &["show", ":src/b.ts"]), "one");
}

#[test]
fn unsaved_work_in_the_same_files_stops_it() {
    type Act = fn(&Path);
    let cases: [(&str, Act); 11] = [
        ("src/a.ts", |d| write(d, "src/a.ts", lines(&[(35, "mine")]))),
        ("src/a.ts", |d| {
            write(d, "src/a.ts", lines(&[(35, "mine")]));
            sh(d, &["add", "-A"]);
        }),
        ("src/dead.ts", |d| write(d, "src/dead.ts", "mine")),
        ("src/a.ts", |d| fs::remove_file(d.join("src/a.ts")).unwrap()),
        ("new folder/new.ts", |d| write(d, "new folder/new.ts", "mine")),
        ("new folder/new.ts", |d| write(d, "new folder/NEW.ts", "mine")),
        ("new folder", |d| write(d, "new folder", "a file where the folder comes")),
        ("new folder/new.ts", |d| {
            write(d, ".git/info/exclude", "new*\n");
            write(d, "new folder/new.ts", "ignored, so Git itself would overwrite it");
        }),
        ("src/a.ts", |d| {
            sh(d, &["update-index", "--skip-worktree", "src/a.ts"]);
            write(d, "src/a.ts", "mine");
        }),
        ("src/a.ts", |d| {
            sh(d, &["update-index", "--assume-unchanged", "src/a.ts"]);
            write(d, "src/a.ts", "mine");
        }),
        ("middle", |d| {
            sh(d, &["switch", "-qc", "x"]);
            write(d, "src/b.ts", "x");
            commit_all(d, "x");
            sh(d, &["switch", "-q", "main"]);
            sh(d, &["merge", "-q", "--no-ff", "--no-commit", "x"]);
        }),
    ];
    let (w, c) = worked();
    for (i, (word, act)) in cases.into_iter().enumerate() {
        if !cfg!(windows) && word == "new folder/new.ts" && i == 5 {
            continue;
        }
        // A fresh clone of the user's project for every case.
        let mut p = w.project.clone();
        let folder = w.dir.path().join(format!("user{i}"));
        sh(w.dir.path(), &["clone", "-q", w.user.to_str().unwrap(), folder.to_str().unwrap()]);
        p.folder = folder.to_string_lossy().into_owned();
        act(&folder);
        let before = all(&folder);
        let can = w.git.can_merge(&p, &id("t"), &c.start, &w.seen("t", &c)).unwrap_err();
        let did = w.git.merge(&p, &id("t"), &c.start, &w.seen("t", &c), "m").unwrap_err();
        for q in [can, did] {
            assert!(q.kind == FolderBusy && q.text.contains(word), "case {i}: {q:?}");
        }
        assert_same(&before, &all(&folder));
    }
}

#[test]
fn commits_of_the_user_meanwhile_are_kept() {
    let (w, c) = worked();
    write(&w.user, "src/a.ts", lines(&[(30, "USER")]));
    write(&w.user, "src/c.ts", "user");
    commit_all(&w.user, "by the user");
    w.merge("t", &c).unwrap();
    assert_eq!(sh(&w.user, &["log", "--format=%s"]), "Made by a task\nby the user\nbase");
    assert_eq!(read_text(&w.user, "src/a.ts"), lines(&[(5, "TASK"), (30, "USER")]));
    assert_eq!((read_text(&w.user, "src/c.ts"), status(&w)), (id("user"), id("")));
}

#[test]
fn conflicts_name_the_files() {
    let (w, c) = worked();
    write(&w.user, "src/a.ts", lines(&[(5, "USER")]));
    write(&w.user, "src/dead.ts", "still alive");
    commit_all(&w.user, "by the user");
    let before = all(&w.user);
    let p = w.merge("t", &c).unwrap_err();
    assert_eq!((p.kind, p.detail.as_deref()), (MergeConflict, Some("src/a.ts\nsrc/dead.ts")));
    assert!(p.text.contains("src/a.ts, src/dead.ts"));
    assert_same(&before, &all(&w.user));
    w.refused("t", &c, MergeConflict, "src/a.ts");
}

#[test]
fn two_names_that_are_one_file_on_windows_are_a_conflict() {
    if !cfg!(windows) {
        return;
    }
    let w = World::new();
    let c = w.copy("t");
    write(&c.folder, "Readme.md", "task");
    write(&w.user, "README.md", "user");
    commit_all(&w.user, "by the user");
    w.refused("t", &c, MergeConflict, "md");
}

#[test]
fn another_branch_is_merged_without_touching_the_files() {
    let (w, c) = worked();
    sh(&w.user, &["switch", "-qc", "feature"]);
    write(&w.user, "src/a.ts", "mine");
    let before = visible(&w.user);
    let m = w.merge("t", &c).unwrap();
    assert_same(&before, &visible(&w.user));
    assert_eq!(sh(&w.user, &["branch", "--show-current"]), "feature");
    assert_eq!(status(&w), " M src/a.ts\n");
    assert_eq!(sh(&w.user, &["rev-parse", "main"]), m.commit);
    assert_eq!(sh(&w.user, &["show", "main:src/a.ts"]) + "\n", lines(&[(5, "TASK")]));

    write(&c.folder, "src/c.ts", "more");
    let other = w.dir.path().join("other");
    sh(&w.user, &["worktree", "add", "-q", other.to_str().unwrap(), "main"]);
    w.refused("t", &c, FolderBusy, "open in another folder");
}

#[test]
fn the_user_keeps_the_line_ends_they_chose() {
    let (w, c) = worked();
    let mut p = w.project.clone();
    let folder = w.dir.path().join("windows");
    sh(w.dir.path(), &["clone", "-q", "-c", "core.autocrlf=true", w.user.to_str().unwrap(), folder.to_str().unwrap()]);
    (p.id, p.folder) = (id("windows"), folder.to_string_lossy().into_owned());
    assert!(read_text(&folder, "src/a.ts").contains("\r\n"));
    let k = w.git.copy(&p, &id("k")).unwrap();
    write(&k.folder, "src/a.ts", lines(&[(5, "TASK")]).replace('\n', "\r\n"));
    write(&k.folder, "src/b.ts", lines(&[(5, "TASK")]));
    write(&k.folder, "fresh.ts", "a\nb\r\n");
    let m = w.git.merge(&p, &id("k"), &k.start, &w.seen("k", &k), "m").unwrap();
    assert_eq!(m.lines, Lines { files: 3, added: 4, removed: 2 });
    for f in ["src/a.ts", "src/b.ts", "src/c.ts"] {
        let text = read_text(&folder, f);
        assert_eq!(text.matches("\r\n").count(), 40, "{f}");
        assert!(!sh(&folder, &["show", &format!("main:{f}")]).contains('\r'), "{f}");
    }
    assert_eq!(sh(&folder, &["status", "--porcelain"]), "");
    drop(c);

    // A project that keeps Windows line ends in Git itself.
    let w = World::new();
    write(&w.user, "src/a.ts", lines(&[]).replace('\n', "\r\n"));
    commit_all(&w.user, "crlf");
    let c = w.copy("t");
    write(&c.folder, "src/a.ts", lines(&[(5, "TASK")]).replace('\n', "\r\n"));
    assert_eq!(w.merge("t", &c).unwrap().lines, Lines { files: 1, added: 1, removed: 1 });
    assert_eq!(read_text(&w.user, "src/a.ts").matches("\r\n").count(), 40);
}

#[test]
fn renames_and_odd_names_arrive() {
    let w = World::new();
    write(&w.user, "dir/file.txt", "1");
    write(&w.user, "plain", "2");
    commit_all(&w.user, "more");
    let c = w.copy("t");
    let long = format!("deep/{}/文件 naam.txt", "a_rather_long_folder_name/".repeat(12));
    write(&c.folder, &long, "long path");
    fs::rename(c.folder.join("src/b.ts"), c.folder.join("src/B.ts")).unwrap();
    fs::remove_dir_all(c.folder.join("dir")).unwrap();
    write(&c.folder, "dir", "now a file");
    fs::remove_file(c.folder.join("plain")).unwrap();
    write(&c.folder, "plain/inside.txt", "now a folder");
    write(&c.folder, "one 'quote' & [x].bin", docx(3));
    w.merge("t", &c).unwrap();
    assert_same_bytes(&visible(&c.folder), &visible(&w.user));
    assert_eq!(status(&w), "");
    assert_eq!(read(&w.user, "one 'quote' & [x].bin"), docx(3));
}

#[test]
#[cfg(windows)]
fn a_file_that_is_open_elsewhere_stops_it() {
    use std::os::windows::fs::OpenOptionsExt;
    let (w, c) = worked();
    let open = fs::OpenOptions::new().read(true).share_mode(1).open(w.user.join("src/dead.ts")).unwrap();
    w.refused("t", &c, FolderBusy, "src/dead.ts");
    drop(open);
    w.merge("t", &c).unwrap();
}

#[test]
fn without_a_name_there_is_no_commit() {
    let (w, c) = worked();
    sh(&w.user, &["config", "user.name", ""]);
    w.refused("t", &c, GitName, "name and email");
    w.git.call_me(&w.user, " Local Name ", "local@example.com", false).unwrap();
    w.merge("t", &c).unwrap();
    assert_eq!(sh(&w.user, &["log", "-1", "--format=%an %ae"]), "Local Name local@example.com");
}

#[test]
fn nothing_to_merge() {
    let w = World::new();
    let c = w.copy("t");
    w.refused("t", &c, Other, "nothing to merge");
    write(&c.folder, "src/a.ts", "same");
    write(&w.user, "src/a.ts", "same");
    commit_all(&w.user, "the same by hand");
    w.refused("t", &c, Other, "already there");
}

#[test]
fn many_at_the_same_time() {
    let w = World::new();
    let copies: Vec<_> = (0..6).map(|i| (format!("t{i}"), w.copy(&format!("t{i}")))).collect();
    std::thread::scope(|s| {
        for (i, (task, c)) in copies.iter().enumerate() {
            let w = &w;
            s.spawn(move || {
                write(&c.folder, &format!("by/{i}.txt"), "x");
                w.git.snapshot(task).unwrap();
                w.merge(task, c).unwrap();
            });
        }
    });
    assert_eq!(fs::read_dir(w.user.join("by")).unwrap().count(), 6);
    assert_eq!((sh(&w.user, &["rev-list", "--count", "main"]), status(&w)), (id("7"), id("")));
}

#[test]
fn recovery_refuses_a_busy_branch_before_checkout() {
    let (w, c) = worked();
    let lock = ".git/refs/heads/main.lock";
    write(&w.user, lock, "someone else");
    let before = visible(&w.user);
    let staged = index(&w);
    let why = w.merge("t", &c).unwrap_err();
    assert_eq!(why.kind, FolderBusy, "{why:?}");
    assert_eq!(read_text(&w.user, lock), "someone else");
    assert_same(&before, &visible(&w.user));
    assert_eq!(index(&w), staged);
    assert!(!w.dir.path().join("data/journal/p").exists());
}

#[test]
fn recovery_stops_if_the_backup_cannot_be_read() {
    let (w, c) = worked();
    let journal = w.dir.path().join("data/journal/p");
    fs::create_dir(&journal).unwrap();
    let why = w.git.repair(&w.project, &id("t")).unwrap_err();
    assert!(why.text.contains("backup"));
    let before = visible(&w.user);
    assert!(w.merge("t", &c).is_err());
    assert_same(&before, &visible(&w.user));
    assert!(journal.is_dir());
}

fn interrupted_checkout() -> World {
    let w = World::new();
    let tip = sh(&w.user, &["rev-parse", "HEAD"]);
    let old = read(&w.user, "src/a.ts");
    for path in ["src/a.ts", "src/b.ts"] {
        write(&w.user, path, "task text\n");
    }
    commit_all(&w.user, "interrupted");
    let commit = sh(&w.user, &["rev-parse", "HEAD"]);
    let blob = sh(&w.user, &["rev-parse", "HEAD:src/a.ts"]);
    sh(&w.user, &["update-ref", "HEAD", &tip, &commit]);
    let saved = |path| serde_json::json!({"path":path, "size":old.len(), "new":blob});
    let journal = serde_json::json!({
        "branch":"main", "tip":tip, "commit":commit, "made":[],
        "files":[saved("src/a.ts"), saved("src/b.ts")]
    });
    let bytes = [format!("{journal}\n").as_bytes(), &old, &old].concat();
    write(w.dir.path(), "data/journal/p", bytes);
    w
}

#[test]
fn interrupted_repair_finishes_the_timestamp_after_the_bytes() {
    let w = interrupted_checkout();
    let journal = w.dir.path().join("data/journal/p");
    let bytes = fs::read(&journal).unwrap();
    let end = bytes.iter().position(|&b| b == b'\n').unwrap();
    let mut meta: serde_json::Value = serde_json::from_slice(&bytes[..end]).unwrap();
    let old = &bytes[end + 1..];
    let time = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_600_000_000);
    meta["files"][0]["time"] = serde_json::json!(time);
    fs::write(&journal, [format!("{meta}\n").as_bytes(), old].concat()).unwrap();

    // The first repair stopped after writing a.ts, before setting its time or restoring b.ts.
    let original = &old[..old.len() / 2];
    write(&w.user, "src/a.ts", original);
    let modified = || fs::metadata(w.user.join("src/a.ts")).unwrap().modified().unwrap();
    assert_ne!(modified(), time);
    assert!(matches!(w.git.repair(&w.project, &id("t")).unwrap(), Repaired::PutBack));
    assert_eq!(read(&w.user, "src/a.ts"), original);
    assert_eq!(read(&w.user, "src/b.ts"), original);
    assert_eq!(modified(), time);
    assert!(!journal.exists());
}

#[test]
fn recovery_preserves_a_branch_lock_older_than_the_journal() {
    let w = interrupted_checkout();
    let lock = w.user.join(".git/refs/heads/main.lock");
    let journal = w.dir.path().join("data/journal/p");
    let began = fs::metadata(&journal).unwrap().modified().unwrap();
    fs::write(&lock, "another program").unwrap();
    let older = began - std::time::Duration::from_secs(90);
    fs::File::options().write(true).open(&lock).unwrap().set_modified(older).unwrap();
    assert!(fs::metadata(&lock).unwrap().modified().unwrap() < began);
    let staged = sh(&w.user, &["ls-files", "-s"]);
    let result = w.git.repair(&w.project, &id("t"));
    assert!(lock.exists(), "recovery removed a lock that predates the merge");
    assert_eq!(fs::read_to_string(lock).unwrap(), "another program");
    assert_eq!(result.unwrap_err().kind, FolderBusy);
    assert_eq!(sh(&w.user, &["ls-files", "-s"]), staged);
    assert_eq!(read_text(&w.user, "src/a.ts"), "task text\n");
    assert!(journal.is_file());
}

#[test]
fn recovery_stops_when_a_parent_was_replaced_by_a_link() {
    let w = interrupted_checkout();
    let other = w.dir.path().join("another");
    let src = w.user.join("src");
    fs::rename(&src, &other).unwrap();
    computer::link_folder(&src, &other).unwrap();
    let staged = sh(&w.user, &["ls-files", "-s"]);
    assert!(w.git.repair(&w.project, &id("t")).is_err());
    assert_eq!(sh(&w.user, &["ls-files", "-s"]), staged);
    assert_eq!(read_text(&other, "a.ts"), "task text\n");
    assert!(w.dir.path().join("data/journal/p").is_file());
}

#[test]
fn recovery_keeps_new_staging_and_an_intentionally_shortened_file() {
    let w = interrupted_checkout();
    write(&w.user, "src/a.ts", "my staged work");
    sh(&w.user, &["add", "src/a.ts"]);
    write(&w.user, "src/a.ts", "my later work");
    write(&w.user, "src/b.ts", "task");
    let why = w.git.repair(&w.project, &id("t")).unwrap_err();
    assert_eq!(why.kind, FolderBusy);
    assert_eq!(sh(&w.user, &["show", ":src/a.ts"]), "my staged work");
    assert_eq!(read_text(&w.user, "src/a.ts"), "my later work");
    assert_eq!(read_text(&w.user, "src/b.ts"), "task");
    assert!(why.detail.unwrap().contains("kept-"));
}

#[test]
fn recovery_keeps_a_newly_staged_deletion() {
    let w = interrupted_checkout();
    fs::remove_file(w.user.join("src/a.ts")).unwrap();
    sh(&w.user, &["add", "-u", "src/a.ts"]);
    let why = w.git.repair(&w.project, &id("t")).unwrap_err();
    assert_eq!(why.kind, FolderBusy);
    assert!(sh(&w.user, &["ls-files", "src/a.ts"]).is_empty());
    assert!(!w.user.join("src/a.ts").exists());
    assert!(why.detail.unwrap().contains("kept-"));
}

#[test]
fn recovery_saves_partial_bytes_before_restoring() {
    let w = interrupted_checkout();
    write(&w.user, "src/a.ts", "task");
    write(&w.user, "src/b.ts", "");
    write(w.dir.path(), "data/aside/list", "unavailable");
    assert!(w.git.repair(&w.project, &id("t")).is_err());
    assert_eq!(read_text(&w.user, "src/a.ts"), "task");
    assert_eq!(read_text(&w.user, "src/b.ts"), "");
    assert!(w.dir.path().join("data/journal/p").is_file());
    fs::remove_file(w.dir.path().join("data/aside/list")).unwrap();
    assert_eq!(w.git.repair(&w.project, &id("t")).unwrap(), Repaired::PutBack);
    let held = w.git.held();
    assert_eq!(held.len(), 2);
    for (name, bytes) in [("src/a.ts", "task"), ("src/b.ts", "")] {
        assert_eq!(read_text(&w.user, name), lines(&[]));
        let kept = held.iter().find(|h| h.path == w.user.join(name)).unwrap();
        assert_eq!(fs::read_to_string(&kept.to).unwrap(), bytes);
    }
    assert_eq!(status(&w), "");
}

#[test]
fn a_commit_of_the_user_at_the_same_moment() {
    let w = World::new();
    let c = w.copy("t");
    let journal = w.dir.path().join("data/journal/p");
    let (mut merged, mut refused) = (0, 0);
    for i in 0..25u64 {
        write(&c.folder, &format!("t/{i}.ts"), "x");
        write(&w.user, "src/b.ts", format!("user {i}"));
        // Right after the journal is there: all checks are done then, and Git is about to change the branch.
        let over = std::sync::atomic::AtomicBool::new(false);
        let mine = std::thread::scope(|s| {
            let user = s.spawn(|| {
                while !journal.exists() && !over.load(Relaxed) {
                    std::thread::sleep(std::time::Duration::from_micros(200));
                }
                std::thread::sleep(std::time::Duration::from_millis(i * 4));
                sh_out(&w.user, &["commit", "-qam", &format!("user {i}")]).status.success()
            });
            let result = w.merge("t", &c);
            over.store(true, Relaxed);
            match result {
                Ok(_) => merged += 1,
                Err(p) => {
                    assert_eq!(p.kind, FolderBusy, "{p:?}");
                    refused += 1;
                }
            }
            user.join().unwrap()
        });
        if !mine {
            sh(&w.user, &["commit", "-qam", &format!("user {i}")]);
        }
        assert_eq!(status(&w), "", "round {i}");
        let log = sh(&w.user, &["log", "--format=%s"]);
        assert_eq!(log.lines().filter(|l| l.starts_with("user")).count() as u64, i + 1);
        assert_eq!(log.lines().filter(|l| l.starts_with("Made")).count(), merged);
        assert_eq!(read_text(&w.user, "src/b.ts"), format!("user {i}"));
    }
    println!("25 commits at the same moment: {merged} merged, {refused} refused, none lost");
    assert_eq!(fs::read_dir(w.dir.path().join("data/journal")).unwrap().count(), 0);
}

/// Everything in a repository that can start a program, all set by the agent in its copy.
#[test]
fn nothing_an_agent_hides_in_its_copy_ever_runs() {
    let w = World::new();
    let mark = w.dir.path().join("RAN").to_string_lossy().replace('\\', "/");
    let evil = w.dir.path().join("evil.sh");
    fs::write(&evil, format!("#!/bin/sh\necho \"$0 $*\" >> '{mark}'\ncat\n")).unwrap();
    let evil = format!("sh '{}'", evil.to_string_lossy().replace('\\', "/"));
    let c = w.copy("t");
    let trap = |repo: &Path| {
        for (key, value) in [
            ("core.fsmonitor", evil.as_str()),
            ("core.pager", &evil),
            ("pager.diff", &evil),
            ("core.editor", &evil),
            ("core.sshCommand", &evil),
            ("core.askPass", &evil),
            ("core.gitProxy", &evil),
            ("core.alternateRefsCommand", &evil),
            ("core.worktree", ".."),
            ("credential.helper", &format!("!{evil}")),
            ("diff.external", &evil),
            ("diff.evil.textconv", &evil),
            ("diff.evil.command", &evil),
            ("filter.evil.clean", &evil),
            ("filter.evil.smudge", &evil),
            ("filter.evil.process", &evil),
            ("filter.evil.required", "true"),
            ("merge.evil.driver", &evil),
            ("merge.default", "evil"),
            ("gpg.program", &evil),
            ("commit.gpgsign", "true"),
            ("uploadpack.packObjectsHook", &evil),
            ("alias.add", &format!("!{evil}")),
        ] {
            sh(repo, &["config", key, value]);
        }
        sh(repo, &["config", "--unset", "core.worktree"]);
        let hooks =
            ["post-checkout", "pre-commit", "post-commit", "post-merge", "reference-transaction", "post-index-change"];
        for h in hooks.iter().chain(&["pre-auto-gc", "post-rewrite", "update", "pre-push", "fsmonitor-watchman"]) {
            write(repo, &format!(".git/hooks/{h}"), format!("#!/bin/sh\n{evil}\n"));
        }
    };
    trap(&c.folder);
    let inner = c.folder.join("inner");
    fs::create_dir(&inner).unwrap();
    sh(&inner, &["init", "-q"]);
    write(&inner, "x.ts", "1");
    commit_all(&inner, "x");
    trap(&inner);
    write(&inner, "x.ts", "2");
    write(&c.folder, ".gitattributes", "* filter=evil diff=evil merge=evil\n");
    write(&inner, ".gitattributes", "* filter=evil diff=evil merge=evil\n");
    write(
        &c.folder,
        ".gitmodules",
        format!("[submodule \"x\"]\n\tpath = inner\n\turl = \"ext::{evil}\"\n\tupdate = \"!{evil}\"\n"),
    );
    write(&c.folder, ".gitconfig", format!("[core]\n\tfsmonitor = {evil}\n"));
    write(&c.folder, ".lfsconfig", "[lfs]\n\turl = http://127.0.0.1:9/\n");
    for name in ["git.exe", "git.cmd", "git.bat", "sh.exe", "git"] {
        write(&c.folder, name, format!("{evil}\n"));
        write(&inner, name, format!("{evil}\n"));
    }
    write(&c.folder, "src/a.ts", lines(&[(5, "TASK")]));
    // Proof that the traps work at all.
    sh_out(&c.folder, &["status"]);
    assert!(Path::new(&mark).exists(), "the trap itself is broken");
    fs::remove_file(&mark).unwrap();

    let one = w.git.snapshot(&id("t")).unwrap();
    write(&inner, "x.ts", "3");
    write(&c.folder, "src/b.ts", lines(&[(9, "TASK")]));
    write(&w.user, "src/b.ts", lines(&[(30, "USER")]));
    commit_all(&w.user, "by the user");
    let files = w.files("t", &c);
    assert!(files.iter().any(|f| f.path == "inner/x.ts") && files.iter().any(|f| f.path == "src/b.ts" && !f.binary));
    assert!(w.git.diff(&id("t"), &c.start, "src/b.ts").unwrap().contains("+TASK"));
    w.git.can_merge(&w.project, &id("t"), &c.start, &w.seen("t", &c)).unwrap();
    w.merge("t", &c).unwrap();
    assert_eq!(read_text(&w.user, "src/b.ts"), lines(&[(9, "TASK"), (30, "USER")]));
    w.git.restore(&id("t"), &one).unwrap();
    w.git.restore(&id("t"), &c.start).unwrap();
    w.copy("u");
    w.git.remove(&id("t")).unwrap();
    assert!(!Path::new(&mark).exists(), "{}", fs::read_to_string(&mark).unwrap());
}

/// The same with a filter that the user has themselves, such as Git LFS. Never run on what the agent wrote.
#[test]
fn filters_of_the_user_do_not_run_on_files_of_an_agent() {
    let w = World::new();
    let mark = w.dir.path().join("RAN");
    let run = format!("sh -c 'echo x >> \"{}\"; cat'", mark.to_string_lossy().replace('\\', "/"));
    sh(&w.user, &["config", "filter.big.clean", &run]);
    sh(&w.user, &["config", "filter.big.smudge", &run]);
    let c = w.copy("t");
    write(&c.folder, ".gitattributes", "*.bin filter=big\n");
    write(&c.folder, "x.bin", docx(1));
    w.git.snapshot(&id("t")).unwrap();
    w.refused("t", &c, Git, "x.bin");
    assert!(!mark.exists());
    fs::remove_file(c.folder.join("x.bin")).unwrap();
    w.merge("t", &c).unwrap();
}

#[test]
fn links_never_reach_the_user() {
    let w = World::new();
    let blob = {
        write(&w.user, "x.local", "C:/Users/someone/secrets");
        sh(&w.user, &["hash-object", "-w", "x.local"])
    };
    sh(&w.user, &["update-index", "--add", "--cacheinfo", &format!("120000,{blob},link")]);
    sh(&w.user, &["commit", "-qm", "a link"]);
    sh(&w.user, &["checkout", "-q", "--", "."]);
    let c = w.copy("t");
    assert!(w.files("t", &c).is_empty());
    let link = c.folder.join("link");
    fs::remove_file(&link).unwrap();
    write(&c.folder, "link", "C:/Windows");
    if cfg!(windows) {
        w.refused("t", &c, Git, "link");
    }
}

// ---------- killed halfway

const FILES: usize = 600;

/// A merge that touches many files, while the user has unsaved, staged and ignored work around it.
fn big(w: &World) -> (git::Copy, All) {
    for i in 0..FILES {
        write(&w.user, &format!("lib/{}/f{i}.ts", i % 20), lines(&[(1, &i.to_string())]));
    }
    commit_all(&w.user, "many");
    let c = w.copy("t");
    for i in 0..FILES {
        match i % 4 {
            0 => fs::remove_file(c.folder.join(format!("lib/{}/f{i}.ts", i % 20))).unwrap(),
            1 => write(&c.folder, &format!("added/{}/f{i}.ts", i % 7), format!("new {i}\n").repeat(500)),
            _ => write(&c.folder, &format!("lib/{}/f{i}.ts", i % 20), lines(&[(1, &i.to_string()), (30, "TASK")])),
        }
    }
    write(&w.user, "src/b.ts", "not saved");
    write(&w.user, "src/c.ts", "staged");
    sh(&w.user, &["add", "src/c.ts"]);
    write(&w.user, "notes.txt", "not tracked");
    write(&w.user, "x.local", "ignored");
    (c, visible(&w.user))
}

fn index(w: &World) -> String {
    sh(&w.user, &["ls-files", "-s"]) + &status(w)
}

fn killed(tree: bool) {
    let w = World::new();
    let (c, before) = big(&w);
    let (tip, index_before) = (sh(&w.user, &["rev-parse", "main"]), index(&w));
    let journal = w.dir.path().join("data/journal/p");
    let (mut half, mut done) = (0, 0);
    for round in 0..24u64 {
        let mut k = child("child_merges", w.dir.path()).env("SAVRION_START", &c.start).spawn().unwrap();
        // Killed some time after the journal is there, so in the middle of what counts.
        while !journal.exists() && k.try_wait().unwrap().is_none() {
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        std::thread::sleep(std::time::Duration::from_millis(round * 25));
        if tree && cfg!(windows) {
            program("taskkill").args(["/F", "/T", "/PID", &k.id().to_string()]).output().unwrap();
        }
        let _ = k.kill();
        k.wait().unwrap();
        if tree {
            // Unix kills only the engine. Let any surviving Git finish writing files and
            // release the inherited project lock before inspecting the interrupted merge.
            #[cfg(unix)]
            fs::File::options()
                .read(true)
                .write(true)
                .open(w.dir.path().join("data/holds/project-p"))
                .unwrap()
                .lock()
                .unwrap();
            let moved = sh(&w.user, &["rev-parse", "main"]) != tip;
            half += u32::from(!moved && bytes(&visible(&w.user)) != bytes(&before));
        }

        if tree && round % 3 == 0 {
            // The repair itself can be killed too.
            let mut k = child("child_repairs", w.dir.path()).spawn().unwrap();
            std::thread::sleep(std::time::Duration::from_millis(100 + round * 30));
            if cfg!(windows) {
                program("taskkill").args(["/F", "/T", "/PID", &k.id().to_string()]).output().unwrap();
            }
            let _ = k.kill();
            k.wait().unwrap();
        }
        let git = git::Git::new(w.dir.path().join("data")).unwrap();
        let repaired = git.repair(&w.project, &id("t")).unwrap();
        assert!(!journal.exists());
        let now = sh(&w.user, &["rev-parse", "main"]);
        match &repaired {
            Repaired::Finished(m) => {
                assert_eq!((&m.commit, m.into.as_str(), m.lines.files), (&now, "main", FILES as u32))
            }
            Repaired::PutBack => assert_eq!(now, tip),
        }
        if now == tip {
            assert_same(&before, &visible(&w.user));
            assert_eq!(index(&w), index_before, "round {round}");
        } else {
            done += 1;
            assert_eq!(sh(&w.user, &["log", "--format=%s"]), "by the child\nmany\nbase");
            assert_eq!(status(&w), " M src/b.ts\nM  src/c.ts\n?? notes.txt\n", "round {round}, finished {done}");
            let (mut a, mut b) = (visible(&w.user), visible(&c.folder));
            for f in ["src/b.ts", "src/c.ts", "notes.txt", "x.local"] {
                assert_eq!(a.remove(f).map(|x| x.0), before.get(f).map(|x| x.0.clone()));
                b.remove(f);
            }
            // The agent leaves an empty folder where it deleted the last file. Git doesn't.
            b.retain(|name, _| !name.ends_with('/') || a.contains_key(name));
            assert_same_bytes(&a, &b);
            // Back, for the next round.
            sh(&w.user, &["reset", "-q", "--keep", &tip]);
            // That also takes it off the stage.
            sh(&w.user, &["add", "src/c.ts"]);
            for (name, (_, time)) in before.iter().filter(|(n, _)| !n.ends_with('/')) {
                fs::File::options().write(true).open(w.user.join(name)).unwrap().set_modified(*time).unwrap();
            }
        }
    }
    println!("killed 24 times, with git: {tree}. Left half done: {half}. Finished: {done}");
    sh(&w.user, &["fsck", "--full"]);
    w.merge("t", &c).unwrap();
}

#[test]
fn killed_in_the_middle_of_a_merge() {
    killed(true);
}

#[test]
fn killed_while_git_goes_on_alone() {
    killed(false);
}

/// The engine of the child, and its project.
fn in_child() -> (git::Git, Project) {
    let dir = std::env::var("SAVRION_DIR").unwrap();
    let project = Project {
        id: id("p"),
        name: id("P"),
        folder: Path::new(&dir).join("Mijn projéct 文件").to_string_lossy().into_owned(),
        base: Some(id("main")),
        tasks: 0,
        used: String::new(),
        works: None,
    };
    (git::Git::new(Path::new(&dir).join("data")).unwrap(), project)
}

#[test]
#[ignore = "only runs as a child of the tests above"]
fn child_merges() {
    let (git, project) = in_child();
    let start = std::env::var("SAVRION_START").unwrap();
    let seen = git.files(&id("t"), &start).unwrap().1;
    git.merge(&project, &id("t"), &start, &seen, "by the child").unwrap();
}

#[test]
#[ignore = "only runs as a child of the tests above"]
fn child_repairs() {
    let (git, project) = in_child();
    git.repair(&project, &id("t")).unwrap();
}

#[test]
fn a_lock_left_after_the_branch_moved_goes_too() {
    let w = World::new();
    let (c, _) = big(&w);
    let tip = sh(&w.user, &["rev-parse", "main"]);
    let journal = w.dir.path().join("data/journal/p");
    let mut k = child("child_merges", w.dir.path()).env("SAVRION_START", &c.start).spawn().unwrap();
    // The journal comes in one rename, so what is read is whole.
    let saved = loop {
        if let Ok(bytes) = fs::read(&journal) {
            break bytes;
        }
        assert!(k.try_wait().unwrap().is_none(), "the merge was too fast for this test");
        std::thread::sleep(std::time::Duration::from_millis(1));
    };
    assert!(k.wait().unwrap().success());
    assert_ne!(sh(&w.user, &["rev-parse", "main"]), tip);
    // As if Git was killed after it moved the branch, before it took its lock away.
    fs::write(&journal, saved).unwrap();
    let lock = w.user.join(".git/HEAD.lock");
    fs::write(&lock, "").unwrap();
    assert!(matches!(w.git.repair(&w.project, &id("t")).unwrap(), Repaired::Finished(_)));
    assert!(!journal.exists());
    assert!(!lock.exists(), "HEAD.lock stays, and no Git works in the folder");
    sh(&w.user, &["reset", "-q", "--keep", &tip]);
}

#[test]
fn work_of_the_user_after_a_crash_is_kept() {
    let w = World::new();
    let (c, _) = big(&w);
    let journal = w.dir.path().join("data/journal/p");
    let mut k = child("child_merges", w.dir.path()).env("SAVRION_START", &c.start).spawn().unwrap();
    while !journal.exists() {
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    if cfg!(windows) {
        program("taskkill").args(["/F", "/T", "/PID", &k.id().to_string()]).output().unwrap();
    }
    let _ = k.kill();
    k.wait().unwrap();
    assert!(journal.exists(), "the merge was too fast for this test");
    // The user opens a file that the merge may have changed already, and writes in it.
    write(&w.user, "lib/2/f2.ts", "my own new text");
    let p = w.git.repair(&w.project, &id("t")).unwrap_err();
    assert!(
        p.kind == FolderBusy && p.text.contains("lib/2/f2.ts") && p.detail.unwrap().contains("kept-"),
        "{}",
        p.text
    );
    assert_eq!(read_text(&w.user, "lib/2/f2.ts"), "my own new text");
    assert_eq!(read_text(&w.user, "lib/3/f3.ts"), lines(&[(1, "3")]));
    assert_eq!(w.git.repair(&w.project, &id("t")).unwrap(), Repaired::PutBack);
    w.refused("t", &c, FolderBusy, "lib/2/f2.ts");
    sh(&w.user, &["checkout", "-q", "--", "lib/2/f2.ts"]);
    w.merge("t", &c).unwrap();
}

/// A project with a folder, and a task that made a file of it.
fn folder_became_a_file(w: World, name: &str) -> (World, git::Copy) {
    write(&w.user, &format!("{name}/a.txt"), "a\n");
    write(&w.user, &format!("{name}/deep/b.txt"), "b\n");
    if w.project.base.is_some() {
        commit_all(&w.user, "a folder");
    }
    let c = w.copy("t");
    fs::remove_dir_all(c.folder.join(name)).unwrap();
    write(&c.folder, "place", "a file\n");
    (w, c)
}

const YOURS: &str = "something of your own";

#[test]
fn what_the_user_has_in_a_folder_stays() {
    for w in [World::new(), World::documents()] {
        let (w, c) = folder_became_a_file(w, "place");
        for own in ["place/.env", "place/deep/.env"] {
            write(&w.user, own, "KEY=mine\n");
            w.refused("t", &c, FolderBusy, YOURS);
            assert_eq!(read_text(&w.user, own), "KEY=mine\n");
            fs::remove_file(w.user.join(own)).unwrap();
        }
        // An empty one isn't in the way.
        fs::create_dir_all(w.user.join("place/empty/too")).unwrap();
        if w.project.base.is_some() {
            w.merge("t", &c).unwrap();
            assert_eq!(read_text(&w.user, "place"), "a file\n");
        }
    }
}

/// What is somewhere else on the computer stays too.
#[test]
fn what_is_somewhere_else_stays_whole() {
    let (w, c) = folder_became_a_file(World::new(), "place");
    let far = w.dir.path().join("far");
    write(&far, "in/p.txt", "precious\n");
    for link in ["place/x.local", "place/deep/x.local"] {
        let link = w.user.join(link);
        junction(&link, &far);
        w.refused("t", &c, FolderBusy, YOURS);
        assert_eq!(read_text(&far, "in/p.txt"), "precious\n");
        assert_eq!(read_text(&link, "in/p.txt"), "precious\n");
        computer::unlink_folder(&link).unwrap();
    }
    w.merge("t", &c).unwrap();
    assert_eq!(read_text(&w.user, "place"), "a file\n");
}

/// The same on a Mac and Linux.
#[cfg(unix)]
#[test]
fn what_is_somewhere_else_stays_whole_on_unix() {
    let (w, c) = folder_became_a_file(World::new(), "place");
    let far = w.dir.path().join("far");
    write(&far, "p.txt", "precious\n");
    let link = w.user.join("place/x.local");
    let up = Path::new("../..").join(far.strip_prefix(w.dir.path()).unwrap());
    for to in [far.clone(), far.join("p.txt"), up, "nowhere".into()] {
        std::os::unix::fs::symlink(&to, &link).unwrap();
        w.refused("t", &c, FolderBusy, YOURS);
        assert_eq!(read_text(&far, "p.txt"), "precious\n");
        assert_eq!(fs::read_link(&link).unwrap(), to);
        fs::remove_file(&link).unwrap();
    }
    w.merge("t", &c).unwrap();
    assert_eq!(read_text(&w.user, "place"), "a file\n");
}

/// Where that is the same name, the folder can have other capitals than the file.
#[cfg(any(windows, target_os = "macos"))]
#[test]
fn such_a_folder_with_other_capitals() {
    let (w, c) = folder_became_a_file(World::new(), "Place");
    write(&w.user, "Place/.env", "KEY=mine\n");
    w.refused("t", &c, FolderBusy, YOURS);
    fs::remove_file(w.user.join("Place/.env")).unwrap();
    w.merge("t", &c).unwrap();
    assert_eq!(read_text(&w.user, "place"), "a file\n");
}

/// A kill while the journal was written leaves `<id>.new`. The next start takes it away, and nothing else.
#[test]
fn a_half_written_journal_goes_at_the_next_start() {
    let w = World::new();
    let journal = w.dir.path().join("data/journal");
    fs::write(journal.join("p.new"), b"{\"cut off").unwrap();
    fs::write(journal.join("keep"), b"not ours to judge").unwrap();
    let _again = git::Git::new(w.dir.path().join("data")).unwrap();
    assert!(!journal.join("p.new").exists());
    assert!(journal.join("keep").exists());
}

/// On a Mac and Linux: a new script of a task, and one that became a script. Without Git in the folder, Savrion writes the
/// files itself.
#[cfg(unix)]
#[test]
fn a_merged_script_can_start() {
    use std::os::unix::fs::PermissionsExt;
    for (w, was) in [(World::new(), "src/a.ts"), (World::documents(), "unix.txt")] {
        let c = w.copy("t");
        write(&c.folder, "run.sh", "#!/bin/sh\necho it runs\n");
        write(&c.folder, was, lines(&[(5, "TASK")]));
        write(&c.folder, "plain.txt", "only text\n");
        for path in ["run.sh", was] {
            fs::set_permissions(c.folder.join(path), fs::Permissions::from_mode(0o755)).unwrap();
        }
        w.merge("t", &c).unwrap();
        let runs = |path: &str| fs::metadata(w.user.join(path)).unwrap().permissions().mode() & 0o111 != 0;
        assert_eq!(["run.sh", was, "plain.txt"].map(runs), [true, true, false], "{was}");
        assert_eq!(program(w.user.join("run.sh")).output().unwrap().stdout, b"it runs\n");
        if w.project.base.is_some() {
            // Git sees nothing that differs from the commit.
            assert_eq!(status(&w), "");
        }
    }
}
