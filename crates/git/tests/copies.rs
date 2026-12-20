//! Looking, copies, snapshots, restoring, lists of files and diffs.

mod common;
use common::*;
use protocol::{FileState, ProblemKind};
use std::fs;
use std::path::Path;

fn id(s: &str) -> String {
    s.to_string()
}

#[test]
fn only_one_place_starts_programs() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let count = |dir: &str| -> usize {
        let files = fs::read_dir(root.join(dir)).unwrap().map(|f| f.unwrap().path()).filter(|p| p.is_file());
        files.map(|f| fs::read_to_string(f).unwrap().matches(concat!("Command", "::new(")).count()).sum()
    };
    assert_eq!(count("src"), 1, "start programs with sys::command, or they open a window on the screen of the user");
    assert_eq!((count("tests"), count("tests/common")), (0, 1), "start programs with common::program");
}

#[cfg(unix)]
#[test]
fn looking_keeps_whitespace_at_the_end_of_the_chosen_repository() {
    let w = World::empty();
    for ending in ["", " ", "\t", "\r", "\n"] {
        let selected = w.user.join(format!("demo{ending}"));
        fs::create_dir(&selected).unwrap();
        sh(&selected, &["init", "-q"]);
        let found = w.git.look(&selected).unwrap();
        assert!(found.git);
        assert_eq!(found.folder, selected.canonicalize().unwrap());
    }
}

#[test]
fn looking_tells_the_kinds_of_folders_apart() {
    let w = World::new();
    let before = all(&w.user);
    let found = w.git.look(&w.user).unwrap();
    // Git expands temporary folder aliases such as RUNNER~1 on Windows and /var on macOS.
    // Expect the exact physical root in Git's ordinary spelling, without the Windows device prefix.
    fn root(p: &Path) -> std::path::PathBuf {
        let path = p.canonicalize().unwrap();
        #[cfg(windows)]
        if let Some(rest) = path.to_str().unwrap().strip_prefix(r"\\?\") {
            return match rest.strip_prefix(r"UNC\") {
                Some(share) => format!(r"\\{share}").into(),
                None => rest.into(),
            };
        }
        path
    }
    assert_eq!((found.folder, found.base, found.git), (root(&w.user), Some(id("main")), true));
    // A part of it: never all of it.
    let found = w.git.look(&w.user.join("src")).unwrap();
    assert_eq!((found.folder, found.base, found.git), (w.user.join("src"), None, false));
    assert_same(&before, &all(&w.user));

    sh(&w.user, &["switch", "-qc", "feature/é"]);
    assert_eq!(w.git.look(&w.user).unwrap().base, Some(id("feature/é")));
    sh(&w.user, &["switch", "-q", "--detach"]);
    assert_eq!(w.git.look(&w.user).unwrap().base, Some(id("main")));
    sh(&w.user, &["branch", "-qm", "main", "trunk"]);
    sh(&w.user, &["branch", "-qD", "feature/é"]);
    assert_eq!(w.git.look(&w.user).unwrap().base, Some(id("trunk")));
    assert!(w.git.look(&w.user.join(".git")).is_err());
    assert!(w.git.look(&w.user.join("nope")).is_err());

    // Ignored by a repository above it: a folder of its own.
    write(&w.user, "build/letters/a.txt", "x");
    let found = w.git.look(&w.user.join("build/letters")).unwrap();
    assert_eq!((found.folder, found.base, found.git), (w.user.join("build").join("letters"), None, false));

    let w = World::empty();
    let found = w.git.look(&w.user).unwrap();
    assert_eq!((&found.folder, &found.base, found.git), (&w.user, &None, false));
    sh(&w.user, &["init", "-q"]);
    let found = w.git.look(&w.user).unwrap();
    assert_eq!((found.folder, found.base, found.git), (root(&w.user), None, true));
}

#[test]
fn a_copy_has_the_last_commit_and_nothing_else() {
    let w = World::new();
    write(&w.user, "src/a.ts", "not committed");
    write(&w.user, "new.ts", "not tracked");
    write(&w.user, ".env", "KEY=secret");
    write(&w.user, "app/.env.production", "KEY=secret");
    write(&w.user, "app/.env.example", "KEY=");
    write(&w.user, "node_modules/x/.env", "KEY=");
    write(&w.user, ".git/hooks/post-checkout", "#!/bin/sh\necho x > HOOK\n");
    sh(&w.user, &["branch", "secret-plans"]);
    let before = all(&w.user);
    let c = w.copy("t");
    assert_same(&before, &all(&w.user));
    assert_eq!(read_text(&c.folder, "src/a.ts"), lines(&[]));
    assert!(!c.folder.join("new.ts").exists() && !c.folder.join(".env").exists() && !c.folder.join("HOOK").exists());
    assert_eq!(sh(&c.folder, &["remote"]), "");
    assert_eq!(sh(&c.folder, &["status", "--porcelain"]), "");
    assert_eq!(sh(&c.folder, &["branch", "-a"]), "* main");
    assert_eq!(sh(&c.folder, &["log", "--format=%s %an"]), "base Jan de Tester");
    assert_eq!(w.git.env_files(&w.project).unwrap(), [".env", "app/.env.production"]);
    assert_eq!(w.copy("t"), c, "the same copy again");
    assert!(w.files("t", &c).is_empty());

    // The agent can't reach the user through it, whatever it breaks.
    for f in walk_files(&c.folder.join(".git")) {
        let mut p = fs::metadata(&f).unwrap().permissions();
        #[allow(clippy::permissions_set_readonly_false)]
        p.set_readonly(false);
        fs::set_permissions(&f, p).unwrap();
        fs::write(&f, "broken").unwrap();
    }
    assert_same(&before, &all(&w.user));
    sh(&w.user, &["fsck", "--full"]);
    write(&c.folder, "src/a.ts", "still works");
    assert_eq!(w.files("t", &c).len(), 1);

    assert!(w.git.copy(&w.project, &id("../x")).is_err());
    assert!(w.git.snapshot(&id("unknown")).is_err());
}

fn walk_files(dir: &Path) -> Vec<std::path::PathBuf> {
    fs::read_dir(dir)
        .unwrap()
        .flat_map(|e| {
            let p = e.unwrap().path();
            if p.is_dir() { walk_files(&p) } else { vec![p] }
        })
        .collect()
}

#[test]
fn restore_gives_every_byte_back() {
    let w = World::new();
    write(&w.user, "crlf.txt", "a\r\nb\r\n");
    write(&w.user, ".gitattributes", "*.bat text eol=crlf\n*.id ident\n");
    write(&w.user, "run.bat", "echo 1\necho 2\n");
    write(&w.user, "v.id", "$Id$\n");
    commit_all(&w.user, "more");
    let c = w.copy("t");
    assert_eq!(read(&c.folder, "run.bat"), b"echo 1\r\necho 2\r\n", "the project's own rules count");
    assert!(w.files("t", &c).is_empty(), "{:?}", w.files("t", &c));
    let start = visible(&c.folder);

    let long = format!("deep/{}/文件 naam.txt", "a_rather_long_folder_name/".repeat(12));
    write(&c.folder, &long, "long path");
    write(&c.folder, "src/a.ts", "mixed\r\nline\nends\r");
    write(&c.folder, "with space & [brackets].ts", "x");
    write(&c.folder, "run.bat", "echo 3\n");
    write(&c.folder, "data.bin", docx(7));
    write(&c.folder, "empty", "");
    write(&c.folder, "ignored.local", "mine");
    write(&c.folder, ".env", "KEY=1");
    fs::remove_file(c.folder.join("src/dead.ts")).unwrap();
    fs::rename(c.folder.join("src/b.ts"), c.folder.join("src/B.ts")).unwrap();
    let one = w.git.snapshot(&id("t")).unwrap();
    assert_eq!(w.git.snapshot(&id("t")).unwrap(), one, "nothing changed: the same snapshot");
    let at_one = visible(&c.folder);

    // A folder becomes a file, the other way around, and the agent stops ignoring its ignored file.
    fs::remove_dir_all(c.folder.join("src")).unwrap();
    write(&c.folder, "src", "now a file");
    fs::remove_file(c.folder.join("empty")).unwrap();
    write(&c.folder, "empty/now/a folder.txt", "x");
    write(&c.folder, ".gitignore", "");
    let two = w.git.snapshot(&id("t")).unwrap();
    let at_two = visible(&c.folder);

    w.git.restore(&id("t"), &one).unwrap();
    assert_same_bytes(&at_one, &visible(&c.folder));
    w.git.restore(&id("t"), &two).unwrap();
    assert_same_bytes(&at_two, &visible(&c.folder));
    w.git.restore(&id("t"), &c.start).unwrap();
    let mut now = visible(&c.folder);
    assert_eq!(
        (now.remove("ignored.local").unwrap().0, now.remove(".env").unwrap().0),
        (b"mine".into(), b"KEY=1".into())
    );
    assert_same_bytes(&start, &now);

    // What was there just before a restore isn't lost either.
    write(&c.folder, "src/a.ts", "never saved by hand");
    w.git.restore(&id("t"), &one).unwrap();
    let t = w.dir.path().join("data/snaps/t/raw.git");
    let all = sh(&t, &["log", "--format=%H", "refs/savrion/last"]);
    let found = all.lines().any(|h| sh_out(&t, &["show", &format!("{h}:src/a.ts")]).stdout == b"never saved by hand");
    assert!(found);

    for bad in ["", "HEAD", "--help", &"0".repeat(40), &sh(&w.user, &["rev-parse", "HEAD"])] {
        assert!(w.git.restore(&id("t"), bad).is_err(), "{bad}");
        assert!(w.git.files(&id("t"), bad).is_err(), "{bad}");
    }
}

#[test]
fn env_files_never_get_into_a_snapshot() {
    let w = World::new();
    let c = w.copy("t");
    write(&c.folder, ".env", "KEY=hunter2hunter2");
    write(&c.folder, "app/.env.local", "KEY=hunter2hunter2");
    write(&c.folder, ".gitignore", "");
    write(&c.folder, ".env.example", "KEY=");
    let names: Vec<String> = w.files("t", &c).into_iter().map(|f| f.path).collect();
    assert_eq!(names, [".env.example", ".gitignore"]);
    w.merge("t", &c).unwrap();
    assert!(!w.user.join(".env").exists());
    assert_eq!(w.git.diff(&id("t"), &c.start, ".env").unwrap(), "");
}

#[test]
fn links_are_never_followed() {
    let w = World::new();
    write(&w.user, "lib/one.ts", "1");
    commit_all(&w.user, "lib");
    let private = w.dir.path().join("private");
    write(&private, "diary.txt", "secret");
    write(&private, "one.ts", "also secret");
    let c = w.copy("t");
    // One link next to the files, one in the place of a folder of the project, and one that the project ignores.
    junction(&c.folder.join("link"), &private);
    fs::remove_dir_all(c.folder.join("lib")).unwrap();
    junction(&c.folder.join("lib"), &private);
    junction(&c.folder.join("build"), &private);
    let files = w.files("t", &c);
    assert_eq!(files.iter().map(|f| (&*f.path, f.state)).collect::<Vec<_>>(), [("lib/one.ts", FileState::Removed)]);
    let snap = w.git.snapshot(&id("t")).unwrap();
    assert!(!sh(&w.dir.path().join("data/snaps/t/raw.git"), &["ls-tree", "-r", &snap]).contains("diary"));

    let before = all(&private);
    w.git.restore(&id("t"), &c.start).unwrap();
    assert_same(&before, &all(&private));
    assert_eq!(read_text(&c.folder, "lib/one.ts"), "1");
    assert!(!fs::symlink_metadata(c.folder.join("lib")).unwrap().is_symlink());

    // The whole copy becomes a link.
    let copy = w.dir.path().join("data/copies/t");
    fs::rename(&copy, w.dir.path().join("elsewhere")).unwrap();
    junction(&copy, &private);
    assert!(w.git.snapshot(&id("t")).is_err() && w.git.restore(&id("t"), &c.start).is_err());
    w.git.remove(&id("t")).unwrap();
    trash_is_empty(&w);
    assert_same(&before, &all(&private));

    let c = w.copy("u");
    junction(&c.folder.join("link"), &private);
    w.git.remove(&id("u")).unwrap();
    assert!(!c.folder.exists());
    trash_is_empty(&w);
    assert_same(&before, &all(&private));
}

#[test]
fn files_of_a_repository_inside_the_copy_are_saved_too() {
    let w = World::new();
    let c = w.copy("t");
    let inner = c.folder.join("tools/inner");
    fs::create_dir_all(inner.join("deeper")).unwrap();
    for d in [&inner, &inner.join("deeper")] {
        sh(d, &["init", "-q"]);
    }
    write(&inner, "a.txt", "1");
    write(&inner, ".env", "KEY=1");
    write(&inner, "deeper/b.txt", "1");
    commit_all(&inner.join("deeper"), "b");
    let ignored = c.folder.join("build/cloned");
    fs::create_dir_all(&ignored).unwrap();
    sh(&ignored, &["init", "-q"]);
    write(&ignored, "x.txt", "1");
    let names: Vec<String> = w.files("t", &c).into_iter().map(|f| f.path).collect();
    assert_eq!(names, ["tools/inner/a.txt", "tools/inner/deeper/b.txt"]);
    let one = w.git.snapshot(&id("t")).unwrap();
    write(&inner, "a.txt", "2");
    fs::remove_file(inner.join("deeper/b.txt")).unwrap();
    write(&inner, "c.txt", "new");
    w.git.restore(&id("t"), &one).unwrap();
    assert_eq!((read_text(&inner, "a.txt"), read_text(&inner, "deeper/b.txt")), (id("1"), id("1")));
    assert!(!inner.join("c.txt").exists());
    w.merge("t", &c).unwrap();
    assert_eq!(read_text(&w.user, "tools/inner/deeper/b.txt"), "1");
}

#[test]
#[cfg(windows)]
fn strange_names_do_not_stop_a_snapshot() {
    let w = World::new();
    let c = w.copy("t");
    let top = format!(r"\\?\{}", c.folder.display());
    for name in ["nul", "con.txt", "dot.", "space "] {
        fs::write(format!(r"{top}\{name}"), "x").unwrap();
    }
    write(&c.folder, "fine.txt", "x");
    let files = w.files("t", &c);
    assert_eq!(files.iter().map(|f| &*f.path).collect::<Vec<_>>(), ["fine.txt"]);
    w.git.restore(&id("t"), &c.start).unwrap();
    w.git.remove(&id("t")).unwrap();
    assert!(!c.folder.exists());
    trash_is_empty(&w);
}

/// Removing goes on behind the scenes.
fn trash_is_empty(w: &World) {
    let trash = w.dir.path().join("data/trash");
    let began = std::time::Instant::now();
    while fs::read_dir(&trash).unwrap().next().is_some() {
        assert!(began.elapsed().as_secs() < 60, "{:?}", fs::read_dir(&trash).unwrap().collect::<Vec<_>>());
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

#[test]
fn removing_is_all_or_nothing_and_goes_on_after_a_restart() {
    let w = World::new();
    let (t, u) = (w.copy("t"), w.copy("u"));
    write(&t.folder, "node_modules/x/index.js", "x");
    w.git.remove(&id("t")).unwrap();
    assert!(!t.folder.exists() && !w.dir.path().join("data/snaps/t").exists());
    assert!(w.git.snapshot(&id("t")).is_err());
    // Twice, or a task that never had a copy.
    w.git.remove(&id("t")).unwrap();
    w.git.remove(&id("never")).unwrap();
    // The other tasks stay whole.
    write(&u.folder, "src/a.ts", "u");
    w.git.restore(&id("u"), &u.start).unwrap();
    trash_is_empty(&w);

    // An engine that ended before everything was deleted.
    write(&w.dir.path().join("data/trash"), "copies-old-1/a/b.txt", "x");
    git::Git::new(w.dir.path().join("data")).unwrap();
    trash_is_empty(&w);

    #[cfg(windows)]
    {
        let open = fs::File::open(u.folder.join("src/b.ts")).unwrap();
        let p = w.git.remove(&id("u")).unwrap_err();
        assert_eq!(p.kind, ProblemKind::FolderBusy);
        assert!(u.folder.join("src/a.ts").exists());
        drop(open);
        w.git.remove(&id("u")).unwrap();
        trash_is_empty(&w);
    }
    assert_eq!(w.copy("t").start.len(), 40);
}

#[test]
fn lists_and_diffs_show_what_changed() {
    let w = World::new();
    write(&w.user, "no end.txt", "one\ntwo");
    write(&w.user, "pic.bin", docx(1));
    commit_all(&w.user, "more");
    let c = w.copy("t");
    write(&c.folder, "src/a.ts", lines(&[(5, "changed"), (41, "")]));
    fs::rename(c.folder.join("src/b.ts"), c.folder.join("src/één naam 文.ts")).unwrap();
    write(&c.folder, "src/één naam 文.ts", lines(&[(1, "top")]));
    fs::remove_file(c.folder.join("src/dead.ts")).unwrap();
    write(&c.folder, "no end.txt", "one\nthree");
    write(&c.folder, "pic.bin", docx(9));
    write(&c.folder, "[a]!.txt", "x\ny\n");
    let files = w.files("t", &c);
    let find = |p: &str| files.iter().find(|f| f.path == p).unwrap_or_else(|| panic!("{p} in {files:#?}"));
    assert_eq!(files.len(), 6);
    let f = find("src/a.ts");
    assert_eq!((f.state, f.added, f.removed, f.binary), (FileState::Changed, 1, 1, false));
    let f = find("src/één naam 文.ts");
    assert_eq!((f.state, f.from.as_deref(), f.added, f.removed), (FileState::Renamed, Some("src/b.ts"), 1, 1));
    let f = find("src/dead.ts");
    assert_eq!((f.state, f.added, f.removed), (FileState::Removed, 0, 40));
    let f = find("pic.bin");
    assert_eq!((f.state, f.added, f.removed, f.binary), (FileState::Changed, 0, 0, true));

    let diff = |f: &str| w.git.diff(&id("t"), &c.start, f).unwrap();
    assert!(diff("src/a.ts").contains("\n-line 5\n+changed\n"));
    let d = diff("src/één naam 文.ts");
    assert!(d.contains("rename from src/b.ts") && d.contains("-line 1\n+top") && !d.contains("line 30"), "{d}");
    assert!(diff("no end.txt").contains("\\ No newline at end of file"));
    assert!(diff("pic.bin").contains("Binary files"));
    assert_eq!(diff("src/c.ts"), "");
    assert_eq!(diff("*"), "");

    // Only what happened after a snapshot.
    let one = w.git.snapshot(&id("t")).unwrap();
    write(&c.folder, "later.txt", "x");
    let files = w.git.files(&id("t"), &one).unwrap().0;
    assert_eq!(files.iter().map(|f| &*f.path).collect::<Vec<_>>(), ["later.txt"]);
}

#[test]
fn other_line_ends_are_not_a_change() {
    let w = World::new();
    sh(&w.user, &["config", "core.autocrlf", "true"]);
    let c = w.copy("t");
    // What an editor on Windows can do with a file.
    write(&c.folder, "src/a.ts", lines(&[(3, "new")]).replace('\n', "\r\n"));
    write(&c.folder, "src/b.ts", lines(&[]).replace('\n', "\r\n"));
    write(&c.folder, "fresh.ts", "a\r\nb\r\n");
    let files = w.files("t", &c);
    let short: Vec<_> = files.iter().map(|f| (&*f.path, f.added, f.removed)).collect();
    assert_eq!(short, [("fresh.ts", 2, 0), ("src/a.ts", 1, 1)]);
}

/// Git writes some files with other bytes than it keeps. A snapshot has the bytes on disk, also right at the start.
#[test]
fn files_that_git_changes_on_the_way_out_are_saved_as_they_are() {
    let w = World::new();
    write(&w.user, ".gitattributes", "*.bat eol=crlf\n*.id ident\n*.u16 working-tree-encoding=UTF-16LE\n");
    write(&w.user, "run.bat", "echo 1\necho 2\n");
    write(&w.user, "x.id", "$Id$\n");
    let utf16: Vec<u8> = "hallo\n".encode_utf16().flat_map(u16::to_le_bytes).collect();
    write(&w.user, "t.u16", &utf16);
    write(&w.user, "build/forced.bat", "echo forced\n");
    sh(&w.user, &["add", "-f", "build/forced.bat"]);
    // Written after the others, so that Git doesn't look at those again by chance: they are older than its list.
    for i in 0..2000 {
        write(&w.user, &format!("zz/{i}.txt"), "x");
    }
    commit_all(&w.user, "rules");
    let c = w.copy("t");
    assert!(c.notes.is_empty(), "{:?}", c.notes);
    assert_eq!(read(&c.folder, "run.bat"), b"echo 1\r\necho 2\r\n");
    assert!(read_text(&c.folder, "x.id").starts_with("$Id: "));
    assert_eq!(read(&c.folder, "t.u16"), utf16);
    assert_eq!(sh(&w.user, &["cat-file", "blob", "HEAD:t.u16"]), "hallo", "Git keeps it as UTF-8");
    let raw = w.dir.path().join("data/snaps/t/raw.git");
    for f in ["run.bat", "x.id", "t.u16", "build/forced.bat", "src/a.ts"] {
        let saved = sh_out(&raw, &["cat-file", "blob", &format!("{}:{f}", c.start)]).stdout;
        assert_eq!(saved, read(&c.folder, f), "{f}");
    }
    assert!(w.files("t", &c).is_empty());
    assert_eq!(w.git.snapshot(&id("t")).unwrap(), c.start);
    write(&c.folder, "run.bat", "echo 3\r\n");
    write(&c.folder, "x.id", "$Id$\nmore\n");
    let files = w.files("t", &c);
    assert_eq!(
        files.iter().map(|f| (&*f.path, f.added, f.removed)).collect::<Vec<_>>(),
        [("run.bat", 1, 2), ("x.id", 1, 0)]
    );
    w.merge("t", &c).unwrap();
    assert_eq!(sh(&w.user, &["show", "HEAD:run.bat"]), "echo 3");
    assert_eq!(sh(&w.user, &["status", "--porcelain"]), "");
}

/// Said when the task begins, and not first at the merge.
#[test]
fn what_a_task_cannot_do_is_said_at_the_start() {
    let w = World::new();
    // Unix checks out a real symlink, which needs a nonempty target.
    write(&w.user, "x.local", "src/a.ts");
    let blob = sh(&w.user, &["hash-object", "-w", "x.local"]);
    sh(&w.user, &["update-index", "--add", "--cacheinfo", &format!("120000,{blob},a link")]);
    let commit = sh(&w.user, &["rev-parse", "HEAD"]);
    sh(&w.user, &["update-index", "--add", "--cacheinfo", &format!("160000,{commit},sub")]);
    write(&w.user, ".gitattributes", "*.psd filter=lfs diff=lfs merge=lfs -text\n");
    sh(&w.user, &["add", ".gitattributes"]);
    sh(&w.user, &["commit", "-qm", "all three"]);
    let notes = w.copy("t").notes;
    assert_eq!(notes.len(), 3, "{notes:?}");
    assert!(notes[0].contains("1 link") && notes[1].contains("1 submodule") && notes[2].contains("LFS"), "{notes:?}");
    assert_eq!(w.copy("t").notes, notes, "the same again");

    let w = World::documents();
    let elsewhere = w.dir.path().join("elsewhere");
    fs::create_dir(&elsewhere).unwrap();
    junction(&w.user.join("old"), &elsewhere);
    let notes = w.copy("t").notes;
    assert!(notes.len() == 1 && notes[0].contains("1 link to other places"), "{notes:?}");
}

#[test]
fn unusual_repositories_work() {
    // Only the newest commit.
    let w = World::new();
    write(&w.user, "src/a.ts", lines(&[(1, "x")]));
    commit_all(&w.user, "two");
    let shallow = w.dir.path().join("shallow");
    let from = format!("file://{}", w.user.to_string_lossy().replace('\\', "/"));
    sh(w.dir.path(), &["clone", "-q", "--depth=1", &from, "shallow"]);
    let mut p = w.project.clone();
    (p.id, p.folder) = (id("shallow"), shallow.to_string_lossy().into_owned());
    let c = w.git.copy(&p, &id("s")).unwrap();
    write(&c.folder, "src/b.ts", "task");
    w.git.merge(&p, &id("s"), &c.start, &w.seen("s", &c), "m").unwrap();
    assert_eq!(sh(&shallow, &["log", "--format=%s"]), "m\ntwo");
    assert_eq!(read_text(&shallow, "src/b.ts"), "task");

    // Another kind of numbers.
    let other = w.dir.path().join("sha256");
    fs::create_dir(&other).unwrap();
    sh(&other, &["init", "-q", "-b", "main", "--object-format=sha256"]);
    write(&other, "a", "1");
    commit_all(&other, "one");
    (p.id, p.folder) = (id("sha256"), other.to_string_lossy().into_owned());
    let c = w.git.copy(&p, &id("h")).unwrap();
    write(&c.folder, "a", "2");
    w.git.merge(&p, &id("h"), &c.start, &w.seen("h", &c), "m").unwrap();
    assert_eq!(read_text(&other, "a"), "2");

    // A second folder of the same repository.
    let tree = w.dir.path().join("second folder");
    sh(&w.user, &["worktree", "add", "-q", "-b", "two", tree.to_str().unwrap()]);
    let found = w.git.look(&tree).unwrap();
    (p.id, p.folder, p.base) = (id("w"), found.folder.to_string_lossy().into_owned(), found.base);
    let c = w.git.copy(&p, &id("w")).unwrap();
    write(&c.folder, "src/b.ts", "task");
    assert_eq!(w.git.merge(&p, &id("w"), &c.start, &w.seen("w", &c), "m").unwrap().into, "two");
    assert_eq!((read_text(&tree, "src/b.ts"), sh(&tree, &["status", "--porcelain"])), (id("task"), id("")));

    // The branch or the folder is gone.
    p.base = Some(id("gone"));
    let problem = w.git.copy(&p, &id("x")).unwrap_err();
    assert!(problem.kind == ProblemKind::Git && problem.text.contains("gone"), "{problem:?}");
    p.folder = w.dir.path().join("nothing here").to_string_lossy().into_owned();
    assert!(w.git.copy(&p, &id("x")).unwrap_err().text.contains("gone"));
}

#[test]
fn killed_while_making_a_copy_or_a_snapshot() {
    let w = World::new();
    for i in 0..300 {
        write(&w.user, &format!("many/{}/f{i}.ts", i % 10), lines(&[(1, &i.to_string())]));
    }
    commit_all(&w.user, "many");
    let before = all(&w.user);
    for round in 0..20 {
        let mut c = child("child_copies", w.dir.path()).env("SAVRION_TASK", format!("t{round}")).spawn().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(60 * round));
        c.kill().unwrap();
        c.wait().unwrap();
        let task = format!("t{round}");
        let c = w.copy(&task);
        let files = w.files(&task, &c);
        // The child writes one file after its copy is done.
        assert!(files.len() <= 1, "{files:?}");
        w.git.restore(&task, &c.start).unwrap();
        assert!(w.files(&task, &c).is_empty());
        assert_eq!(visible(&c.folder).len(), visible(&w.user).len());
    }
    assert_same(&before, &all(&w.user));
}

#[test]
#[ignore = "only runs as a child of the test above"]
fn child_copies() {
    let dir = std::env::var("SAVRION_DIR").unwrap();
    let task = std::env::var("SAVRION_TASK").unwrap();
    let git = git::Git::new(Path::new(&dir).join("data")).unwrap();
    let project = protocol::Project {
        id: id("p"),
        name: id("P"),
        folder: Path::new(&dir).join("Mijn projéct 文件").to_string_lossy().into_owned(),
        base: Some(id("main")),
        tasks: 0,
        used: String::new(),
        works: None,
    };
    let c = git.copy(&project, &task).unwrap();
    for i in 0.. {
        write(&c.folder, "by the child.txt", i.to_string());
        git.snapshot(&task).unwrap();
    }
}
