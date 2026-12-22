//! Work that a restart of Savrion cut off: it waits, or goes on by itself when the user wants that, and never twice.

use crate::window::*;
use protocol::*;
use std::time::Duration;

fn start(p: &Place, speed: &str) -> Engine {
    let mut c = p.command(speed, &["--fake"]);
    // The pretend agent still knows what it was told, also after the crash.
    let memory = p.data().join("memory");
    Engine(c.env("SAVRION_FAKE_MEMORY", memory).spawn().unwrap())
}

fn count(chat: &[Event], is: fn(&Body) -> bool) -> usize {
    chat.iter().filter(|e| is(&e.body)).count()
}
const SAID: fn(&Body) -> bool = |b| matches!(b, Body::User { .. });
const BEGAN: fn(&Body) -> bool = |b| matches!(b, Body::TurnStarted {});
const NOTED: fn(&Body) -> bool =
    |b| matches!(b, Body::Note { text } if text.contains("goes on by itself after"));
const ENOUGH: fn(&Body) -> bool =
    |b| matches!(b, Body::Note { text } if text.contains("waits for you"));

async fn switch(w: &mut Window, on: bool) {
    assert_eq!(w.ask(Call::AgainSet { on }).await, Ok(Reply::Again { on }));
}

#[tokio::test]
async fn off_it_waits_and_on_it_goes_on_once_with_what_the_agent_already_has() {
    let p = Place::new();
    let engine = start(&p, "50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let off = w.ask(Call::AgainRead {}).await;
    assert_eq!(off, Ok(Reply::Again { on: false }));
    let task = w.start_task(&project, "fix it", Setting::AskMe).await;
    w.state(&task, TaskState::Question).await;
    drop((engine, w));

    let engine = start(&p, "50");
    let mut w = p.window().await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    let chat = w.chat(&task).await;
    assert_eq!(w.task(&task).state, TaskState::Stopped);
    assert_eq!((count(&chat, BEGAN), count(&chat, NOTED)), (1, 0));

    // On. What already waits stays as it is: only what a restart cuts off from now on.
    switch(&mut w, true).await;
    w.ask(send_call(&task, "append again.js", When::Now))
        .await
        .unwrap();
    w.state(&task, TaskState::Question).await;
    drop((engine, w));
    let _engine = start(&p, "50");
    let mut w = p.window().await;
    w.allow_all(&task, TaskState::Answered).await;
    let chat = w.chat(&task).await;
    assert_eq!((count(&chat, BEGAN), count(&chat, NOTED)), (3, 1));
    assert_eq!(count(&chat, SAID), 2, "no message is in the chat twice");
    let ask = "what do you know?";
    w.ask(send_call(&task, ask, When::Now)).await.unwrap();
    w.until("what it knows", |w| {
        w.events
            .iter()
            .any(|e| matches!(&e.body, Body::Agent { text, .. } if text.starts_with("I know: ")))
    })
    .await;
    let knows = w.events.iter().rev().find_map(|e| match &e.body {
        Body::Agent { text, .. } => text.strip_prefix("I know: "),
        _ => None,
    });
    let told: Vec<&str> = knows.unwrap().split(" | ").collect();
    let times = |m: &str| told.iter().filter(|t| t.trim_end().ends_with(m)).count();
    assert_eq!(
        (times("fix it"), times("append again.js")),
        (1, 1),
        "{told:?}"
    );
}

/// The agent said that it has the message and ended before it saved it. It would go on without knowing what it's about.
#[tokio::test]
async fn work_waits_when_the_agent_did_not_save_the_message() {
    let p = Place::new();
    let engine = start(&p, "50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    switch(&mut w, true).await;
    let task = w.start_task(&project, "fix it", Setting::AskMe).await;
    w.state(&task, TaskState::Question).await;
    drop((engine, w));
    let mut lost = 0;
    for file in std::fs::read_dir(p.data().join("memory")).unwrap() {
        std::fs::write(file.unwrap().path(), "[]").unwrap();
        lost += 1;
    }
    assert_eq!(lost, 1);

    let _engine = start(&p, "50");
    let mut w = p.window().await;
    tokio::time::sleep(Duration::from_millis(700)).await;
    let chat = w.chat(&task).await;
    assert_eq!(w.task(&task).state, TaskState::Stopped);
    assert_eq!((count(&chat, BEGAN), count(&chat, NOTED)), (1, 0));
    // The user decides.
    let call = Call::TaskContinue { task: task.clone() };
    w.ask(call).await.unwrap();
    w.allow_all(&task, TaskState::Answered).await;
}

#[tokio::test]
async fn work_that_is_cut_off_again_right_away_waits_for_the_user() {
    let p = Place::new();
    let engine = start(&p, "50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    switch(&mut w, true).await;
    let task = w.start_task(&project, "fix it", Setting::AskMe).await;
    w.state(&task, TaskState::Question).await;
    drop((engine, w));

    // So slow that it surely still works when it is killed again.
    let engine = start(&p, "0.05");
    let mut w = p.window().await;
    w.until("it goes on", |w| w.task(&task).state == TaskState::Working)
        .await;
    let mut chat = w.chat(&task).await;
    for _ in 0..200 {
        if count(&chat, BEGAN) == 2 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
        chat = w.chat(&task).await;
    }
    assert_eq!((count(&chat, BEGAN), count(&chat, NOTED)), (2, 1));
    drop((engine, w));

    for _ in 0..2 {
        let engine = start(&p, "50");
        let mut w = p.window().await;
        tokio::time::sleep(Duration::from_millis(700)).await;
        let chat = w.chat(&task).await;
        assert_eq!(w.task(&task).state, TaskState::Stopped);
        assert_eq!((count(&chat, BEGAN), count(&chat, SAID)), (2, 1));
        assert_eq!(count(&chat, ENOUGH), 1, "said once");
        drop((engine, w));
    }

    // Continue still works, and what comes after it is new work.
    let _engine = start(&p, "50");
    let mut w = p.window().await;
    let call = Call::TaskContinue { task: task.clone() };
    w.ask(call).await.unwrap();
    w.allow_all(&task, TaskState::Answered).await;
}

/// It was sent without internet, for when the agent is done. Then the internet came back, and Savrion ended halfway.
#[tokio::test]
async fn work_goes_on_first_and_then_the_message_that_waits_for_the_internet() {
    let p = Place::new();
    let gone = p.data().join("pretend-offline");
    std::fs::create_dir_all(p.data()).unwrap();
    std::fs::write(&gone, "").unwrap();
    let engine = start(&p, "50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    switch(&mut w, true).await;
    let task = w.start_task(&project, "fix it", Setting::AskMe).await;
    w.ask(send_call(&task, "append later.js", When::WhenDone))
        .await
        .unwrap();
    std::fs::remove_file(&gone).unwrap();
    w.state(&task, TaskState::Question).await;
    let waits = |w: &Window| w.task(&task).queue.iter().any(|q| q.offline == Some(true));
    assert!(waits(&w), "for when the agent is done");
    std::fs::write(&gone, "").unwrap();
    drop((engine, w));

    let _engine = start(&p, "50");
    let mut w = p.window().await;
    w.allow_all(&task, TaskState::Answered).await;
    let chat = w.chat(&task).await;
    assert_eq!((count(&chat, NOTED), count(&chat, SAID)), (1, 1));
    assert!(waits(&w), "still no internet");
    std::fs::remove_file(&gone).unwrap();
    w.until("it goes", |w| w.task(&task).queue.is_empty()).await;
    // It changed a file, so there is something to review.
    w.allow_all(&task, TaskState::Ready).await;
    assert_eq!(count(&w.chat(&task).await, SAID), 2);
}
