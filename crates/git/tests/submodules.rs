//! A project with a submodule in it. What is in there stays whole.

mod common;
use common::*;
use git::Open;
use protocol::{BranchOpened, BranchRef, Problem, ProblemKind};
use std::fs;
use std::path::{Path, PathBuf};

fn open(w: &World, name: &str) -> Result<BranchOpened, Problem> {
    let branch = BranchRef { name: name.into(), remote: None };
    w.git.open_branch(&w.project, Open::There(&branch), &["p".to_string()], || Ok(()))
}

/// It names these files, and nothing at all changed.
fn refused(w: &World, name: &str, says: &[&str]) {
    let before = all(&w.user);
    let p = open(w, name).unwrap_err();
    assert_same_bytes(&before, &all(&w.user));
    assert!(p.kind == ProblemKind::FolderBusy && says.iter().all(|s| p.text.contains(s)), "{p:?}");
    // Not only because Windows calls a folder a file in use.
    assert!(!p.text.contains("another program"), "{p:?}");
}

/// A repository inside the project, with a commit, a change and a file that are nowhere else.
fn fill(lib: &Path) {
    fs::create_dir_all(lib).unwrap();
    sh(lib, &["init", "-q", "-b", "main"]);
    write(lib, "in.txt", "in\n");
    commit_all(lib, "inside");
    write(lib, "more.txt", "more\n");
    commit_all(lib, "only here");
    write(lib, "in.txt", "changed\n");
    write(lib, "loose.txt", "mine\n");
}

fn whole(lib: &Path) {
    assert_eq!(sh(lib, &["log", "--format=%s"]), "only here\ninside");
    assert_eq!((read_text(lib, "in.txt"), read_text(lib, "loose.txt")), ("changed\n".into(), "mine\n".into()));
}

/// `main` with a submodule `name`.
fn with_submodule(name: &str) -> (World, PathBuf) {
    let w = World::new();
    let lib = w.user.join(name);
    fill(&lib);
    commit_all(&w.user, "with one inside");
    (w, lib)
}

/// `branch` begins at `main`, without the submodule, and has these files. `~`: another commit of it. The folder isn't touched.
fn beside(w: &World, branch: &str, name: &str, files: &[&str]) {
    write(w.dir.path(), "text", "of the other branch\n");
    let blob = sh(&w.user, &["hash-object", "-w", &w.dir.path().join("text").to_string_lossy()]);
    sh(&w.user, &["branch", "-f", branch, "main"]);
    sh(&w.user, &["symbolic-ref", "HEAD", &format!("refs/heads/{branch}")]);
    sh(&w.user, &["update-index", "--force-remove", name]);
    for f in files {
        let entry = if *f == "~" { format!("160000,{},{name}", "1".repeat(40)) } else { format!("100644,{blob},{f}") };
        sh(&w.user, &["update-index", "--add", "--cacheinfo", &entry]);
    }
    sh(&w.user, &["commit", "-qm", branch]);
    sh(&w.user, &["symbolic-ref", "HEAD", "refs/heads/main"]);
    sh(&w.user, &["reset", "-q"]);
}

const OTHER: &str = "of the other branch\n";

#[test]
fn what_is_in_a_submodule_stays() {
    let mut cases = vec![("lib", "lib"), ("d/lib", "d")];
    if cfg!(any(windows, target_os = "macos")) {
        cases.push(("lib", "LIB"));
    }
    for (name, file) in cases {
        let (w, lib) = with_submodule(name);
        beside(&w, "release", name, &[file]);
        refused(&w, "release", &[file]);
        whole(&lib);
        // One that was never filled may go.
        fs::rename(&lib, w.dir.path().join("away")).unwrap();
        fs::create_dir(&lib).unwrap();
        open(&w, "release").unwrap();
        assert_eq!(read_text(&w.user, file), OTHER);
    }
}

#[test]
fn a_file_of_the_user_stays() {
    for files in [["lib"], ["lib/x.txt"], ["~"]] {
        let (w, lib) = with_submodule("lib");
        beside(&w, "release", "lib", &files);
        fs::rename(&lib, w.dir.path().join("away")).unwrap();
        write(&w.user, "lib", "mine\n");
        refused(&w, "release", &["lib"]);
        assert_eq!(read_text(&w.user, "lib"), "mine\n");
        fs::remove_file(&lib).unwrap();
        open(&w, "release").unwrap();
    }
    // The same with a folder above it.
    let (w, lib) = with_submodule("d/lib");
    beside(&w, "release", "d/lib", &["d"]);
    fs::rename(&lib, w.dir.path().join("away")).unwrap();
    write(&w.user, "d/lib", "mine\n");
    refused(&w, "release", &["d"]);
    assert_eq!(read_text(&w.user, "d/lib"), "mine\n");
    fs::remove_file(&lib).unwrap();
    open(&w, "release").unwrap();
    assert_eq!(read_text(&w.user, "d"), OTHER);
    // Nothing comes there, so Git leaves it.
    let (w, lib) = with_submodule("lib");
    beside(&w, "release", "lib", &[]);
    fs::rename(&lib, w.dir.path().join("away")).unwrap();
    write(&w.user, "lib", "mine\n");
    open(&w, "release").unwrap();
    assert_eq!(read_text(&w.user, "lib"), "mine\n");
}

/// There and back, with the submodule at the same commit, at another one, and not there at all.
#[test]
fn branches_of_a_project_with_a_submodule_open_as_always() {
    let (w, lib) = with_submodule("lib");
    beside(&w, "another", "lib", &["~", "src/new.txt"]);
    beside(&w, "without", "lib", &["src/new.txt"]);
    sh(&w.user, &["branch", "same"]);
    for branch in ["another", "without", "same"] {
        open(&w, branch).unwrap();
        assert_eq!(sh(&w.user, &["symbolic-ref", "HEAD"]), format!("refs/heads/{branch}"));
        assert_eq!(w.user.join("src/new.txt").exists(), branch != "same");
        whole(&lib);
        open(&w, "main").unwrap();
        assert!(!w.user.join("src/new.txt").exists());
        whole(&lib);
    }
}

/// Merging and getting the newest don't change submodules at all.
#[test]
fn a_merge_leaves_a_submodule_whole() {
    let (w, lib) = with_submodule("lib");
    let c = w.copy("t");
    fs::remove_dir_all(c.folder.join("lib")).unwrap();
    write(&c.folder, "src/a.ts", lines(&[(3, "task")]));
    w.refused("t", &c, ProblemKind::Git, "repositories inside a project");
    whole(&lib);
    let c = w.copy("other");
    write(&c.folder, "src/a.ts", lines(&[(3, "task")]));
    w.merge("other", &c).unwrap();
    assert_eq!(read_text(&w.user, "src/a.ts"), lines(&[(3, "task")]));
    whole(&lib);
}

/// The same in the copy of a task.
#[test]
fn going_back_leaves_a_file_of_the_user() {
    let (w, _) = with_submodule("d/lib");
    let c = w.copy("t");
    let (t, d) = ("t".to_string(), c.folder.join("d"));
    let start = w.git.snapshot(&t).unwrap();
    fs::remove_dir_all(&d).unwrap();
    write(&c.folder, "d", "a file\n");
    let file = w.git.snapshot(&t).unwrap();
    w.git.restore(&t, &start).unwrap();
    let _ = fs::remove_dir(d.join("lib"));
    write(&c.folder, "d/lib", "mine\n");
    let p = w.git.restore(&t, &file).unwrap_err();
    assert!(p.kind == ProblemKind::FolderBusy && p.text.ends_with(": d."), "{p:?}");
    assert_eq!(read_text(&c.folder, "d/lib"), "mine\n");
    fs::remove_file(d.join("lib")).unwrap();
    w.git.restore(&t, &file).unwrap();
    assert_eq!(read_text(&c.folder, "d"), "a file\n");
}
