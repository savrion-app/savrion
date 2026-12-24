//! What a copy and a folder take from each other.

mod common;
use common::*;
use git::Put;
use std::fs;
use std::path::Path;

fn put(path: &str, before: Option<&str>, after: Option<&str>) -> Vec<Put> {
    let bytes = |t: Option<&str>| t.map(|t| t.as_bytes().to_vec());
    vec![Put { path: path.into(), before: bytes(before), after: bytes(after), program: false }]
}

/// False: this Windows account can't make one.
fn point(from: &Path, to: &Path) -> bool {
    #[cfg(unix)]
    return std::os::unix::fs::symlink(to, from).is_ok();
    #[cfg(windows)]
    std::os::windows::fs::symlink_file(to, from).is_ok()
}

#[test]
fn a_change_stays_in_the_copy() {
    let w = World::new();
    let c = w.copy("copy");
    let other = w.dir.path().join("other.txt");
    for text in ["same\n", ""] {
        for after in [Some("agent\n"), None] {
            fs::write(&other, text).unwrap();
            let name = c.folder.join("note.txt");
            let _ = fs::remove_file(&name);
            if !point(&name, &other) {
                println!("not tested: this account can't make one");
                return;
            }
            let left = w.git.give(&"copy".to_string(), put("note.txt", Some(text), after), false).unwrap();
            assert_eq!(fs::read_to_string(&other).unwrap(), text);
            assert!(left.len() == 1 && fs::symlink_metadata(&name).is_ok(), "{left:?}");
        }
    }
    let left = w.git.give(&"copy".to_string(), put("plain.txt", None, Some("agent\n")), false).unwrap();
    assert!(left.is_empty() && read_text(&c.folder, "plain.txt") == "agent\n");
}

/// What Git keeps for itself stays the same, and other names are taken as always.
#[cfg(windows)]
#[test]
fn the_folder_of_git_stays_as_it_is() {
    let (w, t) = (World::new(), "t".to_string());
    let c = w.copy("copy");
    let desk = git::Desk { key: "p".into(), top: w.user.clone() };
    w.git.sit(&desk, &t).unwrap();
    w.git.desk_look(&desk, Some(&t)).unwrap();
    let own = || (all(&w.user.join(".git")), all(&c.folder.join(".git")));
    let before = own();
    for name in [
        ".git/x",
        ".GIT/x",
        ".git./x",
        ".git /x",
        ".Git. ./x",
        "GIT~1/x",
        "git~1./x",
        ".git.",
        "src/.git./x",
        ".. /x",
        ".../x",
    ] {
        let left = w.git.give(&"copy".to_string(), put(name, None, Some("new\n")), false).unwrap();
        let (came, stays) = w.git.desk_put(&desk, &t, put(name, None, Some("new\n")), true, false).unwrap();
        assert!(left.len() == 1 && stays.len() == 1 && came.is_empty(), "{name}: {left:?} {came:?} {stays:?}");
        let now = own();
        assert_same(&before.0, &now.0);
        assert_same(&before.1, &now.1);
    }
    for name in [".gitignore2", ".github/x", "git~notes.txt", "git/x"] {
        let left = w.git.give(&"copy".to_string(), put(name, None, Some("new\n")), false).unwrap();
        let (came, _) = w.git.desk_put(&desk, &t, put(name, None, Some("new\n")), true, false).unwrap();
        assert!(left.is_empty() && came == [name], "{name}: {left:?} {came:?}");
    }
}
