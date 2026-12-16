//! A clone that is done, while a virus scanner still looks at its files.
#![cfg(windows)]

mod common;
use common::*;
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

/// Waits for a file of the clone and keeps it open for a while, as a scanner does.
fn scan(file: PathBuf, ms: u64) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        let began = Instant::now();
        loop {
            if let Ok(open) = std::fs::OpenOptions::new().read(true).share_mode(1 | 2).open(&file) {
                std::thread::sleep(Duration::from_millis(ms));
                return drop(open);
            }
            assert!(began.elapsed() < Duration::from_secs(60), "the clone never had this file");
            std::thread::yield_now();
        }
    })
}

fn bare(w: &World) -> (String, PathBuf) {
    let bare = w.dir.path().join("shop.git");
    sh(w.dir.path(), &["clone", "-q", "--bare", &w.user.to_string_lossy(), &bare.to_string_lossy()]);
    let into = w.dir.path().join("Projects");
    std::fs::create_dir(&into).unwrap();
    (bare.to_string_lossy().into_owned(), into)
}

fn half(into: &Path) -> PathBuf {
    into.join(".shop.savrion-clone")
}

#[test]
fn a_clone_waits_for_a_scanner() {
    let w = World::new();
    let (from, into) = bare(&w);
    let scanner = scan(half(&into).join("src/a.ts"), 4000);
    let folder = w.git.clone_into(&from, &into, &AtomicBool::new(false), |_, _| {}).unwrap();
    assert!(folder.join("src/a.ts").is_file());
    scanner.join().unwrap();
}

/// Longer than anybody waits. Then the next try is only the name, also when the place it came from is gone.
#[test]
fn a_clone_that_stays_open_is_kept_for_the_next_try() {
    let w = World::new();
    let (from, into) = bare(&w);
    let scanner = scan(half(&into).join("src/a.ts"), 13_000);
    let stop = AtomicBool::new(false);
    let mut heard = vec![];
    let again = w.git.clone_into(&from, &into, &stop, |what, _| heard.push(what)).unwrap_err();
    assert!(again.text.contains("All files are here"), "{again:?}");
    assert!(heard.last().unwrap().contains("another program"));
    assert!(half(&into).join("src/a.ts").is_file());
    scanner.join().unwrap();
    // Of another address nothing is taken over.
    std::fs::rename(&from, w.dir.path().join("away.git")).unwrap();
    let folder = w.git.clone_into(&from, &into, &stop, |_, _| {}).unwrap();
    assert!(folder.join("src/a.ts").is_file() && !folder.join(".git/savrion-done").exists());
    assert!(!half(&into).exists());
}
