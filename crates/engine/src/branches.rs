//! Branches of a project: the list, opening or making one in the user's own folder, and where a new task begins. Git's part
//! is in `crates/git/src/branches.rs`; this says if a task works in the folder.

use crate::engine::Engine;
use crate::hub::busy;
use crate::{own_data, problem};
use git::Open;
use protocol::*;
use std::collections::HashMap;
use std::path::Path;
use std::sync::mpsc;
use std::time::{Duration, Instant};

fn gone() -> Problem {
    problem("This project is gone.", None)
}

pub fn list(e: &Engine, id: &Id) -> Result<Reply, Problem> {
    let project = e.hub.project(id).ok_or_else(gone)?;
    let branches = e.git.branches(&project)?;
    Ok(Reply::Branches { branches })
}

/// One of both folders is in the other, or they're the same. A project can be a part of a larger repository.
fn same_name(a: &str, b: &str) -> bool {
    let clean = |p: &str| match cfg!(any(windows, target_os = "macos")) {
        true => p.to_lowercase().replace('\\', "/"),
        false => p.to_string(),
    };
    let (a, b) = (clean(a), clean(b));
    Path::new(&a).starts_with(&b) || Path::new(&b).starts_with(&a)
}

#[derive(Debug, PartialEq)]
enum Near {
    Same,
    /// Nobody can say it. Better a branch that waits than one that opens under a working agent.
    Maybe,
    Apart,
}

/// Where folders really are. Git gives the long name of one that was added with a short one of Windows, or behind a link.
/// None: a removed disk, a network folder that doesn't answer in time, or a link to nothing.
struct Places(HashMap<String, Option<String>>);

impl Places {
    /// All at the same time, so that several silent ones take no longer than one.
    fn look(folders: impl IntoIterator<Item = String>) -> Places {
        let mut all: HashMap<String, Option<String>> =
            folders.into_iter().map(|f| (f, None)).collect();
        let (tx, rx) = mpsc::channel();
        for folder in all.keys().cloned() {
            let tx = tx.clone();
            std::thread::spawn(move || {
                let real = own_data::real(Path::new(&folder)).map(|p| own_data::written(&p));
                let _ = tx.send((folder, real));
            });
        }
        drop(tx);
        let until = Instant::now() + Duration::from_secs(3);
        while let Ok((folder, real)) =
            rx.recv_timeout(until.saturating_duration_since(Instant::now()))
        {
            all.insert(folder, real);
        }
        Places(all)
    }

    fn near(&self, a: &str, b: &str) -> Near {
        let real = |f: &str| self.0.get(f).and_then(Option::as_deref);
        match (real(a), real(b)) {
            _ if same_name(a, b) => Near::Same,
            (Some(a), Some(b)) if same_name(a, b) => Near::Same,
            (Some(_), Some(_)) => Near::Apart,
            _ => Near::Maybe,
        }
    }
}

/// Who works in this folder now, also from another project that is in it.
fn free(e: &Engine, places: &Places, folder: &str) -> Result<(), Problem> {
    let works = |t: &Task| {
        t.works == WorksIn::Folder
            && t.deleted.is_none()
            && (busy(t.state) || t.running_checks.is_some() || t.subagents > 0)
    };
    let mut maybe = None;
    let all = e.hub.projects().into_iter();
    for t in all.flat_map(|p| e.hub.tasks_of(&p.id)).filter(works) {
        let Some(at) = &t.folder else { continue };
        match places.near(at, folder) {
            Near::Same => return Err(works_there(&t, "works in this folder now")),
            Near::Maybe => maybe = Some(t),
            Near::Apart => {}
        }
    }
    let how = "works now, in a folder that Savrion can't tell apart from this one";
    maybe.map_or(Ok(()), |t| Err(works_there(&t, how)))
}

fn works_there(t: &Task, how: &str) -> Problem {
    Problem {
        kind: ProblemKind::FolderBusy,
        text: format!(
            "\"{}\" {how}. Wait until it's done or stop it, then open another branch.",
            t.title
        ),
        detail: None,
    }
}

/// `project.branch.open` and `project.branch.new`.
pub fn open(e: &Engine, id: &Id, what: Open) -> Result<Reply, Problem> {
    let project = e.hub.project(id).ok_or_else(gone)?;
    let all = e.hub.projects();
    let tasks = all.iter().flat_map(|p| e.hub.tasks_of(&p.id));
    let used = tasks.filter(|t| t.works == WorksIn::Folder && t.deleted.is_none());
    let folders = used.filter_map(|t| t.folder);
    let places = Places::look(folders.chain(all.iter().map(|p| p.folder.clone())));
    let here = |p: &Project| places.near(&p.folder, &project.folder) != Near::Apart;
    let desks: Vec<Id> = all.into_iter().filter(here).map(|p| p.id).collect();
    let done = e
        .git
        .open_branch(&project, what, &desks, || free(e, &places, &project.folder));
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
        assert_eq!(same_name(a, b), same, "{a} {b}");
    }
    if cfg!(windows) {
        assert!(same_name("C:\\Work\\Shop", "c:\\work\\shop\\docs"));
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
    std::os::unix::fs::symlink(at("nothing"), at("lost")).unwrap();
    let all = [
        "shop",
        "other",
        "link",
        "link/docs",
        "link/new",
        "new",
        "lost",
    ];
    let places = Places::look(all.map(at));
    let near = |a: &str| places.near(&at(a), &at("shop"));
    assert_eq!([near("link"), near("link/docs")], [Near::Same, Near::Same]);
    // A folder that isn't there yet has a place as well.
    assert_eq!([near("link/new"), near("new")], [Near::Same, Near::Apart]);
    assert_eq!([near("other"), near("lost")], [Near::Apart, Near::Maybe]);
}
