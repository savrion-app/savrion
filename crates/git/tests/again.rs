//! A task that goes on after its work was merged: its copy is the newest code, and only what changes from then on counts.

mod common;
use common::*;
use git::{Copy, Renewed};
use std::fs;

const T: &str = "t1";

fn renew(w: &World) -> Renewed {
    w.git.renew(&w.project, &T.to_string()).unwrap()
}

fn paths(w: &World, c: &Copy) -> Vec<String> {
    w.files(T, c).into_iter().map(|f| f.path).collect()
}

/// The first round: one file changed, one new, one gone, and merged.
fn merged(w: &World) -> Copy {
    let c = w.copy(T);
    write(&c.folder, "src/a.ts", lines(&[(3, "round one")]));
    write(&c.folder, "src/new.ts", "new\n");
    fs::remove_file(c.folder.join("src/dead.ts")).unwrap();
    // Not in Git, so it stays whatever happens.
    write(&c.folder, "build/out.js", "built\n");
    w.merge(T, &c).unwrap();
    c
}

#[test]
fn three_rounds_are_three_commits_with_only_their_own_changes() {
    let w = World::new();
    let c = merged(&w);
    for round in 2..=3 {
        // Someone else commits in between: another line of the same file, a new file, and one that the task made is gone.
        write(&w.user, "src/b.ts", lines(&[(round, "by someone else")]));
        write(&w.user, &format!("src/other{round}.ts"), "other\n");
        let text = read_text(&w.user, "src/a.ts").replace(&format!("line {}\n", 20 + round), "theirs\n");
        write(&w.user, "src/a.ts", text);
        let _ = fs::remove_file(w.user.join("src/new.ts"));
        commit_all(&w.user, "someone else");

        let r = renew(&w);
        assert!(r.newest && r.files == if round == 2 { 4 } else { 3 }, "{r:?}");
        assert_eq!(r.copy.folder, c.folder);
        assert!(w.files(T, &r.copy).is_empty(), "nothing of the earlier round counts");
        assert!(read_text(&c.folder, "src/a.ts").contains("round one\n"));
        assert!(read_text(&c.folder, "src/a.ts").contains("theirs\n") && c.folder.join("src/other2.ts").is_file());
        assert!(!c.folder.join("src/new.ts").exists() && !c.folder.join("src/dead.ts").exists());
        assert_eq!(read_text(&c.folder, "build/out.js"), "built\n");
        // The agent's own Git agrees: the newest commit, and nothing to commit.
        assert_eq!(sh(&c.folder, &["rev-parse", "HEAD"]), sh(&w.user, &["rev-parse", "HEAD"]));
        assert_eq!(sh(&c.folder, &["status", "--porcelain"]), "");

        write(&c.folder, "src/c.ts", lines(&[(round, "the next round")]));
        assert_eq!(paths(&w, &r.copy), ["src/c.ts"]);
        let m = w.merge(T, &r.copy).unwrap();
        assert_eq!(m.lines.files, 1);
        assert_eq!(sh(&w.user, &["show", "--format=", "--name-only", "HEAD"]), "src/c.ts");
        assert_eq!(sh(&w.user, &["status", "--porcelain"]), "");
    }
}

#[test]
fn calling_it_again_changes_nothing() {
    let w = World::new();
    merged(&w);
    let (a, b) = (renew(&w), renew(&w));
    assert!(a.newest && b.newest && a.files == 0 && b.files == 0);
    assert!(w.files(T, &a.copy).is_empty() && w.files(T, &b.copy).is_empty());
}

#[test]
fn a_copy_that_was_cleaned_up_comes_back() {
    let w = World::new();
    let c = merged(&w);
    let seen = w.seen(T, &c);
    fs::remove_dir_all(&c.folder).unwrap();
    // What was merged can still be looked at.
    assert_eq!((paths(&w, &c).len(), w.seen(T, &c)), (3, seen));
    assert!(w.git.diff(&T.to_string(), &c.start, "src/a.ts").unwrap().contains("+round one"));
    let r = renew(&w);
    assert!(r.newest && w.files(T, &r.copy).is_empty());
    assert!(read_text(&c.folder, "src/a.ts").contains("round one") && c.folder.join("src/new.ts").is_file());
    assert_eq!(sh(&c.folder, &["status", "--porcelain"]), "");

    // And without anything of it left.
    write(&c.folder, "src/c.ts", "two\n");
    w.merge(T, &r.copy).unwrap();
    let data = w.dir.path().join("data");
    for gone in ["copies", "snaps"] {
        fs::remove_dir_all(data.join(gone).join(T)).unwrap();
    }
    let r = renew(&w);
    assert!(r.newest && w.files(T, &r.copy).is_empty());
    assert_eq!(read_text(&c.folder, "src/c.ts"), "two\n");
}

#[test]
fn a_merge_that_the_user_took_back_stays_in_the_copy() {
    let w = World::new();
    let c = merged(&w);
    sh(&w.user, &["reset", "-q", "--hard", "HEAD^"]);
    let r = renew(&w);
    assert!(!r.newest);
    assert!(read_text(&c.folder, "src/a.ts").contains("round one"), "the only place that still has the work");
}

#[test]
fn a_merge_that_was_rewritten_still_counts() {
    let w = World::new();
    let c = merged(&w);
    sh(&w.user, &["commit", "-q", "--amend", "-m", "Better words"]);
    write(&w.user, "src/b.ts", "other\n");
    commit_all(&w.user, "other");
    let r = renew(&w);
    assert!(r.newest && r.files == 1, "{r:?}");
    assert_eq!(read_text(&c.folder, "src/b.ts"), "other\n");
}

#[test]
fn what_changed_in_the_copy_after_the_merge_is_not_lost() {
    let w = World::new();
    let c = merged(&w);
    write(&c.folder, "src/c.ts", lines(&[(5, "in the terminal")]));
    write(&w.user, "src/b.ts", "other\n");
    commit_all(&w.user, "other");
    let r = renew(&w);
    assert!(r.newest);
    assert_eq!(paths(&w, &r.copy), ["src/c.ts"], "it's a change of the new round");
    assert_eq!(read_text(&c.folder, "src/b.ts"), "other\n");
}

#[test]
fn line_ends_of_the_user_stay_out_of_it() {
    let w = World::new();
    sh(&w.user, &["config", "core.autocrlf", "true"]);
    write(&w.user, ".gitattributes", "*.bat eol=crlf\n");
    write(&w.user, "run.bat", "one\r\ntwo\r\n");
    commit_all(&w.user, "rules");
    let c = merged(&w);
    write(&w.user, "run.bat", "one\r\nthree\r\n");
    write(&w.user, "src/b.ts", "x\r\ny\r\n");
    commit_all(&w.user, "other");
    let r = renew(&w);
    assert!(r.newest && w.files(T, &r.copy).is_empty(), "{:?}", w.files(T, &r.copy));
    assert_eq!(read_text(&c.folder, "src/b.ts"), "x\ny\n");
    write(&c.folder, "src/b.ts", "x\nz\n");
    assert_eq!(paths(&w, &r.copy), ["src/b.ts"]);
    w.merge(T, &r.copy).unwrap();
    assert_eq!(sh(&w.user, &["status", "--porcelain"]), "");
}

#[test]
fn a_folder_without_git_goes_on_too() {
    let w = World::documents();
    let c = w.copy(T);
    write(&c.folder, "notes.txt", "round one\r\n");
    w.merge(T, &c).unwrap();
    // The user goes on in the same file. Without the newest code the next merge would refuse that file.
    write(&w.user, "notes.txt", "round one\r\nby hand\r\n");
    write(&w.user, "cijfers/2027.xlsx", docx(9));
    let r = renew(&w);
    assert!(r.newest && r.files == 2 && w.files(T, &r.copy).is_empty(), "{r:?}");
    assert_eq!(read(&c.folder, "cijfers/2027.xlsx"), docx(9));
    write(&c.folder, "notes.txt", "round one\r\nby hand\r\nround two\r\n");
    assert_eq!(paths(&w, &r.copy), ["notes.txt"]);
    w.merge(T, &r.copy).unwrap();
    assert_eq!(read_text(&w.user, "notes.txt"), "round one\r\nby hand\r\nround two\r\n");
}

/// An agent owns the `.git` in its copy. Nothing in there may run or lead somewhere else when the task goes on.
#[test]
fn nothing_an_agent_left_in_its_git_folder_counts() {
    let w = World::new();
    let c = merged(&w);
    let out = w.dir.path().join("ran");
    sh(&c.folder, &["config", "core.fsmonitor", &format!("touch '{}'", out.to_string_lossy().replace('\\', "/"))]);
    sh(&c.folder, &["config", "user.name", "Agent"]);
    write(&c.folder, ".git/hooks/post-checkout", "#!/bin/sh\ntouch ran\n");
    let _ = fs::remove_file(&out);
    let r = renew(&w);
    assert!(r.newest && !out.exists());
    let config = read_text(&c.folder, ".git/config");
    assert!(!config.contains("fsmonitor") && !config.contains("Agent") && !c.folder.join(".git/hooks").exists());
}
