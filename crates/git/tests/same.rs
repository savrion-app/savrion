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

/// The Git of this computer, used as if it were an older one: the way that Savrion then goes has to end the same.
#[test]
fn the_way_of_an_older_git_ends_the_same() {
    let dir = tempfile::tempdir().unwrap();
    let ask = |old: Option<&str>| {
        let file = dir.path().join(old.unwrap_or("new"));
        let mut c = program(std::env::current_exe().unwrap());
        c.args(["--exact", "every_git_makes_the_same_bytes", "--nocapture"]).env("SAVRION_SAME", &file);
        if let Some(old) = old {
            c.env("SAVRION_GIT_AS", old);
        }
        let out = c.output().unwrap();
        assert!(out.status.success(), "{old:?}: {}", String::from_utf8_lossy(&out.stderr));
        std::fs::read_to_string(file).unwrap()
    };
    let new = ask(None);
    for old in ["2.42", "2.39", "2.34"] {
        let said = ask(Some(old));
        let differs: Vec<_> = new.lines().zip(said.lines()).filter(|(a, b)| a != b).collect();
        assert!(differs.is_empty() && new.lines().count() == said.lines().count(), "{old}: {differs:#?}");
    }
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
    write(user, "names/one.txt", lines(&[(2, "one")]));
    write(user, "names/two.txt", lines(&[(2, "two")]));
    write(user, "place/in.txt", "in\n");
    write(user, "git.md", format!("<<<<<<< HEAD\nas in a text about Git\n{}", lines(&[])));
    // Not a file with rules, because of its capitals. So it says nothing about the one next to it.
    write(user, "caps/.GitAttributes", "*.txt merge=union\n");
    write(user, "caps/both.txt", "start\n");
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
    write(&c.folder, "caps/both.txt", "start\ntask\n");
    // Both gave it another name, one gave a name to what the other took out, a file came in the place of a folder, and a
    // text that has marks of its own.
    std::fs::rename(c.folder.join("names/one.txt"), c.folder.join("names/of the task.txt")).unwrap();
    std::fs::rename(c.folder.join("names/two.txt"), c.folder.join("names/second.txt")).unwrap();
    std::fs::remove_dir_all(c.folder.join("place")).unwrap();
    write(&c.folder, "place", "a file\n");
    write(&c.folder, "git.md", format!("<<<<<<< HEAD\nas in a text about Git\n{}", lines(&[(1, "task")])));
    write(user, "src/a.ts", lines(&[(5, "other"), (33, "other")]));
    write(user, "photo.bin", docx(4));
    std::fs::remove_file(user.join("src/b.ts")).unwrap();
    write(user, "src/c.ts", lines(&[(1, "other")]));
    write(user, "twice.txt", "user\n");
    write(user, "caps/both.txt", "start\nuser\n");
    sh(user, &["mv", "names/one.txt", "names/of the user.txt"]);
    sh(user, &["rm", "-q", "names/two.txt"]);
    write(user, "place/in.txt", "in and more\n");
    write(user, "git.md", format!("<<<<<<< HEAD\nas in a text about Git\n{}", lines(&[(1, "user")])));
    commit_all(user, "the user goes on again");
    let solving = w.git.solve(&w.project, &"clash".to_string(), &c.start, &Onto::Base).unwrap();
    assert!(solving.files.iter().any(|f| f.path == "caps/both.txt"), "{:?}", solving.files);
    writeln!(said, "{:?}", solving.files.iter().map(|f| (&f.path, f.kind, &f.from)).collect::<Vec<_>>()).unwrap();
    note(said, "clash", &c.folder);
    let n = Copy { start: solving.start, ..c };
    // Everything that both sides are in still, and the names that Git made up, get one plain answer.
    for name in visible(&n.folder).into_keys().filter(|n| !n.ends_with('/') && n.contains('~')) {
        std::fs::remove_file(n.folder.join(name)).unwrap();
    }
    for file in ["src/a.ts", "src/b.ts", "src/c.ts", "twice.txt", "caps/both.txt", "git.md"] {
        write(&n.folder, file, format!("solved {file}\n"));
    }
    write(&n.folder, "photo.bin", docx(5));
    // What stands in its way, if anything does, has to be the same too.
    let merged = w.merge("clash", &n).map(drop).map_err(|p| without_numbers(&p.text));
    writeln!(said, "{merged:?}").unwrap();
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

    // Folders that moved, with a new file on the other side. Git can stop there without the name of a file.
    for folder in ["split", "move", "way"] {
        for i in 0..4 {
            write(user, &format!("{folder}/f{i}"), lines(&[(1, &format!("{folder} {i}"))]));
        }
    }
    commit_all(user, "folders");
    // And our side has a submodule where the task has a folder.
    for task in ["split", "move", "way", "part"] {
        let c = w.copy(task);
        write(&c.folder, &format!("{task}/new"), "of the task\n");
        match task {
            "part" => {
                std::fs::create_dir(user.join("part")).unwrap();
                sh(user, &["update-index", "--add", "--cacheinfo", &format!("160000,{},part", "1".repeat(40))]);
            }
            _ => {
                for i in 0..4 {
                    let to = format!("{task} {}", if task == "split" { i / 2 } else { 0 });
                    std::fs::create_dir_all(user.join(&to)).unwrap();
                    sh(user, &["mv", &format!("{task}/f{i}"), &format!("{to}/f{i}")]);
                }
            }
        }
        if task == "way" {
            write(user, "way 0/new", "of the user\n");
            sh(user, &["add", "-A"]);
        }
        sh(user, &["commit", "-qm", task]);
        let merged = w.merge(task, &c).map(drop);
        assert!(merged.as_ref().is_err_and(|p| p.kind == protocol::ProblemKind::MergeConflict), "{task}: {merged:?}");
        writeln!(said, "{:?}", merged.map_err(|p| without_numbers(&format!("{} {:?}", p.text, p.detail)))).unwrap();
        let solving = w.git.solve(&w.project, &task.to_string(), &c.start, &Onto::Base);
        let solving =
            solving.map(|s| s.files.iter().map(|f| (f.path.clone(), f.kind, f.from.clone())).collect::<Vec<_>>());
        writeln!(said, "{:?}", solving.map_err(|p| p.text)).unwrap();
        note(said, task, &c.folder);
    }

    if let Some(file) = std::env::var_os("SAVRION_SAME") {
        std::fs::write(file, said.as_bytes()).unwrap();
    }
}
