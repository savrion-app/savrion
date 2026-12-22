//! What happens to a task whose worker or engine ended while it was busy.

use crate::again::{Cut, Then};
use crate::engine::{Engine, disk};
use crate::ground::Ground;
use crate::hub::lock;
use crate::subagents::Subagents;
use crate::{problem, task, time};
use git::Repaired;
use protocol::*;
use store::Extra;

/// A worker broke. Its agent went with it.
pub fn worker_broke(e: &Engine, id: &Id, detail: String) {
    let (Some(mut task), Some(mut extra)) = (e.hub.task(id), lock(&e.extras).get(id).cloned())
    else {
        return;
    };
    task::schedule::revoke(&mut task);
    if let (Some(desk), false) = (Ground::of(&task, &extra).desk(), extra.start.is_empty()) {
        let _ = e.git.desk_over(desk, &task.id, true);
    }
    // Out::Read appends the user's message before publishing the shorter
    // queue. A panic in between leaves the hub one save behind the chat.
    let before = task.queue.len();
    if before > 0
        && let Ok((events, _)) = e.store.read(&task.chat, None, 2000)
    {
        task.queue.retain(|q| {
            let Some(receipt) = events.iter().rev().find(|event| {
                event.task == task.id
                    && event.chat == task.chat
                    && event.helper.is_none()
                    && matches!(&event.body, Body::User { id, .. } if id == &q.id)
            }) else {
                return true;
            };
            task.seq = task.seq.max(receipt.seq);
            extra.turn = extra.turn.max(receipt.turn);
            extra.removing.retain(|id| id != &q.id);
            false
        });
    }
    // A worker can break even after publishing the shorter queue. Keep the
    // guard across another restart, scoped to this chat and its next receipt.
    extra.interrupted_chat = Some(task.chat.clone());
    lock(&e.extras).insert(id.clone(), extra.clone());
    let text = if !task.queue.is_empty() {
        "Savrion stopped unexpectedly. Check the chat before sending queued messages again."
    } else if before > 0 {
        "The agent received your message before Savrion stopped. Check the chat before continuing."
    } else {
        "Something in Savrion broke. Your files and the chat are still here."
    };
    task.state = TaskState::Failed;
    task.since = time::now();
    task.problem = Some(problem(text, Some(detail)));
    (task.question, task.merge, task.subagents) = (None, None, 0);
    crate::setup::halt(&mut task);
    crate::task::programs::none_runs(&mut task);
    lock(&e.serving).remove(id);
    let _ = e.store.put_task(&task, &extra);
    e.hub.update_task(task);
}

/// The engine ended while this task was busy. The chat tells how far it came.
pub fn after_restart(e: &Engine, task: &mut Task, extra: &mut Extra) -> Result<(), Problem> {
    task::schedule::revoke(task);
    // Its steps ended with the engine, and nobody knows when.
    if let (Some(desk), false) = (Ground::of(task, extra).desk(), extra.start.is_empty()) {
        let _ = e.git.desk_over(desk, &task.id, true);
    }
    let (events, _) = e.store.read(&task.chat, None, 2000).map_err(disk)?;
    let bodies = || events.iter().rev().map(|e| &e.body);
    match events.last() {
        // The message itself comes right after it, so that one wasn't saved. It still waits, and its turn never began.
        Some(Event {
            body: Body::Snapshot { .. } | Body::Point { .. },
            ..
        })
        | None => {}
        Some(last) => extra.turn = extra.turn.max(last.turn),
    }
    // Already read by the agent or returned to the user before the queue was saved.
    task.queue.retain(|q| {
        !bodies()
            .any(|b| matches!(b, Body::User { id, .. } | Body::Unsent { id, .. } if *id == q.id))
    });

    let (id, chat, turn) = (task.id.clone(), task.chat.clone(), extra.turn);
    let mut seq = events.last().map_or(task.seq, |e| task.seq.max(e.seq));
    let mut add = |body| -> Result<(), Problem> {
        seq = e
            .store
            .append(&id, &chat, turn, None, body)
            .map_err(disk)?
            .seq;
        Ok(())
    };
    for b in bodies() {
        let Body::Asked { question } = b else {
            continue;
        };
        // An answer can be taken back, so only the newest counts.
        let newest = bodies().find(|b| {
            matches!(b, Body::Answered { question: q, .. } | Body::Expired { question: q } | Body::Reopened { question: q, .. } if *q == question.id)
        });
        let closed = newest.is_some_and(|b| !matches!(b, Body::Reopened { .. }));
        if !closed {
            add(Body::Expired {
                question: question.id.clone(),
            })?;
        }
    }

    // Subagents ended with the engine, also those that went on after the agent's answer.
    let some = |b: &Body| matches!(b, Body::HelperStarted { .. } | Body::HelperDone { .. });
    let mut cut_off = 0;
    if task.subagents > 0 || events.iter().any(|e| e.helper.is_some() || some(&e.body)) {
        let all = Subagents::read(&e.store, &chat, task.agent, e.fake)?;
        for one in all.working() {
            cut_off += 1;
            let (id, end) = (one.id.clone(), Some(HelperEnd::Stopped));
            add(Body::HelperDone {
                id,
                ok: false,
                end,
                why: None,
            })?;
        }
    }
    task.subagents = 0;

    // The agent never read these, so the user gets them back. Without its first message a task has nothing to go on with.
    if turn > 0 {
        // A pending cancellation may already have reached the agent. Do not
        // promise the user it was unread or put it back in the composer.
        while let Some(i) = task
            .queue
            .iter()
            // The mark goes before the agent gets it, so with it the agent never had this one. It goes on waiting.
            .position(|q| {
                q.schedule.is_none() && q.offline != Some(true) && !extra.removing.contains(&q.id)
            })
        {
            let q = task.queue[i].clone();
            add(Body::Unsent {
                id: q.id,
                text: q.text,
                files: q.files,
            })?;
            task.queue.remove(i);
        }
    }

    let restarted = || {
        Problem {
        kind: ProblemKind::EngineRestarted,
        text: "The engine of Savrion stopped while this task was working. Everything that was finished is still here.".into(),
        detail: None,
    }
    };
    let (state, problem) = if let Some(merge) = task.merge.take() {
        let (body, state, problem) = after_merge(e, task, merge)?;
        if let Body::MergeDone { lines, .. } = &body {
            (task.lines, extra.merged) = (*lines, true);
        }
        add(body)?;
        (state, problem)
    } else {
        use Body::*;
        // Nothing else is left than what waits for the internet.
        let waits = task.queue.iter().all(|q| q.offline == Some(true));
        let last = bodies().find(|b| {
            matches!(
                b,
                User { .. }
                    | TurnStarted {}
                    | TurnDone { .. }
                    | TurnStopped { .. }
                    | TurnFailed { .. }
            )
        });
        match last {
            // It never began, and it goes once there is internet.
            None if waits && !task.queue.is_empty() => (TaskState::Answered, None),
            // The turn was over, only the state wasn't saved yet.
            Some(TurnDone { lines, .. }) if cut_off > 0 && waits => {
                task.lines = *lines;
                let what = if cut_off == 1 {
                    "a subagent was".into()
                } else {
                    format!("{cut_off} subagents were")
                };
                let mut p = restarted();
                p.text = format!(
                    "The engine of Savrion stopped while {what} working. What was finished is still here."
                );
                (TaskState::Stopped, Some(p))
            }
            Some(TurnDone { lines, .. }) if waits => {
                task.lines = *lines;
                (task::end_state(*lines, task.works), None)
            }
            Some(TurnFailed { problem }) if waits => (TaskState::Failed, Some(problem.clone())),
            Some(User { .. } | TurnStarted {}) => {
                // It lasted until the last thing we know of.
                let at = |e: Option<&Event>| e.and_then(|e| time::millis(&e.at)).unwrap_or(0);
                let began = events
                    .iter()
                    .rev()
                    .find(|e| matches!(e.body, TurnStarted {}));
                let ms = at(events.last()).saturating_sub(at(began));
                add(TurnStopped {
                    ms,
                    text: Some(interrupted(&events)),
                })?;
                let said = events.iter().rev().find_map(|e| match &e.body {
                    User { id, .. } => Some(id),
                    _ => None,
                });
                let cut = Cut { turn, ms, said };
                if e.again.cut_off(e, task, extra, &cut) == Then::Enough {
                    let text = "It had gone on by itself after an earlier restart and was cut off again, so now it waits for you.";
                    add(Note { text: text.into() })?;
                }
                // That line in the chat says it, once. No problem as well, or the window shows it twice.
                (TaskState::Stopped, None)
            }
            _ => (TaskState::Stopped, Some(restarted())),
        }
    };
    (task.state, task.problem, task.question) = (state, problem, None);
    let never = task.state == TaskState::Answered && !task.queue.is_empty() && extra.turn == 0;
    let since = if never {
        task.created.clone()
    } else {
        time::now()
    };
    (task.since, task.seq) = (since, seq);
    Ok(())
}

/// Why the turn ended, for the chat. Only a Stop of the user says nothing.
fn interrupted(events: &[Event]) -> String {
    let done = |id: &Id| {
        events
            .iter()
            .any(|e| matches!(&e.body, Body::StepDone { step, .. } if step.id == *id))
    };
    let command = events.iter().rev().any(|e| {
        matches!(&e.body, Body::StepStarted { step } if step.kind == StepKind::Command && !done(&step.id))
    });
    let what = if command { "the command" } else { "the agent" };
    format!("The engine of Savrion restarted, so {what} was interrupted.")
}

/// Nothing merges if the engine ended in the 10 seconds. A merge that had begun was finished, or Git puts it back.
fn after_merge(
    e: &Engine,
    task: &Task,
    merge: MergeWait,
) -> Result<(Body, TaskState, Option<Problem>), Problem> {
    let text = "The merge stopped because the engine of Savrion stopped. Nothing was merged.";
    let undone = |p: Option<Problem>| {
        let body = Body::MergeStopped { text: text.into() };
        let detail = p.map(|p| p.detail.unwrap_or(p.text));
        let p = Problem {
            kind: ProblemKind::EngineRestarted,
            text: text.into(),
            detail,
        };
        Ok((body, TaskState::Ready, Some(p)))
    };
    if !merge.started {
        return undone(None);
    }
    let Some(project) = e.project_of(task) else {
        return undone(None);
    };
    match e.git.repair(&project, &task.id) {
        Ok(Repaired::Finished(m)) => {
            let done = Body::MergeDone {
                commit: m.commit,
                into: m.into,
                lines: m.lines,
            };
            Ok((done, TaskState::Merged, None))
        }
        Ok(Repaired::PutBack) => undone(None),
        Err(p) => undone(Some(p)),
    }
}
