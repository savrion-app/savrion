//! To Git a name with a `:` in front can be an order, such as `:(glob)x`. For Savrion it's only a name. Windows has no such
//! files.
#![cfg(unix)]

mod common;
use common::*;
use git::Desk;
use std::path::Path;

/// The first one is a usual name, to compare with.
const NAMES: [&str; 8] = ["x", ":(glob)x", ":!x", ":/x", ":(exclude)x", ":^x", ":x", ":(glob)*/in.ts"];
const T: &str = "t";

/// Files that the project leaves out, and that stand next to it.
const OUT: [&str; 4] = [".env", "node_modules/p/index.js", "secret.local", ":(top).local"];

fn project() -> World {
    let w = World::new();
    write(&w.user, ".gitignore", "*.local\n.env\nnode_modules/\n");
    commit_all(&w.user, "what is left out");
    w
}

fn gone(top: &Path) -> Vec<&'static str> {
    OUT.into_iter().filter(|n| !top.join(n).is_file()).collect()
}

/// Runs it for each name, and says at the end for which it went wrong.
fn for_each_name(what: &str, run: impl Fn(&str) -> Result<(), String>) {
    let bad: Vec<String> = NAMES.iter().filter_map(|n| Some(format!("{n}: {}", run(n).err()?))).collect();
    assert!(bad.is_empty(), "{what}\n{}", bad.join("\n"));
}

/// The rules for what is left out are the same all the time.
#[test]
fn going_back_leaves_ignored_files_alone() {
    for_each_name("going back, the same .gitignore", |name| {
        let w = project();
        let c = w.copy(T);
        OUT.iter().for_each(|n| write(&c.folder, n, "mine\n"));
        write(&c.folder, name, "new\n");
        w.git.restore(&T.to_string(), &c.start).map_err(|p| format!("{p:?}"))?;
        let gone = gone(&c.folder);
        if gone.is_empty() && !c.folder.join(name).exists() { Ok(()) } else { Err(format!("lost {gone:?}")) }
    });
}

/// The task took those rules away, so for a while the files are a part of its work. In the state it goes back to, they are
/// left out again.
#[test]
fn going_back_to_older_rules_leaves_ignored_files_alone() {
    for_each_name("going back, another .gitignore", |name| {
        let (w, t) = (project(), T.to_string());
        let c = w.copy(T);
        OUT.iter().for_each(|n| write(&c.folder, n, "mine\n"));
        write(&c.folder, ".gitignore", "build/\n");
        write(&c.folder, name, "new\n");
        let mark = w.git.snapshot(&t).unwrap();
        w.git.restore(&t, &c.start).map_err(|p| format!("{p:?}"))?;
        let lost = gone(&c.folder);
        if lost.is_empty() && !c.folder.join(name).exists() {
            return Ok(());
        }
        w.git.restore(&t, &mark).map_err(|p| format!("{p:?}"))?;
        Err(format!("lost {lost:?}, and after going forward again {:?}", gone(&c.folder)))
    });
}

/// Everything else that a chat with a copy does with its files.
#[test]
fn a_copy_with_such_a_file() {
    for_each_name("a copy", |name| {
        let (w, t) = (project(), T.to_string());
        write(&w.user, "src/old.ts", lines(&[]));
        write(&w.user, &format!("{name}.old"), lines(&[]));
        commit_all(&w.user, "one is there already");
        let c = w.copy(T);
        let say = |p: protocol::Problem| format!("{p:?}");
        write(&c.folder, name, "new\n");
        write(&c.folder, &format!("{name}.old"), lines(&[(3, "changed")]));
        let left = format!("{name}.local");
        write(&c.folder, &left, "mine\n");
        let asked = [name.to_string(), left.clone(), "a.local".into()];
        let mut out: Vec<String> = w.git.ignored(&t, &asked).map_err(say)?.into_iter().collect();
        out.sort();
        let mut want = vec!["a.local".to_string(), left];
        want.sort();
        if out != want {
            return Err(format!("left out: {out:?}"));
        }
        let (files, state) = w.git.files(&t, &c.start).map_err(say)?;
        let mut names: Vec<&str> = files.iter().map(|f| f.path.as_str()).collect();
        names.sort_unstable();
        if names != [name, &format!("{name}.old")[..]] {
            return Err(format!("changed: {names:?}"));
        }
        for f in &files {
            let text = w.git.diff_in(&t, &c.start, &state, &f.path).map_err(say)?;
            if text.matches("diff --git").count() != 1 || !text.contains(&f.path) {
                return Err(format!("the change of {}: {text}", f.path));
            }
        }
        // One file back, and forward again.
        let mark = w.git.snapshot(&t).map_err(say)?;
        w.git.restore_some(&t, &c.start, &[name.to_string()]).map_err(say)?;
        if c.folder.join(name).exists() || !read_text(&c.folder, &format!("{name}.old")).contains("changed") {
            return Err("one file back".into());
        }
        w.git.restore(&t, &mark).map_err(say)?;
        w.merge(T, &c).map_err(say)?;
        if read_text(&w.user, name) != "new\n" || !sh(&w.user, &["status", "--porcelain"]).is_empty() {
            return Err("the merge".into());
        }
        Ok(())
    });
}

/// In the user's own folder, where it isn't saved in Git yet.
#[test]
fn the_users_own_folder_with_such_a_file() {
    for_each_name("the own folder", |name| {
        let (w, t) = (project(), T.to_string());
        let say = |p: protocol::Problem| format!("{p:?}");
        let desk = Desk { key: "p".into(), top: w.user.clone() };
        w.git.sit(&desk, &t).map_err(say)?;
        OUT.iter().for_each(|n| write(&w.user, n, "mine\n"));
        write(&w.user, name, "the user's\n");
        // Before each message.
        w.git.desk_look(&desk, Some(&t)).map_err(say)?;
        w.git.desk_ready(&desk, &mut |_, _| true).map_err(say)?;
        let new = format!("{name}.new");
        for (n, text) in [(name, "changed\n"), (&new[..], "new\n")] {
            let only = [n.to_string()];
            w.git.desk_begin(&desk, &t, n, &only).map_err(say)?;
            write(&w.user, n, text);
            w.git.desk_end(&desk, &t, n, &only).map_err(say)?;
        }
        w.git.desk_look(&desk, None).map_err(say)?;
        let did = w.git.desk_did(&desk, &t, None).map_err(say)?;
        if did.files.len() != 2 {
            return Err(format!("did {:?}", did.files));
        }
        for f in &did.files {
            let text = w.git.desk_diff(&desk, &did.state, &f.path).map_err(say)?;
            if text.matches("diff --git").count() != 1 {
                return Err(format!("the change of {}: {text}", f.path));
            }
        }
        let undo = w.git.desk_undo(&desk, &t, None, None, false).map_err(say)?.0;
        let (lost, is, there) = (gone(&w.user), read_text(&w.user, name), w.user.join(&new).exists());
        // An Undo in the own folder doesn't write names with a `:` in them. Then it says so for each, and they stay as they are.
        let left: Vec<&str> = undo.left.iter().map(|l| l.path.as_str()).collect();
        let fine = match name.contains(':') {
            true => is == "changed\n" && there && left == [name, &new[..]],
            false => is == "the user's\n" && !there && left.is_empty(),
        };
        if !fine || !lost.is_empty() {
            return Err(format!("undo, lost {lost:?}, {is:?}, new: {there}, {undo:?}"));
        }
        // A commit takes it along.
        w.git.desk_begin(&desk, &t, "again", std::slice::from_ref(&new)).map_err(say)?;
        write(&w.user, &new, "new\n");
        w.git.desk_end(&desk, &t, "again", std::slice::from_ref(&new)).map_err(say)?;
        let draft = w.git.desk_draft(&desk, &t).map_err(say)?;
        w.git.desk_commit(&desk, &t, &draft.did.state, "Many", &[]).map_err(say)?;
        let there = sh(&w.user, &["ls-tree", "-r", "-z", "--name-only", "HEAD"]);
        if !there.split('\0').any(|n| n == new) {
            return Err(format!("the commit has {there:?}"));
        }
        Ok(())
    });
}
