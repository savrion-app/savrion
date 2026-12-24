//! New projects: a clone of a repository on this computer (no network), and a new empty folder.

mod common;
use common::*;
use std::sync::atomic::AtomicBool;

/// `https://example.invalid/` leads to the folder with all test folders. All tests here begin with this, so nobody reads the
/// settings yet when that goes in.
fn world() -> World {
    own_settings();
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let file = std::env::var("GIT_CONFIG_GLOBAL").unwrap();
        let temp = std::env::temp_dir().to_string_lossy().replace('\\', "/");
        let rule = format!("[url \"{}/\"]\n\tinsteadOf = https://example.invalid/\n", temp.trim_end_matches('/'));
        let before = std::fs::read_to_string(&file).unwrap();
        std::fs::write(&file, before + &rule).unwrap();
    });
    World::new()
}

/// Nothing of a clone stays behind next to where it was going.
fn only(dir: &std::path::Path) -> Vec<String> {
    let mut names: Vec<String> =
        std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    names
}

#[test]
fn privacy_an_existing_folder_is_not_discarded_by_clone() {
    let w = world();
    let into = w.dir.path().join("Projects");
    let half = into.join(".missing.savrion-clone");
    write(&half, "important.txt", "keep this");
    let missing = w.dir.path().join("missing.git");
    let clone = w.git.clone_into(&missing.to_string_lossy(), &into, &AtomicBool::new(false), |_, _| {});
    assert!(clone.is_err());
    assert_eq!(read_text(&half, "important.txt"), "keep this");
}

#[test]
fn a_clone_is_whole_or_nothing() {
    let w = world();
    let bare = w.dir.path().join("shop.git");
    sh(w.dir.path(), &["clone", "-q", "--bare", &w.user.to_string_lossy(), &bare.to_string_lossy()]);
    let into = w.dir.path().join("Projects");
    std::fs::create_dir(&into).unwrap();
    let from = bare.to_string_lossy().into_owned();

    // Stopped: nothing is made.
    let stop = AtomicBool::new(true);
    let stopped = w.git.clone_into(&from, &into, &stop, |_, _| {});
    assert!(stopped.unwrap_err().text.contains("stopped"));
    assert_eq!(only(&into), Vec::<String>::new());

    // A place that isn't there: nothing is made, and Git's words are in the details.
    let go = AtomicBool::new(false);
    let missing = w.dir.path().join("nothing.git").to_string_lossy().into_owned();
    let failed = w.git.clone_into(&missing, &into, &go, |_, _| {}).unwrap_err();
    assert!(failed.detail.is_some(), "{failed:?}");
    assert_eq!(only(&into), Vec::<String>::new());

    // It works, with the user's files and history, and the project can be used at once.
    let mut heard = vec![];
    let folder = w.git.clone_into(&from, &into, &go, |phase, _| heard.push(phase)).unwrap();
    assert_eq!(folder, into.join("shop"));
    assert_eq!(only(&into), ["shop"]);
    assert!(folder.join("src/a.ts").is_file());
    assert_eq!(w.git.look(&folder).unwrap().base.as_deref(), Some("main"));
    assert!(heard.iter().all(|p| !p.is_empty()));

    // Never over a folder that is already there.
    let again = w.git.clone_into(&from, &into, &go, |_, _| {}).unwrap_err();
    assert!(again.text.contains("already there"), "{again:?}");
    assert_eq!(only(&into), ["shop"]);
}

#[test]
fn a_new_folder_gets_a_first_commit_only_when_asked() {
    let w = world();
    let into = w.dir.path().join("Projects");
    std::fs::create_dir(&into).unwrap();
    let plain = w.git.new_folder(&into, "notes", false).unwrap();
    let found = w.git.look(&plain).unwrap();
    assert!(found.git && found.base.is_none(), "{found:?}");
    let with = w.git.new_folder(&into, "shop", true).unwrap();
    let found = w.git.look(&with).unwrap();
    assert!(found.git && found.base.is_some(), "{found:?}");
    assert_eq!(sh(&with, &["log", "--format=%s"]), "First commit");
    for no in ["", "..", "a/b", "con:", "name."] {
        assert!(w.git.new_folder(&into, no, false).is_err(), "{no}");
    }
    assert!(w.git.new_folder(&into, "shop", false).unwrap_err().text.contains("already there"));
    assert_eq!(only(&into), ["notes", "shop"]);
}

#[test]
fn a_clone_runs_no_helper_and_reads_no_file_it_was_not_given() {
    let w = world();
    let marker = w.dir.path().join("ran");
    let into = w.dir.path().join("Projects");
    std::fs::create_dir(&into).unwrap();
    let go = AtomicBool::new(false);
    let m = marker.to_string_lossy().replace('\\', "/");
    for evil in [
        format!("ext::sh -c touch% {m}"),
        format!("ext::cmd /c type nul > {m}"),
        format!("--upload-pack=touch {m}"),
        format!("-u touch {m}"),
        "fd::0".to_string(),
    ] {
        let no = w.git.clone_into(&evil, &into, &go, |_, _| {}).unwrap_err();
        assert!(no.text.contains("isn't an address"), "{evil}: {no:?}");
    }
    assert!(!marker.exists());
    assert_eq!(only(&into), Vec::<String>::new());

    // The user's settings can't turn a web address into a local folder, and their filters don't run on the files.
    write(&w.user, ".gitattributes", "* filter=stops\n");
    commit_all(&w.user, "attributes");
    let bare = w.dir.path().join("shop.git");
    sh(w.dir.path(), &["clone", "-q", "--bare", &w.user.to_string_lossy(), &bare.to_string_lossy()]);
    // Without the protocol rule this would clone `<dir>/shop.git`, the same repository.
    let url = format!("https://example.invalid/{}/shop.git", w.dir.path().file_name().unwrap().to_string_lossy());
    assert_eq!(
        sh(&w.user, &["ls-remote", &url, "HEAD"]).split('\t').next(),
        Some(&*sh(&w.user, &["rev-parse", "HEAD"]))
    );
    let rewritten = w.git.clone_into(&url, &into, &go, |_, _| {});
    let typed = w.git.clone_into(&bare.to_string_lossy(), &into, &go, |_, _| {});
    let refused = rewritten.unwrap_err();
    assert!(refused.detail.as_deref().unwrap_or_default().contains("not allowed"), "{refused:?}");
    let folder = typed.unwrap();
    assert!(folder.join("src/a.ts").is_file());
    assert_eq!(only(&into), ["shop"]);
}

/// Such as a home folder that keeps its settings in Git, or a folder of projects that is a repository itself.
#[test]
fn a_clone_can_go_into_a_folder_that_has_git_itself() {
    let w = world();
    let bare = w.dir.path().join("shop.git");
    sh(w.dir.path(), &["clone", "-q", "--bare", &w.user.to_string_lossy(), &bare.to_string_lossy()]);
    let from = bare.to_string_lossy().into_owned();
    let [plain, own, broken] = ["plain", "own", "broken"].map(|f| w.dir.path().join(f));
    let part = own.join("work/projects");
    for dir in [&plain, &part, &broken.join(".git")] {
        std::fs::create_dir_all(dir).unwrap();
    }
    sh(&own, &["init", "-q", "-b", "home"]);
    write(&own, "dot.txt", "mine\n");
    commit_all(&own, "home");
    let before = visible(&own);
    for into in [&plain, &own, &part, &broken] {
        let go = AtomicBool::new(false);
        let folder =
            w.git.clone_into(&from, into, &go, |_, _| {}).unwrap_or_else(|p| panic!("{}: {p:?}", into.display()));
        assert_eq!(read_text(&folder, "src/a.ts"), lines(&[]), "{}", into.display());
        assert_eq!(sh(&folder, &["status", "--porcelain"]), "");
        assert_eq!(w.git.look(&folder).unwrap().base.as_deref(), Some("main"));
    }
    assert_eq!(sh(&own, &["rev-parse", "--abbrev-ref", "HEAD"]), "home");
    assert_eq!(read_text(&own, "dot.txt"), "mine\n");
    assert_eq!(before["dot.txt"], visible(&own)["dot.txt"]);
}
