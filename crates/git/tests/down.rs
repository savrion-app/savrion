//! What this version writes down, an older one can still use, and the other way around. The three tests run one after the
//! other on the same data, in SAVRION_DOWN: `make` here, `older` in a checkout of the older version, and `newer` here again.
//! `bench/undoclock/round1.sh` does that. So this file only uses what both versions have, and
//! the script takes the lines with `desk_awake` out for the older one.

use git::{Desk, Git};
use std::path::{Path, PathBuf};
use std::{env, fs};

const FILES: [&str; 4] = ["a.txt", "b.txt", "c.txt", "d.txt"];

fn open() -> (Git, Desk, String) {
    let dir = PathBuf::from(env::var_os("SAVRION_DOWN").unwrap());
    let top = dir.join("letters");
    fs::create_dir_all(&top).unwrap();
    (Git::new(dir.join("data")).unwrap(), Desk { key: "p".into(), top }, "task-a".into())
}

fn edit(git: &Git, desk: &Desk, task: &String, file: &str, text: &str) {
    let files = [file.to_string()];
    git.desk_before(desk, &files).unwrap();
    git.desk_begin(desk, task, "e", &files).unwrap();
    fs::write(desk.top.join(file), text).unwrap();
    git.desk_end(desk, task, "e", &files).unwrap();
}

fn is_of_the_user(top: &Path, file: &str) {
    assert_eq!(fs::read_to_string(top.join(file)).unwrap(), format!("{file} of the user\n"));
}

#[test]
#[ignore = "only together with an older version"]
fn make() {
    let (git, desk, task) = open();
    for f in FILES {
        fs::write(desk.top.join(f), format!("{f} of the user\n")).unwrap();
    }
    git.sit(&desk, &task).unwrap();
    let _awake = git.desk_awake(&desk);
    git.desk_look(&desk, Some(&task)).unwrap();
    git.desk_ready(&desk, &mut |_, _| true).unwrap();
    for n in 0..5 {
        edit(&git, &desk, &task, FILES[n % 2], &format!("agent {n}\n"));
        git.desk_look(&desk, None).unwrap();
    }
    // The older one has to find out itself who did this.
    git.desk_begin_command(&desk, &task, "c", &[]).unwrap();
    fs::write(desk.top.join("d.txt"), "a command\n").unwrap();
    git.desk_end(&desk, &task, "c", &[]).unwrap();
}

#[test]
#[ignore = "only together with a newer version"]
fn older() {
    let (git, desk, task) = open();
    edit(&git, &desk, &task, "c.txt", "agent of the older one\n");
    let (undo, _) = git.desk_undo(&desk, &task, None, Some(&["a.txt".to_string()]), false).unwrap();
    assert_eq!(undo.back, ["a.txt"], "{undo:?}");
    is_of_the_user(&desk.top, "a.txt");
    assert_eq!(fs::read_to_string(desk.top.join("b.txt")).unwrap(), "agent 3\n");
}

#[test]
#[ignore = "only together with an older version"]
fn newer() {
    let (git, desk, task) = open();
    let _awake = git.desk_awake(&desk);
    let (undo, _) = git.desk_undo(&desk, &task, None, None, false).unwrap();
    assert_eq!((undo.back, undo.left.len()), (["b.txt", "c.txt", "d.txt"].map(String::from).to_vec(), 0));
    FILES.iter().for_each(|f| is_of_the_user(&desk.top, f));
}
