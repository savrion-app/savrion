//! Several subagents at once: the list, whose question it is, stopping one, those that go on after the answer, and a
//! restart halfway.

use crate::window::*;
use protocol::*;

async fn list(w: &mut Window, task: &Id) -> Vec<Subagent> {
    match w.ask(Call::SubagentsRead { task: task.clone() }).await {
        Ok(Reply::Subagents { subagents }) => subagents,
        other => panic!("{other:?}"),
    }
}

async fn part(w: &mut Window, task: &Id, helper: Option<Id>) -> Vec<Event> {
    let chat = w.task(task).chat.clone();
    let main = helper.is_none();
    match w
        .ask(Call::ChatRead {
            chat,
            before: None,
            limit: 5000,
            helper,
            main,
        })
        .await
    {
        Ok(Reply::Events {
            events,
            more: false,
        }) => events,
        other => panic!("{other:?}"),
    }
}

fn count(all: &[Subagent], state: SubagentState) -> usize {
    all.iter().filter(|s| s.state == state).count()
}

fn ends(w: &Window, task: &Id) -> bool {
    let done = |e: &Event| e.task == *task && matches!(e.body, Body::TurnDone { .. });
    w.events.iter().any(done)
}

#[tokio::test]
async fn several_at_once_and_two_that_go_on_after_the_answer() {
    let p = Place::new();
    let _engine = p.start("3");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let task = w
        .start_task(&project, "subagents please", Setting::OnItsOwn)
        .await;
    w.until("five at once", |w| {
        w.tasks.get(&task).is_some_and(|t| t.subagents >= 5)
    })
    .await;

    // The question says whose it is, and the others go on meanwhile.
    w.state(&task, TaskState::Question).await;
    let t = w.task(&task).clone();
    let by = t.asked_by.expect("a subagent asks");
    assert_eq!(by.title, "Check the texts on the page");
    let all = list(&mut w, &task).await;
    let asks = all.iter().find(|s| s.id == by.helper).unwrap();
    assert_eq!(asks.asks, t.question.as_ref().map(|q| q.id.clone()));
    let own = all
        .iter()
        .find(|s| s.title == "Check the Dutch texts")
        .unwrap();
    assert_eq!(own.parent.as_ref(), Some(&by.helper), "one of its own");
    let question = t.question.unwrap().id;
    w.answer(&task, &question, "1").await.unwrap().unwrap();
    w.until("no question", |w| w.task(&task).asked_by.is_none())
        .await;

    // The agent has answered, but the task still works.
    w.until("the answer", |w| ends(w, &task)).await;
    let t = w.task(&task).clone();
    assert_eq!(t.state, TaskState::Working);
    assert!(t.subagents > 0, "two go on in the background");
    w.until("the last one is done", |w| w.task(&task).subagents == 0)
        .await;
    w.until("the end", |w| {
        !matches!(
            w.task(&task).state,
            TaskState::Working | TaskState::Starting
        )
    })
    .await;
    assert!(matches!(
        w.task(&task).state,
        TaskState::Ready | TaskState::Answered
    ));

    let all = list(&mut w, &task).await;
    assert_eq!(all.len(), 7);
    assert_eq!(
        (
            count(&all, SubagentState::Done),
            count(&all, SubagentState::Failed)
        ),
        (6, 1)
    );
    let cart = all.iter().find(|s| s.title == "Test the cart").unwrap();
    assert_eq!((cart.files, cart.steps, cart.doing), (1, 4, false));
    assert!(cart.tokens.is_some() && cart.ended.is_some() && cart.said.is_some());

    // The chat itself isn't flooded, and what one did stands on its own.
    let main = part(&mut w, &task, None).await;
    let quiet = |e: &Event| e.helper.is_none() || matches!(e.body, Body::Asked { .. });
    assert!(main.iter().all(quiet));
    let its = part(&mut w, &task, Some(cart.id.clone())).await;
    assert!(
        matches!(&its[0].body, Body::HelperStarted { asked: Some(a), .. } if a.contains("cart"))
    );
    assert!(matches!(
        its.last().unwrap().body,
        Body::HelperDone { ok: true, .. }
    ));
    let steps = its
        .iter()
        .filter(|e| matches!(e.body, Body::StepDone { .. }))
        .count();
    assert_eq!(steps, 4);
}

#[tokio::test]
async fn one_is_stopped_and_the_others_go_on() {
    let p = Place::new();
    let _engine = p.start("4");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let task = w
        .start_task(&project, "subagents please", Setting::OnItsOwn)
        .await;
    w.until("five at once", |w| {
        w.tasks.get(&task).is_some_and(|t| t.subagents >= 5)
    })
    .await;
    let all = list(&mut w, &task).await;
    let one = all.iter().find(|s| s.title == "Test the cart").unwrap();
    assert!(one.can_stop);
    let stop = Call::SubagentStop {
        task: task.clone(),
        helper: one.id.clone(),
    };
    w.ask(stop.clone()).await.unwrap();
    let id = one.id.clone();
    let over = |e: &Event| matches!(&e.body, Body::HelperDone { id: x, end: Some(HelperEnd::Stopped), .. } if *x == id);
    w.until("it stopped", |w| w.events.iter().any(over)).await;
    let all = list(&mut w, &task).await;
    assert_eq!(count(&all, SubagentState::Stopped), 1);
    assert!(count(&all, SubagentState::Working) >= 3);
    // A second fast click finds that it has ended, and that is no problem.
    w.ask(stop).await.unwrap();
    assert_eq!(w.events.iter().filter(|e| over(e)).count(), 1);

    // Stop of the whole task ends every one of them.
    w.ask(Call::TaskStop { task: task.clone() }).await.unwrap();
    w.state(&task, TaskState::Stopped).await;
    let all = list(&mut w, &task).await;
    assert_eq!(
        (count(&all, SubagentState::Working), w.task(&task).subagents),
        (0, 0)
    );
}

#[tokio::test]
async fn after_a_restart_the_list_is_right() {
    let p = Place::new();
    let engine = p.start("2");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let task = w
        .start_task(&project, "subagents please", Setting::OnItsOwn)
        .await;
    w.until("five at once", |w| {
        w.tasks.get(&task).is_some_and(|t| t.subagents >= 5)
    })
    .await;
    let before = list(&mut w, &task).await;
    drop(engine);
    let _engine = p.start("2");
    let mut w = p.window().await;
    let t = w.task(&task).clone();
    assert_eq!(
        (t.state, t.subagents, t.asked_by),
        (TaskState::Stopped, 0, None)
    );
    let after = list(&mut w, &task).await;
    assert!(after.len() >= before.len());
    assert_eq!(count(&after, SubagentState::Working), 0);
    for s in before.iter().filter(|s| s.state == SubagentState::Working) {
        let now = after.iter().find(|x| x.id == s.id).unwrap();
        assert_eq!((now.state, now.doing), (SubagentState::Stopped, false));
        assert!(now.ended.is_some());
    }
}

#[tokio::test]
async fn fifty_at_once() {
    let p = Place::new();
    let _engine = p.start("10");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let task = w
        .start_task(&project, "fifty please", Setting::OnItsOwn)
        .await;
    w.until("a lot at once", |w| {
        w.tasks.get(&task).is_some_and(|t| t.subagents >= 40)
    })
    .await;
    w.until("the answer", |w| ends(w, &task)).await;
    let all = list(&mut w, &task).await;
    assert_eq!(all.len(), 50);
    assert_eq!(
        (
            count(&all, SubagentState::Done),
            count(&all, SubagentState::Failed)
        ),
        (48, 2)
    );
}
