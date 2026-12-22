//! A folder that is a link in one branch or moment and a real folder in another. A path from Git then leads to files of
//! another place, and nothing there may be lost: also not outside the project.

mod common;
use common::*;
use git::{Open, Put};
use protocol::{BranchOpened, BranchRef, Problem, ProblemKind};
use std::fs;
use std::path::Path;

/// As Git makes one. On Windows it needs Developer Mode or an administrator. False: this account can't.
fn link(to: &str, at: &Path) -> bool {
    #[cfg(windows)]
    let made = std::os::windows::fs::symlink_dir(to.replace('/', "\\"), at);
    #[cfg(unix)]
    let made = std::os::unix::fs::symlink(to, at);
    match made {
        // ERROR_PRIVILEGE_NOT_HELD
        Err(e) if cfg!(windows) && e.raw_os_error() == Some(1314) => false,
        made => made.map(|()| true).unwrap(),
    }
}

fn is_link(at: &Path) -> bool {
    fs::symlink_metadata(at).is_ok_and(|m| m.is_symlink())
}

fn open(w: &World, name: &str) -> Result<BranchOpened, Problem> {
    let b = BranchRef { name: name.into(), remote: None };
    w.git.open_branch(&w.project, Open::There(&b), &["p".to_string()], || Ok(()))
}

fn status(w: &World) -> String {
    sh(&w.user, &["status", "--porcelain"])
}

/// A filter as LFS has one, that can't give the file. All tests in this file share these settings, and on Windows they can't be
/// written while the Git of another test reads them.
fn filter_of_the_user(w: &World, name: &str, on: bool) {
    for (k, v) in [("clean", "cat"), ("smudge", "false"), ("required", "true")] {
        let key = format!("filter.{name}.{k}");
        let args = if on { ["config", "--global", &key, v] } else { ["config", "--global", "--unset", &key] };
        let done = (0..100).any(|_| {
            let good = sh_out(&w.user, &args).status.success();
            if !good {
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            good
        });
        assert!(done, "{args:?}");
    }
}

const FILES: [(&str, &str); 2] = [("readme.md", "same\n"), ("more.md", "more\n")];

fn has_all(folder: &Path) {
    for (name, text) in FILES {
        assert_eq!(fs::read_to_string(folder.join(name)).ok().as_deref(), Some(text), "{}/{name}", folder.display());
    }
}

/// `main` has the folder `docs`. In `release` that is a link to `to`, which has the same files.
fn world(to: &str) -> Option<World> {
    let w = World::new();
    sh(&w.user, &["config", "core.symlinks", "true"]);
    for (name, text) in FILES {
        write(&w.user, &format!("docs/{name}"), text);
        write(&w.user.join(to), name, text);
    }
    commit_all(&w.user, "both");
    sh(&w.user, &["switch", "-qc", "release"]);
    sh(&w.user, &["rm", "-rq", "docs"]);
    if !link(to, &w.user.join("docs")) {
        eprintln!("not tested: this account can't make links");
        return None;
    }
    commit_all(&w.user, "a link");
    assert!(sh(&w.user, &["ls-files", "-s", "docs"]).starts_with("120000"));
    sh(&w.user, &["switch", "-q", "main"]);
    Some(w)
}

/// Inside the project and outside it.
const PLACES: [&str; 2] = ["content", "../elsewhere"];

#[test]
fn a_folder_that_became_a_link() {
    for to in PLACES {
        let Some(w) = world(to) else { return };
        let done = open(&w, "release").unwrap();
        has_all(&w.user.join(to));
        assert!(is_link(&w.user.join("docs")), "{to}");
        assert_eq!((status(&w).as_str(), done.stuck.len()), ("", 0), "{to}: {:?}", done.stuck);
    }
}

#[test]
fn and_back_to_the_folder() {
    for to in PLACES {
        let Some(w) = world(to) else { return };
        sh(&w.user, &["switch", "-q", "release"]);
        let done = open(&w, "main").unwrap_or_else(|p| panic!("{to}: {p:?}"));
        has_all(&w.user.join(to));
        has_all(&w.user.join("docs"));
        assert!(!is_link(&w.user.join("docs")), "{to}");
        assert_eq!((status(&w).as_str(), done.stuck.len()), ("", 0), "{to}: {:?}", done.stuck);
    }
}

/// A link of the user that no branch knows isn't one that goes.
#[test]
fn a_link_of_the_user_is_still_in_the_way() {
    let w = World::new();
    sh(&w.user, &["switch", "-qc", "release"]);
    write(&w.user, "docs/readme.md", "of release\n");
    commit_all(&w.user, "docs");
    sh(&w.user, &["switch", "-q", "main"]);
    let away = w.dir.path().join("elsewhere");
    write(&away, "readme.md", "same\n");
    junction(&w.user.join("docs"), &away);
    let p = open(&w, "release").unwrap_err();
    assert!(format!("{p:?}").contains("docs"), "{p:?}");
    assert_eq!(read_text(&away, "readme.md"), "same\n");
}

/// The user moved a folder of the project and put a link there. The files are the same, so to Git nothing changed.
#[test]
fn a_folder_that_the_user_moved_and_linked() {
    let w = World::new();
    for (name, text) in FILES {
        write(&w.user, &format!("docs/{name}"), text);
    }
    commit_all(&w.user, "docs");
    sh(&w.user, &["switch", "-qc", "without"]);
    sh(&w.user, &["rm", "-rq", "docs"]);
    commit_all(&w.user, "no docs");
    sh(&w.user, &["switch", "-qc", "other", "main"]);
    write(&w.user, "docs/readme.md", "other\n");
    commit_all(&w.user, "other docs");
    sh(&w.user, &["switch", "-q", "main"]);
    let away = w.dir.path().join("elsewhere");
    fs::rename(w.user.join("docs"), &away).unwrap();
    junction(&w.user.join("docs"), &away);
    for name in ["without", "other"] {
        let done = open(&w, name);
        has_all(&away);
        assert!(done.is_err() && is_link(&w.user.join("docs")), "{name}: {done:?}");
    }
}

/// A switch that Git stops halfway. What it wrote goes back, and nothing behind the link does.
#[test]
fn a_switch_that_fails() {
    for to in PLACES {
        for (from, goal, filter) in [("release", "main", "links-a"), ("main", "release", "links-b")] {
            let Some(w) = world(to) else { return };
            sh(&w.user, &["switch", "-q", goal]);
            write(&w.user, ".gitattributes", format!("*.big filter={filter}\n"));
            write(&w.user, "z.big", "large\n");
            commit_all(&w.user, "large");
            sh(&w.user, &["switch", "-q", from]);
            // Of the user, as LFS is.
            filter_of_the_user(&w, filter, true);
            let p = open(&w, goal).unwrap_err();
            filter_of_the_user(&w, filter, false);
            let case = format!("{to}, {from} to {goal}: {p:?}");
            assert_eq!(status(&w), "", "{case}");
            assert!(p.detail.as_ref().is_some_and(|d| d.contains("z.big")), "{case}");
            assert_eq!(is_link(&w.user.join("docs")), from == "release", "{case}");
            has_all(&w.user.join(to));
            has_all(&w.user.join("docs"));
        }
    }
}

/// The same without a link: a file that is a folder in the other branch.
#[test]
fn a_switch_that_fails_with_a_folder_in_the_place_of_a_file() {
    let w = World::new();
    write(&w.user, "notes", "one file\n");
    commit_all(&w.user, "a file");
    sh(&w.user, &["switch", "-qc", "release"]);
    fs::remove_file(w.user.join("notes")).unwrap();
    write(&w.user, "notes/a.md", "a\n");
    write(&w.user, "notes/deep/b.md", "b\n");
    write(&w.user, ".gitattributes", "*.big filter=links-c\n");
    write(&w.user, "z.big", "large\n");
    commit_all(&w.user, "a folder");
    sh(&w.user, &["switch", "-q", "main"]);
    filter_of_the_user(&w, "links-c", true);
    let p = open(&w, "release").unwrap_err();
    filter_of_the_user(&w, "links-c", false);
    assert_eq!(status(&w), "", "{p:?}");
    assert_eq!(read_text(&w.user, "notes"), "one file\n");
}

/// The task changed, deleted and made files in a folder that is a link by the time of the merge.
#[test]
fn a_merge_into_a_folder_that_became_a_link() {
    for git in [true, false] {
        let w = if git { World::new() } else { World::documents() };
        for (name, text) in FILES {
            write(&w.user, &format!("docs/{name}"), text);
        }
        if git {
            commit_all(&w.user, "docs");
        }
        let c = w.copy("t");
        write(&c.folder, "docs/readme.md", "of the task\n");
        fs::remove_file(c.folder.join("docs/more.md")).unwrap();
        let seen = w.seen("t", &c);
        let away = w.dir.path().join("elsewhere");
        fs::rename(w.user.join("docs"), &away).unwrap();
        junction(&w.user.join("docs"), &away);
        let before = all(&away);
        let p = w.git.merge(&w.project, &"t".to_string(), &c.start, &seen, "m").unwrap_err();
        assert_eq!(p.kind, ProblemKind::FolderBusy, "git: {git}, {p:?}");
        assert_same(&before, &all(&away));
        assert!(is_link(&w.user.join("docs")), "git: {git}");
    }
}

/// Going back in the copy of a task, to when a folder was a link and to when it wasn't.
#[test]
fn going_back_in_a_copy() {
    let w = World::new();
    for (name, text) in FILES {
        write(&w.user, &format!("docs/{name}"), text);
    }
    commit_all(&w.user, "docs");
    let away = w.dir.path().join("elsewhere");
    for (name, text) in FILES {
        write(&away, name, text);
    }
    let c = w.copy("t");
    let task = "t".to_string();
    fs::remove_dir_all(c.folder.join("docs")).unwrap();
    junction(&c.folder.join("docs"), &away);
    let linked = w.git.snapshot(&task).unwrap();
    w.git.restore(&task, &c.start).unwrap();
    has_all(&away);
    has_all(&c.folder.join("docs"));
    assert!(!is_link(&c.folder.join("docs")));
    // The files go, and a link stands there by then.
    fs::remove_dir_all(c.folder.join("docs")).unwrap();
    junction(&c.folder.join("docs"), &away);
    w.git.restore(&task, &linked).unwrap();
    has_all(&away);
}

/// A task that moves to a copy takes its changes along, but never through a link in it.
#[test]
fn changes_that_move_to_a_copy() {
    let w = World::new();
    write(&w.user, "docs/readme.md", "same\n");
    commit_all(&w.user, "docs");
    let away = w.dir.path().join("elsewhere");
    write(&away, "readme.md", "same\n");
    let c = w.copy("t");
    fs::remove_dir_all(c.folder.join("docs")).unwrap();
    junction(&c.folder.join("docs"), &away);
    for after in [None, Some(b"changed\n".to_vec())] {
        let put = Put { path: "docs/readme.md".into(), before: Some(b"same\n".to_vec()), after, program: false };
        let left = w.git.give(&"t".to_string(), vec![put], false).unwrap();
        assert_eq!(left.len(), 1, "{left:?}");
        assert_eq!(read_text(&away, "readme.md"), "same\n");
    }
}
