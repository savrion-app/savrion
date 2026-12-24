//! A question on the side: it knows the chat, changes nothing, and the chat doesn't hear of it.

use crate::window::*;
use protocol::*;

fn call(id: &str, task: &Id, text: &str, before: Vec<AsideSaid>) -> Call {
    Call::AsideAsk {
        id: id.into(),
        task: task.clone(),
        text: text.into(),
        before,
    }
}
async fn ask(w: &mut Window, id: &str, task: &Id, text: &str) -> String {
    match w.ask(call(id, task, text, vec![])).await {
        Ok(Reply::Aside { text, .. }) => text,
        other => panic!("{other:?}"),
    }
}
fn anywhere(folder: &std::path::Path, name: &str) -> bool {
    let all = std::fs::read_dir(folder).into_iter().flatten().flatten();
    all.into_iter().any(|f| {
        f.file_name() == *name
            || f.file_type().is_ok_and(|t| t.is_dir()) && anywhere(&f.path(), name)
    })
}
/// The chat without what a question on the side may add: how much it used.
fn said(chat: &[Event]) -> Vec<Body> {
    let all = chat.iter().map(|e| e.body.clone());
    all.filter(|b| !matches!(b, Body::Usage { .. })).collect()
}

#[tokio::test]
async fn it_knows_the_chat_and_the_chat_doesnt_know_it() {
    let p = Place::new();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let task = w.start_task(&project, "fix it", Setting::AskMe).await;
    w.allow_all(&task, TaskState::Ready).await;
    let (before, git) = (w.chat(&task).await, p.git(&["status", "--porcelain"]));

    let answer = ask(&mut w, "one", &task, "what do you know?").await;
    assert!(answer.starts_with("I know: "), "{answer}");
    assert!(answer.contains("fix it"), "{answer}");
    // While it was written this window heard it, and it's the same text.
    w.until("all of it", |w| {
        w.aside.get("one").is_some_and(|a| a.0 == answer)
    })
    .await;

    // What was asked on the side before goes along with the next one.
    let earlier = vec![AsideSaid {
        question: "WHY-BLUE".into(),
        answer: "BECAUSE-SKY".into(),
    }];
    let next = call("two", &task, "what do you know?", earlier);
    let Ok(Reply::Aside { text, .. }) = w.ask(next).await else {
        panic!("no answer")
    };
    assert!(
        text.contains("WHY-BLUE") && text.contains("BECAUSE-SKY"),
        "{text}"
    );

    // An edit is refused, also when the agent wants it: no file changes, and nobody is asked.
    let answer = ask(&mut w, "three", &task, "append on-the-side.js").await;
    assert!(!answer.contains("I added a line"), "{answer}");
    assert!(!anywhere(&p.data(), "on-the-side.js") && !anywhere(&p.project(), "on-the-side.js"));
    assert_eq!(p.git(&["status", "--porcelain"]), git);

    // Nothing of it is in the chat, and the agent of the chat wasn't told.
    assert_eq!(said(&w.chat(&task).await), said(&before));
    assert_eq!(w.task(&task).state, TaskState::Ready);
    w.ask(send_call(&task, "what do you know?", When::Now))
        .await
        .unwrap();
    let knows = |w: &Window| {
        w.events.iter().rev().find_map(|e| match &e.body {
            Body::Agent { text, .. } if text.starts_with("I know: ") => Some(text.clone()),
            _ => None,
        })
    };
    w.until("what the chat knows", |w| knows(w).is_some()).await;
    let knows = knows(&w).unwrap();
    assert!(
        knows.contains("fix it") && !knows.contains("on the side") && !knows.contains("WHY-BLUE"),
        "{knows}"
    );
}

/// Full access is for the work, not for a question about it.
#[tokio::test]
async fn it_changes_nothing_with_full_access_either() {
    let p = Place::new();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let task = w.start_task(&project, "fix it", Setting::OnItsOwn).await;
    w.state(&task, TaskState::Ready).await;
    for (id, text) in [("one", "append on-the-side.js"), ("two", "run: echo hi")] {
        let answer = ask(&mut w, id, &task, text).await;
        assert!(!answer.contains("I added a line"), "{answer}");
    }
    assert!(!anywhere(&p.data(), "on-the-side.js") && !anywhere(&p.project(), "on-the-side.js"));
    // The chat itself still may.
    let ask = "append in-the-chat.js";
    w.ask(send_call(&task, ask, When::Now)).await.unwrap();
    w.until("the edit", |w| {
        w.events.iter().any(
            |e| matches!(&e.body, Body::Agent { text, .. } if text.starts_with("I added a line")),
        )
    })
    .await;
}

#[tokio::test]
async fn it_answers_while_the_task_waits_and_leaves_its_question_alone() {
    let p = Place::new();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let task = w.start_task(&project, "fix it", Setting::AskMe).await;
    w.state(&task, TaskState::Question).await;
    let question = w.task(&task).question.clone();
    let answer = ask(&mut w, "one", &task, "what do you know?").await;
    assert!(answer.contains("fix it"), "{answer}");
    assert_eq!(w.task(&task).state, TaskState::Question);
    assert_eq!(w.task(&task).question, question);
    // The work goes on as if nothing was asked.
    w.allow_all(&task, TaskState::Ready).await;
}

#[tokio::test]
async fn it_can_be_stopped_and_says_so_when_it_cant() {
    let p = Place::new();
    // Slow, so that it surely still answers.
    let _engine = p.start("0.05");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let task = w.start_task(&project, "fix it", Setting::AskMe).await;
    // Before its first message is saved there is nothing to ask about.
    w.until("the message", |w| {
        let said = |e: &Event| matches!(e.body, Body::User { .. });
        w.events.iter().any(said)
    })
    .await;
    w.send(900, call("one", &task, "fix it", vec![])).await;
    tokio::time::sleep(std::time::Duration::from_millis(600)).await;
    let stop = Call::AsideStop { id: "one".into() };
    assert_eq!(w.ask(stop).await, Ok(Reply::Done));
    w.until("the end", |w| w.replies.contains_key(&900)).await;
    let end = w.replies.remove(&900).unwrap().unwrap_err();
    assert_eq!(end.text, "You stopped this.");
    assert_eq!(
        w.task(&task).state,
        TaskState::Working,
        "only that one stops"
    );
    assert!(w.ask(call("two", &task, "  ", vec![])).await.is_err());
    let gone = "not-there".to_string();
    assert!(w.ask(call("three", &gone, "why?", vec![])).await.is_err());
}
