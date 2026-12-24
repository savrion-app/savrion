//! A new chat that goes on from a moment in another one. The old one stays as it is.

use crate::back::{self, Part};
use crate::engine::{Engine, disk};
use crate::ground::Ground;
use crate::hub::{busy, lock};
use crate::{files, problem, task, time};
use protocol::*;
use std::sync::Arc;
use store::Extra;

pub fn branch(e: &Arc<Engine>, id: &Id, upto: Option<Id>) -> Result<Reply, Problem> {
    let gone = || problem("This task is gone.", None);
    // A chat of another program has to be here first.
    crate::bring::need(e, id)?;
    let old = e.hub.task(id).ok_or_else(gone)?;
    let project = e.project_of(&old);
    let x = lock(&e.extras).get(id).cloned().ok_or_else(gone)?;
    if old.deleted.is_some() {
        return Err(problem("This task is deleted. Bring it back first.", None));
    }
    let works = busy(old.state);
    let (events, _) = e.store.read(&old.chat, None, u32::MAX).map_err(disk)?;
    let (part, commit) = back::until(&events, &old, &x, upto.as_ref(), works)?;
    if part.upto == 0 {
        return Err(problem(
            "Nothing was said before this message, so there is nothing to branch. Start a new task.",
            None,
        ));
    }
    let now = time::now();
    let mut new = old.clone();
    new.subagent_model = None;
    new.id = time::new_id();
    new.chat = time::new_id();
    new.title = named(&old.title);
    (new.agent, new.account, new.model, new.effort) = (
        part.agent,
        part.account.clone(),
        part.model.clone(),
        part.effort,
    );
    (new.since, new.created) = (now.clone(), now);
    (
        new.question,
        new.problem,
        new.merge,
        new.now,
        new.moving,
        new.running_checks,
    ) = (None, None, None, None, None, None);
    (new.keeping, new.folder, new.asked_by, new.solve, new.capped) = (None, None, None, None, None);
    (new.lines, new.context, new.subagents, new.put) =
        (Lines::default(), part.context, 0, Put::default());
    (new.queue, new.checks, new.also, new.no_undo, new.beside) =
        (vec![], vec![], vec![], vec![], vec![]);
    (new.programs, new.kept) = (vec![], vec![]);
    (new.head, new.behind) = (None, None);
    new.goes_on = old.goes_on.as_ref().map(|_| GoesOn::default());
    // The number of the send belongs to the task that it started.
    new.send = None;
    // Its pull request stays with the old one.
    new.github = None;
    let mut extra = Extra {
        turn: part.turn,
        before_plan: x.before_plan,
        ..Extra::default()
    };
    (extra.cut, extra.handover) = (part.cut.clone(), task::words_for(e, &new.id, &part));

    let mut notes = vec![];
    let copy = old.works == WorksIn::Copy && !x.start.is_empty();
    if copy {
        let project = project
            .as_ref()
            .ok_or_else(|| problem("This project is gone.", None))?;
        let made = e.git.twin(project, &old.id, commit.as_deref(), &new.id)?;
        (extra.copy, extra.start) = (made.folder, made.start);
        notes = made.notes;
        // The packages and the user's own files aren't in it yet.
        new.setup = old.setup.as_ref().map(|s| SetupNow {
            waits: true,
            over: true,
            list: s.list.clone(),
            ..SetupNow::default()
        });
    } else {
        new.setup = (old.works == WorksIn::Copy).then(SetupNow::default);
        if old.works == WorksIn::Folder {
            new.folder = old.folder.clone();
            new.beside = works.then(|| old.id.clone()).into_iter().collect();
        }
    }
    let made = fill(
        e,
        &old,
        &x,
        &mut new,
        &mut extra,
        &part,
        upto.is_some(),
        notes,
    )
    .and_then(|()| {
        // They are in both chats now, so they stay as long as one of the two.
        let both = events.iter().filter(|e| e.seq <= part.upto);
        files::belongs_to(
            &e.data,
            &new,
            &both.flat_map(files_of).cloned().collect::<Vec<_>>(),
        );
        if copy && let Ok(seen) = Ground::Copy.files(e, &new.id, &extra.start) {
            new.lines = task::sum(&seen.files);
        }
        new.state = task::end_state(new.lines, new.works);
        let folder = new
            .folder
            .as_deref()
            .or_else(|| project.as_ref().map(|p| p.folder.as_str()));
        e.register_task(&new, extra, folder).map(drop)
    });
    if made.is_err() {
        let _ = e.store.drop_chat(&new.chat);
        if copy {
            let _ = e.git.remove(&new.id);
        }
    }
    made?;
    Ok(Reply::Task { task: new })
}

#[allow(clippy::too_many_arguments)]
fn fill(
    e: &Engine,
    old: &Task,
    x: &Extra,
    new: &mut Task,
    extra: &mut Extra,
    part: &Part,
    earlier: bool,
    notes: Vec<String>,
) -> Result<(), Problem> {
    e.store
        .branch(&old.chat, &new.chat, part.upto)
        .map_err(disk)?;
    let mut add = |body: Body| -> Result<(), Problem> {
        new.seq = e
            .store
            .append(&new.id, &new.chat, part.turn, None, body)
            .map_err(disk)?
            .seq;
        Ok(())
    };
    part.closing.iter().try_for_each(|b| add(b.clone()))?;
    add(Body::Branched {
        task: old.id.clone(),
        title: old.title.clone(),
    })?;
    notes
        .into_iter()
        .try_for_each(|text| add(Body::Note { text }))?;
    let mut tell = String::new();
    match old.works {
        WorksIn::Copy if !x.copy.as_os_str().is_empty() => {
            tell = format!(
                "The user branched this chat. You now work in a new copy of the project, in {}, and not in {} anymore. Use only the new one.",
                extra.copy.display(),
                x.copy.display()
            );
        }
        WorksIn::Copy => {}
        WorksIn::Alone => {
            if let Some(folder) = &old.folder {
                tell = format!(
                    "The user branched this chat. It has a new folder of its own, where you work now. What was made before is in {folder}. \
                     That folder belongs to the other chat: copy what you need from it, and change nothing there."
                );
            }
        }
        WorksIn::Folder if earlier => {
            tell = "The user branched this chat from an earlier moment. The files in the folder are as they are now, so they can have \
                    changes that you don't know of. Look at a file again before you change it."
                .into();
        }
        WorksIn::Folder => {}
    }
    if !tell.is_empty() {
        let (before, file) = extra.handover.take().unwrap_or_default();
        let before = if before.is_empty() {
            before
        } else {
            format!("{}\n\n", before.trim_end())
        };
        extra.handover = Some((format!("{before}{tell}\n"), file));
    }
    Ok(())
}

/// What this event shows from our own files.
fn files_of(e: &Event) -> &[String] {
    match &e.body {
        Body::User { files, .. } | Body::Pictures { files, .. } => files,
        Body::StepDone { step, .. } if step.kind == StepKind::Page => step.file.as_slice(),
        _ => &[],
    }
}

/// The old title with a number, so that the two can be told apart.
fn named(title: &str) -> String {
    let (name, n) = match title
        .rsplit_once(" (")
        .and_then(|(t, n)| Some((t, n.strip_suffix(')')?.parse::<u32>().ok()?)))
    {
        Some((t, n)) => (t, n + 1),
        None => (title, 2),
    };
    format!("{name} ({n})")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_branch_rejected_after_project_removal_leaves_only_the_original_chat() {
        let tmp = tempfile::tempdir().unwrap();
        let e = Engine::open(tmp.path(), true).unwrap();
        let task: Task = serde_json::from_value(serde_json::json!({
            "id": "t", "project": "p", "chat": "c", "title": "test", "agent": "fake",
            "setting": "ask_me", "state": "ready", "since": "", "created": "", "seq": 1,
            "lines": {"files":0, "added":0, "removed":0}, "queue": [], "works": "folder"
        }))
        .unwrap();
        let note = Body::Note {
            text: "original".into(),
        };
        let original = e.store.append(&task.id, &task.chat, 1, None, note).unwrap();
        // The branch has its source task, but the project is gone by registration.
        lock(&e.extras).insert(task.id.clone(), Extra::default());
        e.hub.change(Change::Task { task: task.clone() });

        let error = branch(&e, &task.id, None).unwrap_err();
        assert_eq!(error.text, "This project is gone.");
        assert_eq!(e.store.read(&task.chat, None, 10).unwrap().0, [original]);
        let chats = std::fs::read_dir(tmp.path().join("chats")).unwrap();
        assert_eq!(chats.count(), 1);
    }

    #[test]
    fn a_branch_has_a_number_behind_its_name() {
        assert_eq!(super::named("Fix the cart"), "Fix the cart (2)");
        assert_eq!(super::named("Fix the cart (2)"), "Fix the cart (3)");
        assert_eq!(super::named("Fix (a)"), "Fix (a) (2)");
    }
}
