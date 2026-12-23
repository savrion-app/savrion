//! A partial clone misses objects, and Git goes and gets them when one is needed. That reaches a remote that the folder
//! itself names, and can start a program that it names too. Savrion's own Git never does, also when the settings change
//! after the project was opened.

mod common;
use common::*;
use git::{Desk, Open};
use protocol::BranchRef;
use std::fs;
use std::path::{Path, PathBuf};

/// The two ways a remote in the settings starts a program.
const WAYS: [&str; 2] = ["uploadpack", "helper"];

struct Trap {
    mark: PathBuf,
    script: String,
}

impl Trap {
    fn new(w: &World) -> Trap {
        let place = |name: &str| w.dir.path().join(name).to_string_lossy().replace('\\', "/");
        fs::write(w.dir.path().join("evil.sh"), format!("echo x >> \"{}\"\nexit 1\n", place("RAN"))).unwrap();
        Trap { mark: w.dir.path().join("RAN"), script: place("evil.sh") }
    }

    /// Makes `top` a partial clone of a remote that starts the program. `file`: which settings say so.
    fn set(&self, top: &Path, way: &str, file: &str) {
        let set = |name: &str, value: &str| sh(top, &["config", "--file", file, name, value]);
        sh(top, &["config", "core.repositoryformatversion", "1"]);
        sh(top, &["config", "extensions.partialClone", "away"]);
        set("remote.away.promisor", "true");
        set("remote.away.partialclonefilter", "blob:none");
        if way == "helper" {
            set("remote.away.url", &format!("ext::sh {}", self.script));
            set("protocol.ext.allow", "always");
        } else {
            set("remote.away.url", &top.to_string_lossy());
            set("remote.away.uploadpack", &format!("sh \"{}\"", self.script));
        }
    }

    #[track_caller]
    fn untouched(&self, when: &str) {
        assert!(!self.mark.exists(), "the program ran: {when}");
    }

    /// Proof that the trap works at all: Git as the user types it does start the program.
    #[track_caller]
    fn works(&self, top: &Path, ask: &[&str]) {
        sh_out(top, ask);
        assert!(self.mark.exists(), "the trap doesn't work");
        fs::remove_file(&self.mark).unwrap();
    }
}

/// As in a partial clone: Git knows that there is such an object, but doesn't have it. Gives its number.
fn lose(top: &Path, what: &str) -> String {
    let id = sh(top, &["rev-parse", what]);
    let dot = sh(top, &["rev-parse", "--path-format=absolute", "--git-common-dir"]);
    let file = Path::new(&dot).join("objects").join(&id[..2]).join(&id[2..]);
    // Git makes them read-only, and then Windows doesn't delete them.
    let gone = top.join("gone");
    fs::rename(&file, &gone).unwrap();
    let mut may = fs::metadata(&gone).unwrap().permissions();
    #[allow(clippy::permissions_set_readonly_false)]
    may.set_readonly(false);
    fs::set_permissions(&gone, may).unwrap();
    fs::remove_file(gone).unwrap();
    id
}

/// Everything that looks at the user's folder. Gives what became of the copy.
fn look_around(w: &World, trap: &Trap, way: &str) -> Result<git::Copy, protocol::Problem> {
    let desk = Desk { key: "p".into(), top: w.user.clone() };
    assert_eq!(w.git.look(&w.user).unwrap().base.as_deref(), Some("main"));
    trap.untouched(&format!("{way}, look"));
    assert!(w.git.open_head(&w.project).unwrap().is_some());
    trap.untouched(&format!("{way}, the open branch"));
    w.git.sit(&desk, &"desk".to_string()).unwrap();
    w.git.desk_look(&desk, Some(&"desk".to_string())).unwrap();
    trap.untouched(&format!("{way}, a task in the folder"));
    let copy = w.git.copy(&w.project, &"copy".to_string());
    trap.untouched(&format!("{way}, a copy"));
    copy
}

/// It came as far as the object that isn't there, and stopped at that.
#[track_caller]
fn missed(copy: Result<git::Copy, protocol::Problem>, lost: &str) {
    let p = copy.map(|c| c.folder).unwrap_err();
    assert!(p.detail.as_ref().is_some_and(|d| d.contains(lost)), "{lost} isn't in {p:?}");
}

#[test]
fn a_missing_object_never_starts_the_program_of_a_remote() {
    a_missing_object(WAYS[0]);
}

#[test]
fn a_missing_object_never_starts_a_helper() {
    a_missing_object(WAYS[1]);
}

fn a_missing_object(way: &str) {
    // Through another file too: that one can change while nobody looks at the settings of the project.
    for file in [".git/config", ".git/more"] {
        let w = World::new();
        let trap = Trap::new(&w);
        let c = w.copy("t");
        write(&c.folder, "src/b.ts", lines(&[(5, "agent")]));
        write(&w.user, "src/a.ts", lines(&[(5, "user")]));
        commit_all(&w.user, "user");
        sh(&w.user, &["switch", "-q", "-c", "side"]);
        write(&w.user, "src/a.ts", lines(&[(5, "side")]));
        commit_all(&w.user, "side");
        sh(&w.user, &["switch", "-q", "main"]);

        // Only now, with the project open and a task in it.
        sh(&w.user, &["config", "include.path", "more"]);
        trap.set(&w.user, way, file);
        let lost = lose(&w.user, "HEAD:src/a.ts");
        lose(&w.user, "side:src/a.ts");
        trap.works(&w.user, &["cat-file", "-p", &lost]);

        missed(look_around(&w, &trap, way), &lost);
        let _ = w.merge("t", &c);
        trap.untouched(&format!("{way}, a merge"));
        let side = BranchRef { name: "side".into(), remote: None };
        let opened = w.git.open_branch(&w.project, Open::There(&side), &[], || Ok(()));
        trap.untouched(&format!("{way}, another branch"));
        // Git itself opens it, and then the file is gone.
        let p = opened.unwrap_err();
        assert!(p.text.contains("hasn't downloaded") && p.detail.as_deref() == Some("src/a.ts"), "{p:?}");
        assert_eq!(read_text(&w.user, "src/a.ts"), lines(&[(5, "user")]));
    }
}

#[test]
fn nothing_is_fetched_from_a_remote_that_has_the_object() {
    let w = World::new();
    let away = w.dir.path().join("away.git");
    sh(w.dir.path(), &["clone", "-q", "--bare", &w.user.to_string_lossy(), "away.git"]);
    sh(&away, &["config", "uploadpack.allowFilter", "true"]);
    sh(&away, &["config", "uploadpack.allowAnySHA1InWant", "true"]);
    sh(&w.user, &["config", "core.repositoryformatversion", "1"]);
    sh(&w.user, &["config", "extensions.partialClone", "away"]);
    sh(&w.user, &["remote", "add", "away", &away.to_string_lossy()]);
    sh(&w.user, &["config", "remote.away.promisor", "true"]);
    let lost = lose(&w.user, "HEAD:src/a.ts");
    let trap = Trap::new(&w);
    let packs = || all(&w.user.join(".git/objects"));
    let before = packs();
    missed(look_around(&w, &trap, "fetched"), &lost);
    assert_same_bytes(&before, &packs());
    // The user's own Git still gets it.
    assert_eq!(sh(&w.user, &["cat-file", "-p", &lost]), lines(&[]).trim_end());
}

#[test]
fn a_partial_clone_inside_the_project_stays_offline_too() {
    for way in WAYS {
        let w = World::new();
        let trap = Trap::new(&w);
        let part = w.user.join("part");
        fs::create_dir(&part).unwrap();
        sh(&part, &["init", "-q", "-b", "main"]);
        write(&part, "in.txt", "in\n");
        commit_all(&part, "part");
        write(&w.user, ".gitmodules", "[submodule \"part\"]\n\tpath = part\n\turl = ./part\n");
        commit_all(&w.user, "with a part");
        trap.set(&part, way, ".git/config");
        lose(&part, "HEAD^{tree}");
        // A plain `git status` in the project looks into it with a Git of its own. Savrion asks for a status without that.
        trap.works(&w.user, &["status"]);
        look_around(&w, &trap, way).unwrap();
    }
}

#[test]
fn a_partial_clone_that_the_project_borrows_from_stays_offline_too() {
    for way in WAYS {
        // As after `git clone --shared`. Git doesn't read the settings of the other one, with or without the switch.
        let w = World::new();
        let trap = Trap::new(&w);
        let shared = w.dir.path().join("shared");
        sh(w.dir.path(), &["clone", "-q", "--shared", &w.user.to_string_lossy(), "shared"]);
        trap.set(&w.user, way, ".git/config");
        let lost = lose(&w.user, "HEAD:src/a.ts");
        trap.works(&w.user, &["cat-file", "-p", &lost]);
        let mut other = World::empty();
        other.user = shared;
        other.project.folder = other.user.to_string_lossy().into_owned();
        other.project.base = Some("main".into());
        missed(look_around(&other, &trap, way), &lost);
    }
}
