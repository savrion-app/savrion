//! What the agent thinks you say next: shown, never sent, never in the chat, and gone once something else happens.

use crate::window::*;
use protocol::*;

#[tokio::test]
async fn a_guess_is_only_shown_and_goes_with_the_next_message() {
    let p = Place::new();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let first = "what do you know?";
    let task = w.start_task(&project, first, Setting::AskMe).await;
    w.state(&task, TaskState::Answered).await;
    // An agent that doesn't guess: nothing is made up for it.
    assert!(w.suggested.is_empty());

    let ask = "suggest: now add a test";
    w.ask(send_call(&task, ask, When::Now)).await.unwrap();
    w.until("the guess", |w| !w.suggested.is_empty()).await;
    assert_eq!(w.suggested[&task], "now add a test");
    // It isn't a message: not in the chat, not in the queue, and nothing begins.
    let chat = w.chat(&task).await;
    let said = |e: &&Event| matches!(&e.body, Body::User { .. });
    assert_eq!(chat.iter().filter(said).count(), 2);
    assert!(w.task(&task).queue.is_empty());
    assert_eq!(w.task(&task).state, TaskState::Answered);

    // A window that opens later sees it too.
    let mut later = p.window().await;
    later
        .until("the guess again", |w| !w.suggested.is_empty())
        .await;
    drop(later);

    // After your own message it's about the past, so a new window doesn't get it anymore.
    let ask = "what do you know?";
    w.ask(send_call(&task, ask, When::Now)).await.unwrap();
    w.until("the next answer", |w| {
        w.events
            .iter()
            .filter(|e| matches!(e.body, Body::TurnDone { .. }))
            .count()
            >= 3
    })
    .await;
    let mut last = p.window().await;
    last.chat(&task).await;
    assert!(last.suggested.is_empty());
}
