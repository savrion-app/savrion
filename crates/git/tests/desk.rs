//! Tasks that work in the user's own folder: who changed what, taking it back, and never losing what is the user's.

mod common;
use common::*;
use git::{Desk, Did, Put};
use protocol::{FileState, ProblemKind, Undo};
use std::fs;
use std::path::{Path, PathBuf};

const A: &str = "task-a";
const B: &str = "task-b";

struct Room {
    w: World,
    desk: Desk,
}

/// As a command finds them.
fn found(top: &Path, names: &[&str]) -> Vec<PathBuf> {
    names.iter().flat_map(|n| git::matching(top, n, true)).collect()
}

impl Room {
    fn new(w: World) -> Room {
        let desk = Desk { key: "p".into(), top: w.user.clone() };
        for t in [A, B] {
            w.git.sit(&desk, &t.to_string()).unwrap();
        }
        Room { w, desk }
    }
    /// A message of the user goes to this task.
    fn message(&self, task: &str) -> String {
        self.w.git.desk_look(&self.desk, Some(&task.to_string())).unwrap()
    }
    /// A step that names its files, as the agents' own editing does.
    fn edit(&self, task: &str, path: &str, text: impl AsRef<[u8]>) {
        let (t, p) = (task.to_string(), [path.to_string()]);
        self.w.git.desk_begin(&self.desk, &t, "e", &p).unwrap();
        write(&self.w.user, path, text);
        self.w.git.desk_end(&self.desk, &t, "e", &p).unwrap();
    }
    /// A command: nobody says which files it changes. As in the engine it waits until everything has a copy.
    fn command(&self, task: &str, run: impl FnOnce(&Path)) {
        let t = task.to_string();
        self.w.git.desk_ready(&self.desk, &mut |_, _| true).unwrap();
        self.w.git.desk_begin(&self.desk, &t, "c", &[]).unwrap();
        run(&self.w.user);
        self.w.git.desk_end(&self.desk, &t, "c", &[]).unwrap();
    }
    fn did(&self, task: &str, from: Option<&str>) -> Did {
        self.w.git.desk_look(&self.desk, None).unwrap();
        self.w.git.desk_did(&self.desk, &task.to_string(), from).unwrap()
    }
    fn names(&self, task: &str) -> Vec<String> {
        self.did(task, None).files.into_iter().map(|f| f.path).collect()
    }
    fn undo(&self, task: &str, from: Option<&str>, files: Option<&[&str]>) -> (Undo, String) {
        let files: Option<Vec<String>> = files.map(|f| f.iter().map(|s| s.to_string()).collect());
        let t = task.to_string();
        // It first says what it will do, and changes nothing then.
        let before = all(&self.w.user);
        let says = self.w.git.desk_undo(&self.desk, &t, from, files.as_deref(), true).unwrap().0;
        assert_same(&before, &all(&self.w.user));
        let did = self.w.git.desk_undo(&self.desk, &t, from, files.as_deref(), false).unwrap();
        assert_eq!(says, did.0);
        did
    }
    /// Windows can be a moment behind with when a file changed.
    fn later(&self) {
        std::thread::sleep(std::time::Duration::from_millis(120));
    }
    fn text(&self, path: &str) -> String {
        read_text(&self.w.user, path)
    }
}

fn left(u: &Undo) -> Vec<&str> {
    u.left.iter().map(|l| l.path.as_str()).collect()
}

/// Work of the user that isn't committed: changed, staged, new, and gone.
fn unfinished(w: &World) {
    write(&w.user, "src/b.ts", lines(&[(1, "mine, not committed")]));
    write(&w.user, "src/c.ts", lines(&[(2, "mine, staged")]));
    sh(&w.user, &["add", "src/c.ts"]);
    write(&w.user, "src/c.ts", lines(&[(2, "mine, staged"), (30, "mine, not staged")]));
    write(&w.user, "mine.txt", "new and mine\n");
    write(&w.user, ".env", "KEY=secret\n");
    write(&w.user, "build/out.js", "built\n");
}

#[test]
fn only_what_the_task_did_counts_and_undo_gives_every_byte_back() {
    for w in [World::new(), World::documents()] {
        let plain = w.project.base.is_none();
        if !plain {
            unfinished(&w);
        }
        let (before, r) = (all(&w.user), Room::new(w));
        let first = r.message(A);
        assert_same(&before, &all(&r.w.user));
        assert!(r.names(A).is_empty());
        let (one, two) = if plain { ("notes.txt", "cijfers/2026.xlsx") } else { ("src/b.ts", "mine.txt") };
        let text = r.text(one).replace("line 20", "by the agent");
        r.edit(A, one, text);
        r.edit(A, "new/deep/file.txt", "made by the agent\n");
        let second = r.message(A);
        r.command(A, |top| {
            fs::remove_file(top.join(two)).unwrap();
            fs::write(top.join("report.md"), "# Report\n").unwrap();
        });
        let mut all_names = vec![two.to_string(), one.into(), "new/deep/file.txt".into(), "report.md".into()];
        all_names.sort();
        assert_eq!(r.names(A), all_names);
        assert!(r.names(B).is_empty());
        let did = r.did(A, Some(&second));
        assert_eq!(did.files.len(), 2, "{did:?}");
        // Nobody knows if a command did it or the user, and it says that.
        assert!(did.files.iter().all(|f| f.maybe));
        let mine = r.did(A, None).files;
        assert!(mine.iter().filter(|f| f.path == one || f.path == "new/deep/file.txt").all(|f| !f.maybe), "{mine:?}");
        let diff = r.w.git.desk_diff(&r.desk, &r.did(A, None).state, one).unwrap();
        assert!(diff.contains("\n-line 20\n+by the agent\n"), "{diff}");

        // Only the last message.
        let (u, back) = r.undo(A, Some(&second), None);
        assert!(u.left.is_empty() && u.part.is_empty() && u.back.len() == 2 && u.maybe.len() == 2, "{u:?}");
        assert!(r.w.user.join(two).exists() && !r.w.user.join("report.md").exists());
        assert!(r.text(one).contains("by the agent"));
        // And the Undo itself can be taken back.
        r.undo(A, Some(&back), None);
        assert!(!r.w.user.join(two).exists() && r.text("report.md") == "# Report\n");
        // One file.
        let (u, _) = r.undo(A, None, Some(&["report.md"]));
        assert_eq!(u.back, ["report.md"]);
        assert!(!r.w.user.join(two).exists());
        // Everything.
        let (u, _) = r.undo(A, Some(&first), None);
        assert!(u.left.is_empty(), "{u:?}");
        assert_same_bytes(&before, &all(&r.w.user));
        assert!(r.names(A).is_empty());
    }
}

#[test]
fn what_the_user_did_later_stays() {
    let w = World::new();
    unfinished(&w);
    let r = Room::new(w);
    r.message(A);
    for f in ["src/a.ts", "src/b.ts", "src/dead.ts"] {
        r.edit(A, f, r.text(f).replace("line 20\n", "agent\n"));
    }
    r.edit(A, "new.txt", "agent\n");
    r.command(A, |top| fs::remove_file(top.join("src/c.ts")).unwrap());
    r.did(A, None);
    r.later();
    // Other lines of the same file, the same line, a file that the task made, one that the task took away, and one for himself.
    write(&r.w.user, "src/a.ts", r.text("src/a.ts").replace("line 3\n", "mine\n"));
    write(&r.w.user, "src/b.ts", r.text("src/b.ts").replace("agent\n", "agent and me\n"));
    write(&r.w.user, "new.txt", "agent\nand me\n");
    write(&r.w.user, "src/c.ts", "written again\n");
    write(&r.w.user, "mine2.txt", "mine\n");
    assert_eq!(r.names(A), ["new.txt", "src/a.ts", "src/b.ts", "src/c.ts", "src/dead.ts"]);

    let (u, _) = r.undo(A, None, None);
    assert_eq!((u.back.as_slice(), u.part.as_slice()), (&["src/dead.ts".into()][..], &["src/a.ts".into()][..]));
    assert_eq!(left(&u), ["new.txt", "src/b.ts", "src/c.ts"]);
    assert_eq!(r.text("src/a.ts"), lines(&[(3, "mine")]));
    assert_eq!(r.text("src/b.ts"), lines(&[(1, "mine, not committed"), (20, "agent and me")]));
    assert_eq!((r.text("new.txt"), r.text("src/c.ts")), ("agent\nand me\n".into(), "written again\n".into()));
    assert_eq!(r.text("mine2.txt"), "mine\n");
}

#[test]
fn what_the_user_typed_just_before_an_edit_is_the_users() {
    let r = Room::new(World::new());
    r.message(A);
    // Nobody looked since this. With other capitals, as agents do.
    write(&r.w.user, "src/a.ts", lines(&[(30, "mine")]));
    r.later();
    let name = if cfg!(windows) { "src/A.ts" } else { "src/a.ts" };
    r.w.git.desk_before(&r.desk, &[name.into()]).unwrap();
    r.edit(A, name, lines(&[(3, "agent"), (30, "mine")]));
    let d = r.did(A, None);
    assert_eq!(d.files.iter().map(|f| (f.path.as_str(), f.added)).collect::<Vec<_>>(), [("src/a.ts", 1)]);
    r.undo(A, None, None);
    assert_eq!(r.text("src/a.ts"), lines(&[(30, "mine")]));
}

#[test]
fn some_files_of_a_copy_go_back() {
    let w = World::new();
    let t = A.to_string();
    let c = w.git.copy(&w.project, &t).unwrap();
    write(&c.folder, "src/a.ts", "agent\n");
    fs::rename(c.folder.join("src/b.ts"), c.folder.join("src/z.ts")).unwrap();
    write(&c.folder, "new.txt", "new\n");
    let all_of_it = w.git.snapshot(&t).unwrap();
    w.git.restore_some(&t, &c.start, &["src/a.ts".into(), "src/z.ts".into()]).unwrap();
    let names: Vec<_> = w.git.files(&t, &c.start).unwrap().0.into_iter().map(|f| f.path).collect();
    assert_eq!(names, ["new.txt"]);
    assert_eq!(read_text(&c.folder, "src/a.ts"), lines(&[]));
    w.git.restore_some(&t, &all_of_it, &["src/a.ts".into()]).unwrap();
    assert_eq!(read_text(&c.folder, "src/a.ts"), "agent\n");
    assert!(w.git.restore_some(&t, "main", &["src/a.ts".into()]).is_err());
}

#[test]
fn two_tasks_in_one_folder_know_what_is_theirs() {
    let r = Room::new(World::new());
    r.message(A);
    r.message(B);
    r.edit(A, "src/a.ts", lines(&[(5, "by a")]));
    r.edit(B, "src/a.ts", lines(&[(5, "by a"), (30, "by b")]));
    r.edit(A, "src/b.ts", lines(&[(1, "by a")]));
    r.command(B, |top| write(top, "src/c.ts", lines(&[(1, "by b")])));
    let (a, b) = (r.did(A, None), r.did(B, None));
    let names = |d: &Did| d.files.iter().map(|f| (f.path.clone(), f.added, f.maybe)).collect::<Vec<_>>();
    assert_eq!(names(&a), [("src/a.ts".to_string(), 1, false), ("src/b.ts".into(), 1, false)]);
    assert_eq!(names(&b), [("src/a.ts".to_string(), 1, false), ("src/c.ts".into(), 1, true)]);
    let also = |d: &Did| d.also.iter().map(|x| (x.path.clone(), x.task.clone())).collect::<Vec<_>>();
    assert_eq!(also(&a), [("src/a.ts".to_string(), B.to_string())]);
    assert_eq!(also(&b), [("src/a.ts".to_string(), A.to_string())]);

    let (u, _) = r.undo(A, None, None);
    assert_eq!((u.back, u.part), (vec!["src/b.ts".to_string()], vec!["src/a.ts".to_string()]));
    assert_eq!(r.text("src/a.ts"), lines(&[(30, "by b")]));
    assert_eq!(r.names(B), ["src/a.ts", "src/c.ts"]);
    r.undo(B, None, None);
    assert_eq!(r.text("src/a.ts"), lines(&[]));
    assert_eq!(sh(&r.w.user, &["status", "--porcelain"]), "");
}

#[test]
fn when_two_commands_run_at_once_it_says_maybe() {
    let r = Room::new(World::new());
    r.message(A);
    r.message(B);
    let t = [A.to_string(), B.to_string()];
    for t in &t {
        r.w.git.desk_begin(&r.desk, t, "c", &[]).unwrap();
    }
    write(&r.w.user, "src/a.ts", "somebody\n");
    for t in &t {
        r.w.git.desk_end(&r.desk, t, "c", &[]).unwrap();
    }
    for t in [A, B] {
        let d = r.did(t, None);
        assert!(d.files.len() == 1 && d.files[0].maybe, "{d:?}");
    }
    // Not by itself, only when the user names it.
    let (u, _) = r.undo(A, None, None);
    assert_eq!((left(&u), u.back.len()), (vec!["src/a.ts"], 0));
    let (u, _) = r.undo(A, None, Some(&["src/a.ts"]));
    assert_eq!(u.back, ["src/a.ts"]);
    assert_eq!(r.text("src/a.ts"), lines(&[]));
}

#[test]
fn what_the_user_does_while_the_agent_works_is_the_users() {
    let r = Room::new(World::new());
    r.message(A);
    r.edit(A, "src/a.ts", "agent\n");
    r.later();
    write(&r.w.user, "src/b.ts", "mine\n");
    r.later();
    // No step of the task went on when that file changed.
    r.command(A, |top| write(top, "src/c.ts", "agent\n"));
    assert_eq!(r.names(A), ["src/a.ts", "src/c.ts"]);
    r.undo(A, None, None);
    assert_eq!(r.text("src/b.ts"), "mine\n");
}

#[test]
fn it_says_what_undo_cannot_do() {
    let r = Room::new(World::new());
    write(&r.w.user, "build/out.js", "old\n");
    write(&r.w.user, "node_modules/x/index.js", "x\n");
    r.message(A);
    // Nobody said that this one would change, and a build makes it, so we have no copy.
    r.edit(A, "build/out.js", "new\n");
    r.command(A, |top| write(top, "node_modules/x/index.js", "y\n"));
    let d = r.did(A, None);
    let why: Vec<_> = d.no_undo.iter().map(|n| n.path.as_str()).collect();
    assert_eq!(why, ["build/out.js"]);
    let (u, _) = r.undo(A, None, None);
    assert_eq!(left(&u), ["build/out.js"]);
    // When the step says so first, we do.
    r.w.git.desk_before(&r.desk, &["build/out.js".into()]).unwrap();
    r.edit(B, "build/out.js", "newer\n");
    let (u, _) = r.undo(B, None, None);
    assert_eq!((u.back, r.text("build/out.js")), (vec!["build/out.js".to_string()], "new\n".into()));
}

#[test]
fn small_files_that_the_project_leaves_out_come_back() {
    let r = Room::new(World::new());
    write(&r.w.user, ".gitignore", "*.local\n.env\n*.sqlite\n");
    write(&r.w.user, ".env", "KEY=1\n");
    write(&r.w.user, "data.local", docx(5));
    write(&r.w.user, "settings.local", "mine\n");
    write(&r.w.user, "shop.sqlite", docx(6));
    let before = all(&r.w.user);
    r.message(A);
    r.edit(A, ".env", "KEY=2\n");
    r.command(A, |top| fs::remove_file(top.join("data.local")).unwrap());
    r.command(A, |top| write(top, "settings.local", "agent\n"));
    // A program of the user writes in its database while the agent works. So it's said, and an Undo of everything leaves it.
    r.command(A, |top| write(top, "shop.sqlite", docx(7)));
    let d = r.did(A, None);
    let names: Vec<_> = d.files.iter().map(|f| f.path.as_str()).collect();
    assert_eq!((names, d.no_undo.len()), (vec![".env", "data.local", "settings.local", "shop.sqlite"], 0), "{d:?}");
    // Never in a commit.
    let c = r.w.git.desk_draft(&r.desk, &A.to_string()).unwrap();
    assert!(c.did.files.is_empty() && c.left.len() == 4, "{:?}", c.left);
    let (u, _) = r.undo(A, None, None);
    assert_eq!(left(&u), ["shop.sqlite"], "{u:?}");
    assert_eq!(read(&r.w.user, "shop.sqlite"), docx(7));
    assert_eq!(r.undo(A, None, Some(&["shop.sqlite"])).0.back, ["shop.sqlite"]);
    assert_same_bytes(&before, &all(&r.w.user));
}

#[test]
fn it_knows_what_would_be_lost_for_good() {
    let w = World::new();
    let outside = w.dir.path().join("Recordings");
    write(&outside, "one.mov", docx(3));
    write(&w.user, "node_modules/x/index.js", "x\n");
    write(&w.user, "video/trip.mov", docx(4));
    write(&w.user, "video/old/repo/.git/HEAD", "ref\n");
    let large = fs::File::create(w.user.join("video/film.mov")).unwrap();
    large.set_len(101 * 1000 * 1000).unwrap();
    drop(large);
    let r = Room::new(w);
    let lost = |paths: &[&str]| {
        let paths: Vec<String> = paths.iter().map(|p| p.to_string()).collect();
        let l = r.w.git.desk_lost(&r.desk, &paths).unwrap();
        let names: Vec<String> = l.files.iter().map(|f| f.path.clone()).collect();
        (names, l.count, l.bytes)
    };
    // Before the first look we have nothing.
    assert_eq!(lost(&["src/a.ts"]).0, ["src/a.ts"]);
    r.message(A);
    assert_eq!(lost(&["src", "node_modules", "gone.txt", "video/*.txt"]), (vec![], 0, 0));
    assert_eq!(lost(&["video/*.mov"]), (vec!["video/film.mov".into()], 1, 101_000_000));
    if cfg!(windows) {
        assert_eq!(lost(&["VIDEO\\F?LM.MOV"]).0, ["video/film.mov"]);
        assert_eq!(lost(&["Video"]).0.len(), 2);
    }
    let all_of = lost(&["video"]);
    assert_eq!((all_of.0.len(), all_of.0[1].as_str()), (2, "video/old/repo/.git"));
    assert_eq!(lost(&[]).0, ["video/film.mov"]);
    let full = outside.to_string_lossy().into_owned();
    let (names, _, bytes) = lost(&[&full]);
    assert_eq!((names.len(), bytes), (1, docx(3).len() as u64));
    assert_eq!(lost(&["../Recordings"]).0, names);
    // It changed after the last look.
    write(&r.w.user, "src/a.ts", "just now\n");
    assert_eq!(lost(&["src"]).0, ["src/a.ts"]);
}

#[test]
fn recovery_keeps_shortened_text_during_an_unfinished_undo() {
    let r = Room::new(World::new());
    r.message(A);
    r.edit(A, "src/a.ts", "agent text\n");
    r.undo(A, None, None);
    let log = r.w.dir.path().join("data/desks/p/log");
    let text = fs::read_to_string(&log).unwrap();
    let end = text.trim_end().rfind('\n').unwrap() + 1;
    assert!(text[end..].contains("undone"));
    fs::write(&log, &text[..end]).unwrap();
    write(&r.w.user, "src/a.ts", "line 1\n");
    let short = sh(&r.w.user, &["hash-object", "src/a.ts"]);
    let git = git::Git::new(r.w.dir.path().join("data")).unwrap();
    git.desk_look(&r.desk, None).unwrap();
    assert_eq!(r.text("src/a.ts"), "agent text\n");
    assert!(fs::read_to_string(&log).unwrap().contains(&short));
}

#[cfg(windows)]
#[test]
fn recovery_keeps_the_record_when_the_held_folder_cannot_be_removed() {
    use std::os::windows::fs::OpenOptionsExt;
    let r = Room::new(World::new());
    let path = r.w.user.join("video");
    fs::create_dir(&path).unwrap();
    r.w.git.desk_aside(&r.desk, &A.to_string(), "Clean up", std::slice::from_ref(&path)).unwrap();
    let held = r.w.git.held().pop().unwrap();
    fs::create_dir(&path).unwrap();
    // A handle to the directory that shares reads and writes but not removal.
    let handle = fs::File::options().read(true).share_mode(3).custom_flags(0x02000000).open(&held.to).unwrap();
    assert!(r.w.git.held_back(&held.id, None).is_err());
    assert_eq!(r.w.git.held()[0].id, held.id);
    drop(handle);
    r.w.git.held_back(&held.id, None).unwrap();
    assert!(r.w.git.held().is_empty());
}

#[test]
fn what_was_moved_away_comes_back() {
    let w = World::new();
    let outside = w.dir.path().join("Recordings");
    write(&outside, "one.mov", docx(3));
    for n in 1..4u8 {
        write(&w.user, &format!("video/{n}.mov"), docx(n));
    }
    write(&w.user, "big.mov", docx(9));
    let before = all(&w.user);
    let r = Room::new(w);
    let t = A.to_string();
    r.message(A);
    let second = r.message(A);
    let aside = |names: &[&str]| {
        let paths: Vec<PathBuf> = names.iter().flat_map(|n| git::matching(&r.w.user, n, true)).collect();
        r.w.git.desk_begin(&r.desk, &t, "d", &[]).unwrap();
        let did = r.w.git.desk_aside(&r.desk, &t, "Clean up", &paths).unwrap();
        r.w.git.desk_end(&r.desk, &t, "d", &[]).unwrap();
        did
    };
    let full = outside.to_string_lossy().into_owned();
    let (went, left) = aside(&["video", "big.mov", &full, ".git", "../.."]);
    assert_eq!((went.len(), left.len()), (3, 2), "{went:?} {left:?}");
    assert!(!r.w.user.join("video").exists() && !outside.exists() && r.w.user.join(".git").exists());
    assert!(r.names(A).contains(&"big.mov".to_string()) && r.names(A).contains(&"video/2.mov".to_string()));
    // The user makes something with the same name in the meantime.
    write(&r.w.user, "big.mov", "mine now");
    write(&r.w.user, "video/new.mov", "also mine");
    let (u, _) = r.undo(A, Some(&second), None);
    assert!(u.left.iter().any(|l| l.path == "big.mov"), "{u:?}");
    assert_eq!((r.text("big.mov"), r.text("video/new.mov")), ("mine now".into(), "also mine".into()));
    assert_eq!((read(&r.w.user, "video/2.mov"), read(&outside, "one.mov")), (docx(2), docx(3)));
    fs::remove_file(r.w.user.join("big.mov")).unwrap();
    fs::remove_file(r.w.user.join("video/new.mov")).unwrap();
    let (u, _) = r.undo(A, None, None);
    assert!(u.left.is_empty(), "{u:?}");
    assert_same_bytes(&before, &all(&r.w.user));
    assert!(r.names(A).is_empty());
    // One of them, and never a second time.
    aside(&["video/1.mov", "video/2.mov"]);
    let (u, _) = r.undo(A, None, Some(&["video/1.mov"]));
    assert_eq!(u.back, ["video/1.mov"]);
    assert!(!r.w.user.join("video/2.mov").exists());
    // What nobody took back stays, also when the task and its folder are gone for good. Only the user deletes it.
    aside(&[&full]);
    r.w.git.remove(&t).unwrap();
    r.w.git.remove(&B.to_string()).unwrap();
    assert!(!r.w.dir.path().join("data/desks/p").exists());
    let held = r.w.git.held();
    assert_eq!(held.len(), 2, "{held:?}");
    assert_eq!((held[0].title.as_str(), held[0].folder, held[0].bytes), ("Clean up", true, docx(3).len() as u64));
    assert_eq!((held[1].path.file_name().unwrap().to_str().unwrap(), held[1].folder), ("2.mov", false));
    write(&r.w.user, "video/2.mov", "mine now");
    assert!(
        r.w.git.held_back(&held[1].id, None).is_err_and(|p| p.kind == ProblemKind::Taken)
            && r.text("video/2.mov") == "mine now"
    );
    // With another name, as long as that one is free too and can be a name.
    let other = |name| r.w.git.held_back(&held[1].id, Some(name));
    assert!(other("2.mov").is_err_and(|p| p.kind == ProblemKind::Taken));
    for odd in ["", "..", "a/b", r"..\x", "C:", "x.", "x ", "nul.mov", "a?"] {
        assert!(other(odd).is_err_and(|p| p.kind == ProblemKind::Other), "{odd}");
    }
    assert_eq!(r.w.git.held().len(), 2);
    other("2 (2).mov").unwrap();
    assert_eq!((read(&r.w.user, "video/2 (2).mov"), r.text("video/2.mov")), (docx(2), "mine now".into()));
    assert!(other("3.mov").is_err());
    // A folder goes into the one that is there now, but not a part of it.
    write(&outside, "one.mov", "mine now");
    assert!(r.w.git.held_back(&held[0].id, None).is_err_and(|p| p.kind == ProblemKind::Taken));
    assert_eq!(read(&outside, "one.mov"), b"mine now");
    fs::remove_dir_all(&outside).unwrap();
    r.w.git.held_delete(&held[0].id).unwrap();
    assert!(r.w.git.held().is_empty() && !outside.exists());
    for odd in ["..", "../../x", "nothing"] {
        assert!(r.w.git.held_delete(odd).is_err() && r.w.git.held_back(odd, None).is_err());
    }
    assert!(!r.w.dir.path().join("data/aside").join(A).exists());
}

/// What the rules do before a command that deletes.
#[test]
fn only_what_nobody_has_is_moved_before_a_command_deletes_it() {
    let w = World::new();
    write(&w.user, "node_modules/x/index.js", "x\n");
    write(&w.user, "video/small.mov", docx(4));
    for f in ["video/film.mov", "other/film.mov"] {
        write(&w.user, f, "");
        fs::File::options().write(true).open(w.user.join(f)).unwrap().set_len(101 * 1000 * 1000).unwrap();
    }
    let outside = w.dir.path().join("Recordings");
    write(&outside, "one.mov", docx(3));
    let before = all(&w.user);
    let r = Room::new(w);
    r.message(A);
    let t = A.to_string();
    let names = |n: &[&str]| n.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    r.w.git.desk_begin(&r.desk, &t, "d", &[]).unwrap();
    let went = r
        .w
        .git
        .desk_rescue(&r.desk, &t, "Clean up", &found(&r.w.user, &["src", "node_modules", "video/*", "nothing"]), false)
        .unwrap();
    assert_eq!((went.went, went.left.len(), went.bytes), (names(&["video/film.mov"]), 0, 101_000_000));
    for gone in ["src", "node_modules", "video"] {
        fs::remove_dir_all(r.w.user.join(gone)).unwrap();
    }
    r.w.git.desk_end(&r.desk, &t, "d", &[]).unwrap();
    let (u, _) = r.undo(A, None, None);
    assert!(u.left.is_empty(), "{u:?}");
    let mut want = before;
    want.retain(|k, _| !k.starts_with("node_modules"));
    assert_same_bytes(&want, &all(&r.w.user));

    // Another task runs a command while this one is taken back. It didn't make those files.
    r.w.git.desk_begin(&r.desk, &t, "d2", &[]).unwrap();
    r.w.git.desk_rescue(&r.desk, &t, "Clean up", &found(&r.w.user, &["video"]), false).unwrap();
    r.w.git.desk_end(&r.desk, &t, "d2", &[]).unwrap();
    r.w.git.desk_begin(&r.desk, &B.to_string(), "b", &[]).unwrap();
    r.undo(A, None, None);
    r.w.git.desk_rescue(&r.desk, &t, "Clean up", &found(&r.w.user, &["other"]), false).unwrap();
    r.w.git.held_back(&r.w.git.held()[0].id, None).unwrap();
    assert!(r.names(B).is_empty(), "{:?}", r.names(B));
    r.w.git.desk_end(&r.desk, &B.to_string(), "b", &[]).unwrap();

    // From a copy only what is outside of it counts.
    let c = r.w.git.copy(&r.w.project, &"t".to_string()).unwrap();
    let t = "t".to_string();
    let desk = Desk { key: t.clone(), top: c.folder.clone() };
    let full = outside.to_string_lossy().into_owned();
    let went = r.w.git.desk_rescue(&desk, &t, "Clean up", &found(&c.folder, &["src", &full]), true).unwrap();
    assert!(went.went.len() == 1 && !outside.exists() && c.folder.join("src").exists(), "{went:?}");
    let (back, left) = r.w.git.aside_back(&desk, &t, &c.start, false).unwrap();
    assert!(back.len() == 1 && left.is_empty() && read(&outside, "one.mov") == docx(3));
}

#[test]
fn a_commit_with_hundreds_of_files() {
    let r = Room::new(World::new());
    r.message(A);
    let name = |n: usize| format!("packages/a-folder-with-a-long-name/and-another-one-in-it/component-number-{n}.ts");
    r.command(A, |top| (0..600).for_each(|n| write(top, &name(n), format!("{n}\n"))));
    let start = std::time::Instant::now();
    let d = r.w.git.desk_draft(&r.desk, &A.to_string()).unwrap();
    let c = r.w.git.desk_commit(&r.desk, &A.to_string(), &d.did.state, "Many", &[]).unwrap();
    println!("600 files: {:?}", start.elapsed());
    assert_eq!(c.lines.files, 600);
    assert_eq!(sh(&r.w.user, &["status", "--porcelain"]), "");
    assert_eq!(sh(&r.w.user, &["show", &format!("HEAD:{}", name(599))]), "599");
}

#[test]
fn a_large_file_is_kept_just_before_a_step_that_names_it() {
    let r = Room::new(World::documents());
    // Together more than what is kept of files that nobody touched, so the largest have no copy yet.
    for n in 0..5 {
        write(&r.w.user, &format!("{n}.mov"), vec![n as u8; 80_000_000]);
    }
    r.message(A);
    let lost = r.w.git.desk_lost(&r.desk, &[]).unwrap();
    assert!(lost.count > 0, "{lost:?}");
    let film = lost.files[0].path.clone();
    let bytes = std::fs::read(r.w.user.join(&film)).unwrap();
    r.w.git.desk_before(&r.desk, std::slice::from_ref(&film)).unwrap();
    r.w.git.desk_look(&r.desk, None).unwrap();
    assert_eq!(r.w.git.desk_lost(&r.desk, std::slice::from_ref(&film)).unwrap().count, 0);
    r.edit(A, &film, "cut");
    let (u, _) = r.undo(A, None, None);
    assert_eq!((u.back, u.left.len()), (vec![film.clone()], 0));
    assert!(std::fs::read(r.w.user.join(&film)).unwrap() == bytes);
}

#[test]
fn versions_that_look_alike_take_little_room() {
    let r = Room::new(World::documents());
    // Words that can't be made smaller by themselves.
    let mut n = 7u64;
    let mut word = || {
        n = n.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        format!("{n:x}\n")
    };
    let text: Vec<String> = (0..20_000).map(|_| word()).collect();
    write(&r.w.user, "long.txt", text.concat());
    let m = r.message(A);
    for n in 0..8 {
        let mut new = text.clone();
        new[n * 1000] = "agent\n".into();
        r.edit(A, "long.txt", new.concat());
    }
    let size = || all(&r.w.dir.path().join("data/desks/p/store.git")).values().map(|v| v.0.len()).sum::<usize>();
    let before = size();
    r.w.git.desk_tidy(&r.desk).unwrap();
    println!("store: {before}, then {}", size());
    assert!(size() * 4 < before, "{before}, then {}", size());
    // All of it can still be undone, also after a second time.
    r.w.git.desk_tidy(&r.desk).unwrap();
    let (u, _) = r.undo(A, Some(&m), None);
    assert_eq!(u.back, ["long.txt"]);
    assert_eq!(r.text("long.txt"), text.concat());
}

#[test]
fn windows_line_ends_of_a_checkout_come_back_exactly() {
    let w = World::new();
    sh(&w.user, &["config", "core.autocrlf", "true"]);
    for f in ["a", "b", "c", "dead"] {
        fs::remove_file(w.user.join(format!("src/{f}.ts"))).unwrap();
    }
    sh(&w.user, &["checkout", "-q", "--", "src"]);
    // The list of Git is only trusted for files that are older than it.
    std::thread::sleep(std::time::Duration::from_millis(1100));
    sh(&w.user, &["update-index", "--refresh"]);
    sh(&w.user, &["update-index", "--force-write-index"]);
    let before = all(&w.user);
    assert!(read_text(&w.user, "src/a.ts").contains("line 1\r\n"));
    let r = Room::new(w);
    r.message(A);
    r.edit(A, "src/a.ts", lines(&[(4, "agent")]).replace('\n', "\r\n"));
    r.command(A, |top| {
        fs::remove_file(top.join("src/b.ts")).unwrap();
        // Touched, and the same bytes.
        let same = fs::read(top.join("src/c.ts")).unwrap();
        fs::write(top.join("src/c.ts"), same).unwrap();
    });
    let d = r.did(A, None);
    let files: Vec<_> = d.files.iter().map(|f| (f.path.as_str(), f.added, f.removed)).collect();
    assert_eq!(files, [("src/a.ts", 1, 1), ("src/b.ts", 0, 40)]);
    r.undo(A, None, None);
    assert_same_bytes(&before, &all(&r.w.user));
}

#[test]
fn a_renamed_file_goes_back_under_its_old_name() {
    let r = Room::new(World::new());
    r.message(A);
    r.command(A, |top| fs::rename(top.join("src/a.ts"), top.join("src/z.ts")).unwrap());
    let d = r.did(A, None);
    assert!(d.files.len() == 1 && d.files[0].state == FileState::Renamed, "{d:?}");
    r.undo(A, None, Some(&["src/z.ts"]));
    assert!(r.w.user.join("src/a.ts").exists() && !r.w.user.join("src/z.ts").exists());
    // Only other capitals, which on Windows is the same file.
    r.command(A, |top| fs::rename(top.join("src/a.ts"), top.join("src/A.ts")).unwrap());
    r.undo(A, None, None);
    let names: Vec<_> = visible(&r.w.user).into_keys().filter(|k| k.to_lowercase() == "src/a.ts").collect();
    assert_eq!(names, ["src/a.ts"]);
    assert_eq!(r.text("src/a.ts"), lines(&[]));
}

#[cfg(windows)]
#[test]
fn a_file_that_is_locked_is_only_that_file() {
    use std::os::windows::fs::OpenOptionsExt;
    let r = Room::new(World::documents());
    let hold = |p: &str, share| fs::OpenOptions::new().read(true).share_mode(share).open(r.w.user.join(p)).unwrap();
    // Nobody can even read this one.
    let shut = hold("unix.txt", 0);
    r.message(A);
    r.edit(A, "notes.txt", "agent\n");
    r.edit(A, "Brief aan oma.docx", docx(9));
    drop(shut);
    // Word lets others read it, but not write.
    let word = hold("Brief aan oma.docx", 1);
    let (u, _) = r.undo(A, None, None);
    assert_eq!((u.back, u.left.len()), (vec!["notes.txt".to_string()], 1));
    assert!(u.left[0].why.contains("another program"), "{:?}", u.left);
    drop(word);
    let (u, _) = r.undo(A, None, None);
    assert_eq!(u.back, ["Brief aan oma.docx"]);
    assert_eq!(read(&r.w.user, "Brief aan oma.docx"), docx(1));
}

#[cfg(windows)]
#[test]
fn a_file_that_is_only_online_is_never_read() {
    let r = Room::new(World::documents());
    // What OneDrive gives a file that isn't on this computer. Nothing can be read of it here: somebody else holds it.
    let path = r.w.user.join("cijfers/2026.xlsx");
    assert!(program("attrib").args(["+O"]).arg(&path).status().unwrap().success());
    use std::os::windows::fs::OpenOptionsExt;
    let held = fs::OpenOptions::new().read(true).share_mode(0).open(&path).unwrap();
    r.message(A);
    drop(held);
    r.command(A, |top| {
        program("attrib").args(["-O"]).arg(&path).status().unwrap();
        write(top, "cijfers/2026.xlsx", docx(7));
    });
    let d = r.did(A, None);
    assert_eq!(d.no_undo.len(), 1, "{d:?}");
    assert!(d.no_undo[0].why.contains("only online"), "{d:?}");
    let (u, _) = r.undo(A, None, None);
    assert_eq!(left(&u), ["cijfers/2026.xlsx"]);
    assert_eq!(read(&r.w.user, "cijfers/2026.xlsx"), docx(7));
}

#[test]
fn never_through_a_link() {
    let w = World::new();
    let outside = w.dir.path().join("outside");
    write(&outside, "secret.txt", "not yours\n");
    let r = Room::new(w);
    r.message(A);
    r.edit(A, "src/a.ts", "agent\n");
    r.command(A, |top| junction(&top.join("linked"), &outside));
    r.edit(A, "linked/secret.txt", "changed\n");
    assert_eq!(r.names(A), ["src/a.ts"]);
    // The folder with the changed file becomes a link.
    fs::rename(r.w.user.join("src"), outside.join("src")).unwrap();
    junction(&r.w.user.join("src"), &outside.join("src"));
    let (u, _) = r.undo(A, None, None);
    assert!(u.back.is_empty(), "{u:?}");
    assert_eq!(read_text(&outside, "src/a.ts"), "agent\n");
}

/// The engine is killed at every place where it can be killed while it writes.
#[test]
fn a_crash_in_the_middle_of_an_undo_puts_everything_back() {
    for cut in 0..4 {
        let w = World::new();
        unfinished(&w);
        let r = Room::new(w);
        r.message(A);
        for f in ["src/a.ts", "src/b.ts"] {
            r.edit(A, f, r.text(f).replace("line 20\n", "agent\n"));
        }
        r.edit(A, "new.txt", "agent\n");
        r.command(A, |top| fs::remove_file(top.join("mine.txt")).unwrap());
        let (names, before) = (r.names(A), visible(&r.w.user));
        r.undo(A, None, None);
        let after = visible(&r.w.user);
        // As if it never said that it was done, and only got this far.
        let log = r.w.dir.path().join("data/desks/p/log");
        let text = fs::read_to_string(&log).unwrap();
        let end = text.trim_end().rfind('\n').unwrap() + 1;
        assert!(text[end..].contains("undone"));
        fs::write(&log, format!("{}{}", &text[..end], if cut == 3 { "{\"is\":\"undo" } else { "" })).unwrap();
        for f in ["src/b.ts", "new.txt"].iter().take(cut) {
            match before.get(*f) {
                Some((b, _)) => write(&r.w.user, f, b),
                None => fs::remove_file(r.w.user.join(f)).unwrap(),
            }
        }
        if cut == 1 {
            // Half written.
            let half = &after["src/a.ts"].0;
            write(&r.w.user, "src/a.ts", &half[..half.len() / 2]);
        }
        let git = git::Git::new(r.w.dir.path().join("data")).unwrap();
        git.desk_look(&r.desk, None).unwrap();
        assert_same_bytes(&before, &visible(&r.w.user));
        let d = git.desk_did(&r.desk, &A.to_string(), None).unwrap();
        assert_eq!(d.files.into_iter().map(|f| f.path).collect::<Vec<_>>(), names);
    }
}

#[test]
fn a_crash_while_the_agent_works_loses_nothing_of_what_it_did() {
    let r = Room::new(World::new());
    let first = r.message(A);
    let t = A.to_string();
    r.edit(A, "src/b.ts", "named\n");
    r.w.git.desk_begin(&r.desk, &t, "c", &[]).unwrap();
    write(&r.w.user, "src/a.ts", "by a command\n");
    // The engine is gone here, in the middle of the command and of writing a line.
    let log = r.w.dir.path().join("data/desks/p/log");
    let text = fs::read(&log).unwrap();
    fs::write(&log, [&text[..], b"{\"is\":\"look\",\"at\":12"].concat()).unwrap();
    let git = git::Git::new(r.w.dir.path().join("data")).unwrap();
    git.desk_over(&r.desk, &t, true).unwrap();
    git.desk_look(&r.desk, None).unwrap();
    let d = git.desk_did(&r.desk, &t, None).unwrap();
    let files: Vec<_> = d.files.iter().map(|f| (f.path.as_str(), f.maybe)).collect();
    assert_eq!(files, [("src/a.ts", true), ("src/b.ts", false)]);
    let (u, _) =
        git.desk_undo(&r.desk, &t, Some(&first), Some(&["src/a.ts".into(), "src/b.ts".into()]), false).unwrap();
    assert_eq!(u.back.len(), 2);
    assert_eq!(sh(&r.w.user, &["status", "--porcelain"]), "");
}

#[test]
fn a_commit_in_a_linked_worktree_preserves_split_staging() {
    let mut w = World::new();
    let main = w.user.clone();
    let other = w.dir.path().join("linked");
    sh(&main, &["worktree", "add", "-q", "-b", "other", other.to_str().unwrap()]);
    w.user = other;
    write(&w.user, "src/b.ts", "my staging");
    sh(&w.user, &["add", "src/b.ts"]);
    sh(&w.user, &["update-index", "--split-index"]);
    let r = Room::new(w);
    r.message(A);
    r.edit(A, "src/a.ts", "agent");
    let task = A.to_string();
    let draft = r.w.git.desk_draft(&r.desk, &task).unwrap();
    r.w.git.desk_commit(&r.desk, &task, &draft.did.state, "task", &[]).unwrap();
    assert_eq!(sh(&r.w.user, &["show", "HEAD:src/a.ts"]), "agent");
    assert_eq!(sh(&r.w.user, &["show", ":src/b.ts"]), "my staging");
    assert_eq!(sh(&r.w.user, &["diff", "--cached", "--name-only"]), "src/b.ts");
    assert_eq!(sh(&main, &["status", "--porcelain"]), "");
    assert_eq!(sh(&main, &["log", "-1", "--format=%s"]), "base");
}

#[test]
fn a_commit_in_a_new_repository_can_roll_back_the_first_index() {
    let w = World::empty();
    sh(&w.user, &["init", "-q", "-b", "main"]);
    let r = Room::new(w);
    r.message(A);
    r.edit(A, "first.txt", "agent");
    let task = A.to_string();
    let draft = r.w.git.desk_draft(&r.desk, &task).unwrap();
    let commit = || r.w.git.desk_commit(&r.desk, &task, &draft.did.state, "first", &[]);
    let lock = r.w.user.join(".git/refs/heads/main.lock");
    fs::write(&lock, "mine").unwrap();
    assert!(!r.w.user.join(".git/index").exists());
    assert!(commit().is_err());
    assert!(!r.w.user.join(".git/index").exists());
    assert!(!r.w.user.join(".git/index.lock").exists());
    assert_eq!(fs::read_to_string(&lock).unwrap(), "mine");
    fs::remove_file(lock).unwrap();
    commit().unwrap();
    assert_eq!(sh(&r.w.user, &["show", "HEAD:first.txt"]), "agent");
    assert_eq!(sh(&r.w.user, &["status", "--porcelain"]), "");
}

#[test]
fn a_commit_has_only_the_work_of_the_task() {
    let w = World::new();
    unfinished(&w);
    let r = Room::new(w);
    r.message(A);
    let was = |args: &[&str]| sh(&r.w.user, args);
    let (staged, stash) = (was(&["diff", "--cached"]), was(&["stash", "list"]));
    r.edit(A, "src/a.ts", lines(&[(9, "agent")]));
    // In a file with work of the user that isn't committed, and in one that is staged.
    r.edit(A, "src/b.ts", r.text("src/b.ts").replace("line 20\n", "agent\n"));
    r.edit(A, "src/c.ts", r.text("src/c.ts").replace("line 15\n", "agent\n"));
    r.edit(A, "mine.txt", "new and mine\nagent\n");
    r.edit(A, "new.ts", "agent\n");
    r.edit(A, "login.ts", concat!("const key = \"ghp_", "0123456789abcdefghijABCDEFGHIJ012345\"\n"));
    r.edit(A, ".env", "KEY=other\n");
    r.command(A, |top| fs::remove_file(top.join("src/dead.ts")).unwrap());
    let before = visible(&r.w.user);

    let d = r.w.git.desk_draft(&r.desk, &A.to_string()).unwrap();
    assert_eq!(d.branch, "main");
    let files: Vec<_> = d.did.files.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(files, ["new.ts", "src/a.ts", "src/b.ts", "src/c.ts", "src/dead.ts"]);
    let out: Vec<_> = d.left.iter().map(|l| l.path.as_str()).collect();
    assert_eq!(out, [".env", "login.ts", "mine.txt"], "{:?}", d.left);
    assert_same(&before, &visible(&r.w.user));
    assert!(r.w.git.desk_commit(&r.desk, &A.to_string(), "0", "x", &[]).is_err());

    let c =
        r.w.git.desk_commit(&r.desk, &A.to_string(), &d.did.state, "Fix it\n\nBecause.", &["new.ts".into()]).unwrap();
    assert_eq!(was(&["rev-parse", "HEAD"]), c.commit);
    assert_eq!(
        was(&["show", "--format=%an %s", "--name-only", "HEAD"]),
        "Jan de Tester Fix it\n\nsrc/a.ts\nsrc/b.ts\nsrc/c.ts\nsrc/dead.ts"
    );
    assert_eq!(was(&["show", "HEAD:src/b.ts"]), lines(&[(20, "agent")]).trim_end());
    assert_eq!(was(&["show", "HEAD:src/c.ts"]), lines(&[(15, "agent")]).trim_end());
    // The user's own work is as it was: in the folder, staged and not staged.
    assert_same(&before, &visible(&r.w.user));
    let strip = |d: String| {
        d.lines()
            .filter(|l| l.starts_with(['+', '-']) && !l.starts_with("+++") && !l.starts_with("---"))
            .map(String::from)
            .collect::<Vec<_>>()
    };
    assert_eq!(strip(was(&["diff", "--cached"])), strip(staged));
    assert_eq!(was(&["stash", "list"]), stash);
    assert_eq!(strip(was(&["diff", "--", "src/b.ts"])), ["-line 1", "+mine, not committed"]);
    assert_eq!(was(&["diff", "--name-only"]), "src/b.ts\nsrc/c.ts");
    // Nothing is left of these, only what stayed out.
    let d = r.w.git.desk_draft(&r.desk, &A.to_string()).unwrap();
    assert_eq!(d.did.files.iter().map(|f| f.path.as_str()).collect::<Vec<_>>(), ["new.ts"]);
}

#[test]
fn nothing_of_the_users_git_changes_by_itself() {
    let w = World::new();
    unfinished(&w);
    sh(&w.user, &["stash", "push", "-q", "--", "src/b.ts"]);
    let inside = |w: &World| {
        let mut a = all(&w.user);
        a.retain(|k, _| k.starts_with(".git/"));
        a
    };
    let before = inside(&w);
    let r = Room::new(w);
    let m = r.message(A);
    r.edit(A, "src/a.ts", "x\n");
    r.command(A, |top| write(top, "y.txt", "y\n"));
    r.did(A, Some(&m));
    r.undo(A, None, None);
    assert_same(&before, &inside(&r.w));
}

#[test]
fn files_from_elsewhere_never_overwrite() {
    let r = Room::new(World::new());
    write(&r.w.user, "taken.txt", "mine\n");
    write(&r.w.user, ".env", "KEY=1\n");
    let put = |path: &str, b: Option<&str>, a: &str| Put {
        path: path.into(),
        before: b.map(|b| b.as_bytes().to_vec()),
        after: Some(a.as_bytes().to_vec()),
        program: false,
    };
    let files = || {
        vec![
            put("taken.txt", None, "other\n"),
            put("free.txt", None, "new\n"),
            put(".env", None, "KEY=2\n"),
            put("src/a.ts", Some(&lines(&[])), &lines(&[(1, "agent")])),
        ]
    };
    let t = A.to_string();
    let (came, stayed) = r.w.git.desk_put(&r.desk, &t, files(), true, false).unwrap();
    assert_eq!((came.len(), stayed.len()), (2, 2));
    assert!(!r.w.user.join("free.txt").exists(), "all or nothing");
    let (came, stayed) = r.w.git.desk_put(&r.desk, &t, files(), false, false).unwrap();
    assert_eq!(came, ["free.txt", "src/a.ts"]);
    assert_eq!(stayed.len(), 2);
    assert_eq!((r.text("taken.txt"), r.text(".env")), ("mine\n".into(), "KEY=1\n".into()));
    // They are changes of the task, so they can be undone.
    r.undo(A, None, None);
    assert!(!r.w.user.join("free.txt").exists() && r.text("src/a.ts") == lines(&[]));
}

#[test]
fn the_folder_of_the_user_stays_when_a_task_goes() {
    let r = Room::new(World::new());
    r.message(A);
    r.edit(A, "src/a.ts", "agent\n");
    let before = all(&r.w.user);
    r.w.git.remove(&A.to_string()).unwrap();
    assert_eq!(r.names(B), Vec::<String>::new());
    r.w.git.remove(&B.to_string()).unwrap();
    assert!(!r.w.dir.path().join("data/desks/p").exists());
    assert_same(&before, &all(&r.w.user));
}

/// Two tasks and the user do things at random. Whatever is undone, every line that the user or the other task wrote last is
/// still there.
#[test]
fn hard_to_lose_anything() {
    let seeds = std::env::var("SAVRION_SEEDS").ok().and_then(|s| s.parse().ok()).unwrap_or(2u64);
    for seed in 1..=seeds {
        let mut n = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15);
        let mut dice = |max: usize| {
            n ^= n << 13;
            n ^= n >> 7;
            n ^= n << 17;
            (n % max as u64) as usize
        };
        let w = if seed % 2 == 0 { World::new() } else { World::documents() };
        let files = ["one.txt", "two.txt", "in/three.txt"];
        for f in files {
            write(&w.user, f, lines(&[]));
        }
        let r = Room::new(w);
        let (mut a, mut b) = (vec![r.message(A)], vec![r.message(B)]);
        for round in 0..30 {
            let file = files[dice(3)];
            let path: PathBuf = r.w.user.join(file);
            let who = dice(3);
            let old = fs::read_to_string(&path).unwrap_or_default();
            let mut text: Vec<String> = old.lines().map(String::from).collect();
            let line = format!("{} {round}", ["user", "a", "b"][who]);
            match dice(6) {
                0 if who > 0 => {
                    let t = [A, B][who - 1];
                    let from = if who == 1 { &a } else { &b };
                    let one = dice(from.len());
                    let from = (dice(2) == 0).then(|| from[one].as_str());
                    let (mine, others) = ([" a ", " b "][who - 1].trim(), ["b", "a"][who - 1]);
                    let before: Vec<(&str, String)> =
                        files.iter().map(|f| (*f, fs::read_to_string(r.w.user.join(f)).unwrap_or_default())).collect();
                    r.undo(t, from, None);
                    for (f, old) in before {
                        let now = fs::read_to_string(r.w.user.join(f)).unwrap_or_default();
                        for l in old.lines().filter(|l| l.starts_with("user ") || l.starts_with(&format!("{others} ")))
                        {
                            assert!(
                                now.lines().any(|n| n == l),
                                "seed {seed}, round {round}: {t} lost {l:?} in {f} ({mine})\n{now}"
                            );
                        }
                    }
                    continue;
                }
                1 if who > 0 => {
                    let m = r.message([A, B][who - 1]);
                    if who == 1 {
                        a.push(m)
                    } else {
                        b.push(m)
                    }
                    continue;
                }
                2 => text.push(line),
                _ if text.is_empty() => text.push(line),
                _ => {
                    let i = dice(text.len());
                    text[i] = line;
                }
            }
            let text = text.join("\n") + "\n";
            match who {
                0 => {
                    write(&r.w.user, file, text);
                    // The user types while nobody works.
                    r.did(A, None);
                }
                w if dice(2) == 0 => r.edit([A, B][w - 1], file, text),
                w => {
                    r.command([A, B][w - 1], |top| write(top, file, text));
                    r.did(A, None);
                }
            }
        }
    }
}

/// Not a test but a measurement: a look at 20,000 files where nothing changed.
/// `cargo test -p git --test desk twenty_thousand -- --ignored --nocapture`
#[test]
#[ignore]
fn a_look_at_twenty_thousand_files() {
    let r = Room::new(World::documents());
    for i in 0..20_000 {
        write(&r.w.user, &format!("notes/{}/{}/{i}.txt", i % 25, i % 40), format!("note {i}\n"));
    }
    r.message(A);
    for round in 1..=3 {
        let mut all: Vec<_> = (0..15)
            .map(|_| {
                let start = std::time::Instant::now();
                r.w.git.desk_look(&r.desk, None).unwrap();
                start.elapsed()
            })
            .collect();
        all.sort();
        println!("round {round}: {:?}, best {:?}, worst {:?}", all[7], all[0], all[14]);
    }
}

/// Not a test but a measurement: a folder of 1 GB without Git. `cargo test -p git --test desk -- --ignored --nocapture`
#[test]
#[ignore]
fn how_much_a_large_folder_takes() {
    let w = World::documents();
    let mut n = 1u64;
    let mut noise = |size: usize| -> Vec<u8> {
        let mut next = || {
            n = n.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (n >> 32) as u32
        };
        (0..size / 4).flat_map(|_| next().to_le_bytes()).collect()
    };
    for i in 0..4000 {
        write(&w.user, &format!("photos/{}/{i}.jpg", i % 40), noise(100_000));
    }
    for i in 0..8 {
        write(&w.user, &format!("video/{i}.mov"), noise(75_000_000));
    }
    let r = Room::new(w);
    let store = || all(&r.w.dir.path().join("data/desks/p")).values().map(|v| v.0.len()).sum::<usize>() / 1_000_000;
    for look in 1..=6 {
        let start = std::time::Instant::now();
        r.message(A);
        println!("look {look}: {:?}, {} MB kept", start.elapsed(), store());
    }
    let start = std::time::Instant::now();
    let lost = r.w.git.desk_lost(&r.desk, &[]).unwrap();
    println!("what would be lost: {} files, {} MB, in {:?}", lost.count, lost.bytes / 1_000_000, start.elapsed());
    // A step says that it will change this one, so it's kept after all.
    r.w.git.desk_before(&r.desk, &["video/7.mov".into()]).unwrap();
    r.edit(A, "video/7.mov", "agent");
    let (u, _) = r.undo(A, None, None);
    assert_eq!((u.back.len(), read(&r.w.user, "video/7.mov").len()), (1, 75_000_000));
    println!("{} MB kept", store());
    let start = std::time::Instant::now();
    r.w.git.desk_tidy(&r.desk).unwrap();
    println!("tidied in {:?}: {} MB", start.elapsed(), store());
}

/// Too large for our own store.
fn film(top: &Path, p: &str) {
    write(top, p, "film");
    fs::File::options().write(true).open(top.join(p)).unwrap().set_len(101_000_000).unwrap();
}

/// Packages that the project leaves out come back with one command. A folder that only has the name is of the user.
#[test]
fn packages_go_and_a_folder_with_their_name_stays() {
    let w = World::new();
    write(&w.user, ".gitignore", "node_modules/\n");
    write(&w.user, "node_modules/a/index.js", "1");
    for folder in ["venv", ".cache", "web/Pods"] {
        film(&w.user, &format!("{folder}/mine.wav"));
    }
    let r = Room::new(w);
    r.message(A);
    let rescue = |p: &str| {
        let got = r.w.git.desk_rescue(&r.desk, &A.to_string(), "t", &found(&r.w.user, &[p]), false).unwrap();
        (got.went, got.bytes)
    };
    assert_eq!(rescue("node_modules"), (vec![], 0));
    for folder in ["venv", ".cache", "web/Pods"] {
        assert_eq!(rescue(folder), (vec![folder.to_string()], 101_000_000));
        assert!(!r.w.user.join(folder).exists());
    }
}

/// `rm -rf link/` empties the folder behind the link, and `rm -rf link` only takes the link.
#[cfg(windows)]
#[test]
fn a_link_with_a_slash_is_what_is_behind_it() {
    let w = World::new();
    write(&w.user, "a.txt", "a");
    let outside = w.dir.path().join("films");
    film(&outside, "mine.mov");
    junction(&w.user.join("link"), &outside);
    let r = Room::new(w);
    r.message(A);
    let rescue = |p: &str| r.w.git.desk_rescue(&r.desk, &A.to_string(), "t", &found(&r.w.user, &[p]), false).unwrap();
    assert!(rescue("link").went.is_empty() && outside.join("mine.mov").exists());
    let got = rescue("link/");
    assert!(got.went.len() == 1 && got.went[0].ends_with("films/mine.mov"), "{got:?}");
    assert!(outside.exists() && !outside.join("mine.mov").exists());
}

/// On a Mac and Linux a script only starts with a mark on its file. It gets that again when it comes back.
#[cfg(unix)]
#[test]
fn a_script_still_starts_after_an_undo() {
    use std::os::unix::fs::PermissionsExt;
    let w = World::new();
    let mark = |path: &str| fs::set_permissions(w.user.join(path), fs::Permissions::from_mode(0o755)).unwrap();
    let text = "#!/bin/sh\necho it runs\n";
    // One that Git knows, and one that nobody added yet.
    for path in ["known.sh", "own.sh", "plain.txt"] {
        write(&w.user, path, text);
    }
    mark("known.sh");
    sh(&w.user, &["add", "known.sh", "plain.txt"]);
    commit_all(&w.user, "scripts");
    write(&w.user, "own.sh", text);
    mark("own.sh");
    let r = Room::new(w);
    let first = r.message(A);
    r.command(A, |top| {
        fs::remove_file(top.join("known.sh")).unwrap();
        fs::rename(top.join("own.sh"), top.join("moved.sh")).unwrap();
        fs::remove_file(top.join("plain.txt")).unwrap();
    });
    let runs = |path: &str| fs::metadata(r.w.user.join(path)).unwrap().permissions().mode() & 0o111 != 0;
    let (undo, back) = r.undo(A, Some(&first), None);
    assert!(undo.left.is_empty(), "{:?}", undo.left);
    for path in ["known.sh", "own.sh"] {
        assert!(runs(path), "{path}");
        let said = program(r.w.user.join(path)).output().unwrap();
        assert_eq!(said.stdout, b"it runs\n", "{path}");
    }
    assert!(!runs("plain.txt"));
    // And when the Undo itself is taken back.
    r.undo(A, Some(&back), None);
    assert!(runs("moved.sh"));
}

#[test]
fn what_was_kept_of_the_folder_goes_with_the_last_task_and_no_sooner() {
    let r = Room::new(World::new());
    let data = r.w.dir.path().join("data");
    for (task, file) in [(A, "src/a.ts"), (B, "src/b.ts")] {
        r.message(task);
        r.edit(task, file, "changed\n");
        r.did(task, None);
    }
    r.w.git.remove(&A.to_string()).unwrap();
    // The other task can still be undone.
    assert!(data.join("desks/p/store.git").is_dir());
    r.undo(B, None, None);
    assert_eq!(r.text("src/b.ts"), lines(&[]));

    r.w.git.remove(&B.to_string()).unwrap();
    assert!(!data.join("desks/p").exists());
    // Without another start.
    let began = std::time::Instant::now();
    while std::fs::read_dir(data.join("trash")).unwrap().next().is_some() {
        assert!(began.elapsed().as_secs() < 60, "it stays in the trash");
        r.later();
    }
    assert_eq!(r.text("src/a.ts"), "changed\n");
}
