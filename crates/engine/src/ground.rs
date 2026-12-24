//! Where a task works, and who knows what it changed there: the snapshots of its copy, or the log of a folder of the user.

use crate::engine::Engine;
use crate::problem;
use git::Desk;
use protocol::*;
use std::path::Path;
use store::Extra;

/// `Extra::start` of a task without a copy. Everything it did in the folder counts.
pub const HERE: &str = "folder";

#[derive(Debug, Clone, PartialEq)]
pub enum Ground {
    Copy,
    Desk(Desk),
}

/// What a task changed.
#[derive(Debug, Clone, Default)]
pub struct Seen {
    pub files: Vec<FileChange>,
    /// Names exactly these changes.
    pub state: String,
    pub also: Vec<AlsoChanged>,
    pub no_undo: Vec<LeftAlone>,
}

impl Ground {
    pub fn of(task: &Task, extra: &Extra) -> Ground {
        let key = match task.works {
            WorksIn::Copy => return Ground::Copy,
            WorksIn::Folder => &task.project,
            WorksIn::Alone => &task.id,
        };
        Ground::Desk(Desk {
            key: key.clone(),
            top: extra.copy.clone(),
        })
    }

    /// A command is about to delete these: names from the folder where the task works, or whole paths, with `*` and `?`. Moves
    /// away what nobody could bring back, so the command finds only the rest, and an Undo of the task brings it back. It takes
    /// no time, however large it is, and asks nobody. Call it after the look that comes before each command, and only when
    /// the step may go. Only the user deletes it for good: see `held.read`.
    pub fn rescue(
        &self,
        e: &Engine,
        task: &Id,
        paths: &[std::path::PathBuf],
    ) -> Result<git::Rescued, Problem> {
        let title = e.hub.task(task).map(|t| t.title).unwrap_or_default();
        match self {
            Ground::Copy => e
                .git
                .desk_rescue(&copy_desk(e, task), task, &title, paths, true),
            Ground::Desk(desk) => e.git.desk_rescue(desk, task, &title, paths, false),
        }
    }

    /// Which of these `rescue` would move away now.
    pub fn would_rescue(
        &self,
        e: &Engine,
        task: &Id,
        paths: &[std::path::PathBuf],
    ) -> Result<Vec<String>, Problem> {
        match self {
            Ground::Copy => e.git.desk_would_rescue(&copy_desk(e, task), paths, true),
            Ground::Desk(desk) => e.git.desk_would_rescue(desk, paths, false),
        }
    }

    pub fn desk(&self) -> Option<&Desk> {
        match self {
            Ground::Copy => None,
            Ground::Desk(desk) => Some(desk),
        }
    }

    /// The files as they are now, as a moment that `task.undo` can go back to.
    pub fn snapshot(&self, e: &Engine, task: &Id) -> Result<String, Problem> {
        match self {
            Ground::Copy => e.git.snapshot(task),
            Ground::Desk(desk) => {
                let none = crate::gitless::NONE.to_string();
                crate::gitless::or_without(desk, task, e.git.desk_look(desk, Some(task)), none)
            }
        }
    }

    /// `from`: `Extra::start` or a moment.
    pub fn files(&self, e: &Engine, task: &Id, from: &str) -> Result<Seen, Problem> {
        match self {
            Ground::Copy => {
                let (files, state) = e.git.files(task, from)?;
                Ok(Seen {
                    files,
                    state,
                    ..Seen::default()
                })
            }
            Ground::Desk(desk) => {
                let did = e.git.desk_look(desk, None).and_then(|_| match from {
                    crate::gitless::NONE => Ok(git::Did::default()),
                    from => e.git.desk_did(desk, task, moment(from)),
                });
                let did = crate::gitless::or_without(desk, task, did, git::Did::default())?;
                Ok(Seen {
                    files: did.files,
                    state: did.state,
                    also: did.also,
                    no_undo: did.no_undo,
                })
            }
        }
    }

    /// The change of one file. `state` comes from `files`.
    pub fn diff(
        &self,
        e: &Engine,
        task: &Id,
        from: &str,
        state: &str,
        file: &str,
    ) -> Result<String, Problem> {
        match self {
            Ground::Copy => e.git.diff_in(task, from, state, file),
            Ground::Desk(desk) => e.git.desk_diff(desk, state, file),
        }
    }

    /// Takes out what the task changed since `from`, and gives the moment just before that. `look`: only says what would
    /// happen.
    pub fn undo(
        &self,
        e: &Engine,
        task: &Id,
        from: &str,
        files: Option<&[String]>,
        look: bool,
    ) -> Result<(Undo, String), Problem> {
        if from == crate::gitless::NONE {
            let text =
                "There was no Git on this computer at that moment, so Savrion can't go back to it.";
            return Err(problem(text, None));
        }
        match self {
            Ground::Desk(desk) => e.git.desk_undo(desk, task, moment(from), files, look),
            Ground::Copy => {
                // Nobody else works in a copy, so all of it goes back.
                let there = e.git.files(task, from)?.0.into_iter().map(|f| f.path);
                let back: Vec<String> = there
                    .filter(|p| files.is_none_or(|f| f.contains(p)))
                    .collect();
                let mut before = String::new();
                if !look {
                    before = e.git.snapshot(task)?;
                    match files {
                        None => e.git.restore(task, from)?,
                        Some(_) => e.git.restore_some(task, from, &back)?,
                    }
                }
                let mut undo = Undo {
                    back,
                    part: vec![],
                    left: vec![],
                    maybe: vec![],
                };
                if files.is_none() {
                    // What a command would have deleted outside the copy.
                    let (back, left) = outside(e, task, from, look)?;
                    undo.back.extend(back);
                    undo.left = left;
                }
                Ok((undo, before))
            }
        }
    }
}

/// Brings back what a command of a task in a copy would have deleted outside that copy since `from`. `look`: only says what.
pub fn outside(
    e: &Engine,
    task: &Id,
    from: &str,
    look: bool,
) -> Result<(Vec<String>, Vec<LeftAlone>), Problem> {
    e.git.aside_back(&copy_desk(e, task), task, from, look)
}

/// A copy as a place to move things away from. Nothing in the copy itself goes there: that has its snapshots.
fn copy_desk(e: &Engine, task: &Id) -> Desk {
    let top = crate::hub::lock(&e.extras)
        .get(task)
        .map(|x| x.copy.clone())
        .unwrap_or_default();
    Desk {
        key: task.clone(),
        top,
    }
}

fn moment(from: &str) -> Option<&str> {
    Some(from).filter(|f| *f != HERE)
}

/// What was moved away before a command deleted it. The tasks can be gone.
pub fn held(e: &Engine) -> Reply {
    let one = |h: git::Held| Held {
        title: e.hub.task(&h.task).map_or(h.title, |t| t.title),
        id: h.id,
        task: h.task,
        path: h.path.to_string_lossy().into_owned(),
        at: crate::time::text(h.at / 1_000_000),
        bytes: h.bytes,
        folder: h.folder,
    };
    Reply::Held {
        held: e.git.held().into_iter().map(one).collect(),
    }
}

/// A commit needs the project's own Git.
pub fn git_of(desk: Option<&Desk>, works: WorksIn) -> Result<&Desk, Problem> {
    desk.filter(|_| works == WorksIn::Folder).ok_or_else(|| {
        let text = match works {
            WorksIn::Copy => "This task has its own copy. Merge it instead.",
            _ => "This chat has no folder of a project, so there is nothing to commit to.",
        };
        problem(text, None)
    })
}

/// Saves a file of a task somewhere else. `over`: the user agreed to replace what is there.
pub fn save(top: &Path, path: &str, to: &str, over: bool) -> Result<(), Problem> {
    let to = Path::new(to);
    if agents::place(top, path) != agents::Place::Inside || !top.join(path).is_file() {
        return Err(problem("This file isn't there anymore.", Some(path.into())));
    }
    let Some(parent) = to
        .parent()
        .filter(|_| to.is_absolute() && to.file_name().is_some())
    else {
        return Err(problem(
            "Choose a folder to save it in.",
            Some(to.display().to_string()),
        ));
    };
    let failed = |e: std::io::Error| {
        let text = "Savrion can't save it there. Is the file open in another program?";
        problem(text, Some(e.to_string()))
    };
    let from = top.join(path);
    if let (Ok(a), Ok(b)) = (from.canonicalize(), to.canonicalize())
        && a == b
    {
        return Ok(());
    }
    let mut source = std::fs::File::open(&from).map_err(failed)?;
    // A link may have appeared since the check above. Check the file we actually opened.
    let real = crate::files::real_path(&source, &from).map_err(failed)?;
    if !real.starts_with(top.canonicalize().map_err(failed)?) {
        return Err(problem(
            "This file is outside the task folder.",
            Some(path.into()),
        ));
    }
    // Only the complete file appears under the chosen name, even if copying fails.
    let mut staged = tempfile::NamedTempFile::new_in(parent).map_err(failed)?;
    std::io::copy(&mut source, &mut staged).map_err(failed)?;
    staged.as_file().sync_all().map_err(failed)?;
    let saved = if over {
        staged.persist(to)
    } else {
        staged.persist_noclobber(to)
    };
    match saved {
        Ok(_) => Ok(()),
        Err(e) if e.error.kind() == std::io::ErrorKind::AlreadyExists => Err(problem(
            "There is already a file with this name.",
            Some(to.display().to_string()),
        )),
        Err(e) => Err(failed(e.error)),
    }
}
