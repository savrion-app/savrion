//! A second window can still have an old review, edit or remove dialog open.
use super::{schedule, scheduled};
use crate::window::*;
use protocol::*;

fn later() -> u64 {
    crate::time::millis(&crate::time::after(3_600_000)).unwrap()
}

fn approve(task: &Task) -> Call {
    let q = &task.queue[0];
    Call::QueueApprove {
        task: task.id.clone(),
        queued: q.id.clone(),
        revision: q.schedule.as_ref().unwrap().revision.clone(),
    }
}

async fn send_once(w: &mut Window, task: &Task) {
    w.ask(approve(task)).await.unwrap();
    w.allow_all(&task.id, TaskState::Ready).await;
    assert!(w.task(&task.id).queue.is_empty());
    let events = w.chat(&task.id).await;
    let sent: Vec<_> = events
        .iter()
        .filter_map(|e| match &e.body {
            Body::User { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(sent, [task.queue[0].text.as_str()]);
}

#[tokio::test]
async fn scheduled_first_message_triggers_a_finish_automation_only_after_delivery() {
    use crate::autos::{plan, set};
    let p = Place::new();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let after = w
        .auto(set(
            None,
            plan(&project, Starts::Task { merged: false }),
            true,
        ))
        .await
        .id;
    w.quiet(&after, 0).await;

    // A first message still waiting for its time has no completed turn.
    let pending = schedule(&mut w, &project, AgentKind::Fake, later()).await;
    w.quiet(&after, 0).await;
    assert_eq!(w.autos[&after].waiting, 0);
    // A refused approval must not start a second task, even after an edit.
    w.ask(Call::QueueEdit {
        task: pending.id.clone(),
        queued: pending.queue[0].id.clone(),
        text: "fix the total on the receipt and explain".into(),
    })
    .await
    .unwrap();
    assert!(w.ask(approve(&pending)).await.is_err());
    w.until("edited draft", |w| {
        w.task(&pending.id).queue[0].id != pending.queue[0].id
    })
    .await;
    w.quiet(&after, 0).await;
    let edited = w.task(&pending.id).queue[0].id.clone();
    w.ask(Call::TaskUnqueue {
        task: pending.id.clone(),
        queued: edited,
    })
    .await
    .unwrap();
    w.quiet(&after, 0).await;
    assert!(w.task(&pending.id).queue.is_empty());
    assert_eq!(w.autos[&after].waiting, 0);

    // Cancellation may also arrive before the first automation tick.
    let fast = schedule(&mut w, &project, AgentKind::Fake, later()).await;
    w.ask(Call::TaskUnqueue {
        task: fast.id.clone(),
        queued: fast.queue[0].id.clone(),
    })
    .await
    .unwrap();
    w.quiet(&after, 0).await;
    assert_eq!(w.tasks.len(), 2);

    let sent = schedule(&mut w, &project, AgentKind::Fake, later()).await;
    w.quiet(&after, 0).await;
    send_once(&mut w, &sent).await;
    let next = w.its_task(&after).await;
    w.allow_all(&next, TaskState::Ready).await;
    let run = w.over(&after, 1).await;
    assert!(matches!(run.why, AutoWhy::Task { task, merged: false, .. } if task == sent.id));
    w.quiet(&after, 1).await;
    assert_eq!(w.autos[&after].waiting, 0);
    assert_eq!(w.tasks.len(), 4);
}

#[tokio::test]
async fn scheduled_first_message_archive_revokes_another_windows_review() {
    let p = Place::new();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let task = schedule(&mut w, &project, AgentKind::Fake, later()).await;
    let mut other = p.window().await;
    let stale = other.task(&task.id).clone();
    for archived in [true, false] {
        let Ok(Reply::Task { task: current }) = w
            .ask(Call::TaskArchive {
                task: task.id.clone(),
                archived,
            })
            .await
        else {
            panic!("expected archive status")
        };
        assert_eq!(current.put.archived.is_some(), archived);
        assert!(current.queue[0].schedule.as_ref().unwrap().review);
        if archived {
            assert!(
                other.ask(approve(&current)).await.is_err(),
                "even a current review cannot send from the archive"
            );
        }
        assert!(
            other.ask(approve(&stale)).await.is_err(),
            "archived={archived}"
        );
    }
    other
        .until("unarchived with fresh review", |w| {
            let t = w.task(&task.id);
            t.put.archived.is_none() && t.queue[0].schedule != stale.queue[0].schedule
        })
        .await;
    let saved = other.task(&task.id).clone();
    assert_eq!(saved.queue[0].text, task.queue[0].text);
    assert!(saved.queue[0].schedule.as_ref().unwrap().review);
    assert_eq!(saved.seq, 0);
    send_once(&mut other, &saved).await;
}

#[tokio::test]
async fn scheduled_first_message_stop_revokes_review_and_timer() {
    let p = Place::new();
    let engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let at = crate::time::millis(&crate::time::after(3_000)).unwrap();
    let task = schedule(&mut w, &project, AgentKind::Fake, at).await;
    w.ask(Call::TaskStop {
        task: task.id.clone(),
    })
    .await
    .unwrap();
    drop((w, engine));
    let _engine = p.start("50");
    let mut w = p.window().await;
    let q = &w.task(&task.id).queue[0];
    assert_eq!(q.text, task.queue[0].text);
    assert!(q.schedule.as_ref().unwrap().review);
    // Let another timer fire after the stopped message was due.
    let when = crate::time::millis(&crate::time::after(2_000))
        .unwrap()
        .max(at + 1);
    let control = schedule(&mut w, &project, AgentKind::Fake, when).await;
    w.allow_all(&control.id, TaskState::Ready).await;
    let saved = w.task(&task.id).clone();
    assert_eq!(saved.seq, 0);
    assert_eq!(saved.queue[0].text, task.queue[0].text);
    assert!(saved.queue[0].schedule.as_ref().unwrap().review);
    assert!(w.ask(approve(&task)).await.is_err());
    send_once(&mut w, &saved).await;
}

#[tokio::test]
async fn scheduled_first_message_undo_delete_requires_fresh_review() {
    let p = Place::new();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let task = schedule(&mut w, &project, AgentKind::Fake, later()).await;
    w.ask(Call::TaskDelete {
        task: task.id.clone(),
    })
    .await
    .unwrap();
    assert!(w.ask(approve(&task)).await.is_err());
    let Ok(Reply::Task { task: restored }) = w
        .ask(Call::TaskBringBack {
            task: task.id.clone(),
        })
        .await
    else {
        panic!("missing restored task");
    };
    assert_eq!(restored.queue[0].text, task.queue[0].text);
    assert!(restored.queue[0].schedule.as_ref().unwrap().review);
    assert!(w.ask(approve(&task)).await.is_err());
    send_once(&mut w, &restored).await;
}

#[tokio::test]
async fn scheduled_first_message_stale_window_cannot_replace_or_remove_an_edit() {
    let p = Place::new();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let task = schedule(&mut w, &project, AgentKind::Fake, later()).await;
    let mut other = p.window().await;
    let old = other.task(&task.id).queue[0].id.clone();
    let edit = |text: &str| Call::QueueEdit {
        task: task.id.clone(),
        queued: old.clone(),
        text: text.into(),
    };
    w.ask(edit("keep this newer draft")).await.unwrap();
    assert!(other.ask(edit("an outdated edit")).await.is_err());
    assert!(
        other
            .ask(Call::TaskUnqueue {
                task: task.id.clone(),
                queued: old,
            })
            .await
            .is_err()
    );
    other
        .until("newer words", |w| {
            w.task(&task.id)
                .queue
                .first()
                .is_some_and(|q| q.text == "keep this newer draft")
        })
        .await;
    assert_eq!(other.task(&task.id).seq, 0);
}

#[tokio::test]
async fn scheduled_first_message_model_and_route_survive_restart_and_undo_attempts() {
    let p = Place::new();
    let engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let make = |agent, name: &str| {
        let mut call = scheduled(&project, agent, later());
        if let Call::TaskSchedule {
            text,
            subagent_model,
            ..
        } = &mut call
        {
            *text = "plan discounts".into();
            *subagent_model = Some(name.into());
        }
        call
    };
    for call in [
        make(AgentKind::Fake, "unknown"),
        make(AgentKind::Claude, "fake"),
        make(AgentKind::Codex, "fake-effort"),
    ] {
        assert!(w.ask(call).await.is_err());
    }
    assert!(w.tasks.is_empty());
    let Ok(Reply::Task { task }) = w.ask(make(AgentKind::Fake, "fake-effort")).await else {
        panic!("missing scheduled task");
    };
    let id = task.id.clone();
    for call in [
        Call::TaskMove {
            task: id.clone(),
            agent: AgentKind::Claude,
            model: None,
            until: None,
            limit: None,
            account: Some(String::new()),
            handover: None,
        },
        Call::TaskUndo {
            task: id.clone(),
            from: None,
            files: None,
            look: false,
        },
        Call::TaskBackUndo {
            task: id.clone(),
            kept: "missing".into(),
        },
    ] {
        assert_eq!(
            w.ask(call).await.unwrap_err().text,
            "Review the scheduled message or remove it first."
        );
    }
    w.ask(Call::TaskSet {
        task: id.clone(),
        title: None,
        setting: Some(Setting::OnItsOwn),
        model: None,
        effort: None,
    })
    .await
    .unwrap();
    drop((w, engine));
    let _engine = p.start("50");
    let mut w = p.window().await;
    let saved = w.task(&id).clone();
    assert_eq!(saved.agent, AgentKind::Fake);
    assert_eq!(saved.subagent_model.as_deref(), Some("fake-effort"));
    assert!(saved.queue[0].schedule.as_ref().unwrap().review);
    assert!(w.ask(approve(&task)).await.is_err());
    w.ask(approve(&saved)).await.unwrap();
    w.state(&id, TaskState::Question).await;
    let Ok(Reply::Subagents { subagents }) = w.ask(Call::SubagentsRead { task: id }).await else {
        panic!("expected the pretend subagent");
    };
    assert_eq!(subagents[0].model.as_deref(), Some("fake-effort"));
}
