use super::*;

/// A project, and a folder next to it that nothing here may touch.
struct Two {
    _tmp: tempfile::TempDir,
    top: PathBuf,
    away: PathBuf,
}

fn two() -> Two {
    let tmp = tempfile::tempdir().unwrap();
    let (top, away) = (tmp.path().join("top"), tmp.path().join("away"));
    for d in [&top.join("src/deep"), &top.join(".git"), &away] {
        fs::create_dir_all(d).unwrap();
    }
    fs::write(top.join("src/a.txt"), "one\r\ntwo\r\n").unwrap();
    fs::write(top.join(".git/config"), "git").unwrap();
    fs::write(top.join(".env"), "KEY=1").unwrap();
    fs::write(away.join("a.txt"), "away").unwrap();
    Two {
        _tmp: tmp,
        top,
        away,
    }
}

/// Everything under a folder, with what is in it. A link is only named.
fn all(dir: &Path) -> Vec<(String, Vec<u8>)> {
    let (mut out, mut to_read) = (vec![], vec![dir.to_path_buf()]);
    while let Some(d) = to_read.pop() {
        for e in fs::read_dir(d).unwrap().flatten() {
            let (path, kind) = (e.path(), e.file_type().unwrap());
            let name = path
                .strip_prefix(dir)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            let bytes = if kind.is_file() {
                fs::read(&path).unwrap()
            } else {
                vec![]
            };
            out.push((name, bytes));
            if kind.is_dir() {
                to_read.push(path);
            }
        }
    }
    out.sort();
    out
}

const FORM: TextForm = TextForm {
    code: TextCode::Utf8,
    mark: false,
    ends: LineEnds::Lf,
};

fn state(r: Result<Reply, Problem>) -> String {
    match r {
        Ok(Reply::Written { state }) => state,
        other => panic!("{other:?}"),
    }
}

/// Never the real Recycle Bin.
fn delete(top: &Path, paths: &[&str]) -> (Vec<String>, Vec<LeftAlone>) {
    let paths = paths.iter().map(|p| p.to_string()).collect();
    match remove(top, paths, true, |_, _| unreachable!()) {
        Reply::Removed { gone, left, .. } => (gone.into_iter().map(|g| g.path).collect(), left),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_file_is_changed_and_keeps_its_form() {
    let t = two();
    let f = open(&t.top, "src/a.txt").unwrap();
    assert_eq!(
        (f.text.as_str(), f.form.ends),
        ("one\ntwo\n", LineEnds::Crlf)
    );
    let s = state(write(
        &t.top,
        "src/a.txt",
        "one\nnew\ntwo\n",
        f.form,
        Some(&f.state),
    ));
    assert_eq!(
        fs::read(t.top.join("src/a.txt")).unwrap(),
        b"one\r\nnew\r\ntwo\r\n"
    );
    assert_eq!(open(&t.top, "src/a.txt").unwrap().state, s);
    // Nothing of the way there is left.
    assert_eq!(fs::read_dir(t.top.join("src")).unwrap().count(), 2);
    // An old kind of text says which sign it doesn't have, and stays as it was.
    fs::write(t.top.join("old.txt"), b"caf\xe9").unwrap();
    let f = open(&t.top, "old.txt").unwrap();
    state(write(&t.top, "old.txt", "café €", f.form, Some(&f.state)));
    assert_eq!(fs::read(t.top.join("old.txt")).unwrap(), b"caf\xe9 \x80");
    let f = open(&t.top, "old.txt").unwrap();
    let p = write(&t.top, "old.txt", "日", f.form, Some(&f.state)).unwrap_err();
    assert!(p.text.contains("“日”"), "{}", p.text);
    assert_eq!(fs::read(t.top.join("old.txt")).unwrap(), b"caf\xe9 \x80");
}

#[test]
fn what_somebody_else_wrote_is_never_lost_without_a_word() {
    let t = two();
    let file = t.top.join("src/a.txt");
    let f = open(&t.top, "src/a.txt").unwrap();
    // The same length, so neither the size nor the time has to say it.
    fs::write(&file, "ONE\r\ntwo\r\n").unwrap();
    let now = match write(&t.top, "src/a.txt", "mine\n", f.form, Some(&f.state)).unwrap() {
        Reply::Differs { now: Some(now) } => now,
        other => panic!("{other:?}"),
    };
    assert_eq!(now.text, "ONE\ntwo\n");
    assert_eq!(fs::read(&file).unwrap(), b"ONE\r\ntwo\r\n");
    // Somebody writes the same words: there is nothing to choose.
    state(write(
        &t.top,
        "src/a.txt",
        "ONE\ntwo\n",
        f.form,
        Some(&f.state),
    ));
    // Your choice, after you saw it.
    state(write(
        &t.top,
        "src/a.txt",
        "mine\n",
        now.form,
        Some(&now.state),
    ));
    assert_eq!(fs::read(&file).unwrap(), b"mine\r\n");
    // Gone, and then there again.
    let f = open(&t.top, "src/a.txt").unwrap();
    fs::remove_file(&file).unwrap();
    let gone = write(&t.top, "src/a.txt", "again\n", f.form, Some(&f.state)).unwrap();
    assert_eq!(gone, Reply::Differs { now: None });
    assert!(!file.exists());
    state(write(&t.top, "src/a.txt", "again\n", f.form, None));
    let there = write(&t.top, "src/a.txt", "other\n", f.form, None).unwrap();
    assert!(matches!(there, Reply::Differs { now: Some(_) }));
    assert_eq!(fs::read(&file).unwrap(), b"again\r\n");
}

/// Another program puts its own file there while the new text goes to the disk: after the look, before the swap.
#[test]
fn a_file_that_is_replaced_during_the_save_stays() {
    let t = two();
    let (file, new) = (t.top.join("src/a.txt"), t.top.join("src/new"));
    let at = spot(&t.top, "src/a.txt").unwrap();
    let was = read(&at).unwrap();
    // As an editor or an agent does it, also while the old one is open here.
    fs::write(&new, "theirs").unwrap();
    fs::rename(&new, &file).unwrap();
    let _ = swap(&at, b"mine", was);
    assert_eq!(fs::read(&file).unwrap(), b"theirs");
    // Nothing of the way there is left.
    assert_eq!(fs::read_dir(t.top.join("src")).unwrap().count(), 2);
}

/// And then you see both, as with every other change.
#[test]
fn what_came_during_the_save_is_shown() {
    let t = two();
    let file = t.top.join("src/a.txt");
    let at = spot(&t.top, "src/a.txt").unwrap();
    let now = |r: Result<Reply, Problem>| match r.unwrap() {
        Reply::Differs { now } => now.map(|f| f.text),
        other => panic!("{other:?}"),
    };
    let was = read(&at).unwrap();
    fs::write(t.top.join("new"), "theirs").unwrap();
    fs::rename(t.top.join("new"), &file).unwrap();
    assert_eq!(now(put(&at, b"mine", was)).as_deref(), Some("theirs"));
    // Deleted, and made where there was nothing.
    let was = read(&at).unwrap();
    fs::rename(&file, t.top.join("src/b.txt")).unwrap();
    assert_eq!(now(put(&at, b"mine", was)), None);
    assert!(!file.exists());
    fs::write(&file, "new").unwrap();
    assert_eq!(now(put(&at, b"mine", None)).as_deref(), Some("new"));
    // Nothing came in between.
    let was = read(&at).unwrap();
    state(put(&at, b"mine", was));
    assert_eq!(fs::read(&file).unwrap(), b"mine");
}

/// The file went with its whole folder. It says so, and only then a save makes the folders again.
#[test]
fn a_file_can_be_saved_again_when_its_whole_folder_is_gone() {
    let t = two();
    fs::write(t.top.join("src/deep/b.txt"), "b\n").unwrap();
    let f = open(&t.top, "src/deep/b.txt").unwrap();
    fs::remove_dir_all(t.top.join("src")).unwrap();
    assert_eq!(open(&t.top, "src/deep/b.txt").unwrap_err().text, GONE);
    let gone = write(&t.top, "src/deep/b.txt", "mine\n", f.form, Some(&f.state));
    assert_eq!(gone.unwrap(), Reply::Differs { now: None });
    assert!(!t.top.join("src").exists(), "not without a choice");
    let s = state(write(&t.top, "src/deep/b.txt", "mine\n", f.form, None));
    assert_eq!(fs::read(t.top.join("src/deep/b.txt")).unwrap(), b"mine\n");
    assert_eq!(open(&t.top, "src/deep/b.txt").unwrap().state, s);
    // A link in the place of the folder leads away, so nothing is made behind it.
    fs::remove_dir_all(t.top.join("src")).unwrap();
    computer::link_folder(&t.top.join("src"), &t.away).unwrap();
    assert_ne!(open(&t.top, "src/deep/b.txt").unwrap_err().text, GONE);
    assert!(write(&t.top, "src/deep/b.txt", "mine\n", f.form, None).is_err());
    assert_eq!(all(&t.away), [("a.txt".to_string(), b"away".to_vec())]);
}

/// Each way out that we know, through every call. Afterwards both folders are exactly as they were.
#[test]
fn no_path_leads_out() {
    let t = two();
    computer::link_folder(&t.top.join("out"), &t.away).unwrap();
    computer::link_folder(&t.top.join("within"), &t.top.join("src")).unwrap();
    computer::link_folder(&t.top.join("git"), &t.top.join(".git")).unwrap();
    let whole = t.away.join("a.txt").to_string_lossy().into_owned();
    let mut paths = vec![
        "",
        ".",
        "..",
        "/",
        "../away/a.txt",
        "../away",
        "src/../../away/a.txt",
        "src/..",
        "./src/a.txt",
        "src/./a.txt",
        "src//a.txt",
        "/src/a.txt",
        "src/a.txt/",
        "out",
        "out/a.txt",
        "out/new.txt",
        "out/new/a.txt",
        "within/new/a.txt",
        "git/new/a",
        ".git/new/a",
        "../new/a.txt",
        "../away/new/a.txt",
        "src/../../new/a.txt",
        "src/a.txt/new/a.txt",
        "new/../../away/b.txt",
        "within/a.txt",
        "git/config",
        ".git",
        ".git/config",
        ".GIT/config",
        ".git/hooks/post-commit",
        "src/.git/config",
        ".g\u{200c}it/config",
        "src\\a.txt",
        "..\\away\\a.txt",
        "src/a\0.txt",
        "src/a\n.txt",
        "~/a.txt/",
        &whole,
    ];
    if cfg!(windows) {
        paths.extend([
            "C:/Windows/win.ini",
            "C:a.txt",
            "C:",
            r"\\?\C:\a.txt",
            "//localhost/c$/a.txt",
            r"\\localhost\c$\a.txt",
            ".git./config",
            ".git /config",
            "GIT~1/config",
            "git~1",
            ".git::$INDEX_ALLOCATION/config",
            "src/a.txt:stream",
            "src/a.txt::$DATA",
            "src::$DATA",
            "src/a.txt.",
            "src/a.txt ",
            "src./a.txt",
            "src /a.txt",
            "NUL",
            "src/nul.txt",
            "CON",
            "src/com1",
            "COM¹",
            "aux.c",
            "src/LPT9.log",
            "CONIN$",
            "src/*",
            "src/a?.txt",
            "src/a|b",
            "src/<a>",
            "src/\"a\"",
            "SRC/new.txt",
            "SRC/new/a.txt",
            "new/nul/a.txt",
            "new./a.txt",
            "PRN/a.txt",
        ]);
    }
    let was = (all(&t.top), all(&t.away));
    for p in &paths {
        assert!(open(&t.top, p).is_err(), "open {p:?}");
        assert!(write(&t.top, p, "bad", FORM, None).is_err(), "write {p:?}");
        assert!(make(&t.top, p, false).is_err(), "make {p:?}");
        assert!(make(&t.top, p, true).is_err(), "make a folder {p:?}");
        assert!(rename(&t.top, p, "stolen.txt").is_err(), "from {p:?}");
        assert!(rename(&t.top, "src/a.txt", p).is_err(), "to {p:?}");
        let (gone, left) = delete(&t.top, &[p]);
        assert!(gone.is_empty() && left.len() == 1, "delete {p:?}");
    }
    assert_eq!((all(&t.top), all(&t.away)), was);

    // Other capitals and short names lead to the same file on Windows, but it isn't the one that was asked for.
    if cfg!(windows) {
        for p in ["src/A.TXT", "SRC/a.txt"] {
            assert!(
                open(&t.top, p).is_err() && rename(&t.top, p, "b.txt").is_err(),
                "{p}"
            );
            assert_eq!(delete(&t.top, &[p]).0.len(), 0, "{p}");
        }
        assert_eq!(all(&t.top), was.0);
    }
}

/// A link to one file. Windows only makes it with a right that not every computer gives.
#[test]
fn a_link_to_a_file_is_left_alone() {
    let t = two();
    let (link, to) = (t.top.join("link.txt"), t.away.join("a.txt"));
    #[cfg(windows)]
    let made = std::os::windows::fs::symlink_file(&to, &link);
    #[cfg(unix)]
    let made = std::os::unix::fs::symlink(&to, &link);
    if made.is_err() {
        return;
    }
    assert_eq!(open(&t.top, "link.txt").unwrap_err().text, LINK);
    assert!(write(&t.top, "link.txt", "bad", FORM, None).is_err());
    assert!(rename(&t.top, "link.txt", "b.txt").is_err());
    assert!(delete(&t.top, &["link.txt"]).0.is_empty());
    assert_eq!(fs::read(&to).unwrap(), b"away");
}

/// A file with two names: a save gives the project its own, and the other one stays as it was.
#[test]
fn a_second_name_outside_the_project_keeps_its_text() {
    let t = two();
    fs::hard_link(t.away.join("a.txt"), t.top.join("both.txt")).unwrap();
    let f = open(&t.top, "both.txt").unwrap();
    state(write(&t.top, "both.txt", "mine", f.form, Some(&f.state)));
    assert_eq!(fs::read(t.away.join("a.txt")).unwrap(), b"away");
    assert_eq!(fs::read(t.top.join("both.txt")).unwrap(), b"mine");
}

/// While we work in a folder, nobody can put a link in its place.
#[cfg(windows)]
#[test]
fn the_folder_stays_where_it_is_during_the_work() {
    let t = two();
    let at = spot(&t.top, "src/deep/new.txt").unwrap();
    assert!(fs::rename(t.top.join("src/deep"), t.top.join("moved")).is_err());
    assert!(fs::rename(t.top.join("src"), t.top.join("moved")).is_err());
    assert!(fs::remove_dir(t.top.join("src/deep")).is_err());
    drop(at);
    fs::rename(t.top.join("src"), t.top.join("moved")).unwrap();
}

#[test]
fn secrets_stay_closed_and_can_go() {
    let t = two();
    fs::write(t.top.join(".env.local"), "KEY=2").unwrap();
    for p in [".env", ".ENV", ".env.local"] {
        assert_eq!(open(&t.top, p).unwrap_err().text, SECRET);
        assert!(write(&t.top, p, "x", FORM, None).is_err());
        assert!(rename(&t.top, p, "plain.txt").is_err());
        assert!(rename(&t.top, "src/a.txt", p).is_err());
        assert!(make(&t.top, p, false).is_err());
    }
    assert_eq!(fs::read(t.top.join(".env")).unwrap(), b"KEY=1");
    make(&t.top, ".env.example", false).unwrap();
    assert_eq!(delete(&t.top, &[".env"]).0, [".env"]);
}

#[test]
fn files_and_folders_are_made_moved_and_deleted() {
    let t = two();
    make(&t.top, "new/in here/a b.ts", false).unwrap();
    make(&t.top, "new/Ünï 日本", true).unwrap();
    assert_eq!(make(&t.top, "src/a.txt", false).unwrap_err().text, TAKEN);
    assert_eq!(make(&t.top, "src", true).unwrap_err().text, TAKEN);
    assert!(make(&t.top, "src/a.txt/b", false).is_err());
    assert_eq!(
        fs::read(t.top.join("src/a.txt")).unwrap(),
        b"one\r\ntwo\r\n"
    );

    rename(&t.top, "src/a.txt", "new/b.txt").unwrap();
    rename(&t.top, "new/b.txt", "new/B.txt").unwrap();
    let names = |d: &str| {
        let mut l: Vec<_> = fs::read_dir(t.top.join(d))
            .unwrap()
            .flatten()
            .map(|e| e.file_name().into_string().unwrap())
            .collect();
        l.sort();
        l
    };
    assert_eq!(names("new"), ["B.txt", "in here", "Ünï 日本"]);
    // Never in the place of something else, a file or a folder.
    fs::write(t.top.join("c.txt"), "c").unwrap();
    assert_eq!(
        rename(&t.top, "c.txt", "new/B.txt").unwrap_err().text,
        TAKEN
    );
    assert_eq!(rename(&t.top, "src", "new").unwrap_err().text, TAKEN);
    assert_eq!(rename(&t.top, "c.txt", "new").unwrap_err().text, TAKEN);
    assert!(rename(&t.top, "new", "new/in here/new").is_err());
    assert!(rename(&t.top, "gone.txt", "d.txt").is_err());
    rename(&t.top, "new", "src/new").unwrap();
    assert_eq!(
        fs::read(t.top.join("src/new/B.txt")).unwrap(),
        b"one\r\ntwo\r\n"
    );

    let (gone, left) = delete(
        &t.top,
        &["src/new", "src/new/B.txt", "c.txt", "gone.txt", "c.txt"],
    );
    assert_eq!(gone, ["c.txt", "src/new"]);
    assert_eq!(
        (left.len(), left[0].path.as_str(), left[0].why.as_str()),
        (1, "gone.txt", GONE)
    );
    assert_eq!(names("src"), ["deep"]);
}

/// A folder with a link in it: only the link goes.
#[test]
fn a_delete_never_follows_a_link() {
    let t = two();
    computer::link_folder(&t.top.join("src/out"), &t.away).unwrap();
    assert_eq!(delete(&t.top, &["src"]).0, ["src"]);
    assert_eq!(fs::read(t.away.join("a.txt")).unwrap(), b"away");
}

#[test]
fn a_save_that_cannot_be_done_leaves_the_old_file() {
    let t = two();
    let file = t.top.join("src/a.txt");
    let f = open(&t.top, "src/a.txt").unwrap();
    let mut rights = fs::metadata(&file).unwrap().permissions();
    rights.set_readonly(true);
    fs::set_permissions(&file, rights.clone()).unwrap();
    assert_eq!(
        write(&t.top, "src/a.txt", "x", f.form, Some(&f.state))
            .unwrap_err()
            .text,
        READ_ONLY
    );
    #[allow(clippy::permissions_set_readonly_false)]
    rights.set_readonly(false);
    fs::set_permissions(&file, rights).unwrap();
    // Another program has it open and lets nobody touch it.
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        let held = File::options()
            .read(true)
            .share_mode(1)
            .open(&file)
            .unwrap();
        assert!(write(&t.top, "src/a.txt", "x", f.form, Some(&f.state)).is_err());
        drop(held);
        let writes = File::options()
            .append(true)
            .share_mode(3)
            .open(&file)
            .unwrap();
        assert_eq!(
            write(&t.top, "src/a.txt", "x", f.form, Some(&f.state))
                .unwrap_err()
                .text,
            OPEN
        );
        drop(writes);
    }
    assert_eq!(fs::read(&file).unwrap(), b"one\r\ntwo\r\n");
    assert_eq!(
        fs::read_dir(t.top.join("src")).unwrap().count(),
        2,
        "and nothing next to it"
    );
}

/// What a crash left behind is no file of the user, and the next save clears it away.
#[test]
fn half_a_file_of_a_crash_goes_with_the_next_save() {
    let t = two();
    let half = format!(".savrion-{}.part", &state_of(b"a.txt")[..12]);
    fs::write(t.top.join("src").join(&half), "hal").unwrap();
    let f = open(&t.top, "src/a.txt").unwrap();
    assert_eq!(f.text, "one\ntwo\n");
    state(write(&t.top, "src/a.txt", "x\n", f.form, Some(&f.state)));
    assert!(!t.top.join("src").join(half).exists());
}

/// Somebody reads the file all the time while it's saved many times: it's always one of the whole versions.
#[test]
fn a_reader_never_sees_half_a_file() {
    let t = two();
    let file = t.top.join("src/a.txt");
    let text = |c: char| c.to_string().repeat(300_000);
    fs::write(&file, text('0')).unwrap();
    let stop = std::sync::atomic::AtomicBool::new(false);
    std::thread::scope(|s| {
        let reader = s.spawn(|| {
            let mut seen = 0;
            while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                // Between two versions Windows can say for a moment that it's busy.
                let Ok(b) = fs::read(&file) else { continue };
                assert!(
                    b.len() == 300_000 && b.iter().all(|x| *x == b[0]),
                    "{}",
                    b.len()
                );
                seen += 1;
            }
            seen
        });
        let mut now = open(&t.top, "src/a.txt").unwrap().state;
        for c in "123456789abcdefghijk".chars() {
            now = state(write(&t.top, "src/a.txt", &text(c), FORM, Some(&now)));
        }
        stop.store(true, std::sync::atomic::Ordering::Relaxed);
        assert!(reader.join().unwrap() > 0);
    });
}

/// Rights, and on Windows that it's hidden and when it was made, stay with the file.
#[test]
fn a_save_keeps_what_the_system_knows_of_the_file() {
    let t = two();
    let file = t.top.join("src/a.txt");
    let f = open(&t.top, "src/a.txt").unwrap();
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        let mut c = crate::hidden::command("attrib");
        assert!(c.arg("+h").arg(&file).status().unwrap().success());
        let was = fs::metadata(&file).unwrap();
        std::thread::sleep(Duration::from_millis(30));
        state(write(&t.top, "src/a.txt", "x", f.form, Some(&f.state)));
        let now = fs::metadata(&file).unwrap();
        assert_eq!(now.file_attributes() & 2, 2);
        assert_eq!(now.created().unwrap(), was.created().unwrap());
        assert_ne!(now.modified().unwrap(), was.modified().unwrap());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&file, fs::Permissions::from_mode(0o750)).unwrap();
        state(write(&t.top, "src/a.txt", "x", f.form, Some(&f.state)));
        assert_eq!(
            fs::metadata(&file).unwrap().permissions().mode() & 0o777,
            0o750
        );
    }
}

#[cfg(unix)]
#[test]
fn a_pipe_does_not_open() {
    let t = two();
    crate::fifo::make(&t.top.join("src/pipe"));
    assert!(crate::fifo::in_time(
        move || open(&t.top, "src/pipe").is_err()
    ));
}

/// `SAVRION_OPEN=<folder> cargo test -p engine --release how_fast_files_open -- --ignored --nocapture`
#[test]
#[ignore = "only to measure"]
fn how_fast_files_open() {
    let top = PathBuf::from(std::env::var("SAVRION_OPEN").unwrap());
    let mut names = vec![];
    for folder in fs::read_dir(&top)
        .unwrap()
        .flatten()
        .filter(|e| e.path().is_dir())
    {
        for file in fs::read_dir(folder.path()).unwrap().flatten() {
            let (a, b) = (folder.file_name(), file.file_name());
            names.push(format!("{}/{}", a.to_string_lossy(), b.to_string_lossy()));
        }
    }
    names.sort_unstable();
    names.retain(|n| !n.starts_with(".git"));
    let began = std::time::Instant::now();
    names.iter().for_each(|n| drop(open(&top, n).unwrap()));
    println!("opened {} files in {:?}", names.len(), began.elapsed());
}
