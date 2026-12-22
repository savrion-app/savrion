//! A message without internet waits and goes by itself when there is: also after a restart, and once after a crash.

use crate::window::*;
use protocol::*;
use std::time::Duration;
use tokio::time::sleep;

fn net(p: &Place, on: bool) {
    let file = p.data().join("pretend-offline");
    match on {
        true => std::fs::remove_file(file).unwrap(),
        false => {
            std::fs::create_dir_all(p.data()).unwrap();
            std::fs::write(file, "").unwrap();
        }
    }
}

fn waits(w: &Window, task: &Id) -> Vec<String> {
    let queue = w
        .tasks
        .get(task)
        .map(|t| t.queue.clone())
        .unwrap_or_default();
    let marked = queue.into_iter().filter(|q| q.offline == Some(true));
    marked.map(|q| q.text).collect()
}

async fn said(w: &mut Window, task: &Id) -> Vec<String> {
    let text = |e: Event| match e.body {
        Body::User { text, .. } => Some(text),
        _ => None,
    };
    w.chat(task).await.into_iter().filter_map(text).collect()
}

fn hold(task: &Id, queued: &Id) -> Call {
    Call::QueueHold {
        task: task.clone(),
        queued: queued.clone(),
        until: None,
        limit: None,
    }
}

#[tokio::test]
async fn messages_without_internet_wait_and_go_by_themselves() {
    let p = Place::new();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    net(&p, false);
    let task = w.start_task(&project, "fix it", Setting::OnItsOwn).await;
    w.until("the first one", |w| waits(w, &task) == ["fix it"])
        .await;
    // Nothing of it began: no copy, no agent, no line in the chat.
    sleep(Duration::from_millis(600)).await;
    assert_eq!(w.task(&task).state, TaskState::Answered);
    assert!(w.chat(&task).await.is_empty());
    assert!(!p.data().join("copies").join(&task).exists());
    for text in ["cancel me", "append a.js"] {
        w.ask(send_call(&task, text, When::AfterStep))
            .await
            .unwrap();
    }
    w.until("all three", |w| waits(w, &task).len() == 3).await;

    // Cancel, Undo and Cancel again.
    let queued = w.task(&task).queue[1].id.clone();
    let cancel = |queued: &Id| Call::TaskUnqueue {
        task: task.clone(),
        queued: queued.clone(),
    };
    w.ask(cancel(&queued)).await.unwrap();
    w.until("one less", |w| waits(w, &task).len() == 2).await;
    let back = Call::QueueBack {
        task: task.clone(),
        queued: queued.clone(),
    };
    w.ask(back).await.unwrap();
    w.until("it waits again", |w| {
        waits(w, &task) == ["fix it", "cancel me", "append a.js"]
    })
    .await;
    w.ask(cancel(&queued)).await.unwrap();

    net(&p, true);
    w.until("both are read", |w| {
        w.task(&task).queue.is_empty() && w.task(&task).state == TaskState::Ready
    })
    .await;
    assert_eq!(said(&mut w, &task).await, ["fix it", "append a.js"]);

    // The second one can still begin a turn of its own.
    sleep(Duration::from_millis(700)).await;
    w.state(&task, TaskState::Ready).await;

    // The same in a chat that has an answer already. It keeps its state.
    net(&p, false);
    w.ask(send_call(&task, "append b.js", When::AfterStep))
        .await
        .unwrap();
    w.until("the next one", |w| waits(w, &task) == ["append b.js"])
        .await;
    // It would have gone by now. The last look said that there was internet, and that was a moment ago.
    sleep(Duration::from_millis(600)).await;
    assert_eq!(w.task(&task).state, TaskState::Ready);
    assert_eq!(waits(&w, &task), ["append b.js"]);
    // Send it anyway.
    let queued = w.task(&task).queue[0].id.clone();
    w.ask(hold(&task, &queued)).await.unwrap();
    w.until("it goes", |w| {
        w.task(&task).queue.is_empty() && w.task(&task).state == TaskState::Ready
    })
    .await;
    assert_eq!(said(&mut w, &task).await.last().unwrap(), "append b.js");
    assert!(p.data().join("copies").join(&task).join("b.js").exists());
}

#[tokio::test]
async fn a_message_that_waits_for_the_internet_outlives_a_restart() {
    let p = Place::new();
    net(&p, false);
    let engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let task = w.start_task(&project, "fix it", Setting::OnItsOwn).await;
    w.until("it waits", |w| waits(w, &task) == ["fix it"]).await;
    drop((w, engine));
    let _engine = p.start("50");
    let mut w = p.window().await;
    sleep(Duration::from_millis(800)).await;
    assert!(said(&mut w, &task).await.is_empty());
    assert_eq!(
        (waits(&w, &task).len(), w.task(&task).state),
        (1, TaskState::Answered)
    );
    // No window asks for this task: it goes by itself.
    net(&p, true);
    w.state(&task, TaskState::Ready).await;
    assert_eq!(said(&mut w, &task).await, ["fix it"]);
}

#[tokio::test]
async fn a_crash_while_it_goes_never_sends_it_twice_and_never_loses_it() {
    let p = Place::new();
    let mut engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let (mut before, mut after) = (0, 0);
    for n in 0..10u64 {
        net(&p, false);
        let task = w.start_task(&project, "fix it", Setting::OnItsOwn).await;
        w.until("it waits", |w| waits(w, &task).len() == 1).await;
        net(&p, true);
        // Half of the kills come on the way to the agent, and half from the moment that it has the message.
        for _ in 0..200 {
            if n < 5 || !said(&mut w, &task).await.is_empty() {
                break;
            }
            sleep(Duration::from_millis(10)).await;
        }
        sleep(Duration::from_millis(if n < 5 {
            n * 180
        } else {
            (n - 5) * 30
        }))
        .await;
        drop((w, engine));
        engine = p.start("50");
        w = p.window().await;
        // Either the agent had it, and the task stopped halfway or was done, or it still goes by itself.
        if said(&mut w, &task).await.is_empty() {
            before += 1;
            // It was on its way to the agent. Nobody knows whether that has it, so the user says that it goes again.
            if waits(&w, &task).is_empty() && w.task(&task).state == TaskState::Stopped {
                let go_on = Call::TaskContinue { task: task.clone() };
                w.ask(go_on).await.unwrap();
            }
            // Killed between the start of its chat and the message, the pretend agent goes on in that chat. Then it answers
            // without changing a file.
            w.until("the agent is done with it", |w| {
                let t = w.task(&task);
                t.queue.is_empty() && matches!(t.state, TaskState::Ready | TaskState::Answered)
            })
            .await;
        } else {
            after += 1;
            sleep(Duration::from_millis(400)).await;
        }
        assert_eq!(said(&mut w, &task).await, ["fix it"], "round {n}");
        assert!(w.task(&task).queue.is_empty(), "round {n}");
    }
    assert!(
        before > 0 && after > 0,
        "{before} before the agent had it, {after} after"
    );
}

#[tokio::test]
async fn a_busy_agent_and_a_model_on_this_computer_do_not_wait_for_the_internet() {
    let p = Place::new();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let task = w.start_task(&project, "fix it", Setting::AskMe).await;
    w.state(&task, TaskState::Question).await;
    net(&p, false);
    w.ask(send_call(&task, "stop deleting my files", When::Now))
        .await
        .unwrap();
    w.until("the agent has it", |w| w.task(&task).queue.is_empty())
        .await;

    let mut call = start_call(&project, "fix it", Setting::OnItsOwn);
    if let Call::TaskStart { model, .. } = &mut call {
        *model = Some("ollama/qwen".into());
    }
    let Ok(Reply::Task { task }) = w.ask(call).await else {
        panic!("it didn't start")
    };
    w.state(&task.id, TaskState::Ready).await;
}
