//! Savrion only writes in the folder it works in, whatever a file is called. On Windows a `:` and a `\` lead somewhere else,
//! on Mac and Linux they are letters. A project can come from the other system.

mod common;
use common::*;
use git::{Desk, Put};
use std::fs;

const T: &str = "t";

/// These lead out of the folder, or into its `.git`, on every system.
const OUT: [&str; 11] = [
    "",
    ".",
    "../out.txt",
    "src/../../out.txt",
    "src/..",
    "./out.txt",
    "src//out.txt",
    "/out.txt",
    ".git/out.txt",
    ".GIT/out.txt",
    "src/.git/out.txt",
];

/// To Windows these lead somewhere else. On Mac and Linux each is a file in the folder.
const WINDOWS: [&str; 9] = [
    "D:",
    "C:out.txt",
    "C:/out.txt",
    "C:\\out.txt",
    "..\\out.txt",
    "a\\..\\..\\out.txt",
    "a\\..\\b",
    "src/a.ts:hidden",
    "\\\\server\\share\\out.txt",
];

fn desk(w: &World) -> Desk {
    let desk = Desk { key: "p".into(), top: w.user.clone() };
    w.git.sit(&desk, &T.to_string()).unwrap();
    w.git.desk_look(&desk, Some(&T.to_string())).unwrap();
    desk
}

/// Everything beside the folder, without Savrion's own data.
fn beside(w: &World) -> All {
    let user = w.user.file_name().unwrap().to_string_lossy().into_owned();
    let mut all = all(w.dir.path());
    all.retain(|n, _| !n.starts_with(&user) && !n.starts_with("data/"));
    all
}

#[test]
fn what_comes_from_elsewhere_stays_in_the_folder() {
    let (w, t) = (World::new(), T.to_string());
    let c = w.copy("copy");
    let desk = desk(&w);
    let whole = w.dir.path().join("out.txt").to_string_lossy().replace('\\', "/");
    let names = OUT.iter().chain(&WINDOWS).map(|n| n.to_string()).chain([whole]);
    let new =
        |path: &str| vec![Put { path: path.into(), before: None, after: Some(b"new\n".to_vec()), program: false }];
    let git = |top: &std::path::Path| all(&top.join(".git"));
    let (outside, own, theirs) = (beside(&w), git(&c.folder), git(&w.user));
    let copies = fs::read_dir(c.folder.parent().unwrap()).unwrap().count();
    for name in names {
        let fine = cfg!(unix) && WINDOWS.contains(&name.as_str());
        let left = w.git.give(&"copy".to_string(), new(&name), false).unwrap();
        let (came, stays) = w.git.desk_put(&desk, &t, new(&name), true, false).unwrap();
        if fine {
            assert!(left.is_empty() && stays.is_empty() && came == [name.clone()], "{name}: {left:?} {stays:?}");
            for top in [&c.folder, &w.user] {
                assert_eq!(read_text(top, &name), "new\n", "{name}");
                assert!(all(top).contains_key(&name), "{name}");
            }
        } else {
            assert!(left.len() == 1 && stays.len() == 1 && came.is_empty(), "{name}: {left:?} {stays:?} {came:?}");
            assert!(left[0].why.contains("this name") && stays[0].why.contains("this name"), "{left:?} {stays:?}");
        }
        assert_same(&outside, &beside(&w));
    }
    assert_same(&own, &git(&c.folder));
    assert_same(&theirs, &git(&w.user));
    assert_eq!(fs::read_dir(c.folder.parent().unwrap()).unwrap().count(), copies);
    if cfg!(windows) {
        assert_eq!(read_text(&w.user, "src/a.ts"), lines(&[]));
    }
}

/// A file that the agent made, in a folder that is a link by the time of the Undo.
#[test]
fn an_undo_does_not_go_through_a_link() {
    for map in ["map", "ma:p", "ma\\p"] {
        if cfg!(windows) && map != "map" {
            continue;
        }
        let (w, t) = (World::new(), T.to_string());
        let away = w.dir.path().join("elsewhere");
        let desk = desk(&w);
        let path = format!("{map}/new.txt");
        w.git.desk_begin(&desk, &t, "e", std::slice::from_ref(&path)).unwrap();
        write(&w.user, &path, "agent\n");
        w.git.desk_end(&desk, &t, "e", std::slice::from_ref(&path)).unwrap();
        write(&away, "new.txt", "agent\n");
        fs::remove_dir_all(w.user.join(map)).unwrap();
        junction(&w.user.join(map), &away);
        let undo = w.git.desk_undo(&desk, &t, None, None, false).unwrap().0;
        assert_eq!(read_text(&away, "new.txt"), "agent\n", "{undo:?}");
        let put = Put { path, before: Some(b"agent\n".to_vec()), after: None, program: false };
        let (came, left) = w.git.desk_put(&desk, &t, vec![put], false, false).unwrap();
        assert_eq!(read_text(&away, "new.txt"), "agent\n", "{came:?} {left:?}");
        assert!(came.is_empty() && left.len() == 1 && left[0].why.contains("a link"), "{came:?} {left:?}");
        let wrong = undo.left.iter().chain(&left).find(|l| l.why.contains("something else"));
        assert!(wrong.is_none(), "{wrong:?}");
    }
}

/// What the agent did in files with such names goes back, and only that.
#[cfg(unix)]
#[test]
fn an_undo_of_names_with_a_colon_or_a_backslash() {
    let more = ["notes 10:30.txt", "a\\b.txt", "10:30/in\\side.txt", ":x"];
    for name in WINDOWS.iter().chain(&more) {
        let (w, t) = (World::new(), T.to_string());
        write(&w.user, name, "the user's\n");
        // The same path as Windows would read it.
        let other = name.replace('\\', "/");
        let twin = other != *name && !other.contains("..") && !other.starts_with('/');
        if twin {
            write(&w.user, &other, "another file\n");
        }
        let desk = desk(&w);
        w.git.desk_ready(&desk, &mut |_, _| true).unwrap();
        let outside = beside(&w);
        let new = format!("{name}.new");
        for (n, text) in [(*name, "agent\n"), (&new[..], "new\n")] {
            let only = [n.to_string()];
            w.git.desk_before(&desk, &only).unwrap();
            w.git.desk_begin(&desk, &t, n, &only).unwrap();
            write(&w.user, n, text);
            w.git.desk_end(&desk, &t, n, &only).unwrap();
        }
        w.git.desk_look(&desk, None).unwrap();
        let did = w.git.desk_did(&desk, &t, None).unwrap();
        let mut names: Vec<(&str, bool)> = did.files.iter().map(|f| (f.path.as_str(), f.maybe)).collect();
        names.sort_unstable();
        assert_eq!(names, [(*name, false), (&new[..], false)]);
        let undo = w.git.desk_undo(&desk, &t, None, None, false).unwrap().0;
        assert!(undo.left.is_empty() && undo.back.len() == 2, "{name}: {undo:?}");
        assert_eq!(read_text(&w.user, name), "the user's\n");
        assert!(!w.user.join(&new).exists());
        if twin {
            assert_eq!(read_text(&w.user, &other), "another file\n");
        }
        assert_same(&outside, &beside(&w));
    }
}

/// A space and a quote are letters in a name there.
#[cfg(unix)]
#[test]
fn a_name_is_taken_as_it_is() {
    let w = World::new();
    let names = ["a.mov", "a.mov ", " a.mov", "'a.mov'"];
    names.iter().for_each(|n| write(&w.user, n, "x"));
    for n in names {
        assert_eq!(git::matching(&w.user, n, true), [w.user.join(n)], "{n:?}");
    }
}

/// Reading a pipe waits until something writes in it, and that can be never.
#[cfg(unix)]
#[test]
fn a_pipe_with_the_name_of_a_file_stops_nothing() {
    let (done, ends) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let (w, t) = (World::new(), T.to_string());
        let desk = desk(&w);
        let path = "src/a.ts".to_string();
        w.git.desk_begin(&desk, &t, "e", std::slice::from_ref(&path)).unwrap();
        write(&w.user, &path, "agent\n");
        w.git.desk_end(&desk, &t, "e", std::slice::from_ref(&path)).unwrap();
        fs::remove_file(w.user.join(&path)).unwrap();
        assert!(program("mkfifo").arg(w.user.join(&path)).status().unwrap().success());
        let put = Put { path: path.clone(), before: Some(b"agent\n".to_vec()), after: None, program: false };
        let (came, left) = w.git.desk_put(&desk, &t, vec![put], false, false).unwrap();
        assert!(came.is_empty() && left.len() == 1, "{came:?} {left:?}");
        done.send("put").unwrap();
        let undo = w.git.desk_undo(&desk, &t, None, None, false).unwrap().0;
        assert!(undo.left.iter().any(|l| l.path == path), "{undo:?}");
        done.send("undo").unwrap();
        assert!(fs::symlink_metadata(w.user.join(&path)).is_ok_and(|m| !m.is_file()));
        done.send("pipe").unwrap();
    });
    for step in ["put", "undo", "pipe"] {
        assert_eq!(ends.recv_timeout(std::time::Duration::from_secs(30)), Ok(step), "{step} didn't end well");
    }
}
