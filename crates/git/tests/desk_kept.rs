//! Tasks in the user's own folder: every file has a copy before a command can change it, and what can't have one is said.

mod common;
use common::*;
use git::{Desk, Did};
use std::fs;
use std::path::Path;

const A: &str = "task-a";

struct Room {
    w: World,
    desk: Desk,
    /// So all of this also holds for a list that stays in memory.
    _awake: git::Awake,
}

impl Room {
    fn new(w: World) -> Room {
        let desk = Desk { key: "p".into(), top: w.user.clone() };
        w.git.sit(&desk, &A.to_string()).unwrap();
        let _awake = w.git.desk_awake(&desk);
        let r = Room { w, desk, _awake };
        r.w.git.desk_look(&r.desk, Some(&A.to_string())).unwrap();
        r
    }
    /// As the engine lets a command go. Gives the files without a copy.
    fn command(&self, names: &[&str], run: impl FnOnce(&Path)) -> Vec<String> {
        let names: Vec<String> = names.iter().map(|n| n.to_string()).collect();
        let without = self.w.git.desk_ready(&self.desk, &mut |_, _| true).unwrap();
        self.w.git.desk_begin_command(&self.desk, &A.to_string(), "c", &names).unwrap();
        run(&self.w.user);
        self.w.git.desk_end(&self.desk, &A.to_string(), "c", &[]).unwrap();
        without.into_iter().map(|l| l.path).collect()
    }
    fn edit(&self, path: &str, text: impl AsRef<[u8]>) {
        let files = [path.to_string()];
        self.w.git.desk_before(&self.desk, &files).unwrap();
        self.w.git.desk_begin(&self.desk, &A.to_string(), "e", &files).unwrap();
        write(&self.w.user, path, text);
        self.w.git.desk_end(&self.desk, &A.to_string(), "e", &files).unwrap();
    }
    fn did(&self) -> Did {
        self.w.git.desk_look(&self.desk, None).unwrap();
        self.w.git.desk_did(&self.desk, &A.to_string(), None).unwrap()
    }
    fn undo(&self) -> protocol::Undo {
        self.w.git.desk_undo(&self.desk, &A.to_string(), None, None, false).unwrap().0
    }
    fn commit(&self) -> Vec<(String, String)> {
        let d = self.w.git.desk_draft(&self.desk, &A.to_string()).unwrap();
        self.w.git.desk_commit(&self.desk, &A.to_string(), &d.did.state, "work", &[]).unwrap();
        d.left.into_iter().map(|l| (l.path, l.why)).collect()
    }
}

/// What the review did: 2,500 letters without Git, and a script that writes over all of them at once.
#[test]
fn a_script_that_writes_over_every_letter() {
    let w = World::documents();
    let letter = |i: usize| (0..40_000).map(|b| ((b * 7 + i * 31) % 251) as u8).collect::<Vec<u8>>();
    for i in 0..2500 {
        write(&w.user, &format!("letters/{}/{i}.docx", i % 20), letter(i));
    }
    let before = visible(&w.user);
    let r = Room::new(w);
    let mut said = vec![];
    r.w.git
        .desk_ready(&r.desk, &mut |done, of| {
            said.push((done, of));
            true
        })
        .unwrap();
    assert!(said.is_sorted() && said.iter().all(|s| s.0 <= s.1), "{said:?}");
    assert!(said.last().is_some_and(|s| s.0 == s.1 && s.0 >= 2500), "{said:?}");
    let without = r.command(&[], |top| {
        for i in 0..2500 {
            write(top, &format!("letters/{}/{i}.docx", i % 20), "gone");
        }
    });
    assert!(without.is_empty());
    let u = r.undo();
    assert!(u.left.is_empty() && u.back.len() == 2500 && u.maybe == u.back, "{:?}", u.left);
    assert_same_bytes(&before, &visible(&r.w.user));
}

#[test]
fn it_says_which_files_have_no_copy() {
    let w = World::documents();
    let film = fs::File::create(w.user.join("film.mov")).unwrap();
    film.set_len(101_000_000).unwrap();
    drop(film);
    let r = Room::new(w);
    assert_eq!(r.command(&[], |top| write(top, "film.mov", "short")), ["film.mov"]);
    let d = r.did();
    assert_eq!(d.no_undo.iter().map(|l| l.path.as_str()).collect::<Vec<_>>(), ["film.mov"]);

    // What the agent made itself is no loss. One that only appeared meanwhile can be the user's.
    let film = |top: &Path, name| fs::File::create(top.join(name)).unwrap().set_len(101_000_000).unwrap();
    r.command(&["made.mov"], |top| {
        film(top, "made.mov");
        film(top, "saved meanwhile.mov");
    });
    assert_eq!(r.command(&[], |_| {}), ["saved meanwhile.mov"]);
    // Once the user worked on it, it's theirs too.
    fs::File::options().write(true).open(r.w.user.join("made.mov")).unwrap().set_len(102_000_000).unwrap();
    r.w.git.desk_look(&r.desk, None).unwrap();
    assert_eq!(r.command(&[], |_| {}), ["made.mov", "saved meanwhile.mov"]);
}

/// A command that names a file surely changed it. What else changes then can be the user's.
#[test]
fn only_what_a_command_names_is_surely_of_it() {
    let r = Room::new(World::documents());
    r.command(&["notes.txt", "out/"], |top| {
        for f in ["notes.txt", "out/a/1.txt", "outside.txt", "letter.txt"] {
            write(top, f, "x\n");
        }
    });
    let sure: Vec<(String, bool)> = r.did().files.into_iter().map(|f| (f.path, f.maybe)).collect();
    let is = |p: &str, m| (p.to_string(), m);
    assert_eq!(
        sure,
        [is("letter.txt", true), is("notes.txt", false), is("out/a/1.txt", false), is("outside.txt", true)]
    );
    assert_eq!(r.undo().maybe, ["letter.txt", "outside.txt"]);
}

#[test]
fn a_file_outside_the_folder_comes_back_too() {
    let w = World::documents();
    let out = w.dir.path().join("elsewhere");
    write(&out, "list.txt", "mine\nsecond\n");
    write(&out, ".env", "KEY=1\n");
    write(&out, "empty/other.txt", "x");
    let name = |p: &str| out.join(p).to_string_lossy().replace('\\', "/");
    let r = Room::new(w);
    let end = |p: &str| r.did().files.into_iter().find(|f| f.path.ends_with(p));
    r.edit(&name("list.txt"), "agent\nsecond\n");
    r.edit(&name("new/made.txt"), "agent\n");
    r.edit(&name(".env"), "KEY=2\n");
    let one = end("elsewhere/list.txt").unwrap();
    assert!((one.added, one.removed, one.maybe) == (1, 1, false) && Path::new(&one.path).is_absolute(), "{one:?}");
    let diff = r.w.git.desk_diff(&r.desk, &r.did().state, &one.path).unwrap();
    assert!(diff.contains("\n-mine\n+agent\n"), "{diff}");
    // It stays where it was, whatever else happens in the folder.
    r.edit("notes.txt", "agent\n");
    let d = r.did();
    assert_eq!((d.files.len(), d.no_undo.len()), (4, 1), "{d:?}");
    assert!(d.no_undo[0].path.ends_with(".env"));
    let u = r.undo();
    assert_eq!((u.back.len(), u.left.len()), (3, 1), "{u:?}");
    assert_eq!(read_text(&out, "list.txt"), "mine\nsecond\n");
    // The folders around it aren't ours to take away.
    assert!(!out.join("new/made.txt").exists() && out.join("new").is_dir());
    // What the user does there afterwards stays.
    r.edit(&name("list.txt"), "agent\nsecond\n");
    write(&out, "list.txt", "mine again\n");
    let u = r.undo();
    assert!(u.left.iter().any(|l| l.path.ends_with("list.txt")), "{u:?}");
    assert_eq!(read_text(&out, "list.txt"), "mine again\n");
}

/// A step that Savrion didn't see begin: then nobody may say that the file is new.
#[test]
fn a_file_outside_that_was_there_already_is_never_deleted() {
    let w = World::documents();
    let out = w.dir.path().join("elsewhere");
    let r = Room::new(w);
    write(&out, "list.txt", "mine\n");
    std::thread::sleep(std::time::Duration::from_millis(120));
    let files = [out.join("list.txt").to_string_lossy().replace('\\', "/")];
    r.w.git.desk_begin(&r.desk, &A.to_string(), "e", &files).unwrap();
    write(&out, "list.txt", "agent\n");
    r.w.git.desk_end(&r.desk, &A.to_string(), "e", &files).unwrap();
    assert_eq!(r.did().no_undo.len(), 1);
    r.undo();
    assert!(out.join("list.txt").exists());
}

/// Git has these in another form than the folder, so only the folder has the exact bytes.
#[test]
fn files_that_git_has_in_another_form() {
    let w = World::new();
    let wide: Vec<u8> = "Größe\r\nzwei\r\n".encode_utf16().flat_map(u16::to_le_bytes).collect();
    write(&w.user, ".gitattributes", "*.txt text\n*.wide text working-tree-encoding=UTF-16LE\n");
    write(&w.user, "mixed.txt", "one\r\ntwo\nthree\r\n");
    write(&w.user, "all.txt", "one\r\ntwo\r\n");
    write(&w.user, "names.wide", &wide);
    commit_all(&w.user, "other forms");
    let names = ["all.txt", "mixed.txt", "names.wide"];
    // So that the list of Git is later than the files.
    std::thread::sleep(std::time::Duration::from_millis(1100));
    for n in names {
        fs::OpenOptions::new().append(true).open(w.user.join(n)).unwrap();
    }
    sh(&w.user, &["update-index", "--refresh"]);
    let before = visible(&w.user);
    let r = Room::new(w);
    let without = r.command(&[], |top| names.iter().for_each(|n| fs::remove_file(top.join(n)).unwrap()));
    assert!(without.is_empty(), "{without:?}");
    let u = r.undo();
    assert!(u.left.is_empty(), "{u:?}");
    assert_same_bytes(&before, &visible(&r.w.user));
}

#[test]
fn a_conflict_stays_a_conflict() {
    let w = World::new();
    write(&w.user, "src/b.ts", lines(&[(5, "stashed")]));
    sh(&w.user, &["stash"]);
    write(&w.user, "src/b.ts", lines(&[(5, "committed")]));
    commit_all(&w.user, "the same line");
    let pop = program("git").args(["stash", "pop"]).current_dir(&w.user).output().unwrap();
    assert!(!pop.status.success());
    let open = sh(&w.user, &["ls-files", "-u"]);
    assert!(!open.is_empty());
    let r = Room::new(w);
    r.edit("src/b.ts", "agent\n");
    r.edit("src/a.ts", "agent\n");
    let left = r.commit();
    assert!(left.len() == 1 && left[0].0 == "src/b.ts" && left[0].1.contains("conflict"), "{left:?}");
    assert_eq!(sh(&r.w.user, &["ls-files", "-u"]), open);
    assert_eq!(sh(&r.w.user, &["show", "HEAD:src/a.ts"]).trim(), "agent");
}

#[test]
fn a_commit_takes_nothing_away_that_the_task_left() {
    let w = World::new();
    write(&w.user, "tools/one.sh", "one\n");
    write(&w.user, "plan", "a file\n");
    commit_all(&w.user, "tools");
    // The user took the folder away and didn't commit that.
    fs::remove_dir_all(w.user.join("tools")).unwrap();
    let own = w.user.join("other");
    fs::create_dir(&own).unwrap();
    sh(&own, &["init", "-q", "-b", "main"]);
    let r = Room::new(w);
    r.edit("tools", "agent\n");
    r.edit("other/new.ts", "agent\n");
    r.edit("src/a.ts", "agent\n");
    // This the task took away itself.
    r.command(&[], |top| {
        fs::remove_file(top.join("plan")).unwrap();
        write(top, "plan/one.md", "agent\n");
    });
    let left = r.commit();
    assert_eq!(left.iter().map(|l| l.0.as_str()).collect::<Vec<_>>(), ["other/new.ts", "tools"], "{left:?}");
    let has = sh(&r.w.user, &["ls-tree", "-r", "--name-only", "HEAD"]);
    let has: Vec<&str> = has.lines().collect();
    assert!(has.contains(&"tools/one.sh") && has.contains(&"plan/one.md") && !has.contains(&"plan"), "{has:?}");
}

#[test]
fn thousands_of_files_that_the_project_leaves_out_are_one_line() {
    let w = World::new();
    write(&w.user, ".gitignore", "up/\n");
    for i in 0..2100 {
        write(&w.user, &format!("up/{}/{i}.txt", i % 3), "upload\n");
    }
    let r = Room::new(w);
    let without = r.command(&[], |top| {
        for i in 0..2100 {
            write(top, &format!("up/{}/{i}.txt", i % 3), "x");
        }
    });
    // The project itself leaves them out, so a command doesn't have to hear it.
    assert!(without.is_empty());
    let d = r.did();
    assert_eq!(d.files.iter().map(|f| f.path.as_str()).collect::<Vec<_>>(), ["up/"]);
    assert!(d.no_undo.len() == 1 && d.no_undo[0].why.starts_with("2100 files"), "{:?}", d.no_undo);
}

/// The disk of Savrion's own folder doesn't take it. Then nobody may think that there is a copy.
#[test]
fn when_no_copy_can_be_made_it_says_so() {
    let r = Room::new(World::documents());
    write(&r.w.user, "new.txt", "mine\n");
    let store = r.w.dir.path().join("data/desks/p/store.git");
    fs::rename(&store, store.with_extension("away")).unwrap();
    fs::write(&store, "in the way").unwrap();
    let p = r.w.git.desk_ready(&r.desk, &mut |_, _| true).unwrap_err();
    assert!(!p.text.is_empty());
    assert_eq!(read_text(&r.w.user, "new.txt"), "mine\n");
}

/// An Undo stopped halfway, in every way that a disk can leave it.
#[test]
fn every_mix_of_two_versions_is_put_back() {
    let old: Vec<u8> = (0..9000).map(|i| b'a' + (i / 7 % 20) as u8).collect();
    let new: Vec<u8> = (0..7000).map(|i| b'A' + (i / 5 % 20) as u8).collect();
    let cut = |a: &[u8], b: &[u8], at: usize| [&a[..at.min(a.len())], &b[at.min(b.len())..]].concat();
    let mut pieces = new.clone();
    pieces[1024..2048].copy_from_slice(&old[1024..2048]);
    pieces[4096..4608].fill(0);
    let mut own = old.clone();
    own[3000] = b'!';
    let halfway = [
        (cut(&new, &old[..7000], 3000), true),
        (cut(&old[..7000], &new, 100), true),
        (pieces, true),
        (new[..5000].to_vec(), true),
        (own, false),
    ];
    for (n, (now, ours)) in halfway.into_iter().enumerate() {
        // The folder has the version of the agent, and the Undo goes back to that of the user.
        let r = Room::new(World::documents());
        write(&r.w.user, "big.txt", &old);
        r.did();
        r.edit("big.txt", &new);
        r.undo();
        let log = r.w.dir.path().join("data/desks/p/log");
        let text = fs::read_to_string(&log).unwrap();
        fs::write(&log, &text[..text.trim_end().rfind('\n').unwrap() + 1]).unwrap();
        write(&r.w.user, "big.txt", &now);
        let git = git::Git::new(r.w.dir.path().join("data")).unwrap();
        git.desk_look(&r.desk, None).unwrap();
        let is = read(&r.w.user, "big.txt");
        // Before the Undo it was the agent's version, and an Undo happened or it didn't.
        assert!(is == if ours { new.clone() } else { now }, "case {n}");
    }
}

/// Commands of Git that throw away what isn't in a commit: the user's own work from before comes back with Undo.
#[test]
fn what_git_takes_back_comes_back() {
    let all: [&[&[&str]]; 8] = [
        &[&["checkout", "-q", "-f"]],
        &[&["checkout", "-q", "--", "."]],
        &[&["restore", "."]],
        &[&["restore", "--staged", "--worktree", "."]],
        &[&["reset", "-q", "--hard"]],
        &[&["switch", "-q", "-f", "main"]],
        &[&["switch", "-q", "--discard-changes", "main"]],
        &[&["stash", "-q", "-u"], &["stash", "drop", "-q"]],
    ];
    for commands in all {
        let w = World::new();
        write(&w.user, "src/a.ts", "typed by the user\n");
        write(&w.user, "staged.ts", "new and staged\n");
        sh(&w.user, &["add", "staged.ts"]);
        write(&w.user, "loose.ts", "new\n");
        let before = visible(&w.user);
        let r = Room::new(w);
        let without = r.command(&[], |top| commands.iter().for_each(|c| drop(sh(top, c))));
        assert!(without.is_empty(), "{without:?}");
        assert!(visible(&r.w.user) != before, "{commands:?} did nothing");
        let u = r.undo();
        assert!(u.left.is_empty(), "{commands:?}: {u:?}");
        assert_same_bytes(&before, &visible(&r.w.user));
    }
}

/// A command writes over a file that it names, and the user saves that file again before anything looks at the folder.
#[test]
fn saved_again_right_after_a_command() {
    let w = World::new();
    write(&w.user, "src/a.ts", lines(&[(2, "typed before"), (20, "typed before")]));
    write(&w.user, ".gitignore", ".env\n");
    write(&w.user, ".env", "KEY=1\n");
    let r = Room::new(w);
    let names = ["src/a.ts", "src/b.ts", "src", "src/", ".env", "nowhere.ts", "C:/nowhere/a.ts"];
    r.command(&names, |top| write(top, "src/a.ts", lines(&[(2, "agent"), (20, "typed before")])));
    std::thread::sleep(std::time::Duration::from_millis(100));
    write(&r.w.user, "src/a.ts", lines(&[(2, "agent"), (20, "typed after")]));
    write(&r.w.user, "src/b.ts", "only the user\n");
    write(&r.w.user, ".env", "KEY=2\n");
    let did = r.did();
    let files: Vec<_> = did.files.iter().map(|f| (f.path.as_str(), f.maybe)).collect();
    assert_eq!(files, [("src/a.ts", false)]);
    assert!(did.no_undo.is_empty(), "{:?}", did.no_undo);
    let u = r.undo();
    assert!(u.left.is_empty(), "{u:?}");
    let is = fs::read_to_string(r.w.user.join("src/a.ts")).unwrap();
    assert_eq!(is, lines(&[(2, "typed before"), (20, "typed after")]));
}
