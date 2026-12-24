//! The names behind `@`.
mod common;

use common::*;
use protocol::WorksIn;
use std::time::Instant;

fn names(w: &World) -> Vec<String> {
    let mut all = w.git.names(&"t".to_string()).unwrap().all;
    all.sort();
    all
}

#[test]
fn the_files_of_a_copy_as_they_are_now() {
    let mut w = World::new();
    w.project.works = Some(WorksIn::Copy);
    let c = w.copy("t");
    let at_start = [".gitignore", "src/a.ts", "src/b.ts", "src/c.ts", "src/dead.ts"];
    assert_eq!(names(&w), at_start);
    let mut before = w.git.names_at_start(&w.project, None).unwrap().unwrap();
    before.all.sort();
    assert_eq!(before.all, at_start, "a new task has the same files");
    assert!(w.git.names_at_start(&w.project, before.commit.as_deref()).unwrap().is_none(), "nothing changed");
    // Not in the copy of a new task, so not in its list.
    write(&w.user, "not-committed.ts", "x");
    assert!(!w.git.names_at_start(&w.project, None).unwrap().unwrap().all.contains(&"not-committed.ts".to_string()));

    std::fs::remove_file(c.folder.join("src/dead.ts")).unwrap();
    for new in ["src/my file's (1).ts", "new/deep/файл.md", "tools/inner/a.txt"] {
        write(&c.folder, new, "x");
    }
    for never in ["build/out.js", "new/x.local", ".env", "node_modules/p/index.js", "new/node_modules/q/index.js"] {
        write(&c.folder, never, "x");
    }
    sh(&c.folder.join("tools/inner"), &["init", "-q"]);
    let want = [
        ".gitignore",
        "new/deep/файл.md",
        "src/a.ts",
        "src/b.ts",
        "src/c.ts",
        "src/my file's (1).ts",
        "tools/inner/a.txt",
    ];
    assert_eq!(names(&w), want);
}

/// A task that works directly in the folder finds there what isn't committed, and what another branch has.
#[test]
fn a_new_task_in_the_folder_finds_what_is_there() {
    let w = World::new();
    sh(&w.user, &["checkout", "-q", "-b", "other"]);
    write(&w.user, "on-this-branch.ts", "x");
    sh(&w.user, &["add", "-A"]);
    sh(&w.user, &["commit", "-q", "-m", "other"]);
    write(&w.user, "build/out.js", "x");
    std::thread::sleep(std::time::Duration::from_millis(30));
    write(&w.user, "src/not-committed.ts", "x");
    write(&w.user, ".env", "x");
    std::fs::remove_file(w.user.join("src/dead.ts")).unwrap();
    let start = w.git.names_at_start(&w.project, None).unwrap().unwrap();
    assert_eq!(start.latest[0], "src/not-committed.ts", "what was written last comes first");
    let (mut all, commit) = (start.all, start.commit);
    all.sort();
    let want = [".gitignore", "on-this-branch.ts", "src/a.ts", "src/b.ts", "src/c.ts", "src/not-committed.ts"];
    assert_eq!((all, commit), (want.map(String::from).into(), None));
}

#[test]
#[cfg(windows)]
fn nothing_behind_a_link_is_named() {
    let w = World::new();
    let private = w.dir.path().join("private");
    write(&private, "diary.txt", "secret");
    let c = w.copy("t");
    junction(&c.folder.join("link"), &private);
    std::fs::remove_dir_all(c.folder.join("src")).unwrap();
    junction(&c.folder.join("src"), &private);
    assert_eq!(names(&w), [".gitignore"]);
    std::fs::rename(&c.folder, w.dir.path().join("elsewhere")).unwrap();
    junction(&c.folder, &private);
    assert!(w.git.names(&"t".to_string()).is_err());
}

#[test]
fn folders_without_a_commit() {
    let w = World::documents();
    let start = w.git.names_at_start(&w.project, None).unwrap().unwrap();
    let (all, commit) = (start.all, start.commit);
    assert!(all.contains(&"Brief aan oma.docx".to_string()) && commit.is_none());
    let w = World::empty();
    sh(&w.user, &["init", "-q"]);
    write(&w.user, ".gitignore", "out/\n");
    write(&w.user, "out/x.js", "x");
    write(&w.user, "a.js", "x");
    let mut all = w.git.names_at_start(&w.project, None).unwrap().unwrap().all;
    all.sort();
    assert_eq!(all, [".gitignore", "a.js"]);
}

/// Windows has no such names.
#[cfg(unix)]
#[test]
fn a_name_that_looks_like_an_order_to_git() {
    let w = World::new();
    let (t, c) = ("t".to_string(), w.copy("t"));
    let odd = [":(glob)*", ":!x", ":/top", ":(glob)*/in.ts"].map(String::from);
    let left = ":(glob).local".to_string();
    for n in odd[1..].iter().chain([&left]) {
        write(&c.folder, n, "x\n");
    }
    let asked = [&odd[..], std::slice::from_ref(&left)].concat();
    assert_eq!(w.git.ignored(&t, &asked).unwrap().into_iter().collect::<Vec<_>>(), std::slice::from_ref(&left));
    let mark = w.git.snapshot(&t).unwrap();
    assert_eq!(w.files("t", &c).len(), 3);
    w.git.restore(&t, &c.start).unwrap();
    assert!(c.folder.join(&left).is_file() && !c.folder.join(":!x").exists());
    w.git.restore(&t, &mark).unwrap();
    assert!(c.folder.join(":!x").is_file());
    // In the user's own folder too.
    let desk = git::Desk { key: "p".into(), top: w.user.clone() };
    w.git.sit(&desk, &"d".to_string()).unwrap();
    for n in odd[1..].iter().chain([&left]) {
        write(&w.user, n, "x\n");
    }
    w.git.desk_look(&desk, Some(&"d".to_string())).unwrap();
}

/// `cargo test -p git --release --test names -- --ignored --nocapture`
#[test]
#[ignore = "makes 100,000 files"]
fn how_long_100_000_names_take() {
    let w = World::new();
    for i in 0..100_000 {
        write(&w.user, &format!("packages/part-{}/src/area-{}/file{i}.ts", i / 2000, i / 100 % 20), "x");
    }
    commit_all(&w.user, "many");
    w.copy("t");
    for _ in 0..2 {
        let t = Instant::now();
        let n = w.git.names(&"t".to_string()).unwrap().all.len();
        let copy = t.elapsed();
        let t = Instant::now();
        let m = w.git.names_at_start(&w.project, None).unwrap().unwrap().all.len();
        println!("{n} names of a copy in {copy:?}, {m} of a new task in {:?}", t.elapsed());
    }
}
