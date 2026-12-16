//! A project that is only a part of a repository: the chosen folder is where the agent works, and nothing else is touched.

mod common;
use common::*;
use git::Desk;
use protocol::Project;

fn part(w: &World) -> Project {
    for (file, text) in [
        (".gitignore", "node_modules/\n/packages/web/dist/\n*.local\n"),
        ("secret of the top.txt", "top\n"),
        ("packages/api/a.ts", "api\n"),
        ("packages/web/a.ts", "one\n"),
        ("packages/web/b.ts", "two\n"),
    ] {
        write(&w.user, file, text);
    }
    commit_all(&w.user, "packages");
    write(&w.user, "packages/web/dist/out.js", "made");
    write(&w.user, "packages/web/new.txt", "not committed");
    let folder = w.user.join("packages").join("web");
    let found = w.git.look(&folder).unwrap();
    assert_eq!(found.folder, folder, "the chosen folder is the project");
    Project { id: "web".into(), folder: folder.to_string_lossy().into_owned(), base: found.base, ..w.project.clone() }
}

#[test]
fn a_copy_has_only_the_chosen_folder_and_goes_back_there() {
    let w = World::new();
    let p = part(&w);
    let copy = w.git.copy(&p, &"t".to_string()).unwrap();
    let mut names = w.git.names(&"t".to_string()).unwrap().all;
    names.sort();
    assert_eq!(names, ["a.ts", "b.ts", "new.txt"], "nothing of the folders above, and not what those leave out");
    assert!(!copy.folder.join("dist").exists());
    std::fs::write(copy.folder.join("a.ts"), "changed\n").unwrap();
    let (files, seen) = w.git.files(&"t".to_string(), &copy.start).unwrap();
    assert_eq!(files.len(), 1);
    w.git.merge(&p, &"t".to_string(), &copy.start, &seen, "change").unwrap();
    assert_eq!(std::fs::read_to_string(w.user.join("packages/web/a.ts")).unwrap(), "changed\n");
    assert_eq!(std::fs::read_to_string(w.user.join("packages/api/a.ts")).unwrap(), "api\n");
}

#[test]
fn working_there_undo_and_a_commit_stay_in_the_folder() {
    let w = World::new();
    let p = part(&w);
    let (desk, t) = (Desk { key: p.id.clone(), top: p.folder.clone().into() }, "t".to_string());
    w.git.sit(&desk, &t).unwrap();
    w.git.desk_look(&desk, Some(&t)).unwrap();
    w.git.desk_begin(&desk, &t, "s", &[]).unwrap();
    write(&w.user, "packages/web/a.ts", "one\nmore\n");
    write(&w.user, "packages/web/made.ts", "made\n");
    write(&w.user, "packages/web/dist/out.js", "made again");
    write(&w.user, "packages/api/a.ts", "someone else\n");
    w.git.desk_end(&desk, &t, "s", &[]).unwrap();
    let draft = w.git.desk_draft(&desk, &t).unwrap();
    let names: Vec<&str> = draft.did.files.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(names, ["a.ts", "made.ts"]);
    assert!(draft.left.iter().all(|l| l.path.starts_with("dist/")), "{:?}", draft.left);
    let made = w.git.desk_commit(&desk, &t, &draft.did.state, "web", &[]).unwrap();
    let show = sh(&w.user, &["show", "--name-only", "--format=", &made.commit]);
    assert_eq!(show.trim(), "packages/web/a.ts\npackages/web/made.ts");
    let left = sh(&w.user, &["status", "--porcelain"]);
    assert_eq!(left.trim(), "M packages/api/a.ts\n?? packages/web/new.txt");
}
