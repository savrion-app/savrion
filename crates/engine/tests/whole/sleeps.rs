//! Agents with nothing to do are closed: sooner in older chats, and each chat goes on as if nothing happened.

use crate::window::*;
use protocol::*;
use std::time::{Duration, Instant};
use tokio::time::sleep;

/// How many agents of the engine started and ended until now.
fn seen(list: &std::path::Path) -> (usize, usize) {
    let all = std::fs::read_to_string(list).unwrap_or_default();
    let n = |what| all.lines().filter(|l| *l == what).count();
    (n("start"), n("end"))
}

async fn until(list: &std::path::Path, wanted: (usize, usize)) {
    let began = Instant::now();
    while seen(list) != wanted {
        let at = seen(list);
        let late = began.elapsed() > Duration::from_secs(20);
        assert!(!late, "{at:?}, not {wanted:?}");
        sleep(Duration::from_millis(20)).await;
    }
}

fn answered(w: &Window, task: &Id) -> usize {
    let done = |e: &&Event| e.task == *task && matches!(e.body, Body::TurnDone { .. });
    w.events.iter().filter(done).count()
}

/// The end of its turn number `n`.
async fn turn(w: &mut Window, task: &Id, n: usize) {
    w.until("the end of the turn", |w| {
        let rests = [TaskState::Ready, TaskState::Answered, TaskState::Done];
        let state = w.tasks.get(task).map(|t| t.state);
        answered(w, task) == n && state.is_some_and(|s| rests.contains(&s))
    })
    .await;
}

/// The last thing that the agent said in this chat.
fn said(w: &Window, task: &Id) -> String {
    let words = |e: &Event| match &e.body {
        Body::Agent { text, .. } if e.task == *task => Some(text.clone()),
        _ => None,
    };
    w.events.iter().rev().find_map(words).unwrap()
}

#[tokio::test]
async fn older_chats_sleep_sooner_and_go_on_in_the_same_chat_of_the_agent() {
    let p = Place::new();
    let list = p.data().with_file_name("starts.txt");
    let mut c = p.command("50", &["--fake"]);
    c.env("SAVRION_FAKE_STARTS", &list)
        .env("SAVRION_FAKE_SLEEP", "120000")
        .env("SAVRION_FAKE_SLEEP_SOON", "3000");
    let _engine = Engine(c.spawn().unwrap());
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let mut tasks = vec![];
    for n in 0..4 {
        let text = format!("fix it, chat {n}");
        let task = w.start_task(&project, &text, Setting::OnItsOwn).await;
        turn(&mut w, &task, 1).await;
        tasks.push(task);
    }
    // The first two go, and nothing says so.
    until(&list, (4, 2)).await;
    let first = tasks[0].clone();
    let (before, chat) = (w.task(&first).clone(), w.chat(&first).await);
    sleep(Duration::from_secs(4)).await;
    assert_eq!(seen(&list), (4, 2), "the newest two stay");
    let now = Task {
        head: before.head.clone(),
        behind: before.behind,
        ..w.task(&first).clone()
    };
    assert_eq!((now, w.chat(&first).await), (before, chat));

    // Typed first, and pasted and sent at once: both agents know what was said before.
    for (n, typed) in [(0, true), (1, false)] {
        let task = tasks[n].clone();
        if typed {
            let warm = Call::TaskWarm { task: task.clone() };
            w.ask(warm).await.unwrap();
            // It's one of the newest from now on, so another one may go.
            while seen(&list).0 < 5 {
                sleep(Duration::from_millis(20)).await;
            }
        }
        let ask = send_call(&task, "what do you know?", When::AfterStep);
        w.ask(ask).await.unwrap();
        turn(&mut w, &task, 2).await;
        let said = said(&w, &task);
        let knows = said.starts_with("I know: ") && said.contains(&format!("fix it, chat {n}"));
        assert!(knows, "{said}");
    }
    // Now those two are the newest, so the other two go.
    until(&list, (6, 4)).await;
    sleep(Duration::from_secs(4)).await;
    assert_eq!(seen(&list), (6, 4));
}
