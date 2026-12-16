//! Folders without Git: documents, or a repository without a commit.

mod common;
use common::*;
use protocol::ProblemKind::*;
use protocol::{FileState, Lines, Project};
use std::fs;
use std::path::Path;

fn id(s: &str) -> String {
    s.to_string()
}

#[test]
fn documents_come_through_byte_for_byte_and_nothing_is_added() {
    let w = World::documents();
    // None of these rules may change a byte here.
    write(&w.user, ".gitattributes", "* text=auto eol=crlf\n*.txt ident\n");
    write(&w.user, "~$Brief aan oma.docx", "Word is open");
    write(&w.user, ".env", "KEY=1");
    write(&w.user, "empty folder/.env", "KEY=1");
    let before = all(&w.user);
    let c = w.copy("t");
    for f in ["Brief aan oma.docx", "cijfers/2026.xlsx", "notes.txt", "unix.txt"] {
        assert_eq!(read(&c.folder, f), read(&w.user, f), "{f}");
    }
    assert!(!c.folder.join("~$Brief aan oma.docx").exists() && !c.folder.join(".env").exists());
    assert!(w.files("t", &c).is_empty());

    write(&c.folder, "Brief aan oma.docx", docx(50));
    write(&c.folder, "notes.txt", lines(&[(4, "new")]).replace('\n', "\r\n"));
    write(&c.folder, "unix.txt", "mixed\r\nlines\nhere\r");
    write(&c.folder, "nieuw/Verslag 文.docx", docx(51));
    write(&c.folder, "nieuw/~$Verslag 文.docx", "a lock");
    assert!(w.files("t", &c).iter().all(|f| !f.path.contains('~')));
    fs::remove_file(c.folder.join("nieuw/~$Verslag 文.docx")).unwrap();
    fs::remove_file(c.folder.join("cijfers/2026.xlsx")).unwrap();
    let files = w.files("t", &c);
    assert_eq!(files.len(), 5);
    assert!(files.iter().any(|f| f.path == "Brief aan oma.docx" && f.binary && f.state == FileState::Changed));
    assert!(files.iter().any(|f| f.path == "notes.txt" && (f.added, f.removed) == (1, 1)));
    w.git.can_merge(&w.project, &id("t"), &c.start, &w.seen("t", &c)).unwrap();
    assert_same(&before, &all(&w.user));

    let m = w.merge("t", &c).unwrap();
    assert_eq!(w.git.repair(&w.project, &id("t")).unwrap(), git::Repaired::Finished(m.clone()));
    assert_eq!((m.into.as_str(), m.lines.files), ("Mijn projéct 文件", 5));
    let mut now = all(&w.user);
    assert!(!now.keys().any(|k| k.starts_with(".git/")), "no .git in the user's folder");
    assert_eq!(read(&w.user, "Brief aan oma.docx"), docx(50));
    assert_eq!(read(&w.user, "nieuw/Verslag 文.docx"), docx(51));
    assert_eq!(read(&w.user, "unix.txt"), b"mixed\r\nlines\nhere\r");
    assert!(!w.user.join("cijfers").exists(), "a folder that became empty goes too, as with Git");
    for f in ["~$Brief aan oma.docx", ".env", "empty folder/", "empty folder/.env"] {
        now.remove(f).unwrap();
    }
    let mut copy = visible(&c.folder);
    copy.remove("cijfers/");
    assert_same_bytes(&copy, &now);
    w.refused("t", &c, Other, "already there");

    assert_eq!(w.git.repair(&w.project, &id("t")).unwrap(), git::Repaired::PutBack, "can_merge forgets it");

    // The next task starts from the new state.
    let c = w.copy("u");
    assert_eq!(read(&c.folder, "Brief aan oma.docx"), docx(50));
}

#[test]
fn restoring_works_on_documents_too() {
    let w = World::documents();
    let c = w.copy("t");
    let before = visible(&c.folder);
    write(&c.folder, "Brief aan oma.docx", "broken by the agent");
    fs::remove_file(c.folder.join("notes.txt")).unwrap();
    w.git.restore(&id("t"), &c.start).unwrap();
    assert_same_bytes(&before, &visible(&c.folder));
}

#[test]
fn what_the_user_changed_meanwhile_is_never_lost() {
    let w = World::documents();
    let c = w.copy("t");
    write(&c.folder, "Brief aan oma.docx", docx(50));
    write(&c.folder, "notes.txt", "task");
    write(&c.folder, "new.txt", "task");
    write(&w.user, "Brief aan oma.docx", docx(60));
    w.refused("t", &c, FolderBusy, "Brief aan oma.docx");
    write(&w.user, "Brief aan oma.docx", docx(1));
    write(&w.user, "new.txt", "user");
    w.refused("t", &c, FolderBusy, "new.txt");
    fs::remove_file(w.user.join("new.txt")).unwrap();
    fs::remove_file(w.user.join("notes.txt")).unwrap();
    w.refused("t", &c, FolderBusy, "notes.txt");
    write(&w.user, "notes.txt", lines(&[]).replace('\n', "\r\n"));
    // Something we never look at, such as a temporary file of Word, stands in the way.
    write(&c.folder, "sub/a.txt", "task");
    write(&w.user, "sub", "user");
    w.refused("t", &c, MergeConflict, "files: sub.");
    fs::remove_file(w.user.join("sub")).unwrap();
    // Work in other files is fine.
    write(&w.user, "cijfers/2026.xlsx", docx(77));
    write(&w.user, "mine.txt", "mine");
    w.merge("t", &c).unwrap();
    assert_eq!((read(&w.user, "cijfers/2026.xlsx"), read_text(&w.user, "mine.txt")), (docx(77), id("mine")));
    assert_eq!((read(&w.user, "Brief aan oma.docx"), read_text(&w.user, "notes.txt")), (docx(50), id("task")));
}

#[test]
fn two_tasks_in_the_same_folder() {
    let w = World::documents();
    let (a, b, c) = (w.copy("a"), w.copy("b"), w.copy("c"));
    write(&a.folder, "unix.txt", lines(&[(3, "A")]));
    write(&b.folder, "unix.txt", lines(&[(30, "B")]));
    write(&a.folder, "cijfers/2026.xlsx", docx(5));
    write(&c.folder, "cijfers/2026.xlsx", docx(6));
    w.merge("a", &a).unwrap();
    w.merge("b", &b).unwrap();
    assert_eq!(read_text(&w.user, "unix.txt"), lines(&[(3, "A"), (30, "B")]));
    w.refused("c", &c, MergeConflict, "cijfers/2026.xlsx");
    // After the merge of a the user writes in it too.
    let d = w.copy("d");
    write(&d.folder, "unix.txt", "D");
    write(&w.user, "unix.txt", "user");
    w.refused("d", &d, FolderBusy, "unix.txt");
}

#[test]
#[cfg(windows)]
fn a_file_that_word_has_open_stops_it() {
    use std::os::windows::fs::OpenOptionsExt;
    let w = World::documents();
    let c = w.copy("t");
    write(&c.folder, "Brief aan oma.docx", docx(50));
    write(&c.folder, "notes.txt", "task");
    write(&c.folder, "new.txt", "task");
    // As Word does it: others may read, and not write or delete.
    let word =
        fs::OpenOptions::new().read(true).write(true).share_mode(1).open(w.user.join("Brief aan oma.docx")).unwrap();
    w.refused("t", &c, FolderBusy, "Brief aan oma.docx");
    drop(word);
    // Even when others may not read it. The user changed it, so we have to.
    write(&w.user, "cijfers/2026.xlsx", docx(70));
    let other = fs::OpenOptions::new().read(true).share_mode(0).open(w.user.join("cijfers/2026.xlsx")).unwrap();
    let p = w.merge("t", &c).unwrap_err();
    assert!(p.kind == FolderBusy && p.text.contains("cijfers/2026.xlsx"), "{p:?}");
    drop(other);
    write(&w.user, "cijfers/2026.xlsx", docx(2));
    // Deleting it isn't possible either.
    fs::remove_file(c.folder.join("cijfers/2026.xlsx")).unwrap();
    let word = fs::OpenOptions::new().read(true).share_mode(1).open(w.user.join("cijfers/2026.xlsx")).unwrap();
    w.refused("t", &c, FolderBusy, "cijfers/2026.xlsx");
    drop(word);
    let mut p = fs::metadata(w.user.join("notes.txt")).unwrap().permissions();
    p.set_readonly(true);
    fs::set_permissions(w.user.join("notes.txt"), p.clone()).unwrap();
    w.refused("t", &c, FolderBusy, "notes.txt");
    #[allow(clippy::permissions_set_readonly_false)]
    p.set_readonly(false);
    fs::set_permissions(w.user.join("notes.txt"), p).unwrap();
    w.merge("t", &c).unwrap();
}

#[test]
fn names_that_change_only_in_capitals_or_from_file_to_folder() {
    let w = World::documents();
    let c = w.copy("t");
    fs::rename(c.folder.join("notes.txt"), c.folder.join("Notes.txt")).unwrap();
    fs::remove_file(c.folder.join("unix.txt")).unwrap();
    write(&c.folder, "unix.txt/inside.txt", "x");
    w.merge("t", &c).unwrap();
    assert_same_bytes(&visible(&c.folder), &all(&w.user));
}

#[test]
fn a_folder_with_our_own_files_in_it_is_refused() {
    let w = World::documents();
    let project = Project { folder: w.dir.path().to_string_lossy().into_owned(), ..w.project.clone() };
    assert!(w.git.copy(&project, &id("t")).unwrap_err().text.contains("smaller folder"));
}

#[test]
fn a_repository_without_a_commit() {
    let w = World::empty();
    sh(&w.user, &["init", "-q"]);
    write(&w.user, "a.txt", "1\n");
    write(&w.user, "b.txt", "1\n");
    sh(&w.user, &["add", "a.txt"]);
    let before = all(&w.user);
    let c = w.copy("t");
    write(&c.folder, "a.txt", "2\n");
    assert_same(&before, &all(&w.user));
    assert_eq!(w.merge("t", &c).unwrap().lines, Lines { files: 1, added: 1, removed: 1 });
    assert_eq!(read_text(&w.user, "a.txt"), "2\n");
    assert_eq!(sh(&w.user, &["status", "--porcelain"]), "AM a.txt\n?? b.txt");
}

#[test]
fn links_in_the_folder_of_the_user_are_left_alone() {
    let w = World::documents();
    let private = w.dir.path().join("private");
    write(&private, "diary.txt", "secret");
    junction(&w.user.join("link"), &private);
    let before = all(&private);
    let c = w.copy("t");
    assert!(!c.folder.join("link").exists());
    write(&c.folder, "link/diary.txt", "written through the link");
    w.refused("t", &c, FolderBusy, "link");
    assert_same(&before, &all(&private));
}

#[test]
fn killed_in_the_middle_of_a_merge() {
    let w = World::documents();
    for i in 0..300 {
        write(&w.user, &format!("lib/{}/f{i}.docx", i % 20), docx(i as u8));
    }
    let c = w.copy("t");
    for i in 0..300 {
        match i % 4 {
            0 => fs::remove_file(c.folder.join(format!("lib/{}/f{i}.docx", i % 20))).unwrap(),
            1 => write(&c.folder, &format!("added/{}/f{i}.docx", i % 7), docx(i as u8 ^ 99)),
            _ => write(&c.folder, &format!("lib/{}/f{i}.docx", i % 20), docx(i as u8 ^ 98)),
        }
    }
    fs::remove_file(c.folder.join("notes.txt")).unwrap();
    write(&c.folder, "Notes.txt", "other capitals and other text");
    write(&c.folder, "Brief aan oma.docx", docx(9).repeat(400));
    write(&w.user, "mine.txt", "mine");
    let before = all(&w.user);
    let journal = w.dir.path().join("data/journal/p");
    let (mut half, mut done) = (0, 0);
    for round in 0..24u64 {
        let mut k = child("child_merges", w.dir.path()).env("SAVRION_START", &c.start).spawn().unwrap();
        while !journal.exists() && k.try_wait().unwrap().is_none() {
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        if round < 20 {
            // Deletions come first. Once an addition appears the merge has changed real files,
            // even on a slow disk. Pick a different addition each time.
            let i = 4 * round + 1;
            let added = w.user.join(format!("added/{}/f{i}.docx", i % 7));
            while !added.exists() && k.try_wait().unwrap().is_none() {
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
        } else {
            // Also try to catch the last writes and the change of the branch.
            std::thread::sleep(std::time::Duration::from_millis(round * 20));
        }
        let _ = k.kill();
        k.wait().unwrap();
        half += u32::from(journal.exists() && bytes(&all(&w.user)) != bytes(&before));
        let repaired = w.git.repair(&w.project, &id("t")).unwrap();
        assert!(!journal.exists());
        let finished = read(&w.user, "Brief aan oma.docx").len() > 1_000_000;
        assert_eq!(matches!(repaired, git::Repaired::Finished(_)), finished);
        if finished {
            done += 1;
            let mut now = all(&w.user);
            assert_eq!(now.remove("mine.txt").unwrap().0, b"mine");
            // The agent leaves an empty folder where it deleted the last file. The merge takes it away.
            let mut copy = visible(&c.folder);
            copy.retain(|name, _| !name.ends_with('/') || now.contains_key(name));
            assert_same_bytes(&copy, &now);
            break;
        }
        // The times too, so no program thinks that something changed.
        let files = |a: All| -> All { a.into_iter().filter(|(n, _)| !n.ends_with('/')).collect() };
        assert_same(&files(before.clone()), &files(all(&w.user)));
        assert_same_bytes(&before, &all(&w.user));
    }
    println!("left half done and put back: {half}. Finished: {done}");
    assert!(half >= 20, "too few kills in the middle: {half}");
    if done == 0 {
        w.merge("t", &c).unwrap();
    }
}

#[test]
#[ignore = "only runs as a child of the test above"]
fn child_merges() {
    let dir = std::env::var("SAVRION_DIR").unwrap();
    let git = git::Git::new(Path::new(&dir).join("data")).unwrap();
    let project = Project {
        id: id("p"),
        name: id("P"),
        folder: Path::new(&dir).join("Mijn projéct 文件").to_string_lossy().into_owned(),
        base: None,
        tasks: 0,
        used: String::new(),
        works: None,
    };
    let start = std::env::var("SAVRION_START").unwrap();
    let seen = git.files(&id("t"), &start).unwrap().1;
    git.merge(&project, &id("t"), &start, &seen, "by the child").unwrap();
}
