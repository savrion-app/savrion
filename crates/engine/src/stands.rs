//! Where each task stands, for the title and the panel of a chat: `Task::head`, the branch that is open in the user's
//! folder for a task that works there, and `Task::behind`, how many commits of the project's branch its copy doesn't
//! have yet. Looked at in the same round as the clashes (`clashes.rs`): after each turn, when a window connects or sends
//! `git.look`, and otherwise every 30 seconds, only while a window is open. Off the window's way: the answer comes as a
//! change of the task, only when it's another one. Nothing of it is saved.
//!
//! Only for tasks that did something since the engine started (they have a worker), and those a window named in
//! `git.look`: with 5,000 old tasks a switch of branch would otherwise be 5,000 changes.

use crate::engine::Engine;
use crate::hub::lock;
use protocol::*;
use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

/// What was found before, so that nothing is asked twice.
#[derive(Default)]
pub struct Seen {
    /// The tree of the project that each `start` began with. The same `start` never gets another one.
    trees: HashMap<String, Option<String>>,
    /// Per task: its `start` and the newest commit of the project, and what they gave.
    behind: HashMap<Id, (String, String, Option<u32>)>,
    /// Tasks that a window opened, with `git.look`.
    asked: HashSet<Id>,
}

pub fn asked(seen: &Mutex<Seen>, task: Id) {
    lock(seen).asked.insert(task);
}

/// A task that is looked at: one with a worker, one a window opened, and one that shows something now, so that it's
/// cleared when it's no longer true.
fn looked_at(e: &Engine, seen: &Mutex<Seen>, t: &Task) -> bool {
    t.head.is_some()
        || t.behind.is_some()
        || e.has_worker(&t.id)
        || lock(seen).asked.contains(&t.id)
}

/// The `start` of a task whose copy can be behind: one of its own, not merged, not in the archive.
fn copy_start(e: &Engine, t: &Task) -> Option<String> {
    let over = matches!(t.state, TaskState::Merged | TaskState::Merging);
    if t.works != WorksIn::Copy || t.deleted.is_some() || t.put.archived.is_some() || over {
        return None;
    }
    let extras = lock(&e.extras);
    let x = extras.get(&t.id)?;
    (!x.merged && !x.start.is_empty()).then(|| x.start.clone())
}

/// The tasks of a project that `look` is about.
pub fn tasks<'a>(e: &Engine, seen: &Mutex<Seen>, all: &'a [Task]) -> Vec<&'a Task> {
    all.iter()
        .filter(|t| t.deleted.is_none() && looked_at(e, seen, t))
        .collect()
}

/// If `look` needs the newest commit of the project.
pub fn wants_tip(e: &Engine, tasks: &[&Task]) -> bool {
    tasks.iter().any(|t| copy_start(e, t).is_some())
}

/// `tasks` from [`tasks`]. `tip`: the newest commit of the project's branch, "" without Git. None: it couldn't be read,
/// so what was known stays.
pub fn look(
    e: &Engine,
    seen: &Mutex<Seen>,
    project: &Project,
    all: &[Task],
    tasks: &[&Task],
    tip: Option<&str>,
) {
    // The outer None: not known now, so it stays as it was. The folder can be away for a moment, such as on a USB stick.
    let head = match tasks.iter().any(|t| t.works == WorksIn::Folder) {
        true => e.git.open_head(project).ok(),
        false => Some(None),
    };
    let copies: Vec<(&Task, String)> = tasks
        .iter()
        .filter_map(|t| Some((*t, copy_start(e, t)?)))
        .collect();
    let behind = match tip {
        Some(tip) => behind(e, seen, project, &copies, tip),
        None => HashMap::new(),
    };
    {
        let mut seen = lock(seen);
        let gone = |id: &Id| all.iter().any(|t| t.id == *id && t.deleted.is_some());
        seen.behind.retain(|id, _| {
            copies.iter().any(|(t, _)| t.id == *id) || !all.iter().any(|t| t.id == *id)
        });
        seen.asked.retain(|id| !gone(id));
    }
    for &t in tasks {
        let head = match t.works {
            WorksIn::Folder => head.clone().unwrap_or_else(|| t.head.clone()),
            _ => None,
        };
        let behind = match copies.iter().any(|(c, _)| c.id == t.id) {
            true => behind.get(&t.id).copied().unwrap_or(t.behind),
            false => None,
        };
        if head != t.head || behind != t.behind {
            e.stands(&t.id, head, behind);
        }
    }
}

/// What is known now, per task. A task that is missing couldn't be looked at.
fn behind(
    e: &Engine,
    seen: &Mutex<Seen>,
    project: &Project,
    copies: &[(&Task, String)],
    tip: &str,
) -> HashMap<Id, Option<u32>> {
    let mut known = HashMap::new();
    let mut ask: Vec<(Id, String, String)> = vec![];
    for (t, start) in copies {
        if tip.is_empty() {
            known.insert(t.id.clone(), None);
            continue;
        }
        if let Some((s, at, n)) = lock(seen).behind.get(&t.id)
            && s == start
            && at == tip
        {
            known.insert(t.id.clone(), *n);
            continue;
        }
        let tree = lock(seen).trees.get(start).cloned();
        let tree = match tree {
            Some(tree) => tree,
            None => match e.git.began_with(&t.id, start) {
                Ok(tree) => {
                    lock(seen).trees.insert(start.clone(), tree.clone());
                    tree
                }
                Err(_) => continue,
            },
        };
        match tree {
            Some(tree) => ask.push((t.id.clone(), start.clone(), tree)),
            None => drop(known.insert(t.id.clone(), None)),
        }
    }
    if ask.is_empty() {
        return known;
    }
    let trees: Vec<String> = ask.iter().map(|(_, _, tree)| tree.clone()).collect();
    let Ok(counts) = e.git.behind(project, tip, &trees) else {
        return known;
    };
    let mut seen = lock(seen);
    for ((id, start, _), n) in ask.into_iter().zip(counts) {
        seen.behind.insert(id.clone(), (start, tip.to_string(), n));
        known.insert(id, n);
    }
    known
}
