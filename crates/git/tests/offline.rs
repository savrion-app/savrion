//! A partial clone misses objects, and Git goes and gets them when one is needed. That reaches a remote that the folder
//! itself names, and can start a program that it names too. Savrion's own Git never does, also when the settings change
//! after the project was opened.

mod common;
use common::*;
use git::Desk;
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
    fn works(&self, top: &Path, object: &str) {
        sh_out(top, &["cat-file", "-p", object]);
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

/// Everything that looks at the user's folder. What it answers isn't the point here.
fn look_around(w: &World, trap: &Trap, way: &str) {
    let desk = Desk { key: "p".into(), top: w.user.clone() };
    let _ = w.git.look(&w.user);
    trap.untouched(&format!("{way}, look"));
    let _ = w.git.open_head(&w.project);
    trap.untouched(&format!("{way}, the open branch"));
    let _ = w.git.sit(&desk, &"desk".to_string());
    let _ = w.git.desk_look(&desk, Some(&"desk".to_string()));
    trap.untouched(&format!("{way}, a task in the folder"));
    let _ = w.git.copy(&w.project, &"copy".to_string());
    trap.untouched(&format!("{way}, a copy"));
}

#[test]
fn a_missing_object_never_starts_a_program_of_the_folder() {
    for way in WAYS {
        // Through another file too: that one can change while nobody looks at the settings of the project.
        for file in [".git/config", ".git/more"] {
            let w = World::new();
            let trap = Trap::new(&w);
            let c = w.copy("t");
            write(&c.folder, "src/b.ts", lines(&[(5, "agent")]));
            write(&w.user, "src/a.ts", lines(&[(5, "user")]));
            commit_all(&w.user, "user");

            // Only now, with the project open and a task in it.
            sh(&w.user, &["config", "include.path", "more"]);
            trap.set(&w.user, way, file);
            let lost = lose(&w.user, "HEAD:src/a.ts");
            trap.works(&w.user, &lost);

            look_around(&w, &trap, way);
            let _ = w.merge("t", &c);
            trap.untouched(&format!("{way}, a merge"));
        }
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
    look_around(&w, &trap, "fetched");
    let copied = w.git.copy(&w.project, &"again".to_string());
    assert!(copied.is_err(), "a copy without all of its files");
    assert_same_bytes(&before, &packs());
    // The user's own Git still gets it.
    assert_eq!(sh(&w.user, &["cat-file", "-p", &lost]), lines(&[]).trim_end());
}

#[test]
fn a_partial_clone_inside_the_project_or_behind_it_stays_offline_too() {
    for way in WAYS {
        // Inside: a submodule. `git status` looks into it with a Git of its own.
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
        let lost = lose(&part, "HEAD^{tree}");
        trap.works(&part, &lost);
        look_around(&w, &trap, way);

        // Behind: the project borrows its objects from another repository, as after `git clone --shared`.
        let w = World::new();
        let trap = Trap::new(&w);
        let shared = w.dir.path().join("shared");
        sh(w.dir.path(), &["clone", "-q", "--shared", &w.user.to_string_lossy(), "shared"]);
        trap.set(&w.user, way, ".git/config");
        let lost = lose(&w.user, "HEAD:src/a.ts");
        trap.works(&w.user, &lost);
        let mut other = World::empty();
        other.user = shared;
        other.project.folder = other.user.to_string_lossy().into_owned();
        other.project.base = Some("main".into());
        look_around(&other, &trap, way);
    }
}
