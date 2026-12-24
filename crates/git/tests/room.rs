//! What the user has in a folder stays. For a merge, see also `merging.rs`.

mod common;
use common::*;
use git::{Copy, Onto};
use protocol::{Problem, ProblemKind};
use std::fs;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

fn id() -> String {
    "t".to_string()
}

/// A project with a folder, and a copy of it.
fn with_folder() -> (World, Copy) {
    let w = World::new();
    write(&w.user, "place/a.txt", "a\n");
    write(&w.user, "place/deep/b.txt", "b\n");
    commit_all(&w.user, "a folder");
    let c = w.copy("t");
    (w, c)
}

fn to_file(top: &std::path::Path) {
    fs::remove_dir_all(top.join("place")).unwrap();
    write(top, "place", "a file\n");
}

/// It says which folder, and nothing changes, as long as something of its own is in there. Then it goes on.
fn only_with_room<T>(w: &World, c: &Copy, go: impl Fn() -> Result<T, Problem>) -> T {
    let far = w.dir.path().join("far");
    write(&far, "in/p.txt", "precious\n");
    let refused = || {
        let before = all(&c.folder);
        let p = go().err().unwrap();
        assert!(p.kind == ProblemKind::FolderBusy && p.text.ends_with(": place."), "{p:?}");
        assert_same_bytes(&before, &all(&c.folder));
        assert_eq!(read_text(&far, "in/p.txt"), "precious\n");
    };
    for own in ["place/.env", "place/deep/.env"] {
        write(&c.folder, own, "KEY=mine\n");
        refused();
        fs::remove_file(c.folder.join(own)).unwrap();
    }
    let link = c.folder.join("place/x.local");
    junction(&link, &far);
    refused();
    computer::unlink_folder(&link).unwrap();
    fs::create_dir_all(c.folder.join("place/empty/too")).unwrap();
    let done = go().unwrap_or_else(|p| panic!("{p:?}"));
    assert_eq!(read_text(&c.folder, "place"), "a file\n");
    done
}

#[test]
fn going_back_to_a_snapshot() {
    let (w, c) = with_folder();
    let folder = w.git.snapshot(&id()).unwrap();
    to_file(&c.folder);
    let file = w.git.snapshot(&id()).unwrap();
    w.git.restore(&id(), &folder).unwrap();
    only_with_room(&w, &c, || w.git.restore(&id(), &file));
    w.git.restore(&id(), &folder).unwrap();
    assert_eq!(read_text(&c.folder, "place/deep/b.txt"), "b\n");
    let some = ["place", "place/a.txt", "place/deep/b.txt"].map(String::from);
    only_with_room(&w, &c, || w.git.restore_some(&id(), &file, &some));
}

#[test]
fn solving_and_taking_it_back() {
    let (w, c) = with_folder();
    write(&c.folder, "src/a.ts", lines(&[(5, "TASK")]));
    to_file(&w.user);
    write(&w.user, "src/a.ts", lines(&[(5, "USER")]));
    commit_all(&w.user, "a file");
    let fitted = only_with_room(&w, &c, || {
        // One that was refused leaves nothing to take back.
        assert!(!w.git.can_solve_back(&id()).unwrap());
        w.git.solve(&w.project, &id(), &c.start, &Onto::Base)
    });
    assert_eq!(fitted.files.iter().map(|f| f.path.as_str()).collect::<Vec<_>>(), ["src/a.ts"]);
    assert!(w.git.solve_back(&id()).unwrap().is_some());
    assert_eq!(read_text(&c.folder, "place/a.txt"), "a\n");
    assert_eq!(read_text(&c.folder, "src/a.ts"), lines(&[(5, "TASK")]));

    // The other way around: the task had the file, and meanwhile it's a folder.
    let w = World::new();
    write(&w.user, "place", "a file\n");
    commit_all(&w.user, "a file");
    let c = w.copy("t");
    write(&c.folder, "src/a.ts", lines(&[(5, "TASK")]));
    write(&w.user, "src/a.ts", lines(&[(5, "USER")]));
    commit_all(&w.user, "the same line");
    w.git.solve(&w.project, &id(), &c.start, &Onto::Base).unwrap();
    fs::remove_file(c.folder.join("place")).unwrap();
    write(&c.folder, "place/deep/b.txt", "b\n");
    let start = only_with_room(&w, &c, || w.git.solve_back(&id()));
    assert_eq!(start, Some(c.start.clone()));
    assert!(!w.git.can_solve_back(&id()).unwrap());
}

#[test]
fn going_on_after_a_merge() {
    let (w, c) = with_folder();
    write(&c.folder, "src/a.ts", lines(&[(5, "TASK")]));
    w.merge("t", &c).unwrap();
    to_file(&w.user);
    commit_all(&w.user, "a file");
    let r = only_with_room(&w, &c, || w.git.renew(&w.project, &id()));
    assert!(r.newest);
}

/// Also what is new there.
#[test]
fn what_is_new_in_a_folder_stays() {
    let (w, c) = with_folder();
    to_file(&c.folder);
    let (journal, own) = (w.dir.path().join("data/journal/p"), w.user.join("place/.env"));
    let tip = sh(&w.user, &["rev-parse", "HEAD"]);
    let over = AtomicBool::new(false);
    let p = std::thread::scope(|s| {
        s.spawn(|| {
            while !journal.exists() && !over.load(Relaxed) {
                std::thread::yield_now();
            }
            fs::write(&own, "KEY=mine\n")
        });
        let p = w.merge("t", &c);
        over.store(true, Relaxed);
        p.err().unwrap()
    });
    assert!(p.kind == ProblemKind::FolderBusy && p.text.contains("something of your own"), "{p:?}");
    assert_eq!(fs::read_to_string(&own).unwrap(), "KEY=mine\n");
    assert_eq!(read_text(&w.user, "place/a.txt"), "a\n");
    assert_eq!((sh(&w.user, &["rev-parse", "HEAD"]), sh(&w.user, &["status", "--porcelain"])), (tip, String::new()));
    assert!(!journal.exists());
    fs::remove_file(&own).unwrap();
    w.merge("t", &c).unwrap();
    assert_eq!(read_text(&w.user, "place"), "a file\n");
}
