//! What a clone doesn't bring along: large files that are kept elsewhere, and other repositories inside it.

mod common;
use common::*;
use std::sync::atomic::AtomicBool;

const POINTER: &str = "version https://git-lfs.github.com/spec/v1\noid sha256:4d7a\nsize 12345\n";

#[test]
fn placeholders_and_empty_repositories_are_counted_with_their_place() {
    let w = World::new();
    assert_eq!(w.git.extras(&w.project).map(|e| (e.large, e.inside, e.from.len())).unwrap(), (0, 0, 0));

    sh(&w.user, &["remote", "add", "origin", "https://me:secret@git.example/tide/app.git"]);
    write(&w.user, ".gitattributes", "*.psd filter=lfs\n");
    write(&w.user, "art/big.psd", POINTER);
    write(&w.user, "art/here already.psd", "the real one");
    write(&w.user, "notes.txt", POINTER);
    write(
        &w.user,
        ".gitmodules",
        "[submodule \"lib\"]\n\tpath = lib\n\turl = ../lib.git\n[include]\n\tpath = art/evil\n",
    );
    write(&w.user, "art/evil", "[submodule \"x\"]\n\turl = https://evil.example/x/y\n");
    sh(&w.user, &["add", "-A"]);
    let head = sh(&w.user, &["rev-parse", "HEAD"]);
    sh(&w.user, &["update-index", "--add", "--cacheinfo", &format!("160000,{head},lib")]);
    sh(&w.user, &["commit", "-q", "-m", "extras"]);
    let lacks = w.git.extras(&w.project).unwrap();
    assert_eq!((lacks.large, lacks.inside), (1, 1));
    assert_eq!(
        lacks.from,
        ["git.example/tide/app", "git.example/tide/lib"],
        "no password, and nothing from an include"
    );

    // There now, so nothing lacks of that.
    write(&w.user, "lib/a.txt", "x");
    assert_eq!(w.git.extras(&w.project).unwrap().inside, 0);
}

/// A repository can't make us fetch from this computer, or start a program.
#[test]
fn only_places_on_the_internet_are_fetched_from() {
    let w = World::new();
    let other = w.dir.path().join("other.git");
    sh(w.dir.path(), &["clone", "-q", "--bare", &w.user.to_string_lossy(), &other.to_string_lossy()]);
    let head = sh(&w.user, &["rev-parse", "HEAD"]);
    let made = w.dir.path().join("made");
    for url in [other.to_string_lossy().replace('\\', "/"), format!("ext::sh -c \"touch {}\"", made.display())] {
        let url = url.replace('\\', "/").replace('"', "\\\"");
        write(&w.user, ".gitmodules", format!("[submodule \"lib\"]\n\tpath = lib\n\turl = \"{url}\"\n"));
        sh(&w.user, &["update-index", "--add", "--cacheinfo", &format!("160000,{head},lib")]);
        commit_all(&w.user, "extras");
        sh(&w.user, &["update-index", "--add", "--cacheinfo", &format!("160000,{head},lib")]);
        assert_eq!(w.git.extras(&w.project).unwrap().inside, 1);
        let mut heard = vec![];
        let got = w.git.get_extras(&w.project, &AtomicBool::new(false), |what, _| heard.push(what));
        assert!(got.is_err(), "{got:?}");
        assert!(!heard.is_empty() && !w.user.join("lib/src").exists() && !made.exists());
        let _ = std::fs::remove_dir_all(w.user.join(".git/modules"));
        let _ = std::fs::remove_dir_all(w.user.join("lib"));
        let _ = sh_out(&w.user, &["config", "--remove-section", "submodule.lib"]);
    }
}
