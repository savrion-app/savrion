//! Files of the user that Git doesn't have: which ones there are, and that they never leave the copy of a task.

mod common;
use common::*;
use std::fs;

#[test]
fn the_files_a_copy_lacks_are_named() {
    let w = World::new();
    write(&w.user, ".env", "KEY=secret");
    write(&w.user, "apps/web/.env.development", "A=1");
    write(&w.user, "config.local", "x");
    write(&w.user, "build/out.js", "in a folder that is ignored as a whole");
    write(&w.user, "build/.env", "in there too");
    write(&w.user, "new.ts", "new, and not ignored");
    write(&w.user, "node_modules/a/.env", "of a package");
    let names = |w: &World| -> Vec<String> { w.git.loose(&w.project).unwrap().into_iter().map(|l| l.path).collect() };
    assert_eq!(names(&w), [".env", "apps/web/.env.development", "config.local"]);

    // Tracked, so every copy has it already.
    sh(&w.user, &["add", "-f", ".env"]);
    commit_all(&w.user, "with .env");
    assert_eq!(names(&w), ["config.local"]);

    let w = World::documents();
    write(&w.user, ".env", "KEY=secret");
    assert_eq!(names(&w), [".env"]);
}

#[test]
fn a_file_of_the_user_is_never_in_a_snapshot_or_a_merge() {
    let w = World::new();
    let task = "t".to_string();
    let c = w.git.copy(&w.project, &task).unwrap();
    w.git.keep_out(&task, &["config.local".into(), "keys/Service.json".into()]).unwrap();
    write(&c.folder, "config.local", "the key");
    write(&c.folder, "keys/service.json", "the other key");
    // The agent changes the rules of Git, and something real.
    write(&c.folder, ".gitignore", "");
    write(&c.folder, "src/a.ts", "changed");
    write(&c.folder, "keys/readme.md", "fine");
    let (files, seen) = w.git.files(&task, &c.start).unwrap();
    let mut names: Vec<&str> = files.iter().map(|f| f.path.as_str()).collect();
    names.sort_unstable();
    // Even a copy on a case-sensitive disk keeps every spelling of the user's file private.
    assert_eq!(names, [".gitignore", "keys/readme.md", "src/a.ts"]);

    let snapshot = w.git.snapshot(&task).unwrap();
    w.git.restore(&task, &c.start).unwrap();
    assert_eq!(read_text(&c.folder, "config.local"), "the key");
    w.git.restore(&task, &snapshot).unwrap();
    w.git.merge(&w.project, &task, &c.start, &seen, "work").unwrap();
    assert!(!w.user.join("config.local").exists());
    assert!(!w.user.join("keys/service.json").exists());
    assert_eq!(read_text(&c.folder, "keys/service.json"), "the other key");
    assert!(!sh(&w.user, &["ls-files"]).contains("local"));
    assert_eq!(fs::read_to_string(c.folder.join("config.local")).unwrap(), "the key");
}
