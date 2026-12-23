//! Seeing, opening and making branches in the user's own folder. All in temporary repositories. After every refusal each
//! byte in the folder, the branch, the list of staged files and all branches have to be what they were.

mod common;
use common::*;
use git::Open;
use protocol::{BranchOpened, BranchRef, Problem, ProblemKind};
use std::cell::Cell;
use std::fs;
use std::path::Path;

fn here(name: &str) -> BranchRef {
    BranchRef { name: name.into(), remote: None }
}

fn there(name: &str) -> BranchRef {
    BranchRef { name: name.into(), remote: Some("origin".into()) }
}

fn open(w: &World, b: &BranchRef) -> Result<BranchOpened, Problem> {
    w.git.open_branch(&w.project, Open::There(b), &["p".to_string()], || Ok(()))
}

fn make(w: &World, name: &str) -> Result<BranchOpened, Problem> {
    w.git.open_branch(&w.project, Open::New(name), &["p".to_string()], || Ok(()))
}

/// As the window shows them: `origin/` in front of one that is only there.
fn names(w: &World) -> Vec<String> {
    let mut all: Vec<String> = w.git.branches(&w.project).unwrap().list.into_iter().map(shown).collect();
    all.sort();
    all
}

fn shown(b: protocol::BranchInfo) -> String {
    b.remote.map_or(b.name.clone(), |r| format!("{r}/{}", b.name))
}

fn at(w: &World) -> String {
    sh(&w.user, &["symbolic-ref", "HEAD"])
}

/// Everything a user could miss.
fn all(w: &World) -> Vec<(String, Vec<u8>)> {
    fn walk(top: &Path, dir: &Path, all: &mut Vec<(String, Vec<u8>)>) {
        for e in fs::read_dir(dir).unwrap().flatten() {
            let name = e.path().strip_prefix(top).unwrap().to_string_lossy().into_owned();
            if name == ".git" {
                continue;
            }
            match e.file_type().unwrap().is_dir() {
                true => walk(top, &e.path(), all),
                false => all.push((name, fs::read(e.path()).unwrap())),
            }
        }
    }
    let mut found = vec![];
    walk(&w.user, &w.user, &mut found);
    let git = |args: &[&str]| sh_out(&w.user, args).stdout;
    found.push((":head".into(), git(&["rev-parse", "--symbolic-full-name", "HEAD"])));
    found.push((":at".into(), git(&["rev-parse", "HEAD"])));
    found.push((":staged".into(), git(&["ls-files", "-s", "-v"])));
    found.push((":refs".into(), git(&["for-each-ref"])));
    found.push((":stash".into(), git(&["stash", "list"])));
    found.sort();
    found
}

/// The problem, and nothing at all changed.
fn refused(w: &World, b: &BranchRef, says: &[&str]) -> Problem {
    let before = all(w);
    let p = open(w, b).unwrap_err();
    assert!(before == all(w), "something changed: {p:?}");
    for s in says {
        assert!(p.text.contains(s), "{s:?} isn't in {:?}", p.text);
    }
    p
}

/// `main` with `release` beside it, which has `a` changed, `b` gone and two new files. One of those is ignored on `main`.
fn two() -> World {
    let w = World::new();
    sh(&w.user, &["switch", "-qc", "release"]);
    write(&w.user, "src/a.ts", lines(&[(3, "release")]));
    fs::remove_file(w.user.join("src/b.ts")).unwrap();
    write(&w.user, "docs/new.md", "from release\n");
    write(&w.user, "settings.local", "from release\n");
    sh(&w.user, &["add", "-Af", "."]);
    sh(&w.user, &["commit", "-qm", "release"]);
    sh(&w.user, &["switch", "-q", "main"]);
    w
}

/// A repository of someone else with these branches, fetched as `origin`.
fn with_remote(w: &World, branches: &[&str]) {
    let far = w.dir.path().join("far.git");
    sh(w.dir.path(), &["init", "-q", "--bare", "-b", "main", "far.git"]);
    sh(&w.user, &["remote", "add", "origin", &far.to_string_lossy()]);
    for b in branches {
        sh(&w.user, &["push", "-q", "origin", &format!("main:refs/heads/{b}")]);
    }
    sh(&w.user, &["fetch", "-q", "origin"]);
}

#[test]
fn another_branch_opens_and_the_way_back_is_the_same() {
    let w = two();
    let before = all(&w);
    let done = open(&w, &here("release")).unwrap();
    assert_eq!(done, BranchOpened { branch: "release".into(), along: 0, stuck: vec![] });
    assert_eq!(at(&w), "refs/heads/release");
    assert_eq!(read_text(&w.user, "docs/new.md"), "from release\n");
    assert!(!w.user.join("src/b.ts").exists());
    assert_eq!(sh(&w.user, &["status", "--porcelain"]), "");

    open(&w, &here("main")).unwrap();
    assert!(before == all(&w));
    // The one that is open already.
    open(&w, &here("main")).unwrap();
    assert!(before == all(&w));
}

#[test]
fn the_list_has_each_branch_once_the_newest_first() {
    let w = two();
    with_remote(&w, &["main", "release", "theirs", "team/fix"]);
    sh(&w.user, &["remote", "set-head", "origin", "main"]);
    let all = w.git.branches(&w.project).unwrap();
    assert_eq!(all.open.unwrap().branch.as_deref(), Some("main"));
    // `release` was pushed without telling Git to remember that, and it's still one branch.
    assert_eq!(names(&w), ["main", "origin/team/fix", "origin/theirs", "release"]);

    sh(&w.user, &["switch", "-qc", "newest"]);
    write(&w.user, "x", "x");
    sh(&w.user, &["add", "x"]);
    let run = program("git")
        .current_dir(&w.user)
        .env("GIT_COMMITTER_DATE", "2040-01-01T00:00:00Z")
        .args(["commit", "-qm", "later"])
        .output()
        .unwrap();
    assert!(run.status.success());
    assert_eq!(shown(w.git.branches(&w.project).unwrap().list.remove(0)), "newest");

    // One of a remote with the same name as another branch here is its own.
    sh(&w.user, &["branch", "-q", "theirs", "release"]);
    sh(&w.user, &["branch", "-q", "--set-upstream-to=origin/main", "theirs"]);
    assert!(names(&w).contains(&"origin/theirs".to_string()));
    refused(&w, &there("theirs"), &["already have a branch called theirs"]);
}

#[test]
fn no_branches_without_git_or_a_commit() {
    let w = World::documents();
    let b = w.git.branches(&w.project).unwrap();
    assert_eq!((b.open, b.list.len()), (None, 0));
    assert!(open(&w, &here("main")).unwrap_err().text.contains("no branches"));
    assert!(make(&w, "x").unwrap_err().text.contains("no branches"));
}

#[test]
fn changes_that_the_branch_leaves_alone_come_along() {
    let w = two();
    write(&w.user, "src/c.ts", "mine\n");
    write(&w.user, "src/dead.ts", "mine, staged\n");
    sh(&w.user, &["add", "src/dead.ts"]);
    write(&w.user, "notes.txt", "new\n");
    let done = open(&w, &here("release")).unwrap();
    assert_eq!((done.along, done.stuck.len()), (2, 0));
    assert_eq!(read_text(&w.user, "src/c.ts"), "mine\n");
    assert_eq!(read_text(&w.user, "notes.txt"), "new\n");
    assert_eq!(sh(&w.user, &["diff", "--cached", "--name-only"]), "src/dead.ts");
}

#[test]
fn a_change_that_isnt_committed_is_never_written_over() {
    // Changed, staged, deleted, and changed in a file that the branch doesn't have.
    let w = two();
    write(&w.user, "src/a.ts", "mine\n");
    let p =
        refused(&w, &here("release"), &["src/a.ts", "didn't commit", "Commit or undo", "its own copy from release"]);
    assert_eq!((p.kind, p.detail.as_deref()), (ProblemKind::FolderBusy, Some("src/a.ts")));
    sh(&w.user, &["add", "src/a.ts"]);
    refused(&w, &here("release"), &["src/a.ts"]);
    sh(&w.user, &["reset", "-q", "--hard"]);
    fs::remove_file(w.user.join("src/a.ts")).unwrap();
    refused(&w, &here("release"), &["src/a.ts"]);
    sh(&w.user, &["reset", "-q", "--hard"]);
    write(&w.user, "src/b.ts", "mine\n");
    refused(&w, &here("release"), &["src/b.ts"]);
    // Also when Git was told to look away from it.
    sh(&w.user, &["update-index", "--assume-unchanged", "src/b.ts"]);
    refused(&w, &here("release"), &["src/b.ts"]);
    sh(&w.user, &["update-index", "--no-assume-unchanged", "--skip-worktree", "src/b.ts"]);
    refused(&w, &here("release"), &["src/b.ts"]);
}

#[test]
fn a_file_that_git_doesnt_know_is_never_written_over() {
    let w = two();
    write(&w.user, "docs/new.md", "mine\n");
    refused(&w, &here("release"), &["docs/new.md", "Git doesn't keep", "Move or rename"]);
    fs::remove_dir_all(w.user.join("docs")).unwrap();
    // Ignored: Git itself writes over this one and says nothing.
    write(&w.user, "settings.local", "my password\n");
    refused(&w, &here("release"), &["settings.local"]);
    fs::remove_file(w.user.join("settings.local")).unwrap();
    // A file where the branch has a folder, and a folder where it has a file.
    write(&w.user, "docs", "mine\n");
    refused(&w, &here("release"), &["docs"]);
    fs::remove_file(w.user.join("docs")).unwrap();
    write(&w.user, "docs/new.md/mine", "mine\n");
    refused(&w, &here("release"), &["docs/new.md"]);
    fs::remove_dir_all(w.user.join("docs")).unwrap();
    open(&w, &here("release")).unwrap();
}

#[test]
fn not_while_git_is_halfway() {
    let w = two();
    write(&w.user, "src/a.ts", lines(&[(3, "main")]));
    commit_all(&w.user, "main");
    let stop = |w: &World, says: &str| {
        refused(w, &here("release"), &[says, "Finish it or call it off"]);
        let before = all(w);
        assert!(make(w, "new").unwrap_err().text.contains(says));
        assert!(before == all(w));
    };
    assert!(!sh_out(&w.user, &["merge", "release"]).status.success());
    stop(&w, "A merge is half done");
    sh(&w.user, &["merge", "--abort"]);
    assert!(!sh_out(&w.user, &["rebase", "release"]).status.success());
    stop(&w, "A rebase is half done");
    sh(&w.user, &["rebase", "--abort"]);
    assert!(!sh_out(&w.user, &["cherry-pick", "release"]).status.success());
    stop(&w, "A cherry-pick is half done");
    sh(&w.user, &["cherry-pick", "--abort"]);
    sh(&w.user, &["bisect", "start"]);
    stop(&w, "A bisect is half done");
    sh(&w.user, &["bisect", "reset"]);

    write(&w.user, ".git/index.lock", "");
    refused(&w, &here("release"), &["Git is busy", "Try again"]);
    fs::remove_file(w.user.join(".git/index.lock")).unwrap();

    // `git stash pop` with a clash leaves only this.
    write(&w.user, "src/a.ts", lines(&[(3, "stashed")]));
    sh(&w.user, &["stash", "-q"]);
    write(&w.user, "src/a.ts", lines(&[(3, "main again")]));
    commit_all(&w.user, "again");
    assert!(!sh_out(&w.user, &["stash", "pop"]).status.success());
    refused(&w, &here("release"), &["still have to come together", "src/a.ts"]);
}

#[test]
fn not_while_a_task_works_there() {
    let w = two();
    let asked = Cell::new(0);
    let busy = || {
        asked.set(asked.get() + 1);
        Err(Problem { kind: ProblemKind::FolderBusy, text: "It works here.".into(), detail: None })
    };
    let before = all(&w);
    let desks = ["q".to_string(), "p".to_string(), "p".to_string()];
    for what in [Open::There(&here("release")), Open::New("new")] {
        assert_eq!(w.git.open_branch(&w.project, what, &desks, busy).unwrap_err().text, "It works here.");
    }
    assert!(before == all(&w));
    assert_eq!(asked.get(), 2);
}

#[test]
fn commits_without_a_branch_are_not_left_behind() {
    let w = two();
    sh(&w.user, &["switch", "-q", "--detach"]);
    // Nothing of its own yet.
    open(&w, &here("main")).unwrap();
    sh(&w.user, &["switch", "-q", "--detach"]);
    write(&w.user, "found.txt", "found\n");
    commit_all(&w.user, "loose");
    refused(&w, &here("main"), &["1 commit here isn't on a branch", "Make a new branch first"]);
    // The way out.
    let commit = sh(&w.user, &["rev-parse", "HEAD"]);
    make(&w, "found").unwrap();
    assert_eq!((at(&w).as_str(), sh(&w.user, &["rev-parse", "found"])), ("refs/heads/found", commit));
    open(&w, &here("main")).unwrap();
}

#[test]
fn a_branch_that_is_open_elsewhere() {
    let w = two();
    let other = w.dir.path().join("other folder");
    sh(&w.user, &["worktree", "add", "-q", &other.to_string_lossy(), "release"]);
    let list = w.git.branches(&w.project).unwrap().list;
    let elsewhere = |n: &str| list.iter().find(|b| b.name == n).unwrap().elsewhere.clone();
    assert!(elsewhere("release").unwrap().contains("other folder"));
    assert_eq!(elsewhere("main"), None);
    refused(&w, &here("release"), &["open in another folder", "other folder"]);
    fs::remove_dir_all(&other).unwrap();
    refused(&w, &here("release"), &["a folder that is gone", "git worktree prune"]);
}

#[test]
fn a_new_branch_changes_no_file() {
    let w = two();
    write(&w.user, "src/a.ts", "mine\n");
    write(&w.user, "src/c.ts", "staged\n");
    sh(&w.user, &["add", "src/c.ts"]);
    write(&w.user, "notes.txt", "new\n");
    let files =
        |w: &World| all(w).into_iter().filter(|(n, _)| ![":head", ":refs"].contains(&n.as_str())).collect::<Vec<_>>();
    let before = files(&w);
    let done = make(&w, "fix/login").unwrap();
    assert_eq!((done.branch.as_str(), done.along), ("fix/login", 2));
    assert!(before == files(&w));
    assert_eq!(at(&w), "refs/heads/fix/login");
    assert_eq!(sh_out(&w.user, &["config", "branch.fix/login.remote"]).stdout, b"");
}

#[test]
fn names_that_cant_be_new() {
    let w = two();
    let before = all(&w);
    for name in
        ["", "-x", "--orphan", "-", "a b", "a..b", "a~1", "@", "@{-1}", "a/", "/a", ".a", "a.lock", "a\nb", "a:b"]
    {
        let p = make(&w, name).unwrap_err();
        assert!(p.text.contains("can't be the name of a branch"), "{name:?}: {}", p.text);
    }
    assert!(make(&w, "main").unwrap_err().text.contains("already have a branch called main"));
    assert!(make(&w, "main/new").unwrap_err().text.contains("can't have main/new next to it"));
    sh(&w.user, &["branch", "-q", "a/b"]);
    assert!(make(&w, "a").unwrap_err().text.contains("called a/b"));
    sh(&w.user, &["branch", "-q", "-D", "a/b"]);
    if cfg!(windows) {
        // With `main` in one packed file, Git would make `Main` beside it, and from then on read that for both.
        sh(&w.user, &["pack-refs", "--all"]);
        assert!(make(&w, "Main").unwrap_err().text.contains("called main"));
    }
    let same = |a: &[(String, Vec<u8>)]| a.iter().filter(|(n, _)| n != ":refs").cloned().collect::<Vec<_>>();
    assert!(same(&before) == same(&all(&w)));
}

#[test]
fn names_of_other_people_are_only_names() {
    let w = two();
    let odd = [
        "-f",
        "--force",
        "--orphan=x",
        "--",
        "HEAD",
        "ünï/côde",
        "🚀/raket",
        "שלום/עולם",
        "a\u{202e}txt.b",
        "a\u{a0}b",
        "a;b&c",
        "$(x)",
        "%PATH%",
        "'q'",
        "refs/heads/main",
    ];
    let release = sh(&w.user, &["rev-parse", "release"]);
    let made: Vec<&str> = odd
        .into_iter()
        // Git makes a few of these itself only when the whole name is given, as a server can.
        .filter(|n| sh_out(&w.user, &["update-ref", &format!("refs/heads/{n}"), &release]).status.success())
        .collect();
    assert!(made.len() > 12, "{made:?}");
    // A tag and a commit with the same name don't win.
    sh(&w.user, &["update-ref", "refs/tags/🚀/raket", "main"]);
    let list = names(&w);
    for name in made {
        assert!(list.contains(&name.to_string()), "{name:?} in {list:?}");
        open(&w, &here(name)).unwrap_or_else(|p| panic!("{name:?}: {p:?}"));
        assert_eq!(at(&w), format!("refs/heads/{name}"));
        assert_eq!(w.git.branches(&w.project).unwrap().open.unwrap().branch.as_deref(), Some(name));
        assert_eq!(read_text(&w.user, "docs/new.md"), "from release\n");
        open(&w, &here("main")).unwrap();
        assert_eq!(sh(&w.user, &["status", "--porcelain"]), "");
    }
    // To Git these two are the branch before this one, and the one that is open.
    open(&w, &here("release")).unwrap();
    open(&w, &here("main")).unwrap();
    for name in ["-", "@"] {
        sh(&w.user, &["update-ref", &format!("refs/heads/{name}"), &release]);
        refused(&w, &here(name), &["means something else"]);
    }
    for name in ["🚀 raket", "-b", "main^{commit}", "release~0", "../main", "nothing"] {
        refused(&w, &here(name), &["is gone"]);
    }
}

#[test]
fn a_branch_of_the_remote_becomes_one_here() {
    let w = two();
    with_remote(&w, &["main", "🚀/new", "-odd", "release/sub"]);
    // Nothing is made while it's refused.
    write(&w.user, "src/a.ts", "mine\n");
    sh(&w.user, &["push", "-q", "origin", "release:refs/heads/theirs"]);
    sh(&w.user, &["fetch", "-q"]);
    refused(&w, &there("theirs"), &["src/a.ts"]);
    sh(&w.user, &["reset", "-q", "--hard"]);

    open(&w, &there("🚀/new")).unwrap();
    assert_eq!(at(&w), "refs/heads/🚀/new");
    assert_eq!(sh(&w.user, &["config", "branch.🚀/new.merge"]), "refs/heads/🚀/new");
    assert!(!names(&w).contains(&"origin/🚀/new".to_string()));
    // A window that still shows the one of the remote means this one, with the commits it has here.
    write(&w.user, "more.txt", "more\n");
    commit_all(&w.user, "more");
    open(&w, &here("main")).unwrap();
    open(&w, &there("🚀/new")).unwrap();
    assert_eq!(read_text(&w.user, "more.txt"), "more\n");
    refused(&w, &there("-odd"), &["can't make a branch with the name -odd"]);
    refused(&w, &there("release/sub"), &["called release"]);
    refused(&w, &there("nothing"), &["is gone"]);
}

#[test]
fn a_task_begins_at_another_branch_and_merges_back_there() {
    let w = two();
    with_remote(&w, &["main"]);
    sh(&w.user, &["push", "-q", "origin", "release:refs/heads/theirs"]);
    sh(&w.user, &["fetch", "-q"]);
    let before = all(&w);
    assert_eq!(w.git.begin_at(&w.project, &here("release")).unwrap(), "release");
    assert!(before == all(&w));
    assert!(w.git.begin_at(&w.project, &here("nothing")).unwrap_err().text.contains("is gone"));

    let mut p = w.project.clone();
    p.base = Some("release".into());
    let copy = w.git.copy(&p, &"t".to_string()).unwrap();
    assert_eq!(read_text(&copy.folder, "docs/new.md"), "from release\n");
    assert_eq!(sh(&copy.folder, &["branch", "--show-current"]), "release");
    write(&copy.folder, "done.txt", "done\n");
    let (_, seen) = w.git.files(&"t".to_string(), &copy.start).unwrap();
    let merged = w.git.merge(&p, &"t".to_string(), &copy.start, &seen, "Done").unwrap();
    assert_eq!(merged.into, "release");
    assert_eq!(sh(&w.user, &["rev-parse", "release"]), merged.commit);
    // What is open in the folder isn't touched.
    assert_eq!(at(&w), "refs/heads/main");
    assert!(!w.user.join("done.txt").exists());
    assert_eq!(sh(&w.user, &["status", "--porcelain"]), "");

    // Only on the remote: it gets a branch here to go back to, and the folder stays.
    assert_eq!(w.git.begin_at(&w.project, &there("theirs")).unwrap(), "theirs");
    assert!(names(&w).contains(&"theirs".to_string()));
    assert_eq!(at(&w), "refs/heads/main");
    // Two agents at once begin there with the same message.
    assert_eq!(w.git.begin_at(&w.project, &there("theirs")).unwrap(), "theirs");
}

#[test]
fn a_task_can_begin_at_any_name_and_at_one_that_was_a_folder_before() {
    let w = two();
    sh(&w.user, &["update-ref", "refs/heads/-f", "release"]);
    sh(&w.user, &["branch", "-q", "login", "release"]);
    let begin = |task: &str, base: &str| {
        let mut p = w.project.clone();
        p.base = Some(base.into());
        let copy = w.git.copy(&p, &task.to_string()).unwrap_or_else(|p| panic!("{base}: {p:?}"));
        assert_eq!(read_text(&copy.folder, "docs/new.md"), "from release\n");
        copy
    };
    begin("a", "-f");
    let old = begin("b", "login");
    sh(&w.user, &["branch", "-q", "-D", "login"]);
    sh(&w.user, &["branch", "-q", "login/new", "release"]);
    sh(&w.user, &["branch", "-q", "other", "release"]);
    begin("c", "login/new");
    begin("d", "other");
    // The copy that began before still has all its commits.
    sh(&old.folder, &["fsck", "--connectivity-only"]);
}

/// A program for files that fails, such as Git LFS without internet. Git stops then with half of the files written.
#[test]
fn what_git_wrote_halfway_goes_back() {
    let w = two();
    sh(&w.user, &["switch", "-q", "release"]);
    write(&w.user, ".gitattributes", "*.big filter=big\n");
    write(&w.user, "z.big", "large\n");
    commit_all(&w.user, "large");
    sh(&w.user, &["switch", "-q", "main"]);
    // Of the user, as LFS is. One that only the repository names never starts.
    for (k, v) in [("clean", "cat"), ("smudge", "false"), ("required", "true")] {
        sh(&w.user, &["config", "--global", &format!("filter.big.{k}"), v]);
    }
    write(&w.user, "src/c.ts", "mine\n");
    let p = refused(&w, &here("release"), &["Git couldn't open this branch", "Your folder is as it was"]);
    assert!(p.detail.unwrap().contains("z.big"));
    for k in ["clean", "smudge", "required"] {
        sh(&w.user, &["config", "--global", "--unset", &format!("filter.big.{k}")]);
    }
}

/// `main` with `Readme.md`, `Lib/a.ts`, `Lib/b.ts` and `Only.md`, and `release` with all but the last one in other capitals.
/// The first two are the same in both. `Lib/b.ts` isn't.
#[cfg(any(windows, target_os = "macos"))]
fn other_capitals() -> World {
    let w = World::new();
    for (name, text) in [("Readme.md", "read me\n"), ("Lib/a.ts", "a\n"), ("Lib/b.ts", "b\n"), ("Only.md", "only\n")] {
        write(&w.user, name, text);
    }
    commit_all(&w.user, "capitals");
    sh(&w.user, &["switch", "-qc", "release"]);
    sh(&w.user, &["mv", "Readme.md", "README.md"]);
    sh(&w.user, &["mv", "Lib", "between"]);
    sh(&w.user, &["mv", "between", "lib"]);
    sh(&w.user, &["rm", "-q", "Only.md"]);
    write(&w.user, "lib/b.ts", "b of release\n");
    commit_all(&w.user, "other capitals");
    sh(&w.user, &["switch", "-q", "main"]);
    w
}

/// On Windows and macOS both names lead to one file, so what the branch before had isn't something left behind.
#[cfg(any(windows, target_os = "macos"))]
#[test]
fn a_name_in_other_capitals_is_not_deleted() {
    let w = other_capitals();
    let before = all(&w);
    let done = open(&w, &here("release")).unwrap();
    assert_eq!(done, BranchOpened { branch: "release".into(), along: 0, stuck: vec![] });
    let there = all(&w);
    let has = |name: &str, text: &str| {
        let name = name.replace('/', std::path::MAIN_SEPARATOR_STR);
        assert!(there.iter().any(|(n, t)| *n == name && t == text.as_bytes()), "{name} isn't there as it should be");
    };
    has("README.md", "read me\n");
    has("lib/a.ts", "a\n");
    has("lib/b.ts", "b of release\n");
    assert!(!w.user.join("Only.md").exists());
    assert_eq!(sh(&w.user, &["status", "--porcelain"]), "");
    open(&w, &here("main")).unwrap();
    assert!(before == all(&w), "and back");
}

/// Git stops halfway, and what it wrote already has the names of the other branch.
#[cfg(any(windows, target_os = "macos"))]
#[test]
fn names_in_other_capitals_go_back_too() {
    for (from, to) in [("main", "release"), ("release", "main")] {
        let w = other_capitals();
        sh(&w.user, &["switch", "-q", to]);
        write(&w.user, ".gitattributes", "*.big filter=huge\n");
        write(&w.user, "z.big", "large\n");
        commit_all(&w.user, "large");
        sh(&w.user, &["switch", "-q", from]);
        // Of the user, as LFS is. Another name than in the test above: the settings are the same for all of them.
        let own = [("clean", "cat"), ("smudge", "false"), ("required", "true")];
        for (k, v) in own {
            sh(&w.user, &["config", "--global", &format!("filter.huge.{k}"), v]);
        }
        refused(&w, &here(to), &["Git couldn't open this branch", "Your folder is as it was"]);
        for (k, _) in own {
            sh(&w.user, &["config", "--global", "--unset", &format!("filter.huge.{k}")]);
        }
        assert_eq!(sh(&w.user, &["status", "--porcelain"]), "");
    }
}

#[cfg(windows)]
#[test]
fn a_file_that_another_program_holds() {
    use std::os::windows::fs::OpenOptionsExt;
    let w = two();
    let held = fs::OpenOptions::new().read(true).share_mode(1).open(w.user.join("src/a.ts")).unwrap();
    refused(&w, &here("release"), &["src/a.ts", "open in another program"]);
    drop(held);
    open(&w, &here("release")).unwrap();
}

/// With a sparse checkout most files aren't in the folder, and that isn't a change of the user.
#[test]
fn files_that_git_left_out_dont_count() {
    let w = two();
    sh(&w.user, &["sparse-checkout", "set", "--no-cone", "/docs/"]);
    assert!(!w.user.join("src/a.ts").exists());
    let done = open(&w, &here("release")).unwrap();
    assert_eq!((done.along, done.stuck.len()), (0, 0));
    assert_eq!(read_text(&w.user, "docs/new.md"), "from release\n");
}

#[test]
fn no_hook_and_no_program_of_the_repository_runs() {
    let w = two();
    let sign = w.dir.path().join("ran");
    let hook = format!("#!/bin/sh\necho x > '{}'\n", sign.to_string_lossy().replace('\\', "/"));
    write(&w.user, ".git/hooks/post-checkout", &hook);
    write(&w.user, ".git/hooks/reference-transaction", &hook);
    open(&w, &here("release")).unwrap();
    make(&w, "new").unwrap();
    assert!(!sign.exists());
}

/// 3,000 branches is a large company. It has to stay quick.
#[test]
fn many_branches() {
    let w = two();
    let id = sh(&w.user, &["rev-parse", "main"]);
    let text: String = (0..3000).map(|n| format!("{id} refs/heads/team-{}/work-{n}\n", n % 40)).collect();
    write(&w.user, ".git/packed-refs", format!("# pack-refs with: peeled fully-peeled sorted \n{}", sorted(&text)));
    let began = std::time::Instant::now();
    assert_eq!(w.git.branches(&w.project).unwrap().list.len(), 3002);
    println!("3,000 branches: {:?}", began.elapsed());
    open(&w, &here("team-7/work-7")).unwrap();
}

fn sorted(text: &str) -> String {
    let mut l: Vec<&str> = text.lines().collect();
    l.sort_by_key(|l| l.split_once(' ').unwrap().1);
    l.into_iter().map(|l| format!("{l}\n")).collect()
}

/// A clone without its files, as `git clone --filter=blob:none` makes it. What isn't written anyway may be missing.
#[test]
fn a_branch_whose_files_arent_downloaded_waits_and_a_sparse_one_opens() {
    let w = World::new();
    let away = w.dir.path().join("away.git");
    sh(&w.user, &["switch", "-qc", "side"]);
    write(&w.user, "src/a.ts", lines(&[(5, "side")]));
    write(&w.user, "far/new.txt", "new\n");
    write(&w.user, "far/more.txt", "more\n");
    commit_all(&w.user, "side");
    sh(&w.user, &["switch", "-q", "main"]);
    sh(&w.user, &["clone", "-q", "--bare", ".", &away.to_string_lossy()]);
    sh(&away, &["config", "uploadpack.allowFilter", "true"]);
    let url = format!("file:///{}", away.to_string_lossy().replace('\\', "/").trim_start_matches('/'));
    let mut small = World::empty();
    fs::remove_dir(&small.user).unwrap();
    let to = small.user.to_string_lossy().into_owned();
    sh(small.dir.path(), &["-c", "protocol.file.allow=always", "clone", "-q", "--filter=blob:none", &url, &to]);
    small.project.base = Some("main".into());
    sh(&small.user, &["branch", "-q", "side", "origin/side"]);

    let before = all(&small);
    let p = open(&small, &here("side")).unwrap_err();
    assert!(p.text.contains("hasn't downloaded") && p.text.contains("git switch side"), "{p:?}");
    assert_eq!(p.detail.as_deref(), Some("far/more.txt"));
    assert_eq!(before, all(&small));
    // Nobody should copy a command with such a name in it.
    for name in ["side;echo", "side$(echo)", "side&echo"] {
        sh(&small.user, &["branch", "-q", name, "origin/side"]);
        let p = open(&small, &here(name)).unwrap_err();
        assert!(p.text.contains("hasn't downloaded") && !p.text.contains("git switch"), "{p:?}");
    }

    // Only `src/a.ts` is written here, and Git gets that one as the text says.
    sh(&small.user, &["sparse-checkout", "set", "src"]);
    assert_eq!(open(&small, &here("side")).unwrap_err().detail.as_deref(), Some("src/a.ts"));
    sh(&small.user, &["cat-file", "blob", "side:src/a.ts"]);
    let done = open(&small, &here("side")).unwrap();
    assert!(done.stuck.is_empty(), "{done:?}");
    assert_eq!(read_text(&small.user, "src/a.ts"), lines(&[(5, "side")]));
    assert!(!small.user.join("far").exists());
}

/// Git says that such a branch is open, and the file is gone from the folder.
#[test]
fn a_branch_with_a_file_that_got_lost_doesnt_open() {
    for borrows in [false, true] {
        let w = World::new();
        let from = w.dir.path().join("from");
        if borrows {
            sh(w.dir.path(), &["clone", "-q", &w.user.to_string_lossy(), "from"]);
        }
        let place = if borrows { &from } else { &w.user };
        sh(place, &["switch", "-qc", "side"]);
        write(place, "src/a.ts", lines(&[(5, "side")]));
        write(place, "src/b.ts", lines(&[(5, "side")]));
        commit_all(place, "side");
        let id = sh(place, &["rev-parse", "side:src/a.ts"]);
        if borrows {
            let list = format!("{}\n", from.join(".git/objects").to_string_lossy().replace('\\', "/"));
            write(&w.user, ".git/objects/info/alternates", list);
            sh(&w.user, &["branch", "-q", "side", &sh(place, &["rev-parse", "side"])]);
        } else {
            sh(&w.user, &["switch", "-q", "main"]);
        }
        // Under another name first: Git makes it read-only, and Windows doesn't write over that.
        fs::rename(place.join(".git/objects").join(&id[..2]).join(&id[2..]), w.dir.path().join("lost")).unwrap();

        let before = all(&w);
        let p = open(&w, &here("side")).unwrap_err();
        assert!(p.text.contains("are missing from this repository") && !p.text.contains("downloaded"), "{p:?}");
        assert_eq!(p.detail.as_deref(), Some("src/a.ts"));
        assert_eq!(before, all(&w));

        fs::rename(w.dir.path().join("lost"), place.join(".git/objects").join(&id[..2]).join(&id[2..])).unwrap();
        assert!(open(&w, &here("side")).unwrap().stuck.is_empty());
        assert_eq!(read_text(&w.user, "src/a.ts"), lines(&[(5, "side")]));
    }
}
