//! Stop on a Git that hangs in the folder of the user. Afterwards their own Git has to work there.

use crate::wait::{Work, during};
use crate::{Git, sys};
use protocol::Problem;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

struct Place {
    _dir: tempfile::TempDir,
    top: PathBuf,
    git: Git,
}

fn new() -> Place {
    let dir = tempfile::tempdir().unwrap();
    let top = dir.path().join("shop");
    fs::create_dir(&top).unwrap();
    let git = Git::new(dir.path().join("data")).unwrap();
    let p = Place { _dir: dir, top, git };
    p.users(&["init", "-q"]);
    p.users(&["config", "user.name", "Jan"]);
    p.users(&["config", "user.email", "jan@example.invalid"]);
    fs::write(p.top.join("a.txt"), "a\n").unwrap();
    p
}

impl Place {
    /// Git as the user runs it, in a program of their own.
    fn users(&self, args: &[&str]) {
        let o = sys::command(Path::new("git")).current_dir(&self.top).args(args).output().unwrap();
        assert!(o.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&o.stderr));
    }

    fn dot(&self, name: &str) -> PathBuf {
        self.top.join(".git").join(name)
    }

    /// Our own Git waits for input that doesn't come, with its lock in hand: as on a drive that doesn't answer. `before`:
    /// just before Stop. Gives what the work hears.
    fn stopped(&self, before: impl FnOnce()) -> Problem {
        let work = Arc::new(Work::default());
        let at = work.clone();
        let run = self.git.git.user(&self.top).args(["update-index", "--add", "-z", "--index-info"]);
        let does = std::thread::spawn(move || {
            let feed = |to: &mut dyn Write| {
                loop {
                    // Only the end of Git ends this.
                    to.write_all(format!("0 {}\tnothing\0", "0".repeat(40)).as_bytes())?;
                    to.flush()?;
                    std::thread::sleep(Duration::from_millis(20));
                }
            };
            during(Some(at), || run.feed(feed))
        });
        let (lock, began) = (self.dot("index.lock"), Instant::now());
        while !lock.exists() {
            assert!(began.elapsed() < Duration::from_secs(20), "it never had its lock");
            std::thread::sleep(Duration::from_millis(10));
        }
        before();
        work.stop();
        does.join().unwrap().unwrap_err()
    }
}

#[test]
fn after_stop_the_git_of_the_user_works() {
    let p = new();
    let lock = p.dot("index.lock");
    let said = p.stopped(|| ());
    assert!(said.text.contains("You stopped this") && !said.text.contains("lock"), "{said:?}");
    assert!(!lock.exists());
    p.users(&["add", "a.txt"]);
    p.users(&["commit", "-q", "-m", "mine"]);
}

/// What was there before isn't ours, however old it looks.
#[test]
fn a_lock_that_was_there_stays() {
    let p = new();
    let theirs = [p.dot("HEAD.lock"), p.dot("refs/heads/main.lock")];
    theirs.iter().for_each(|f| fs::write(f, "theirs").unwrap());
    let said = p.stopped(|| ());
    assert!(!said.text.contains("lock"), "{said:?}");
    assert!(!p.dot("index.lock").exists() && theirs.iter().all(|f| f.exists()));
}

/// A Git of the user that works there at the same moment. The lock could be of that one.
#[test]
fn while_another_git_is_busy_the_lock_stays_and_the_user_hears_it() {
    let p = new();
    // On Unix Git normally cleans up its own index.lock on SIGTERM. Give the
    // other Git its own real index lock that must survive our cleanup.
    let lock = p.dot("other.index.lock");
    let mut busy = None;
    let said = p.stopped(|| {
        let mut c = sys::command(Path::new("git"));
        c.current_dir(p.top.join(".git/refs"))
            .env("GIT_WORK_TREE", &p.top)
            .env("GIT_INDEX_FILE", p.dot("other.index"))
            .args(["update-index", "--index-info"]);
        busy = Some(c.stdin(Stdio::piped()).stdout(Stdio::null()).spawn().unwrap());
        let began = Instant::now();
        while !lock.exists() {
            assert!(began.elapsed() < Duration::from_secs(20), "the second Git never locked its index");
            std::thread::sleep(Duration::from_millis(10));
        }
    });
    assert!(lock.exists());
    // On Windows a hard stop leaves our own lock too. Git cannot safely
    // distinguish it from the other process's lock while both are present.
    #[cfg(windows)]
    assert!(p.dot("index.lock").exists());
    assert!(
        said.text.contains("delete this file")
            && said.detail.as_deref().is_some_and(|s| s.contains("other.index.lock")),
        "{said:?}"
    );
    let mut busy = busy.unwrap();
    drop(busy.stdin.take());
    assert!(busy.wait().unwrap().success());
    assert!(!lock.exists());
}

/// In another repository it doesn't matter.
#[test]
fn a_git_elsewhere_changes_nothing() {
    let (p, other) = (new(), new());
    let mut c = sys::command(Path::new("git"));
    c.current_dir(&p.top).arg("-C").arg(&other.top).args(["hash-object", "--stdin"]);
    let mut busy = c.stdin(Stdio::piped()).stdout(Stdio::null()).spawn().unwrap();
    std::thread::sleep(Duration::from_millis(500));
    p.stopped(|| ());
    assert!(!p.dot("index.lock").exists());
    drop(busy.stdin.take());
    busy.wait().unwrap();
}

/// Not a test: the program of `end_gently_with`.
#[cfg(windows)]
#[test]
#[ignore]
fn helper() {
    assert!(crate::ask_to_end(std::env::args().next_back().unwrap().parse().unwrap()));
}

/// As Ctrl+C: Git takes its lock away itself, and nobody has to end it hard.
#[cfg(windows)]
#[test]
fn git_ends_by_itself_when_asked() {
    let p = new();
    let args = ["--exact", "lock_tests::helper", "--ignored"].map(String::from).to_vec();
    // Not for the other tests: those are about what comes after a hard end.
    let helper = (std::env::current_exe().unwrap(), args);
    crate::others::hear_ctrl_c();
    let mut c = sys::command(Path::new("git"));
    c.current_dir(&p.top).args(["update-index", "--index-info"]).stdin(Stdio::piped());
    let mut hangs = c.spawn().unwrap();
    let began = Instant::now();
    while !p.dot("index.lock").exists() {
        assert!(began.elapsed() < Duration::from_secs(20));
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(crate::others::gently_with(Some(&helper), hangs.id()));
    let began = Instant::now();
    while hangs.try_wait().unwrap().is_none() {
        assert!(began.elapsed() < Duration::from_secs(3), "it didn't listen");
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(!p.dot("index.lock").exists());
}

/// A separate Git tries to commit exactly between checkout and the move of HEAD.
#[test]
fn a_merge_reserves_the_branch_before_checkout() {
    let dir = tempfile::tempdir().unwrap();
    let top = dir.path().join("shop");
    fs::create_dir(&top).unwrap();
    let git = Git::new(dir.path().join("data")).unwrap();
    let hold = crate::run::Hold::wait(&dir.path().join("hold")).unwrap();
    let run = || git.git.user(&top).env("GIT_CONFIG_GLOBAL", dir.path().join("none")).env("GIT_CONFIG_NOSYSTEM", "1");
    let ask = |args: &[&str]| run().args(args).text().unwrap();
    ask(&["init", "-q", "-b", "main"]);
    ask(&["config", "user.name", "Jan"]);
    ask(&["config", "user.email", "jan@example.invalid"]);
    fs::write(top.join("mine.txt"), "base").unwrap();
    ask(&["add", "mine.txt"]);
    ask(&["commit", "-qm", "base"]);
    let base = ask(&["rev-parse", "HEAD"]);
    fs::write(top.join("task.txt"), "task").unwrap();
    ask(&["add", "task.txt"]);
    ask(&["commit", "-qm", "task"]);
    let task = ask(&["rev-parse", "HEAD"]);
    ask(&["reset", "--hard", &base]);
    fs::write(top.join("mine.txt"), "user").unwrap();

    let commit = ["commit", "-qam", "user"];
    run()
        .hold(&hold)
        .advance(&base, &task, || {
            run().args(["read-tree", "-m", "-u", &base, &task]).ok()?;
            let refused = run().args(commit).run()?;
            assert_ne!(refused.code, 0);
            assert!(refused.err.contains("lock"), "{}", refused.err);
            assert_eq!(ask(&["rev-parse", "HEAD"]), base);
            Ok(())
        })
        .unwrap();
    assert_eq!(ask(&["rev-parse", "HEAD"]), task);
    ask(&commit);
    let user = ask(&["rev-parse", "HEAD"]);

    let stale = run().hold(&hold).advance(&base, &task, || panic!("checkout with a stale tip")).unwrap_err();
    assert_eq!(stale.kind, protocol::ProblemKind::FolderBusy);
    assert_eq!(ask(&["rev-parse", "HEAD"]), user);
    assert_eq!(ask(&["log", "--format=%s"]), "user\ntask\nbase");
    assert_eq!(ask(&["show", "HEAD:mine.txt"]), "user");
    assert_eq!(ask(&["show", "HEAD:task.txt"]), "task");
    assert_eq!(ask(&["status", "--porcelain"]), "");
}

#[test]
fn a_merge_stopped_after_prepare_releases_only_its_own_locks() {
    let dir = tempfile::tempdir().unwrap();
    let top = dir.path().join("shop");
    fs::create_dir(&top).unwrap();
    let git = Git::new(dir.path().join("data")).unwrap();
    let hold = crate::run::Hold::wait(&dir.path().join("hold")).unwrap();
    let run = || git.git.user(&top).env("GIT_CONFIG_GLOBAL", dir.path().join("none")).env("GIT_CONFIG_NOSYSTEM", "1");
    let ask = |args: &[&str]| run().args(args).text().unwrap();
    ask(&["init", "-q", "-b", "main"]);
    ask(&["config", "user.name", "Jan"]);
    ask(&["config", "user.email", "jan@example.invalid"]);
    ask(&["commit", "--allow-empty", "-qm", "base"]);
    let base = ask(&["rev-parse", "HEAD"]);
    ask(&["commit", "--allow-empty", "-qm", "task"]);
    let task = ask(&["rev-parse", "HEAD"]);
    ask(&["update-ref", "HEAD", &base, &task]);
    let theirs = top.join(".git/refs/heads/another.lock");
    fs::write(&theirs, "not ours").unwrap();
    let work = Arc::new(Work::default());
    let result = during(Some(work.clone()), || {
        run().hold(&hold).advance(&base, &task, || {
            assert!(top.join(".git/refs/heads/main.lock").is_file());
            work.stop();
            Ok(())
        })
    });
    assert!(result.unwrap_err().text.contains("stopped"));
    assert_eq!(ask(&["rev-parse", "HEAD"]), base);
    assert_eq!(fs::read_to_string(theirs).unwrap(), "not ours");
    for own in ["HEAD.lock", "ORIG_HEAD.lock", "refs/heads/main.lock"] {
        assert!(!top.join(".git").join(own).exists(), "{own} was left behind");
    }
}

/// The same for a branch, whose lock is deeper.
#[test]
fn the_lock_of_a_branch_goes_too() {
    let p = new();
    p.users(&["add", "a.txt"]);
    p.users(&["commit", "-q", "-m", "one"]);
    let work = Arc::new(Work::default());
    let at = work.clone();
    let run = p.git.git.user(&p.top).args(["update-ref", "--stdin"]);
    let does = std::thread::spawn(move || {
        during(Some(at), || {
            run.feed(|to: &mut dyn Write| {
                to.write_all(b"start\ncreate refs/heads/shop/new HEAD\nprepare\n")?;
                loop {
                    to.flush()?;
                    // A line that never ends.
                    to.write_all(b"x")?;
                    std::thread::sleep(Duration::from_millis(50));
                }
            })
        })
    });
    let (lock, began) = (p.dot("refs/heads/shop/new.lock"), Instant::now());
    while !lock.exists() && began.elapsed() < Duration::from_secs(20) && !does.is_finished() {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(lock.exists(), "it never had its lock");
    work.stop();
    let said = does.join().unwrap().unwrap_err();
    assert!(!lock.exists(), "{said:?}");
    p.users(&["branch", "shop/new"]);
}

/// Submodules and large files have a Stop of their own.
#[test]
fn the_stop_of_extras_leaves_nothing() {
    let p = new();
    fs::create_dir_all(p.dot("hooks")).unwrap();
    let hook = p.dot("hooks/pre-commit");
    fs::write(&hook, "#!/bin/sh\ntrap '' INT TERM\ni=0\nwhile [ \"$i\" -lt 300 ]; do echo x >> hook-started || exit 1; sleep 0.1; i=$((i+1)); done\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&hook, fs::Permissions::from_mode(0o700)).unwrap();
    }
    p.users(&["add", "a.txt"]);
    let stop = AtomicBool::new(false);
    // Normally all hooks are disabled. Let just this fixture run so Stop
    // races with neither the creation nor the release of Git's lock.
    let run = p.git.git.user(&p.top).set("core.hooksPath", ".git/hooks").args(["commit", "-a", "-m", "x"]);
    let beat = p.top.join("hook-started");
    std::thread::scope(|s| {
        let does = s.spawn(|| run.watch(&stop, |_: &str| ()));
        let began = Instant::now();
        while !beat.exists() {
            assert!(began.elapsed() < Duration::from_secs(20) && !does.is_finished(), "it never had its lock");
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(p.dot("index.lock").exists());
        stop.store(true, Ordering::Relaxed);
        assert_eq!(does.join().unwrap().unwrap().0, -1);
        assert!(began.elapsed() < Duration::from_secs(25), "Stop waited for the hook to finish");
    });
    let size = || fs::metadata(&beat).unwrap().len();
    let was = size();
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(size(), was, "the hook still runs");
    assert!(!p.dot("index.lock").exists());
    p.users(&["add", "a.txt"]);
}
