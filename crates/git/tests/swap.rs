//! Taking an Undo in a copy back: exactly what was there, and nothing that came after it is lost.

mod common;

use common::*;
use git::{Copy, Swap};
use protocol::Undo;
use std::fs;

fn id(s: &str) -> String {
    s.to_string()
}

/// A copy in which an agent changed, made, removed and renamed files, and then its Undo. Gives the moment before that Undo, the
/// one after it, and what the Undo put back.
fn undone(w: &World) -> (Copy, String, String, Undo) {
    write(&w.user, "keep.txt", lines(&[]));
    write(&w.user, "old name.txt", lines(&[(3, "this one gets another name")]));
    write(&w.user, "gone.txt", "it was here\r\n");
    commit_all(&w.user, "more");
    let c = w.copy("t");
    write(&c.folder, "keep.txt", lines(&[(5, "changed")]));
    write(&c.folder, "new/deep/file.bin", docx(3));
    write(&c.folder, "made.txt", "made\r\nby the agent\n");
    fs::remove_file(c.folder.join("gone.txt")).unwrap();
    fs::rename(c.folder.join("old name.txt"), c.folder.join("new name.txt")).unwrap();
    let before = w.git.mark(&id("t")).unwrap();
    let undo = undo(w, &before, &c.start, false);
    let after = w.git.snapshot(&id("t")).unwrap();
    (c, before, after, undo)
}

fn undo(w: &World, before: &str, to: &str, again: bool) -> Undo {
    w.git.swap(&id("t"), Swap { was: before, goal: to, again, ..Swap::default() }, false).unwrap()
}

fn take_back(w: &World, before: &str, after: &str, did: &Undo, look: bool) -> Undo {
    let how = Swap { was: after, goal: before, back: Some(&did.back), ..Swap::default() };
    w.git.swap(&id("t"), how, look).unwrap()
}

fn left(u: &Undo) -> Vec<&str> {
    u.left.iter().map(|l| l.path.as_str()).collect()
}

#[test]
fn an_undo_taken_back_gives_every_byte() {
    let w = World::new();
    let (c, before, after, did) = undone(&w);
    let clean = w.copy("clean");
    assert_same_bytes(&visible(&clean.folder), &visible(&c.folder));
    assert_eq!(did.back, ["gone.txt", "keep.txt", "made.txt", "new name.txt", "new/deep/file.bin"]);

    // Looking changes nothing.
    let look = take_back(&w, &before, &after, &did, true);
    assert_same_bytes(&visible(&clean.folder), &visible(&c.folder));
    let back = take_back(&w, &before, &after, &did, false);
    assert_eq!((&look, &back.back), (&back, &did.back));
    assert!(back.left.is_empty());
    assert_eq!(read(&c.folder, "made.txt"), b"made\r\nby the agent\n");
    assert_eq!(read(&c.folder, "new/deep/file.bin"), docx(3));
    assert_eq!(read_text(&c.folder, "keep.txt"), lines(&[(5, "changed")]));
    assert!(c.folder.join("new name.txt").exists() && !c.folder.join("old name.txt").exists());
    assert!(!c.folder.join("gone.txt").exists());

    // A second time there is nothing left to do, and nothing is said to be in the way.
    let once_more = take_back(&w, &before, &after, &did, false);
    assert!(once_more.left.is_empty(), "{once_more:?}");
}

#[test]
fn what_changed_since_the_undo_stays() {
    let w = World::new();
    let (c, before, after, did) = undone(&w);
    write(&c.folder, "keep.txt", "my own words");
    write(&c.folder, "old name.txt", "and these");
    // Something else has the name of a file that would come back, and of a folder.
    write(&c.folder, "made.txt", "another one");
    write(&c.folder, "new", "a file");
    write(&c.folder, "unrelated.txt", "mine");
    let back = take_back(&w, &before, &after, &did, false);
    assert_eq!(left(&back), ["keep.txt", "made.txt", "new name.txt", "new/deep/file.bin"]);
    assert_eq!(back.back, ["gone.txt"]);
    assert_eq!(read_text(&c.folder, "keep.txt"), "my own words");
    assert_eq!(read_text(&c.folder, "old name.txt"), "and these");
    assert!(!c.folder.join("new name.txt").exists(), "not both of them");
    assert_eq!(read_text(&c.folder, "made.txt"), "another one");
    assert_eq!(read_text(&c.folder, "new"), "a file");
    assert_eq!(read_text(&c.folder, "unrelated.txt"), "mine");
    assert!(!c.folder.join("gone.txt").exists());
}

#[test]
fn files_that_git_leaves_out_are_never_written_over() {
    let w = World::new();
    write(&w.user, "out.txt", "it was in the project");
    commit_all(&w.user, "more");
    let c = w.copy("t");
    // The agent leaves these out from now on. One it removed, one the user has there, and one is the agent's.
    let rules = String::from_utf8(read(&w.user, ".gitignore")).unwrap_or_default();
    write(&c.folder, ".gitignore", format!("{rules}\nout.txt\nmine.txt\n"));
    fs::remove_file(c.folder.join("out.txt")).unwrap();
    write(&c.folder, "mine.txt", "never in Git");
    write(&c.folder, "late.local", "from the agent, in no list");
    let before = w.git.mark(&id("t")).unwrap();
    let did = undo(&w, &before, &c.start, false);
    let after = w.git.snapshot(&id("t")).unwrap();
    assert_eq!(read_text(&c.folder, "out.txt"), "it was in the project");
    assert_eq!(read_text(&c.folder, "mine.txt"), "never in Git");
    let back = take_back(&w, &before, &after, &did, false);
    assert!(back.left.is_empty(), "{back:?}");
    assert!(!c.folder.join("out.txt").exists(), "gone again, also with the new .gitignore");
    assert_eq!(read_text(&c.folder, "mine.txt"), "never in Git");
    assert_eq!(read_text(&c.folder, "late.local"), "from the agent, in no list");
}

#[test]
fn a_file_that_git_does_not_show_is_in_the_way_too() {
    let w = World::new();
    let c = w.copy("t");
    let start = c.start.clone();
    // What the agent made stands in Git because its rules let it through.
    write(&c.folder, ".gitignore", "");
    write(&c.folder, "cache.local", "of the agent");
    let before = w.git.mark(&id("t")).unwrap();
    let did = undo(&w, &before, &start, false);
    let after = w.git.snapshot(&id("t")).unwrap();
    // That name is left out again, so no list shows what the user has there now.
    write(&c.folder, "cache.local", "of the user");
    let back = take_back(&w, &before, &after, &did, false);
    assert_eq!(read_text(&c.folder, "cache.local"), "of the user");
    assert_eq!(left(&back), ["cache.local"]);
}

#[test]
fn an_undo_that_was_cut_off_is_finished_and_can_be_taken_back() {
    let w = World::new();
    write(&w.user, "keep.txt", lines(&[]));
    write(&w.user, "long.txt", lines(&[(1, "long")]));
    write(&w.user, "not yet.txt", "before");
    write(&w.user, "gone.txt", "it was here");
    write(&w.user, "yours.txt", "before");
    commit_all(&w.user, "more");
    let c = w.copy("t");
    let start = visible(&c.folder);
    for f in ["keep.txt", "long.txt", "not yet.txt", "yours.txt"] {
        write(&c.folder, f, format!("{f} of the agent"));
    }
    fs::remove_file(c.folder.join("gone.txt")).unwrap();
    write(&c.folder, "made.txt", "made");
    let there = visible(&c.folder);
    let before = w.git.mark(&id("t")).unwrap();
    // The power went: one is done, one is cut off, one is gone and has to come, and some still wait.
    write(&c.folder, "keep.txt", lines(&[]));
    write(&c.folder, "long.txt", &lines(&[(1, "long")])[..20]);
    // And before Savrion opened again, the user wrote in one.
    write(&c.folder, "yours.txt", "from after the crash");
    let did = undo(&w, &before, &c.start, true);
    assert_eq!(left(&did), ["yours.txt"]);
    assert_eq!(read_text(&c.folder, "yours.txt"), "from after the crash");
    write(&c.folder, "yours.txt", "before");
    assert_same_bytes(&start, &visible(&c.folder));
    let after = w.git.snapshot(&id("t")).unwrap();
    // It says all that it put back, also what was done before the crash.
    assert_eq!(did.back, ["gone.txt", "keep.txt", "long.txt", "made.txt", "not yet.txt"]);
    write(&c.folder, "yours.txt", "yours.txt of the agent");
    take_back(&w, &before, &after, &did, false);
    assert_same_bytes(&there, &visible(&c.folder));
}

#[test]
fn a_folder_and_a_file_change_places_and_back() {
    let w = World::new();
    let c = w.copy("t");
    fs::remove_dir_all(c.folder.join("src")).unwrap();
    write(&c.folder, "src", "now a file");
    let before = w.git.mark(&id("t")).unwrap();
    let there = visible(&c.folder);
    let did = undo(&w, &before, &c.start, false);
    let after = w.git.snapshot(&id("t")).unwrap();
    // Left out by Git, so it is in no snapshot. The folder can't go then, and nothing of it does.
    write(&c.folder, "src/notes.local", "mine");
    let back = take_back(&w, &before, &after, &did, false);
    assert!(back.back.is_empty() && !back.left.is_empty(), "{back:?}");
    assert_eq!(read_text(&c.folder, "src/notes.local"), "mine");
    assert!(c.folder.join("src/a.ts").exists());
    fs::remove_file(c.folder.join("src/notes.local")).unwrap();
    take_back(&w, &before, &after, &did, false);
    assert_same_bytes(&there, &visible(&c.folder));
}

#[test]
fn a_mark_is_its_own_moment() {
    let w = World::new();
    w.copy("t");
    let one = w.git.snapshot(&id("t")).unwrap();
    let (two, three) = (w.git.mark(&id("t")).unwrap(), w.git.mark(&id("t")).unwrap());
    assert!(one != two && two != three && one != three);
}
