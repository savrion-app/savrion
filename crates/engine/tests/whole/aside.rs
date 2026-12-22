//! An agent that looks at the changes of a task or writes the text of its commit, because the user asked for it.

use super::*;

fn look(task: &Id) -> Call {
    Call::TaskReview {
        task: task.clone(),
        agent: AgentKind::Codex,
        model: None,
    }
}

/// A task that changed two files, with these words in its first message.
async fn done(p: &Place, w: &mut Window, words: &str) -> Id {
    let project = w.add_project(&p.project()).await;
    let task = w.start_task(&project, words, Setting::OnItsOwn).await;
    w.state(&task, TaskState::Ready).await;
    task
}

async fn review(w: &mut Window, task: &Id) -> AiReview {
    match w.ask(look(task)).await {
        Ok(Reply::AiReview {
            agent: None,
            review: Some(r),
        }) => r,
        other => panic!("{other:?}"),
    }
}

fn notes(w: &Window) -> Vec<String> {
    let note = |e: &Event| match &e.body {
        Body::Note { text } => Some(text.clone()),
        _ => None,
    };
    w.events.iter().filter_map(note).collect()
}

#[tokio::test]
async fn a_review_is_a_list_and_changes_nothing() {
    let p = Place::new();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let task = done(&p, &mut w, "fix it, and the reviewer changes it too").await;
    let seen = w.seen(&task).await;
    let turns = |w: &Window| {
        w.events
            .iter()
            .filter(|e| matches!(e.body, Body::TurnStarted {}))
            .count()
    };
    let before = turns(&w);
    let r = review(&mut w, &task).await;
    assert_eq!(
        (r.agent, r.state.as_str()),
        (AgentKind::Codex, seen.as_str())
    );
    assert!(r.text.is_none() && r.left_out.is_empty());
    assert_eq!(r.findings.len(), 2, "{r:?}");
    assert_eq!(r.findings[0].weight, FindingWeight::High);
    // It tried to change a file. The files are as they were, and the chat of the task had no turn of it.
    assert_eq!(w.seen(&task).await, seen);
    assert_eq!(turns(&w), before);
    w.until("the line in the chat", |w| {
        notes(w).iter().any(|n| n.contains("found 2 things"))
    })
    .await;
    // Another window finds the same one.
    let read = Call::TaskReviewRead {
        task: task.clone(),
        wait: true,
    };
    let again = w.ask(read).await;
    assert!(matches!(again, Ok(Reply::AiReview { agent: None, review: Some(x) }) if x == r));
}

#[tokio::test]
async fn the_agent_writes_the_text_of_a_commit_and_commits_nothing() {
    let p = Place::new();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let mut call = start_call(&project, "fix it", Setting::OnItsOwn);
    if let Call::TaskStart { works, .. } = &mut call {
        *works = Some(WorksIn::Folder);
    }
    let Ok(Reply::Task { task }) = w.ask(call).await else {
        panic!()
    };
    w.state(&task.id, TaskState::Done).await;
    let write = |leave: Vec<String>| Call::TaskCommitWrite {
        task: task.id.clone(),
        leave,
    };
    let said = w.ask(write(vec![])).await;
    assert!(
        matches!(&said, Ok(Reply::Text { text }) if text == "Count every item\n\nThe total missed the quantity."),
        "{said:?}"
    );
    assert_eq!(p.git(&["log", "--format=%s"]), "Start");
    let Ok(Reply::CommitDraft { draft }) = w
        .ask(Call::TaskCommitDraft {
            task: task.id.clone(),
        })
        .await
    else {
        panic!()
    };
    let all = draft.files.into_iter().map(|f| f.path).collect();
    assert!(
        w.ask(write(all)).await.is_err(),
        "nothing is left to write about"
    );
}

#[tokio::test]
async fn an_answer_without_a_list_stays_as_it_is() {
    let p = Place::new();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let task = done(&p, &mut w, "fix it, no list").await;
    let r = review(&mut w, &task).await;
    assert!(r.findings.is_empty());
    assert_eq!(
        r.text.as_deref(),
        Some("I read it all. The total can still be wrong.")
    );
}

#[tokio::test]
async fn a_look_can_be_stopped_and_only_one_goes_at_a_time() {
    let p = Place::new();
    // Slow enough to be in time.
    let _engine = p.start("5");
    let mut w = p.window().await;
    let task = done(&p, &mut w, "fix it").await;
    w.send(9001, look(&task)).await;
    // The first one is on its way when this comes: calls of one window are taken in their order.
    let mut busy = false;
    for _ in 0..50 {
        let read = Call::TaskReviewRead {
            task: task.clone(),
            wait: false,
        };
        if let Ok(Reply::AiReview { agent: Some(_), .. }) = w.ask(read).await {
            busy = true;
            break;
        }
        sleep(Duration::from_millis(10)).await;
    }
    assert!(busy, "it never began");
    assert!(w.ask(look(&task)).await.is_err());
    w.ask(Call::TaskAsideStop { task: task.clone() })
        .await
        .unwrap();
    let read = Call::TaskReviewRead {
        task: task.clone(),
        wait: true,
    };
    let over = w.ask(read).await;
    assert!(matches!(
        over,
        Ok(Reply::AiReview {
            agent: None,
            review: None
        })
    ));
}
