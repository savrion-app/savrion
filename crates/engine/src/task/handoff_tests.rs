use super::*;

fn original(dir: &Path) -> Worker {
    let (mut w, _orders, _says) = tests::worker(dir);
    w.task.model = Some("fake".into());
    w.task.subagent_model = Some("fake-effort".into());
    w.extra.session = Some("original".into());
    w.extra.handover = Some(("previous".into(), dir.join("old.md")));
    assert!(w.add(
        None,
        Body::Note {
            text: "original".into()
        }
    ));
    let q = message("still unsent".into(), vec![], When::AfterStep).unwrap();
    w.held.push(q.id.clone());
    w.task.queue.push(q);
    w.publish().unwrap();
    w.move_goes_on = true;
    w
}

fn original_route(task: &Task, extra: &Extra) {
    assert_eq!(task.agent, AgentKind::Fake);
    assert_eq!(task.model.as_deref(), Some("fake"));
    assert_eq!(task.subagent_model.as_deref(), Some("fake-effort"));
    assert_eq!(extra.session.as_deref(), Some("original"));
    assert_eq!(extra.handover.as_ref().unwrap().0, "previous");
    assert_eq!(task.queue.len(), 1);
    assert_eq!(task.queue[0].text, "still unsent");
}

#[cfg(windows)]
#[tokio::test]
async fn handoff_failed_list_or_event_write_keeps_the_original_route() {
    for path in ["list.jsonl", "chats/c/events.jsonl"] {
        let tmp = tempfile::tempdir().unwrap();
        let mut w = original(tmp.path());
        let locked = std::fs::File::open(tmp.path().join(path)).unwrap();
        locked.lock().unwrap();
        let result = w.moved(
            AgentKind::Claude,
            Some("opus".into()),
            "later".into(),
            "details".into(),
            tmp.path().join("new.md"),
        );
        drop(locked);
        assert!(result.is_err());
        assert_eq!(w.task.state, TaskState::Failed);
        original_route(&w.task, &w.extra);
        assert!(w.nudge.is_none());
        assert!(!w.can_go(&w.task.queue[0]));
        assert!(!w.move_goes_on);
        let events = w.e.store.read(&w.task.chat, None, 10).unwrap().0;
        assert!(!events.iter().any(|e| matches!(e.body, Body::Moved { .. })));
        let saved = w.e.store.tasks().unwrap().pop().unwrap();
        original_route(&saved.0, &saved.1);
    }
}

fn stage(w: &Worker, dir: &Path) -> store::PendingHandoff {
    let route = store::PendingHandoff {
        seq: w.task.seq + 1,
        agent: AgentKind::Claude,
        account: "work".into(),
        model: Some("opus".into()),
        effort: Some(Effort::High),
        file: dir.join("new.md"),
    };
    let mut staged = w.extra.clone();
    staged.pending_handoff = Some(Box::new(route.clone()));
    w.e.store.put_task(&w.task, &staged).unwrap();
    route
}

fn commit(w: &Worker, route: &store::PendingHandoff) -> Event {
    let line = Body::Moved {
        from: w.task.agent,
        to: route.agent,
        model: route.model.clone(),
        handover: "later".into(),
        notes: "notes".into(),
        account: Some(MovedAccount {
            from: AccountWas {
                id: String::new(),
                name: "usual".into(),
            },
            to: AccountWas {
                id: route.account.clone(),
                name: "work".into(),
            },
        }),
    };
    w.e.store
        .append(&w.task.id, &w.task.chat, w.extra.turn, None, line)
        .unwrap()
}

fn switched(t: &Task, x: &Extra) {
    assert_eq!(t.agent, AgentKind::Claude);
    assert_eq!(t.account, "work");
    assert_eq!(t.model.as_deref(), Some("opus"));
    assert_eq!(t.effort, Some(Effort::High));
    assert!(t.subagent_model.is_none());
    assert!(x.session.is_none());
    assert_eq!(x.handover.as_ref().unwrap().0, "later");
    assert_eq!(t.queue.len(), 1);
    assert_eq!(t.queue[0].text, "still unsent");
}

#[tokio::test]
async fn handoff_restart_on_either_side_of_the_saved_move() {
    for committed in [false, true] {
        let tmp = tempfile::tempdir().unwrap();
        let mut w = original(tmp.path());
        w.task.queue[0].until = Some(time::after(30_000));
        w.task.queue[0].offline = Some(true);
        let route = stage(&w, tmp.path());
        if committed {
            commit(&w, &route);
        }
        let (mut t, mut x) = w.e.store.tasks().unwrap().pop().unwrap();
        assert!(x.pending_handoff.is_some());
        handoff::recover(&w.e, &mut t, &mut x);
        assert!(x.pending_handoff.is_none());
        assert_eq!(t.state, TaskState::Stopped);
        assert!(t.queue[0].until.is_none() && t.queue[0].offline.is_none());
        assert!(!crate::hub::Hub::waits(&t));
        if committed {
            switched(&t, &x);
        } else {
            original_route(&t, &x);
        }
        assert_eq!(w.e.store.tasks().unwrap().pop().unwrap(), (t, x));
    }
}

#[cfg(windows)]
#[tokio::test]
async fn handoff_failed_final_save_keeps_committed_route_and_holds_queue() {
    let tmp = tempfile::tempdir().unwrap();
    let mut w = original(tmp.path());
    let route = stage(&w, tmp.path());
    let event = commit(&w, &route);
    let list = std::fs::File::open(tmp.path().join("list.jsonl")).unwrap();
    list.lock().unwrap();
    let p = w.finish_handoff(route, event).unwrap_err();
    drop(list);
    assert!(p.text.contains("moved to Claude"));
    switched(&w.task, &w.extra);
    assert_eq!(w.task.state, TaskState::Failed);
    assert!(!w.can_go(&w.task.queue[0]));
    let (mut t, mut x) = w.e.store.tasks().unwrap().pop().unwrap();
    handoff::recover(&w.e, &mut t, &mut x);
    switched(&t, &x);
    assert!(x.pending_handoff.is_none());
}

#[tokio::test]
async fn handoff_recovery_requires_the_matching_destination_account() {
    let tmp = tempfile::tempdir().unwrap();
    let w = original(tmp.path());
    let mut different = stage(&w, tmp.path());
    different.account = "different".into();
    commit(&w, &different);
    let (mut t, mut x) = w.e.store.tasks().unwrap().pop().unwrap();
    handoff::recover(&w.e, &mut t, &mut x);
    original_route(&t, &x);
    assert_eq!(t.state, TaskState::Failed);
    assert!(x.pending_handoff.is_some());
}

// The chat write failed, but a later line took the move's place. A restart
// must not keep refusing the task.
#[tokio::test]
async fn handoff_restart_clears_a_stage_whose_move_was_never_saved() {
    let tmp = tempfile::tempdir().unwrap();
    let w = original(tmp.path());
    let route = stage(&w, tmp.path());
    let note = Body::Note {
        text: "Savrion couldn't save the handoff.".into(),
    };
    let event =
        w.e.store
            .append(&w.task.id, &w.task.chat, w.extra.turn, None, note)
            .unwrap();
    assert_eq!(event.seq, route.seq);
    for restart in 0..2 {
        let (mut t, mut x) = w.e.store.tasks().unwrap().pop().unwrap();
        handoff::recover(&w.e, &mut t, &mut x);
        original_route(&t, &x);
        assert!(x.pending_handoff.is_none(), "restart {restart}");
        assert_eq!(t.state, TaskState::Stopped);
        assert!(
            w.e.store
                .tasks()
                .unwrap()
                .pop()
                .unwrap()
                .1
                .pending_handoff
                .is_none()
        );
    }
}
