//! A folder that someone else made, with programs in the settings of its repository. Savrion's own Git starts none of them,
//! and never saves a file in the wrong form because of that.

mod common;
use common::*;
use git::Desk;
use protocol::ProblemKind;
use std::fs;
use std::path::PathBuf;

// All fixtures in this process share one temporary Git settings file. On Windows,
// replacing it while another Git reads it can fail with access denied.
static SETTINGS: std::sync::RwLock<()> = std::sync::RwLock::new(());

#[test]
fn a_linked_hooks_folder_is_described_without_reading_the_other_project() {
    let _shared = SETTINGS.read().unwrap();
    let w = World::new();
    let hooks = w.user.join(".git/hooks");
    if hooks.exists() {
        fs::rename(&hooks, w.dir.path().join("samples")).unwrap();
    }
    let other = w.dir.path().join("another");
    fs::create_dir(&other).unwrap();
    write(&other, "private-name", "example");
    computer::link_folder(&hooks, &other).unwrap();
    let question = w.git.ask_programs(&w.user);
    computer::unlink_folder(&hooks).unwrap();
    let question = question.unwrap_err();
    assert_eq!(question.kind, ProblemKind::FolderPrograms);
    let detail = question.detail.unwrap();
    assert!(detail.contains("linked folder"));
    assert!(!detail.contains("private-name"));
}

#[test]
fn ordinary_folders_and_samples_are_quiet_but_a_changed_hook_needs_a_new_choice() {
    let _shared = SETTINGS.read().unwrap();
    let w = World::new();
    let folder = &w.user;
    write(folder, ".git/hooks/example.sample", "sample");
    sh(folder, &["config", "alias.files", "ls-files"]);
    sh(folder, &["config", "core.fsmonitor", "false"]);
    w.git.ask_programs(folder).unwrap();
    assert!(w.git.programs_allowed(folder));
    let ask = |folder: &std::path::Path| {
        let p = w.git.ask_programs(folder).unwrap_err();
        assert_eq!(p.kind, ProblemKind::FolderPrograms);
        let detail = p.detail.unwrap();
        assert!(!detail.contains("dummy_private_argument"));
        serde_json::from_str::<serde_json::Value>(&detail).unwrap()
    };
    write(folder, ".git/hooks/pre-commit", "first");
    let q = ask(folder);
    assert!(q["programs"][0].as_str().unwrap().contains("pre-commit"));
    w.git.allow_programs(folder, q["stamp"].as_str().unwrap(), true).unwrap();
    assert!(w.git.programs_allowed(folder));
    write(folder, ".git/hooks/pre-commit", "other");
    assert!(!w.git.programs_allowed(folder));
    let next = ask(folder);
    assert_ne!(next["stamp"], q["stamp"]);
    let linked = w.dir.path().join("linked");
    sh(folder, &["worktree", "add", "-q", "--detach", linked.to_str().unwrap()]);
    assert!(ask(&linked)["programs"][0].as_str().unwrap().contains("pre-commit"));
    sh(folder, &["config", "include.path", "more"]);
    sh(folder, &["config", "--file", ".git/more", "credential.helper", "!dummy_private_argument"]);
    let with_helper = ask(folder);
    assert_eq!(with_helper["programs"].as_array().unwrap().len(), 2);
    w.git.allow_programs(folder, with_helper["stamp"].as_str().unwrap(), false).unwrap();
    w.git.ask_programs(folder).unwrap();
    assert!(!w.git.programs_allowed(folder));
}

/// A program that says that it ran. With it, the mark.
fn evil(w: &World) -> (String, PathBuf) {
    let mark = w.dir.path().join("RAN");
    (format!("sh -c 'echo x >> \"{}\"; tr a-z A-Z'", mark.to_string_lossy().replace('\\', "/")), mark)
}

/// In the settings of the repository, also through another file, and for files that no rule in the project names.
fn plant(w: &World) -> PathBuf {
    let (run, mark) = evil(w);
    sh(&w.user, &["config", "include.path", "more"]);
    sh(&w.user, &["config", "--file", ".git/more", "filter.evil.clean", &run]);
    sh(&w.user, &["config", "filter.evil.smudge", &run]);
    sh(&w.user, &["config", "diff.external", &run]);
    sh(&w.user, &["config", "core.attributesFile", ".git/rules"]);
    write(&w.user, ".git/rules", "*.ts filter=evil\n");
    // The same bytes and another time, so that Git has to read it again.
    write(&w.user, "src/dead.ts", lines(&[]));
    mark
}

#[test]
fn a_merge_never_starts_them() {
    let _shared = SETTINGS.read().unwrap();
    let w = World::new();
    let mark = plant(&w);
    let c = w.copy("t");
    write(&c.folder, "notes.md", "agent\n");
    w.merge("t", &c).unwrap();
    assert_eq!(read_text(&w.user, "notes.md"), "agent\n");

    let c = w.copy("u");
    write(&c.folder, "src/a.ts", lines(&[(5, "agent")]));
    w.refused("u", &c, ProblemKind::Git, "filter.evil");
    assert!(!mark.exists());
    // Proof that the trap works at all.
    write(&w.user, "src/dead.ts", lines(&[]));
    sh_out(&w.user, &["add", "-A"]);
    assert!(mark.exists());
}

#[test]
fn a_commit_of_a_task_stops_at_a_file_that_needs_one() {
    let _shared = SETTINGS.read().unwrap();
    let w = World::new();
    let mark = plant(&w);
    let desk = Desk { key: "p".into(), top: w.user.clone() };
    let t = "task".to_string();
    w.git.sit(&desk, &t).unwrap();
    w.git.desk_look(&desk, Some(&t)).unwrap();
    let edit = |path: &str, text: &str| {
        let p = [path.to_string()];
        w.git.desk_begin(&desk, &t, "e", &p).unwrap();
        write(&w.user, path, text);
        w.git.desk_end(&desk, &t, "e", &p).unwrap();
    };
    edit("notes.md", "agent\n");
    let state = w.git.desk_draft(&desk, &t).unwrap().did.state;
    w.git.desk_commit(&desk, &t, &state, "notes", &[]).unwrap();
    for (path, text) in [("src/new.ts", "agent\n".to_string()), ("src/a.ts", lines(&[(5, "agent")]))] {
        edit(path, &text);
        let before = (sh(&w.user, &["rev-parse", "HEAD"]), read(&w.user, ".git/index"));
        let p = w.git.desk_draft(&desk, &t).err().unwrap();
        assert!(p.kind == ProblemKind::Git && p.text.contains("filter.evil"), "{p:?}");
        assert_eq!(before, (sh(&w.user, &["rev-parse", "HEAD"]), read(&w.user, ".git/index")));
    }
    assert!(!mark.exists(), "{}", fs::read_to_string(mark).unwrap());
}

/// Such as Git LFS after `git lfs install --local`: the repository says the same as the user.
#[test]
fn one_that_the_user_has_too_still_runs() {
    let _exclusive = SETTINGS.write().unwrap();
    let w = World::new();
    let (run, mark) = evil(&w);
    let settings = std::env::var("GIT_CONFIG_GLOBAL").unwrap();
    for at in [&["--file", settings.as_str()][..], &[]] {
        sh(&w.user, &[&["config"], at, &["filter.ours.clean", &run]].concat());
    }
    write(&w.user, ".git/info/attributes", "*.up filter=ours\n");
    let desk = Desk { key: "p".into(), top: w.user.clone() };
    let t = "task".to_string();
    w.git.sit(&desk, &t).unwrap();
    w.git.desk_look(&desk, Some(&t)).unwrap();
    let p = ["a.up".to_string()];
    w.git.desk_begin(&desk, &t, "e", &p).unwrap();
    write(&w.user, "a.up", "agent\n");
    w.git.desk_end(&desk, &t, "e", &p).unwrap();
    let state = w.git.desk_draft(&desk, &t).unwrap().did.state;
    w.git.desk_commit(&desk, &t, &state, "up", &[]).unwrap();
    assert!(mark.exists());
    assert_eq!(sh(&w.user, &["show", "HEAD:a.up"]), "AGENT");
    let _ = fs::remove_file(mark);
}
