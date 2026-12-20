//! Where things stand, for the screen: the branch open in the user's folder, and how far a copy is behind the project.
//! All in temporary repositories.

mod common;
use common::*;
use git::Onto;
use protocol::Head;
use std::fs;
use std::io::Write;
use std::process::Stdio;

fn id(s: &str) -> String {
    s.to_string()
}

fn branch(name: &str) -> Option<Head> {
    Some(Head { branch: Some(name.into()), commit: None })
}

fn tip(w: &World) -> String {
    sh(&w.user, &["rev-parse", "HEAD"])
}

/// How far each of these tasks is behind, in one look.
fn behind(w: &World, tasks: &[(&str, &str)]) -> Vec<Option<u32>> {
    let trees: Vec<String> =
        tasks.iter().map(|(t, start)| w.git.began_with(&id(t), start).unwrap().expect("a tree")).collect();
    w.git.behind(&w.project, &tip(w), &trees).unwrap()
}

#[test]
fn the_branch_that_is_open_in_the_folder() {
    let w = World::new();
    assert_eq!(w.git.open_head(&w.project).unwrap(), branch("main"));

    sh(&w.user, &["checkout", "-q", "-b", "fix/login-ä"]);
    assert_eq!(w.git.open_head(&w.project).unwrap(), branch("fix/login-ä"));

    // Detached: no branch, and the commit instead.
    sh(&w.user, &["checkout", "-q", "--detach"]);
    let short = sh(&w.user, &["rev-parse", "--short", "HEAD"]);
    assert_eq!(w.git.open_head(&w.project).unwrap(), Some(Head { branch: None, commit: Some(short) }));

    // Nothing was written in the user's repository while looking.
    assert_eq!(sh(&w.user, &["status", "--porcelain"]), "");
}

#[test]
fn a_new_repository_has_a_branch_and_no_commit() {
    let mut w = World::empty();
    sh(&w.user, &["init", "-q", "-b", "begin"]);
    w.project.base = Some("begin".into());
    assert_eq!(w.git.open_head(&w.project).unwrap(), branch("begin"));
}

#[test]
fn no_git_no_branch() {
    // A folder without Git.
    let w = World::documents();
    assert_eq!(w.git.open_head(&w.project).unwrap(), None);
    let c = w.copy("t");
    assert_eq!(w.git.began_with(&id("t"), &c.start).unwrap(), None);
    assert_eq!(w.git.behind(&w.project, "", &["x".into()]).unwrap(), [None]);

    // Git was taken away after the project was added.
    let w = World::new();
    fs::remove_dir_all(w.user.join(".git")).unwrap();
    assert_eq!(w.git.open_head(&w.project).unwrap(), None);

    // A task without a copy.
    let w = World::new();
    assert_eq!(w.git.began_with(&id("nothing"), "").unwrap(), None);
}

#[test]
fn how_far_copies_are_behind_the_project() {
    let w = World::new();
    let one = w.copy("one");
    assert_eq!(behind(&w, &[("one", &one.start)]), [Some(0)]);
    assert_eq!(
        w.git.began_with(&id("one"), &one.start).unwrap().unwrap(),
        sh(&w.user, &["rev-parse", "HEAD^{tree}"])
    );

    // The agent works and commits in its copy: that isn't the project moving on.
    write(&one.folder, "src/a.ts", lines(&[(1, "by the agent")]));
    commit_all(&one.folder, "agent");
    assert_eq!(behind(&w, &[("one", &one.start)]), [Some(0)]);

    // The user commits twice.
    for n in 1..=2 {
        write(&w.user, "src/b.ts", lines(&[(n, "by the user")]));
        commit_all(&w.user, "user");
    }
    let two = w.copy("two");
    assert_eq!(behind(&w, &[("one", &one.start), ("two", &two.start)]), [Some(2), Some(0)]);

    // A branch merged in counts with all its commits.
    sh(&w.user, &["checkout", "-q", "-b", "side"]);
    write(&w.user, "src/c.ts", lines(&[(1, "side")]));
    commit_all(&w.user, "side");
    sh(&w.user, &["checkout", "-q", "main"]);
    write(&w.user, "src/d.ts", "new\n");
    commit_all(&w.user, "main");
    sh(&w.user, &["merge", "-q", "--no-ff", "--no-edit", "side"]);
    assert_eq!(behind(&w, &[("one", &one.start), ("two", &two.start)]), [Some(5), Some(3)]);

    // Taking a change back makes an older tree come back: the newest commit with it counts.
    let before = sh(&w.user, &["rev-parse", "HEAD^{tree}"]);
    write(&w.user, "src/e.ts", "for a moment\n");
    commit_all(&w.user, "e");
    sh(&w.user, &["revert", "--no-edit", "HEAD"]);
    assert_eq!(sh(&w.user, &["rev-parse", "HEAD^{tree}"]), before);
    assert_eq!(w.git.behind(&w.project, &tip(&w), &[before]).unwrap(), [Some(0)]);

    // A tree the project never had, such as the copy of a pull request.
    assert_eq!(w.git.behind(&w.project, &tip(&w), &["0".repeat(40)]).unwrap(), [None]);
}

#[test]
fn after_a_solve_and_after_a_merge_it_counts_from_the_newest_code() {
    let w = World::new();
    let c = w.copy("t");
    write(&c.folder, "src/a.ts", lines(&[(1, "by the agent")]));
    write(&w.user, "src/b.ts", lines(&[(1, "by the user")]));
    commit_all(&w.user, "user");
    assert_eq!(behind(&w, &[("t", &c.start)]), [Some(1)]);

    // It fits, so a solve brings nothing in: still behind.
    let fitted = w.git.solve(&w.project, &id("t"), &c.start, &Onto::Base).unwrap();
    assert!(fitted.files.is_empty() && fitted.start == c.start);
    assert_eq!(behind(&w, &[("t", &fitted.start)]), [Some(1)]);

    // A merge, and the task goes on from the newest code.
    w.merge("t", &c).unwrap();
    let r = w.git.renew(&w.project, &id("t")).unwrap();
    assert_eq!(behind(&w, &[("t", &r.copy.start)]), [Some(0)]);

    // The same line on both sides: a solve brings the newest code in.
    write(&r.copy.folder, "src/b.ts", lines(&[(1, "the agent again")]));
    write(&w.user, "src/b.ts", lines(&[(1, "the user again")]));
    commit_all(&w.user, "user again");
    assert_eq!(behind(&w, &[("t", &r.copy.start)]), [Some(1)]);
    let fitted = w.git.solve(&w.project, &id("t"), &r.copy.start, &Onto::Base).unwrap();
    assert!(!fitted.files.is_empty());
    assert_eq!(behind(&w, &[("t", &fitted.start)]), [Some(0)]);
}

#[test]
fn a_long_history_is_searched_only_so_far() {
    let w = World::new();
    let old = sh(&w.user, &["rev-parse", "HEAD^{tree}"]);
    // 5,010 commits in one go, each with another line.
    let parent = tip(&w);
    let mut stream = String::new();
    for n in 0..5010 {
        let text = format!("{n}\n");
        stream += &format!("commit refs/heads/main\ncommitter T <t@example.invalid> {} +0000\n", 1_800_000_000 + n);
        stream += "data 1\nn\n";
        if n == 0 {
            stream += &format!("from {parent}\n");
        }
        stream += &format!("M 100644 inline count.txt\ndata {}\n{text}\n", text.len());
    }
    let mut child = program("git")
        .current_dir(&w.user)
        .args(["fast-import", "--quiet"])
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(stream.as_bytes()).unwrap();
    assert!(child.wait().unwrap().success());
    sh(&w.user, &["reset", "-q", "--hard"]);

    let near = sh(&w.user, &["rev-parse", "HEAD~10^{tree}"]);
    let started = std::time::Instant::now();
    let found = w.git.behind(&w.project, &tip(&w), &[near, old]).unwrap();
    assert_eq!(found, [Some(10), None], "older than 5,000 commits isn't known");
    eprintln!("5,010 commits: {:?}", started.elapsed());
}
