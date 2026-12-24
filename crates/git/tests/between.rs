//! A merge gets its objects from Savrion's own folder. The settings of the project don't change from where or with what.

mod common;
use common::*;
use std::fs;
use std::path::Path;

/// A project with work of a task that is ready, the folder that the merge gets it from, and Git as the user types it there.
fn ready() -> (World, git::Copy, String) {
    let w = World::new();
    let c = w.copy("t");
    write(&c.folder, "src/b.ts", lines(&[(5, "agent")]));
    let from = w.dir.path().join("data").join("snaps").join("t").join("raw.git");
    assert!(from.is_dir());
    (w, c, from.to_string_lossy().into_owned())
}

fn commit_other(other: &Path) {
    write(other, "other.txt", "other\n");
    commit_all(other, "other");
}

fn merged(w: &World, c: &git::Copy) {
    w.merge("t", c).unwrap();
    assert_eq!(read_text(&w.user, "src/b.ts"), lines(&[(5, "agent")]));
}

#[test]
fn a_list_of_bundles_isnt_read() {
    let (w, c, from) = ready();
    let bundle = w.dir.path().join("other.bundle");
    let other = w.dir.path().join("other");
    fs::create_dir(&other).unwrap();
    sh(&other, &["init", "-q", "-b", "main"]);
    commit_other(&other);
    sh(&other, &["bundle", "create", "-q", &bundle.to_string_lossy(), "main"]);
    sh(&w.user, &["config", "fetch.bundleURI", &bundle.to_string_lossy()]);
    merged(&w, &c);
    let bundles = || sh(&w.user, &["for-each-ref", "refs/bundles"]);
    assert_eq!(bundles(), "");
    // Git as the user types it does read it.
    sh_out(&w.user, &["fetch", "-q", &from, "refs/heads/main"]);
    // The setting came in 2.40.
    let says = sh(&w.user, &["version"]);
    let mut numbers = says.split([' ', '.']).filter_map(|n| n.parse::<u32>().ok());
    let version = (numbers.next().unwrap(), numbers.next().unwrap());
    assert_eq!(bundles().is_empty(), version < (2, 40), "{says}");
}

#[test]
fn another_address_for_the_path_doesnt_count() {
    let (w, c, from) = ready();
    let short: String = from.chars().take(3).collect();
    let nowhere = w.dir.path().join("nowhere").to_string_lossy().into_owned();
    let reached = || sh_out(&w.user, &["ls-remote", &from]).status.success();
    assert!(reached());
    for start in [&short, &w.dir.path().to_string_lossy().into_owned()] {
        sh(&w.user, &["config", "--add", &format!("url.{nowhere}/.insteadOf"), start]);
    }
    assert!(!reached(), "the setting does nothing");
    merged(&w, &c);
}

#[test]
fn a_rule_or_a_remote_for_exactly_this_path_doesnt_count() {
    // On a Mac and Linux a path can't be the name of a remote: Git skips every name that begins with `/`.
    for name in if cfg!(windows) { vec!["url", "remote"] } else { vec!["url"] } {
        let (w, c, from) = ready();
        let other = w.dir.path().join("other");
        fs::create_dir(&other).unwrap();
        sh(&other, &["init", "-q", "-b", "elsewhere"]);
        commit_other(&other);
        let other = other.to_string_lossy().into_owned();
        match name {
            "url" => sh(&w.user, &["config", &format!("url.{other}.insteadOf"), &from]),
            _ => sh(&w.user, &["config", &format!("remote.{from}.url"), &other]),
        };
        let seen = sh(&w.user, &["ls-remote", &from]);
        assert!(seen.contains("refs/heads/elsewhere"), "the setting does nothing: {name}: {seen}");
        merged(&w, &c);
    }
}

/// Only on Windows can a path be the name of a remote: elsewhere Git skips every name that begins with `/`.
#[cfg(windows)]
#[test]
fn another_program_for_the_path_doesnt_start() {
    let (w, c, from) = ready();
    let place = |name: &str| w.dir.path().join(name).to_string_lossy().replace('\\', "/");
    fs::write(w.dir.path().join("other.sh"), format!("echo x >> \"{}\"\nexit 1\n", place("RAN"))).unwrap();
    let program = format!("sh \"{}\"", place("other.sh"));
    sh(&w.user, &["config", &format!("remote.{from}.url"), &from]);
    sh(&w.user, &["config", &format!("remote.{from}.uploadpack"), &program]);
    let ran = w.dir.path().join("RAN");
    sh_out(&w.user, &["fetch", "-q", &from, "refs/heads/main"]);
    assert!(ran.exists(), "the setting does nothing");
    fs::remove_file(&ran).unwrap();
    merged(&w, &c);
    assert!(!ran.exists());
}
