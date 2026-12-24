//! What copies, merges, solving, branches and Undo make, down to the byte. With `SAVRION_SAME=<file>` it's written there, so
//! that `packaging/linux/older-git.sh` can lay the answers of an old and a new Git side by side.

mod common;
use common::*;
use git::{Copy, Desk, Onto, Open};
use protocol::BranchRef;
use std::fmt::Write as _;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;

/// The numbers of commits have the time in them, and stand in the text and in names of a clash.
fn without_numbers(text: &str) -> String {
    let mut out = String::new();
    for part in text.split_inclusive(|c: char| !c.is_ascii_hexdigit()) {
        let end = part.trim_start_matches(|c: char| c.is_ascii_hexdigit());
        out += if part.len() - end.len() == 40 { "<number>" } else { &part[..part.len() - end.len()] };
        out += end;
    }
    out
}

fn note(said: &mut String, step: &str, top: &Path) {
    writeln!(said, "== {step}").unwrap();
    for (name, (bytes, _)) in visible(top).iter().filter(|(n, _)| !n.ends_with('/')) {
        let name = without_numbers(name);
        let bytes = match String::from_utf8(bytes.clone()) {
            Ok(text) => without_numbers(&text).into_bytes(),
            Err(e) => e.into_bytes(),
        };
        let mut hash = DefaultHasher::new();
        bytes.hash(&mut hash);
        writeln!(said, "{:016x} {} {name}", hash.finish(), bytes.len()).unwrap();
    }
    writeln!(said, "{}", sh(top, &["ls-tree", "-r", "-t", "HEAD"])).unwrap();
    writeln!(said, "{}", without_numbers(&sh(top, &["status", "--porcelain"]))).unwrap();
}

#[test]
fn every_git_makes_the_same_bytes() {
    let said = &mut String::new();
    let w = World::new();
    let user = &w.user;
    write(user, ".gitattributes", "*.crlf text eol=crlf\n*.bin binary\n*.log merge=union\n");
    write(user, "old/name.txt", lines(&[]));
    write(user, "win.crlf", lines(&[]));
    write(user, "both.log", "start\n");
    write(user, "photo.bin", docx(1));
    write(user, "gone.txt", "gone\n");
    commit_all(user, "more kinds of files");

    // A merge without a clash: other lines of one file, a new name on one side with new lines on the other, a rule of the
    // project that keeps both, and files that come and go.
    let c = w.copy("clean");
    note(said, "copy", &c.folder);
    write(&c.folder, "src/a.ts", lines(&[(30, "task")]));
    write(&c.folder, "old/name.txt", lines(&[(3, "task")]));
    write(&c.folder, "win.crlf", lines(&[(4, "task")]).replace('\n', "\r\n"));
    write(&c.folder, "both.log", "start\ntask\n");
    write(&c.folder, "new/file.txt", "new\n");
    write(&c.folder, "photo.bin", docx(2));
    std::fs::remove_file(c.folder.join("gone.txt")).unwrap();
    write(user, "src/a.ts", lines(&[(5, "user")]));
    write(user, "win.crlf", lines(&[(20, "user")]).replace('\n', "\r\n"));
    write(user, "both.log", "start\nuser\n");
    sh(user, &["mv", "old", "moved"]);
    commit_all(user, "the user goes on");
    w.merge("clean", &c).unwrap();
    note(said, "merge", user);

    // One with clashes: lines, a photo, a file that one side took out, and one that both made.
    let c = w.copy("clash");
    write(&c.folder, "src/a.ts", lines(&[(5, "task"), (12, "task")]));
    write(&c.folder, "photo.bin", docx(3));
    write(&c.folder, "src/b.ts", lines(&[(1, "task")]));
    std::fs::remove_file(c.folder.join("src/c.ts")).unwrap();
    write(&c.folder, "twice.txt", "task\n");
    write(user, "src/a.ts", lines(&[(5, "other"), (33, "other")]));
    write(user, "photo.bin", docx(4));
    std::fs::remove_file(user.join("src/b.ts")).unwrap();
    write(user, "src/c.ts", lines(&[(1, "other")]));
    write(user, "twice.txt", "user\n");
    commit_all(user, "the user goes on again");
    let solving = w.git.solve(&w.project, &"clash".to_string(), &c.start, &Onto::Base).unwrap();
    writeln!(said, "{:?}", solving.files.iter().map(|f| (&f.path, f.kind, &f.from)).collect::<Vec<_>>()).unwrap();
    note(said, "clash", &c.folder);
    let n = Copy { start: solving.start, ..c };
    for file in ["src/a.ts", "src/b.ts", "src/c.ts", "twice.txt"] {
        write(&n.folder, file, format!("solved {file}\n"));
    }
    write(&n.folder, "photo.bin", docx(5));
    w.merge("clash", &n).unwrap();
    note(said, "solved", user);

    // Work in the folder itself, and back.
    let desk = Desk { key: "p".into(), top: user.clone() };
    let t = "desk".to_string();
    w.git.sit(&desk, &t).unwrap();
    w.git.desk_look(&desk, Some(&t)).unwrap();
    let files = ["src/a.ts", "win.crlf", "photo.bin", "src/dead.ts", "src/fresh.ts"].map(String::from);
    w.git.desk_begin(&desk, &t, "e", &files).unwrap();
    write(user, "src/a.ts", "desk\n");
    write(user, "win.crlf", lines(&[(9, "desk")]).replace('\n', "\r\n"));
    write(user, "photo.bin", docx(6));
    std::fs::remove_file(user.join("src/dead.ts")).unwrap();
    write(user, "src/fresh.ts", "fresh\n");
    w.git.desk_end(&desk, &t, "e", &files).unwrap();
    note(said, "desk", user);
    let before = visible(user);
    w.git.desk_look(&desk, Some(&t)).unwrap();
    assert_same_bytes(&before, &visible(user));
    w.git.desk_undo(&desk, &t, None, None, false).unwrap();
    note(said, "undo", user);
    w.git.stand(&t).unwrap();

    // Another branch, and back again.
    let open = |what: Open| w.git.open_branch(&w.project, what, &[], || Ok(())).unwrap();
    open(Open::New("side"));
    write(user, "side.txt", "side\n");
    commit_all(user, "on the side");
    note(said, "branch", user);
    open(Open::There(&BranchRef { name: "main".into(), remote: None }));
    note(said, "back", user);

    if let Some(file) = std::env::var_os("SAVRION_SAME") {
        std::fs::write(file, said.as_bytes()).unwrap();
    }
}
