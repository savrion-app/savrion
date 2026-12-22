//! Branches of a project: the list, opening or making one in the user's own folder, and where a new task begins. Git's part
//! is in `crates/git/src/branches.rs`; this says if a task works in the folder.

use crate::engine::Engine;
use crate::hub::busy;
use crate::{own_data, problem};
use git::Open;
use protocol::*;
use std::path::{Path, PathBuf};
use std::time::Duration;

fn gone() -> Problem {
    problem("This project is gone.", None)
}

pub fn list(e: &Engine, id: &Id) -> Result<Reply, Problem> {
    let project = e.hub.project(id).ok_or_else(gone)?;
    let branches = e.git.branches(&project)?;
    Ok(Reply::Branches { branches })
}

/// One of both folders is in the other, or they're the same. A project can be a part of a larger repository. Where they
/// really are counts: Git gives the long name of a folder that was added with a short one of Windows, or behind a link.
/// When that can't be said they count as the same: better a branch that waits than one that opens under a working agent.
fn same_place(a: &str, b: &str) -> bool {
    let named = |a: &str, b: &str| {
        let clean = |p: &str| match cfg!(any(windows, target_os = "macos")) {
            true => p.to_lowercase().replace('\\', "/"),
            false => p.to_string(),
        };
        let (a, b) = (clean(a), clean(b));
        Path::new(&a).starts_with(&b) || Path::new(&b).starts_with(&a)
    };
    named(a, b)
        || match (really(a), really(b)) {
            (Some(a), Some(b)) => named(&a, &b),
            _ => true,
        }
}

/// None: a removed disk, a network folder that doesn't answer in time, or a link to nothing.
fn really(folder: &str) -> Option<String> {
    let (tx, rx) = std::sync::mpsc::channel();
    let folder = PathBuf::from(folder);
    std::thread::spawn(move || tx.send(own_data::real(&folder)));
    let found = rx.recv_timeout(Duration::from_secs(3)).ok()??;
    Some(own_data::written(&found))
}

/// Who works in this folder now, also from another project that is in it.
fn free(e: &Engine, folder: &str) -> Result<(), Problem> {
    let works = |t: &Task| {
        t.works == WorksIn::Folder
            && t.deleted.is_none()
            && (busy(t.state) || t.running_checks.is_some() || t.subagents > 0)
            && t.folder.as_deref().is_some_and(|f| same_place(f, folder))
    };
    let all = e.hub.projects().into_iter();
    let found = all.flat_map(|p| e.hub.tasks_of(&p.id)).find(works);
    found.map_or(Ok(()), |t| {
        let text = format!(
            "\"{}\" works in this folder now. Wait until it's done or stop it, then open another branch.",
            t.title
        );
        Err(Problem {
            kind: ProblemKind::FolderBusy,
            text,
            detail: None,
        })
    })
}

/// `project.branch.open` and `project.branch.new`.
pub fn open(e: &Engine, id: &Id, what: Open) -> Result<Reply, Problem> {
    let project = e.hub.project(id).ok_or_else(gone)?;
    let here = |p: &Project| same_place(&p.folder, &project.folder);
    let desks: Vec<Id> = e
        .hub
        .projects()
        .into_iter()
        .filter(here)
        .map(|p| p.id)
        .collect();
    let done = e
        .git
        .open_branch(&project, what, &desks, || free(e, &project.folder));
    // Also after a refusal: something can be different from what the window shows.
    if let Ok(head) = e.git.open_head(&project) {
        for t in e.hub.tasks_of(id) {
            if t.works == WorksIn::Folder && t.head.is_some() && t.head != head {
                e.stands(&t.id, head.clone(), t.behind);
            }
        }
    }
    e.clashes.poke();
    done.map(|opened| Reply::BranchOpened { opened })
}

/// The branch a new task begins at, when that is another one than the usual. `works`: where it works.
pub fn begin(
    e: &Engine,
    project: Option<&Project>,
    works: WorksIn,
    from: Option<BranchRef>,
) -> Result<Option<String>, Problem> {
    let Some(from) = from else { return Ok(None) };
    let project = match (project, works) {
        (Some(project), WorksIn::Copy) => project,
        _ => {
            let text = "Only a task in its own copy can begin at another branch.";
            return Err(problem(text, None));
        }
    };
    let name = e.git.begin_at(project, &from)?;
    Ok(Some(name).filter(|n| project.base.as_ref() != Some(n)))
}

/// The project as this task sees it: `base` is the branch it began at and merges into. Never save this one.
pub fn seen_by(mut project: Project, from: Option<&String>) -> Project {
    if let (Some(_), Some(from)) = (&project.base, from) {
        project.base = Some(from.clone());
    }
    project
}

impl Engine {
    /// See [`seen_by`].
    pub(crate) fn project_of(&self, task: &Task) -> Option<Project> {
        let project = self.hub.project(&task.project)?;
        Some(seen_by(project, task.from.as_ref()))
    }
}

#[test]
fn folders_in_each_other() {
    for (a, b, same) in [
        ("/home/a/shop", "/home/a/shop", true),
        ("/home/a/shop", "/home/a/shop/docs", true),
        ("/home/a/shop/docs", "/home/a/shop", true),
        ("/home/a/shop", "/home/a/shop2", false),
        ("/home/a/shop", "/home/a/other", false),
    ] {
        assert_eq!(same_place(a, b), same, "{a} {b}");
    }
    if cfg!(windows) {
        assert!(same_place("C:\\Work\\Shop", "c:\\work\\shop\\docs"));
    }
}

#[cfg(unix)]
#[test]
fn a_folder_behind_a_link_is_the_same_and_one_that_cant_be_found_could_be() {
    let tmp = tempfile::tempdir().unwrap();
    let at = |name: &str| tmp.path().join(name).to_string_lossy().into_owned();
    for name in ["shop/docs", "other"] {
        std::fs::create_dir_all(at(name)).unwrap();
    }
    std::os::unix::fs::symlink(at("shop"), at("link")).unwrap();
    assert!(same_place(&at("link/docs"), &at("shop")));
    assert!(!same_place(&at("link"), &at("other")));
    // A folder that isn't there yet has a place as well.
    assert!(same_place(&at("link/new"), &at("shop")) && !same_place(&at("new"), &at("shop")));
    std::os::unix::fs::symlink(at("nothing"), at("lost")).unwrap();
    assert!(same_place(&at("lost"), &at("shop")));
}
