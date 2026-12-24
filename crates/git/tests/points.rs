//! A repository can say that its files are in another folder. Savrion stays in the folder that was chosen: when it's added,
//! and also when the setting comes later. The usual ways to have a repository go on as they did.

mod common;
use common::*;
use git::Open;
use protocol::BranchRef;
use std::fs;
use std::path::{Path, PathBuf};

/// `home/game` is a repository with the branches `main` and `side`. `home/private` has other files with the same names.
struct Home {
    w: World,
    private: PathBuf,
}

fn home() -> Home {
    let mut w = World::empty();
    let home = w.dir.path().join("home");
    (w.user, w.project.folder) = (home.join("game"), home.join("game").to_string_lossy().into_owned());
    fs::create_dir_all(&w.user).unwrap();
    sh(&w.user, &["init", "-q", "-b", "main"]);
    sh(&w.user, &["config", "core.autocrlf", "false"]);
    write(&w.user, "a.txt", lines(&[]));
    write(&w.user, "b.txt", lines(&[]));
    commit_all(&w.user, "base");
    sh(&w.user, &["switch", "-qc", "side"]);
    write(&w.user, "a.txt", lines(&[(3, "side")]));
    write(&w.user, "only-side.txt", "side\n");
    commit_all(&w.user, "side");
    sh(&w.user, &["switch", "-q", "main"]);
    let private = home.join("private");
    // The same bytes, so Git would see no reason to stop.
    write(&private, "a.txt", lines(&[]));
    write(&private, "b.txt", lines(&[]));
    write(&private, "letter.txt", "private\n");
    w.project.base = Some("main".into());
    Home { w, private }
}

fn slashes(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/")
}

fn point(repo: &Path, to: &str) {
    sh(repo, &["config", "core.worktree", to]);
}

/// The same folder, in whatever words.
fn is(a: &Path, b: &Path) {
    assert_eq!(fs::canonicalize(a).unwrap(), fs::canonicalize(b).unwrap());
}

#[test]
fn a_folder_that_sends_git_elsewhere_isnt_added() {
    let h = home();
    let (game, private) = (&h.w.user, slashes(&h.private));
    let up = slashes(game.parent().unwrap());
    let nowhere = format!("{up}/nothing/here");
    for to in [private.as_str(), &up, "../..", "../../private", nowhere.as_str()] {
        point(game, to);
        let before = (all(game), all(&h.private));
        let p = h.w.git.look(game).err().unwrap_or_else(|| panic!("{to} was followed"));
        assert!(p.text.starts_with("This folder's Git settings point to another folder: "), "{to}: {}", p.text);
        assert!(p.detail.as_ref().is_some_and(|d| d.contains("core.worktree") && d.contains(".git/config")), "{p:?}");
        assert_same(&before.0, &all(game));
        assert_same(&before.1, &all(&h.private));
    }
    // Git itself can't change its settings while they name a folder that isn't there.
    let file = game.join(".git/config");
    // As a path from the repository, and with a file beside it that says something else, which Git doesn't look at.
    let set = |to: &str| format!("[core]\n\trepositoryformatversion = 0\n\tbare = false\n\tworktree = {to}\n");
    for more in [None, Some(slashes(game)), Some(private.clone())] {
        let mut text = set("../../nothing/here");
        if let Some(more) = more {
            fs::write(game.join(".git/more"), set(&more)).unwrap();
            text += "[include]\n\tpath = more\n";
        }
        fs::write(&file, text).unwrap();
        let p = h.w.git.look(game).err().unwrap();
        assert!(p.text.starts_with("This folder's Git settings point to another folder: "), "{p:?}");
        let named = p.text.replace('\\', "/");
        assert!(
            named.contains("/home/nothing/here") && !named.contains("../") && !named.contains("/home/private"),
            "{p:?}"
        );
        assert!(p.detail.unwrap().contains(".git/config"));
    }
    let rest: String =
        fs::read_to_string(&file).unwrap().split_inclusive('\n').filter(|l| !l.contains("worktree =")).collect();
    fs::write(&file, rest).unwrap();
    is(&h.w.git.look(game).unwrap().folder, game);

    // The other file with settings.
    sh(game, &["config", "extensions.worktreeConfig", "true"]);
    fs::write(game.join(".git/config.worktree"), format!("[core]\n\tworktree = {private}\n")).unwrap();
    assert_ne!(sh(game, &["rev-parse", "--show-toplevel"]), slashes(game), "the setting does nothing");
    assert!(h.w.git.look(game).is_err());
}

#[test]
fn a_setting_that_comes_later_changes_nothing() {
    // What happens in one and the same project, without the setting and with it.
    let run = |set: bool| {
        let h = home();
        let (w, game) = (&h.w, &h.w.user);
        let at = |name: &str| {
            let b = BranchRef { name: name.into(), remote: None };
            w.git.open_branch(&w.project, Open::There(&b), &["p".to_string()], || Ok(())).unwrap();
        };
        w.git.look(game).unwrap();
        let before = all(&h.private);
        if set {
            let top = || sh(game, &["rev-parse", "--show-toplevel"]);
            let was = top();
            point(game, &slashes(&h.private));
            assert_ne!(top(), was, "the setting does nothing");
        }
        let c = w.copy("t");
        write(&c.folder, "a.txt", lines(&[(20, "task")]));
        write(&c.folder, "new.txt", "new\n");
        w.merge("t", &c).unwrap();
        let mut seen = vec![bytes_of(game)];
        at("side");
        seen.push(bytes_of(game));
        w.git.open_branch(&w.project, Open::New("mine"), &["p".to_string()], || Ok(())).unwrap();
        at("main");
        seen.push(bytes_of(game));
        assert_same(&before, &all(&h.private));
        assert_eq!(w.git.points_note(&w.project).is_some(), set);
        seen
    };
    let (with, without) = (run(true), run(false));
    assert_eq!(with, without);
    assert!(with[0].iter().any(|(name, _)| name == "new.txt"), "nothing was merged in the folder");
    assert!(with[1].iter().any(|(name, _)| name == "only-side.txt"), "no other branch was opened in the folder");
}

fn bytes_of(top: &Path) -> Vec<(String, Vec<u8>)> {
    visible(top).into_iter().filter(|(name, _)| name != ".git").map(|(name, (bytes, _))| (name, bytes)).collect()
}

#[test]
fn the_same_folder_in_other_words_is_fine() {
    let h = home();
    let game = &h.w.user;
    let whole = slashes(game);
    let mut words = vec!["..".to_string(), "../../game".into(), whole.clone(), format!("{whole}/")];
    if cfg!(windows) {
        words.extend([whole.to_uppercase(), whole.replace('/', "\\\\")]);
    }
    for to in words {
        fs::write(
            game.join(".git/config"),
            format!("[core]\n\trepositoryformatversion = 0\n\tbare = false\n\tworktree = {to}\n"),
        )
        .unwrap();
        let found = h.w.git.look(game).unwrap_or_else(|p| panic!("{to}: {p:?}"));
        is(&found.folder, game);
        assert_eq!((found.base.as_deref(), found.git), (Some("main"), true), "{to}");
        assert_eq!(h.w.git.points_note(&h.w.project), None, "{to}");
    }
}

#[test]
fn a_submodule_and_a_linked_worktree_are_fine() {
    let h = home();
    let (w, game) = (&h.w, &h.w.user);
    let linked = w.dir.path().join("linked");
    sh(game, &["worktree", "add", "-q", &slashes(&linked), "side"]);
    let from = w.dir.path().join("library");
    fs::create_dir(&from).unwrap();
    sh(&from, &["init", "-q", "-b", "main"]);
    write(&from, "lib.txt", "lib\n");
    commit_all(&from, "lib");
    sh(game, &["-c", "protocol.file.allow=always", "submodule", "--quiet", "add", &slashes(&from), "deep/library"]);
    let inner = game.join("deep/library");
    assert!(fs::read_to_string(game.join(".git/modules/deep/library/config")).unwrap().contains("worktree"));
    for (folder, base) in [(&linked, "side"), (&inner, "main"), (game, "main")] {
        let found = w.git.look(folder).unwrap();
        is(&found.folder, folder);
        assert_eq!((found.base.as_deref(), found.git), (Some(base), true));
        let project = protocol::Project { folder: folder.to_string_lossy().into(), ..w.project.clone() };
        assert_eq!(w.git.points_note(&project), None);
    }
    // The settings of the first one say nothing about a linked one.
    point(game, &slashes(&h.private));
    is(&w.git.look(&linked).unwrap().folder, &linked);
}

/// Without a `.git`, but with what is in one.
#[test]
fn a_folder_that_is_the_inside_of_a_repository_leads_nowhere_either() {
    let h = home();
    let up = h.w.dir.path().join("home");
    let odd = up.join("odd");
    sh(&up, &["init", "-q", "--bare", "odd"]);
    write(&odd, "readme.txt", "hello\n");
    fs::create_dir(odd.join("src")).unwrap();
    // The folder above can be a repository of its own.
    for own in [false, true] {
        if own {
            sh(&up, &["init", "-q", "-b", "main"]);
        }
        for to in [&h.private, &up] {
            let set = format!("[core]\n\trepositoryformatversion = 0\n\tbare = false\n\tworktree = {}\n", slashes(to));
            fs::write(odd.join("config"), set).unwrap();
            for from in [odd.clone(), odd.join("src")] {
                match h.w.git.look(&from) {
                    // With a repository around it, it's only a folder in that one.
                    Ok(found) => {
                        assert!(own, "{} led to {}", from.display(), found.folder.display());
                        is(&found.folder, &from);
                    }
                    Err(p) => assert!(p.text.starts_with("This folder's Git settings point to another"), "{p:?}"),
                }
            }
        }
    }
}

#[test]
fn the_first_commit_of_a_project_counts_with_such_a_setting_too() {
    let mut w = World::empty();
    sh(&w.user, &["init", "-q", "-b", "main"]);
    w.project.base = w.git.look(&w.user).unwrap().base;
    assert_eq!(w.project.base, None);
    let other = w.dir.path().join("other");
    fs::create_dir(&other).unwrap();
    let point_away = || point(&w.user, &slashes(&other));
    point_away();
    assert_eq!(w.git.base_now(&w.user).unwrap(), None);
    assert!(w.git.points_note(&w.project).unwrap().contains("point to another folder"));
    sh(&w.user, &["config", "--unset", "core.worktree"]);
    write(&w.user, "a.txt", "a\n");
    commit_all(&w.user, "first");
    point_away();
    assert_eq!(w.git.base_now(&w.user).unwrap().as_deref(), Some("main"));
}

#[test]
fn a_folder_deeper_in_a_repository_stays_the_project() {
    let h = home();
    let (w, game) = (&h.w, &h.w.user);
    let part = game.join("packages/web");
    fs::create_dir_all(&part).unwrap();
    for set in [false, true] {
        if set {
            point(game, &slashes(&h.private));
        }
        let found = w.git.look(&part).unwrap();
        is(&found.folder, &part);
        assert_eq!((found.base, found.git), (None, false));
    }
}

#[test]
fn a_git_folder_that_isnt_one_doesnt_lead_to_the_folder_above() {
    let h = home();
    let part = h.w.user.join("part");
    fs::create_dir_all(part.join(".git")).unwrap();
    let found = h.w.git.look(&part).unwrap();
    is(&found.folder, &part);
    assert!(!found.git);
}

#[test]
fn a_repository_without_files_still_says_so() {
    let h = home();
    let game = &h.w.user;
    sh(game, &["config", "core.bare", "true"]);
    assert!(h.w.git.look(game).err().unwrap().text.contains("inside of a Git repository"));
    sh(game, &["config", "core.bare", "false"]);
    assert!(h.w.git.look(&game.join(".git")).err().unwrap().text.contains("inside of a Git repository"));
}

#[test]
fn a_project_whose_folder_has_no_git_gets_a_question() {
    let h = home();
    let mut p = h.w.project.clone();
    p.folder = h.private.to_string_lossy().into_owned();
    let note = h.w.git.points_note(&p).unwrap();
    assert!(note.contains(&p.folder) && note.contains("Is this the folder that you chose?"), "{note}");
    p.base = None;
    assert_eq!(h.w.git.points_note(&p), None);
}

#[cfg(unix)]
#[test]
fn a_link_to_the_folder_is_fine() {
    let h = home();
    let game = &h.w.user;
    let link = h.w.dir.path().join("link");
    std::os::unix::fs::symlink(game, &link).unwrap();
    // To a part of a repository it gives the whole one.
    fs::create_dir(game.join("part")).unwrap();
    let part = h.w.dir.path().join("link to a part");
    std::os::unix::fs::symlink(game.join("part"), &part).unwrap();
    is(&h.w.git.look(&part).unwrap().folder, game);
    for to in ["..", &slashes(&link), &slashes(game)] {
        point(game, to);
        is(&h.w.git.look(&link).unwrap().folder, game);
        is(&h.w.git.look(game).unwrap().folder, game);
    }
}

/// The ways in which Windows can write one folder.
#[cfg(windows)]
#[test]
fn every_name_that_windows_has_for_the_folder_is_fine() {
    let h = home();
    let game = &h.w.user;
    let link = h.w.dir.path().join("link");
    let mut c = program("cmd");
    assert!(c.args(["/c", "mklink", "/J"]).arg(&link).arg(game).output().unwrap().status.success());
    let mut ways = vec![link.clone(), PathBuf::from(game.to_string_lossy().to_uppercase())];
    // The short name, where the drive keeps those.
    let mut c = program("cmd");
    std::os::windows::process::CommandExt::raw_arg(
        &mut c,
        format!("/c for %I in (\"{}\") do @echo %~sI", game.display()),
    );
    let short = String::from_utf8_lossy(&c.output().unwrap().stdout).trim().to_string();
    assert!(Path::new(&short).is_dir(), "{short}");
    ways.push(short.into());
    // A folder of another computer looks like this, and a folder in WSL too.
    let text = fs::canonicalize(game).unwrap().to_string_lossy().replace(r"\\?\", "");
    let far = PathBuf::from(format!(r"\\localhost\{}${}", &text[..1], &text[2..]));
    let reached = far.is_dir() && sh_out(&far, &["rev-parse", "--show-toplevel"]).status.success();
    println!("through the network: {reached}");
    if reached {
        ways.push(far.clone());
    }
    // Another letter for the same drive. Only on a machine that is ours alone.
    let letter = std::env::var_os("GITHUB_ACTIONS").map(|_| "Q:");
    if let Some(q) = letter {
        assert!(program("subst").arg(q).arg(game.parent().unwrap()).status().unwrap().success());
        ways.push(PathBuf::from(format!("{q}\\game")));
    }
    let tried = std::panic::catch_unwind(|| {
        for way in &ways {
            for to in [None, Some(".."), Some(&*slashes(game)), Some(&*slashes(&link))] {
                match to {
                    Some(to) => point(game, to),
                    None => drop(sh_out(game, &["config", "--unset", "core.worktree"])),
                }
                let git = git::Git::new(h.w.dir.path().join("data")).unwrap();
                let found = git.look(way).unwrap_or_else(|p| panic!("{} with {to:?}: {p:?}", way.display()));
                assert!(found.git && found.base.as_deref() == Some("main"), "{}", way.display());
                assert!(found.folder.join("a.txt").is_file() && !found.folder.join("letter.txt").exists());
            }
            // And still not to another folder.
            point(game, &slashes(&h.private));
            let git = git::Git::new(h.w.dir.path().join("data")).unwrap();
            assert!(git.look(way).is_err(), "{}", way.display());
        }
    });
    if let Some(q) = letter {
        let _ = program("subst").args([q, "/D"]).status();
    }
    tried.unwrap_or_else(|e| std::panic::resume_unwind(e));
}
