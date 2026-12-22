//! An independent review of 15 December 2026: ways to lose work in the user's own folder.
//!
//! Each test is for one problem. One with `#[ignore]` still fails. Take the mark off once it's repaired:
//! `cargo test -j 4 -p git --test review_desk -- --ignored --test-threads=1`

mod common;
use common::*;
use git::{Desk, Did};
use protocol::Undo;
use std::fs;
use std::path::Path;
use std::time::Duration;

const A: &str = "task-a";
const B: &str = "task-b";

struct Room {
    w: World,
    desk: Desk,
    /// So all of this also holds for a list that stays in memory.
    _awake: git::Awake,
}

impl Room {
    fn new(w: World) -> Room {
        let desk = Desk { key: "p".into(), top: w.user.clone() };
        for t in [A, B] {
            w.git.sit(&desk, &t.to_string()).unwrap();
        }
        let _awake = w.git.desk_awake(&desk);
        Room { w, desk, _awake }
    }
    fn text(&self, p: &str) -> String {
        read_text(&self.w.user, p)
    }
    fn message(&self, task: &str) -> String {
        self.w.git.desk_look(&self.desk, Some(&task.to_string())).unwrap()
    }
    fn edit(&self, task: &str, path: &str, text: impl AsRef<[u8]>) {
        let (t, p) = (task.to_string(), [path.to_string()]);
        self.w.git.desk_before(&self.desk, &p).unwrap();
        self.w.git.desk_begin(&self.desk, &t, "e", &p).unwrap();
        write(&self.w.user, path, text);
        self.w.git.desk_end(&self.desk, &t, "e", &p).unwrap();
    }
    /// As the engine does: a look before it, and it waits for that.
    fn command(&self, task: &str, run: impl FnOnce(&Path)) {
        let t = task.to_string();
        self.w.git.desk_look(&self.desk, None).unwrap();
        self.w.git.desk_begin(&self.desk, &t, "c", &[]).unwrap();
        run(&self.w.user);
        self.w.git.desk_end(&self.desk, &t, "c", &[]).unwrap();
        self.w.git.desk_look(&self.desk, None).unwrap();
    }
    fn did(&self, task: &str) -> Did {
        self.w.git.desk_look(&self.desk, None).unwrap();
        self.w.git.desk_did(&self.desk, &task.to_string(), None).unwrap()
    }
    fn undo(&self, task: &str) -> Undo {
        self.w.git.desk_undo(&self.desk, &task.to_string(), None, None, false).unwrap().0
    }
}

fn large(path: &Path, size: u64) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, "film").unwrap();
    if cfg!(windows) {
        assert!(program("fsutil").args(["sparse", "setflag"]).arg(path).output().unwrap().status.success());
    }
    fs::OpenOptions::new().write(true).open(path).unwrap().set_len(size).unwrap();
}

#[test]
fn the_user_saves_while_a_command_runs() {
    let r = Room::new(World::documents());
    r.message(A);
    r.command(A, |top| write(top, "my letter.txt", "mine\n"));
    let d = r.did(A);
    assert!(d.files.iter().all(|f| f.maybe), "it's sure that the agent made it: {d:?}");
}

/// `write_one` writes over the old bytes. `finish` only knows a file that was cut off.
#[test]
fn a_crash_in_the_middle_of_writing_one_file() {
    let r = Room::new(World::documents());
    let (old, new) = (lines(&[(1, "of the user")]), lines(&[(1, "agent"), (39, "agent")]));
    write(&r.w.user, "notes.txt", &old);
    r.message(A);
    r.edit(A, "notes.txt", &new);
    r.did(A);
    r.undo(A);
    let log = r.w.dir.path().join("data/desks/p/log");
    let text = fs::read_to_string(&log).unwrap();
    let end = text.trim_end().rfind('\n').unwrap() + 1;
    fs::write(&log, &text[..end]).unwrap();
    write(&r.w.user, "notes.txt", [&old.as_bytes()[..100], &new.as_bytes()[100..]].concat());
    let git = git::Git::new(r.w.dir.path().join("data")).unwrap();
    git.desk_look(&r.desk, None).unwrap();
    let now = r.text("notes.txt");
    assert!(now == old || now == new, "{now}");
}

#[cfg(windows)]
#[test]
fn another_program_has_the_file_mapped() {
    use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
    unsafe extern "system" {
        fn CreateFileMappingW(
            f: *mut std::ffi::c_void,
            a: *const u8,
            p: u32,
            h: u32,
            l: u32,
            n: *const u16,
        ) -> *mut std::ffi::c_void;
        fn MapViewOfFile(m: *mut std::ffi::c_void, a: u32, h: u32, l: u32, n: usize) -> *mut std::ffi::c_void;
        fn UnmapViewOfFile(v: *mut std::ffi::c_void) -> i32;
    }
    let r = Room::new(World::documents());
    let old = "what the user wrote\n";
    write(&r.w.user, "notes.txt", old);
    r.message(A);
    let new = "this is the much longer text that the agent made of it\n".repeat(3);
    r.edit(A, "notes.txt", &new);
    r.did(A);
    let f = fs::OpenOptions::new().read(true).share_mode(7).open(r.w.user.join("notes.txt")).unwrap();
    // SAFETY: plain calls on a handle that lives long enough.
    let view = unsafe {
        let m = CreateFileMappingW(f.as_raw_handle().cast(), std::ptr::null(), 2, 0, 0, std::ptr::null());
        assert!(!m.is_null());
        MapViewOfFile(m, 4, 0, 0, 0)
    };
    assert!(!view.is_null());
    drop(f);
    let u = r.undo(A);
    let now = r.text("notes.txt");
    // SAFETY: what `MapViewOfFile` gave.
    unsafe { UnmapViewOfFile(view) };
    assert!(now == old || now == new, "{u:?}\n{now}");
}

#[test]
fn a_folder_takes_the_place_of_a_file() {
    let r = Room::new(World::documents());
    let was = r.text("notes.txt");
    r.message(A);
    r.command(A, |top| {
        fs::remove_file(top.join("notes.txt")).unwrap();
        write(top, "notes.txt/part 1.txt", "agent\n");
    });
    let d = r.did(A);
    let u = r.undo(A);
    assert_eq!(fs::read_to_string(r.w.user.join("notes.txt")).ok(), Some(was), "{d:?}\n{u:?}");
}

#[test]
fn files_that_a_command_writes_over_without_a_word() {
    let w = World::new();
    write(&w.user, ".gitignore", "data/\nup/\n*.db\n");
    write(&w.user, "data/measured.csv", vec![b'7'; 11_000_000]);
    write(&w.user, "dev.db", docx(1));
    write(&w.user, "aux.c", "int a;\n");
    for i in 0..2100 {
        write(&w.user, &format!("up/{i}.txt"), "upload\n");
    }
    let all = ["aux.c", "data/measured.csv", "dev.db", "up/7.txt"];
    let r = Room::new(w);
    r.message(A);
    r.command(A, |top| all.iter().for_each(|f| write(top, f, "x")));
    let d = r.did(A);
    let said: Vec<&str> = d.files.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(said, all);
}

#[test]
fn folders_that_have_the_name_of_packages() {
    let w = World::documents();
    large(&w.user.join("Pods/episode 1.wav"), 101_000_000);
    let r = Room::new(w);
    r.message(A);
    let got = r.w.git.desk_rescue(&r.desk, &A.to_string(), "t", &["Pods".into()], false).unwrap();
    assert_eq!(got.went, ["Pods"]);
}

#[test]
fn a_commit_in_a_submodule() {
    let w = World::new();
    let lib = w.dir.path().join("lib");
    fs::create_dir(&lib).unwrap();
    sh(&lib, &["init", "-q", "-b", "main"]);
    write(&lib, "lib.ts", "lib\n");
    commit_all(&lib, "lib");
    sh(
        &w.user,
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            "-q",
            &lib.to_string_lossy().replace('\\', "/"),
            "sub",
        ],
    );
    commit_all(&w.user, "with a submodule");
    let r = Room::new(w);
    r.message(A);
    r.edit(A, "sub/new.ts", "agent\n");
    r.edit(A, "sub/lib.ts", "agent\n");
    r.edit(A, "src/a.ts", "agent\n");
    let d = r.w.git.desk_draft(&r.desk, &A.to_string()).unwrap();
    r.w.git.desk_commit(&r.desk, &A.to_string(), &d.did.state, "work", &[]).unwrap();
    assert!(sh(&r.w.user, &["ls-tree", "HEAD", "sub"]).starts_with("160000 commit"));
}

/// It does what `let_steps_go` in the engine does: a command that can write waits for `desk_ready`, however long that takes.
#[test]
fn the_look_before_a_command_waits_for_another_look() {
    let w = World::new();
    for i in 0..3000 {
        write(&w.user, &format!("lib/{}/{i}.ts", i % 50), format!("export const n = {i}\n"));
    }
    let r = Room::new(w);
    r.message(A);
    r.message(B);
    {
        // So that the other look has something to read: a new file of 60 MB.
        write(&r.w.user, "film.mov", vec![1; 60_000_000]);
        std::thread::scope(|scope| {
            scope.spawn(|| r.message(B));
            std::thread::sleep(Duration::from_millis(60));
            write(&r.w.user, "src/a.ts", lines(&[(5, "an hour of my own work")]));
            r.w.git.desk_ready(&r.desk, &mut |_, _| true).unwrap();
            let t = A.to_string();
            r.w.git.desk_begin(&r.desk, &t, "c", &[]).unwrap();
            write(&r.w.user, "src/a.ts", "written over by the command\n");
            r.w.git.desk_end(&r.desk, &t, "c", &[]).unwrap();
        });
        r.did(A);
        let u = r.undo(A);
        assert!(r.text("src/a.ts").contains("an hour"), "{u:?}");
    }
}

#[test]
fn three_undos_at_once_are_one() {
    let r = Room::new(World::documents());
    let before = visible(&r.w.user);
    r.message(A);
    for f in ["notes.txt", "unix.txt", "new.txt"] {
        r.edit(A, f, "agent\n");
    }
    std::thread::scope(|s| (0..3).for_each(|_| drop(s.spawn(|| r.undo(A)))));
    assert_same_bytes(&before, &visible(&r.w.user));
}

#[test]
fn git_that_throws_away_what_the_user_did_not_commit() {
    let w = World::new();
    write(&w.user, "src/b.ts", lines(&[(1, "mine, not committed")]));
    write(&w.user, "src/c.ts", lines(&[(2, "mine, staged")]));
    sh(&w.user, &["add", "src/c.ts"]);
    write(&w.user, "mine.txt", "new and mine\n");
    let r = Room::new(w);
    let before = visible(&r.w.user);
    r.message(A);
    r.command(A, |top| {
        sh(top, &["reset", "--hard"]);
        sh(top, &["clean", "-fd"]);
    });
    r.undo(A);
    assert_same_bytes(&before, &visible(&r.w.user));
}
