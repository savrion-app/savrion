//! One press of Send starts one task or sends one message, however often the window asks: twice at the same moment, after a
//! crash, after a full disk. And two presses are two, also with the same words.

use crate::window::*;
use protocol::*;
use std::time::Duration;
use tokio::time::sleep;

fn with(mut call: Call, number: Option<&str>) -> Call {
    if let Call::TaskStart { send, .. }
    | Call::TaskSchedule { send, .. }
    | Call::TaskStartAt { send, .. } = &mut call
    {
        *send = number.map(Into::into);
    }
    call
}

fn press(project: &Project, text: &str, number: &str) -> Call {
    with(start_call(project, text, Setting::AskMe), Some(number))
}

fn started(reply: Result<Reply, Problem>) -> Task {
    match reply {
        Ok(Reply::Task { task }) => task,
        other => panic!("{other:?}"),
    }
}

/// The tasks as a new window gets them, so nothing that is still on its way is missed.
async fn all(p: &Place) -> Vec<Task> {
    p.window().await.tasks.into_values().collect()
}

/// How often the agent got a message in this task.
async fn got(p: &Place, task: &Id) -> usize {
    let chat = p.window().await.chat(task).await;
    let said = |e: &&Event| matches!(e.body, Body::User { .. });
    chat.iter().filter(said).count()
}

#[tokio::test]
async fn the_same_start_again_gives_the_same_task() {
    let p = Place::new();
    let engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let call = press(&project, "fix it", "one");
    let first = started(w.ask(call.clone()).await);
    assert_eq!(started(w.ask(call.clone()).await).id, first.id);
    w.allow_all(&first.id, TaskState::Ready).await;
    assert_eq!(started(w.ask(call.clone()).await).id, first.id);
    drop((w, engine));

    let _engine = p.start("50");
    let mut w = p.window().await;
    assert_eq!(started(w.ask(call).await).id, first.id);
    sleep(Duration::from_millis(500)).await;
    assert_eq!(all(&p).await.len(), 1);
    assert_eq!(got(&p, &first.id).await, 1);
}

#[tokio::test]
async fn two_windows_at_the_same_moment_start_one_task() {
    let p = Place::new();
    let _engine = p.start("20");
    let (mut a, mut b) = (p.window().await, p.window().await);
    let project = a.add_project(&p.project()).await;
    for n in 0..8 {
        let call = press(&project, "fix it", &format!("press {n}"));
        a.send(1000 + n, call.clone()).await;
        b.send(1000 + n, call).await;
        let mut ids = vec![];
        for w in [&mut a, &mut b] {
            w.until("the reply", |w| w.replies.contains_key(&(1000 + n)))
                .await;
            ids.push(started(w.replies.remove(&(1000 + n)).unwrap()).id);
        }
        assert_eq!(ids[0], ids[1], "press {n}");
        assert_eq!(all(&p).await.len(), n as usize + 1, "press {n}");
        a.allow_all(&ids[0], TaskState::Ready).await;
        assert_eq!(got(&p, &ids[0]).await, 1, "press {n}");
    }
}

/// Before the save, between the save and the answer, and when the agent has it already.
#[tokio::test]
async fn killed_at_any_moment_and_asked_again_it_is_one_task() {
    let p = Place::new();
    let mut before = 0;
    for (n, wait) in [0, 5, 10, 20, 30, 50, 80, 150, 300, 600, 1200]
        .into_iter()
        .enumerate()
    {
        let engine = p.start("20");
        let mut w = p.window().await;
        let project = w.add_project(&p.project()).await;
        let number = format!("press {n}");
        let call = press(&project, "fix it", &number);
        // Nobody hears the answer.
        w.send(1000, call.clone()).await;
        sleep(Duration::from_millis(wait)).await;
        drop((engine, w));

        let engine = p.start("20");
        let mut w = p.window().await;
        let mine = |t: &&Task| t.send.as_deref() == Some(&*number);
        before += w.tasks.values().filter(mine).count();
        let task = started(w.ask(call).await);
        sleep(Duration::from_millis(300)).await;
        let tasks = all(&p).await;
        assert_eq!(tasks.iter().filter(mine).count(), 1, "after {wait} ms");
        assert_eq!(tasks.len(), n + 1, "after {wait} ms");
        // The words are there once: in the chat, or waiting to go.
        let now = tasks.iter().find(|t| t.id == task.id).unwrap();
        let chat = p.window().await.chat(&task.id).await;
        let there = chat
            .iter()
            .filter(|e| matches!(e.body, Body::User { .. } | Body::Unsent { .. }))
            .count();
        assert_eq!(there + now.queue.len(), 1, "after {wait} ms: {chat:#?}");
        drop((engine, w));
    }
    println!("already saved when it was killed: {before} of 11");
    assert!(before > 0, "it was never killed after the save");
}

// A mandatory Windows file lock makes the save fail, as on a full disk.
#[cfg(windows)]
#[tokio::test]
async fn a_start_that_could_not_be_saved_counts_as_new() {
    let p = Place::new();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let call = press(&project, "fix it", "one");
    let list = std::fs::File::open(p.data().join("list.jsonl")).unwrap();
    list.lock().unwrap();
    assert!(w.ask(call.clone()).await.is_err());
    drop(list);
    let task = started(w.ask(call.clone()).await);
    assert_eq!(started(w.ask(call).await).id, task.id);
    w.allow_all(&task.id, TaskState::Ready).await;
    assert_eq!(all(&p).await.len(), 1);
    assert_eq!(got(&p, &task.id).await, 1);
}

#[tokio::test]
async fn a_deleted_task_does_not_start_again() {
    let p = Place::new();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let call = press(&project, "fix it", "one");
    let task = started(w.ask(call.clone()).await);
    w.allow_all(&task.id, TaskState::Ready).await;
    let delete = Call::TaskDelete {
        task: task.id.clone(),
    };
    w.ask(delete).await.unwrap();
    w.until("the delete", |w| w.task(&task.id).deleted.is_some())
        .await;
    let again = started(w.ask(call).await);
    assert_eq!(again.id, task.id);
    assert!(again.deleted.is_some(), "the window can't see it's deleted");
    assert_eq!(all(&p).await.len(), 1);
}

#[tokio::test]
async fn other_words_with_the_same_number_are_refused() {
    let p = Place::new();
    let engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let task = started(w.ask(press(&project, "fix it", "one")).await);
    w.allow_all(&task.id, TaskState::Ready).await;
    let no = w.ask(press(&project, "fix that", "one")).await.unwrap_err();
    assert!(no.text.contains("other words"), "{no:?}");
    drop((w, engine));

    // It isn't forgotten in a restart.
    let _engine = p.start("50");
    let mut w = p.window().await;
    let no = w.ask(press(&project, "fix that", "one")).await.unwrap_err();
    assert!(no.text.contains("other words"), "{no:?}");
    assert_eq!(all(&p).await.len(), 1);
}

/// A few bits of a short secret would be enough to guess it.
#[tokio::test]
async fn nothing_of_words_with_a_secret_is_kept() {
    let p = Place::new();
    std::fs::write(p.project().join(".env"), "PASS_PIN=739164\n").unwrap();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let list = || std::fs::read_to_string(p.data().join("list.jsonl")).unwrap();
    let call = press(&project, "use PASS_PIN=739164", "one");
    let task = started(w.ask(call.clone()).await);
    assert!(!list().contains("\"said\""), "{}", list());
    assert_eq!(started(w.ask(call).await).id, task.id);
    started(w.ask(press(&project, "no secret", "two")).await);
    assert!(list().contains("\"said\""));
}

/// The worst fault would be a message that counts as sent and never went.
#[tokio::test]
async fn equal_words_of_two_presses_are_two_tasks() {
    let p = Place::new();
    let _engine = p.start("20");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let long = "x".repeat(101);
    // The last ones are an older window, and numbers that can't count.
    let numbers = [
        Some("one"),
        Some("two"),
        None,
        None,
        Some(""),
        Some(""),
        Some(&*long),
        Some(&*long),
    ];
    let mut ids = std::collections::BTreeSet::new();
    for number in numbers {
        let call = with(start_call(&project, "fix it", Setting::AskMe), number);
        let task = started(w.ask(call).await);
        w.allow_all(&task.id, TaskState::Ready).await;
        assert_eq!(got(&p, &task.id).await, 1);
        ids.insert(task.id);
    }
    assert_eq!(ids.len(), 8);
    assert_eq!(all(&p).await.len(), 8);
}

#[tokio::test]
async fn a_schedule_that_comes_again_after_its_time_is_the_same_one() {
    let p = Place::new();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let call = Call::TaskSchedule {
        subagent_model: None,
        project: project.id.clone(),
        text: "later".into(),
        files: vec![],
        agent: AgentKind::Fake,
        model: None,
        effort: None,
        setting: Setting::AskMe,
        at: crate::time::millis(&crate::time::after(3_000)).unwrap(),
        works: Some(WorksIn::Copy),
        after_plan: None,
        account: Some(String::new()),
        send: Some("one".into()),
        from: None,
    };
    let task = started(w.ask(call.clone()).await);
    assert_eq!(started(w.ask(call.clone()).await).id, task.id);
    sleep(Duration::from_millis(3_500)).await;
    assert_eq!(started(w.ask(call).await).id, task.id);
    assert_eq!(all(&p).await.len(), 1);
}

#[tokio::test]
async fn a_start_on_another_computer_that_comes_again_is_the_same_one() {
    let p = Place::new();
    let _engine = p.start("50");
    let mut w = p.window().await;
    // Only a name in the list: nothing connects to it, and the test agent plays here.
    let add = Call::ComputerAdd {
        kind: SpotKind::Ssh,
        name: "Studio".into(),
        address: "me@studio.invalid".into(),
    };
    let Ok(Reply::Computers { computers }) = w.ask(add).await else {
        panic!("no list")
    };
    let call = Call::TaskStartAt {
        on: computers.all[0].id.clone(),
        folder: "/home/me/work".into(),
        text: "what do you know?".into(),
        files: vec![],
        agent: AgentKind::Claude,
        model: None,
        effort: None,
        setting: Setting::AskMe,
        account: None,
        send: Some("one".into()),
    };
    let task = started(w.ask(call.clone()).await);
    assert_eq!(started(w.ask(call).await).id, task.id);
    assert_eq!(all(&p).await.len(), 1);
}

#[tokio::test]
async fn a_branch_does_not_take_the_number_along() {
    let p = Place::new();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let call = press(&project, "fix it", "one");
    let task = started(w.ask(call.clone()).await);
    w.allow_all(&task.id, TaskState::Ready).await;
    let branch = Call::TaskBranch {
        task: task.id.clone(),
        upto: None,
    };
    let branch = started(w.ask(branch).await);
    assert_eq!(branch.send, None);
    assert_eq!(started(w.ask(call).await).id, task.id);
}

/// A pretend Savrion that ends at exactly this place in the engine: see `once::end_at`.
fn ends(p: &Place, place: &str) -> Engine {
    let mut c = p.command("20", &["--fake"]);
    Engine(c.env("SAVRION_FAKE_END", place).spawn().unwrap())
}

/// Asks, and the engine ends before it answers.
async fn asks_and_it_ends(p: &Place, place: &str, call: Call) {
    let mut engine = ends(p, place);
    let mut w = p.window().await;
    assert!(w.try_ask(call).await.is_none(), "{place}: it answered");
    let end = engine.0.wait().unwrap();
    assert_eq!(end.code(), Some(9), "{place}: it ended somewhere else");
}

#[tokio::test]
async fn a_start_that_was_cut_off_just_before_or_after_its_save_is_one_task() {
    for (place, saved) in [
        ("before a start is saved", 0),
        ("after a start is saved", 1),
    ] {
        let p = Place::new();
        let engine = p.start("20");
        let project = p.window().await.add_project(&p.project()).await;
        drop(engine);
        let call = press(&project, "fix it", "one");
        asks_and_it_ends(&p, place, call.clone()).await;

        let _engine = p.start("20");
        let mut w = p.window().await;
        assert_eq!(w.tasks.len(), saved, "{place}");
        let task = started(w.ask(call).await);
        assert_eq!(all(&p).await.len(), 1, "{place}");
        if saved == 0 {
            w.allow_all(&task.id, TaskState::Ready).await;
            assert_eq!(got(&p, &task.id).await, 1, "{place}");
        }
    }
}

// ---------- messages in a chat

fn say(task: &Id, text: &str, number: Option<&str>) -> Call {
    let mut call = send_call(task, text, When::AfterStep);
    if let Call::TaskSend { send, .. } = &mut call {
        *send = number.map(Into::into);
    }
    call
}

/// How often these words were read, came back to the box, or wait.
async fn times(p: &Place, task: &Id, text: &str) -> (usize, usize, usize) {
    let mut w = p.window().await;
    let chat = w.chat(task).await;
    let read = chat
        .iter()
        .filter(|e| matches!(&e.body, Body::User { text: t, .. } if t == text));
    let back = chat
        .iter()
        .filter(|e| matches!(&e.body, Body::Unsent { text: t, .. } if t == text));
    let waits = w.task(task).queue.iter().filter(|q| q.text == text);
    (read.count(), back.count(), waits.count())
}

/// A task whose first message is done.
async fn ready(p: &Place, w: &mut Window) -> Id {
    let project = w.add_project(&p.project()).await;
    let task = w.start_task(&project, "fix it", Setting::AskMe).await;
    w.allow_all(&task, TaskState::Ready).await;
    task
}

#[tokio::test]
async fn the_same_message_again_is_sent_once() {
    let p = Place::new();
    let engine = p.start("20");
    let (mut w, mut other) = (p.window().await, p.window().await);
    let task = ready(&p, &mut w).await;
    let number = crate::time::new_id();
    let call = say(&task, "and this", Some(&number));
    // From two windows at the same moment, and later again.
    w.send(1000, call.clone()).await;
    other.send(1000, call.clone()).await;
    for w in [&mut w, &mut other] {
        w.until("the reply", |w| w.replies.contains_key(&1000))
            .await;
        assert!(w.replies.remove(&1000).unwrap().is_ok());
    }
    w.until("the message in the chat", |w| {
        w.events
            .iter()
            .any(|e| matches!(&e.body, Body::User { id, .. } if *id == number))
    })
    .await;
    w.ask(call.clone()).await.unwrap();
    w.allow_all(&task, TaskState::Ready).await;
    w.ask(call.clone()).await.unwrap();
    assert_eq!(times(&p, &task, "and this").await, (1, 0, 0));
    drop((w, other, engine));

    let _engine = p.start("20");
    let mut w = p.window().await;
    w.ask(call).await.unwrap();
    let no = w.ask(say(&task, "other", Some(&number))).await.unwrap_err();
    assert!(no.text.contains("other words"), "{no:?}");
    sleep(Duration::from_millis(500)).await;
    assert_eq!(times(&p, &task, "and this").await, (1, 0, 0));
    assert_eq!(times(&p, &task, "other").await, (0, 0, 0));
}

#[tokio::test]
async fn a_message_that_was_cut_off_is_never_sent_twice() {
    for place in [
        "before a message is saved",
        "after a message is saved",
        "after a message is read",
    ] {
        let p = Place::new();
        let engine = p.start("20");
        let mut w = p.window().await;
        let task = ready(&p, &mut w).await;
        drop((w, engine));
        let call = say(&task, "and this", Some(&crate::time::new_id()));
        // Read comes well after the answer.
        if place == "after a message is read" {
            let mut engine = ends(&p, place);
            let mut w = p.window().await;
            w.send(1000, call.clone()).await;
            while w.hear().await {}
            assert_eq!(engine.0.wait().unwrap().code(), Some(9));
        } else {
            asks_and_it_ends(&p, place, call.clone()).await;
        }

        let _engine = p.start("20");
        let mut w = p.window().await;
        let again = w.ask(call.clone()).await;
        match place {
            // It never was there, or it lay still there. Now it goes.
            "before a message is saved" | "after a message is saved" => {
                again.unwrap();
                w.until("it works", |w| w.task(&task).state != TaskState::Ready)
                    .await;
                w.allow_all(&task, TaskState::Ready).await;
                assert_eq!(times(&p, &task, "and this").await, (1, 0, 0), "{place}");
            }
            _ => {
                again.unwrap();
                assert_eq!(times(&p, &task, "and this").await, (1, 0, 0), "{place}");
            }
        }
        let _ = w.ask(call).await;
        sleep(Duration::from_millis(500)).await;
        let (read, back, waits) = times(&p, &task, "and this").await;
        assert_eq!(read + back + waits, 1, "{place}");
    }
}

/// The agent has it, and Savrion was cut off before it heard that. It can't know, so the words go back to the user and nothing
/// goes by itself.
#[tokio::test]
async fn a_message_that_the_agent_just_got_is_not_sent_again() {
    let p = Place::new();
    let engine = p.start("20");
    let mut w = p.window().await;
    let task = ready(&p, &mut w).await;
    drop((w, engine));
    let mut engine = ends(&p, "after the agent got a message");
    let mut w = p.window().await;
    let call = say(&task, "and this", Some(&crate::time::new_id()));
    w.send(1000, call.clone()).await;
    while w.hear().await {}
    assert_eq!(engine.0.wait().unwrap().code(), Some(9));

    let _engine = p.start("20");
    let mut w = p.window().await;
    let no = w.ask(call).await.unwrap_err();
    assert!(no.text.contains("back to the message box"), "{no:?}");
    sleep(Duration::from_millis(500)).await;
    assert_eq!(times(&p, &task, "and this").await, (0, 1, 0));
}

/// How long the engine takes to answer Send in a chat of 5,000 messages, just after a start and later, when the newest ones are
/// of now and of yesterday. `SAVRION_TEST_ENGINE` gives another engine to compare with.
#[tokio::test]
#[ignore = "measures"]
async fn how_long_send_takes_in_a_long_chat() {
    let words = "The retry waits a little longer each time, so that the bank isn't asked twice. "
        .repeat(25);
    for (what, ago) in [("now", 0), ("yesterday", 86_400_000)] {
        let p = Place::new();
        let engine = p.start("1");
        let mut w = p.window().await;
        let task = ready(&p, &mut w).await;
        let (chat, mut seq) = (w.task(&task).chat.clone(), 0);
        drop((w, engine));
        let file = p.data().join("chats").join(&chat).join("events.jsonl");
        let mut all = std::fs::read_to_string(&file).unwrap();
        let lines: Vec<serde_json::Value> = all
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        let of = |kind: &str| lines.iter().find(|l| l["type"] == kind).unwrap().clone();
        for l in &lines {
            seq = seq.max(l["seq"].as_u64().unwrap());
        }
        let both = [of("message.user"), of("message.agent")];
        for n in 0..5000 {
            let mut one = both[n % 2].clone();
            seq += 1;
            one["seq"] = seq.into();
            // The last 400 are of the last minutes, like the steps of an agent that worked just now.
            one["at"] = crate::time::ago(if n < 4600 { 86_400_000 } else { ago }).into();
            one["data"]["id"] = format!("old {n}").into();
            one["data"]["text"] = format!("{n} {words}").into();
            all += &format!("{one}\n");
        }
        std::fs::write(&file, all).unwrap();

        let (mut first, mut later) = (vec![], vec![]);
        for _ in 0..8 {
            let _engine = p.start("1");
            let mut w = p.window().await;
            // The engine first checks the chats. That isn't what is measured.
            sleep(Duration::from_millis(1500)).await;
            for n in 0..6 {
                let call = say(&task, "go on", Some(&crate::time::new_id()));
                let began = std::time::Instant::now();
                w.ask(call).await.unwrap();
                let took = began.elapsed().as_secs_f64() * 1000.0;
                if n == 0 {
                    first.push(took)
                } else {
                    later.push(took)
                }
                w.until("it works", |w| w.task(&task).state != TaskState::Ready)
                    .await;
                w.allow_all(&task, TaskState::Ready).await;
            }
        }
        for (when, all) in [("first after a start", &mut first), ("later", &mut later)] {
            all.sort_by(f64::total_cmp);
            println!(
                "newest of {what}, {when}: {} times, shortest {:.1} ms, middle {:.1} ms, longest {:.1} ms",
                all.len(),
                all[0],
                all[all.len() / 2],
                all[all.len() - 1]
            );
        }
    }
}

/// It waited for the agent, and Savrion was cut off. Its words are in the box again, so the number doesn't send them too.
#[tokio::test]
async fn a_message_that_went_back_to_the_box_is_not_sent_again() {
    let p = Place::new();
    let mut engine = ends(&p, "after a message is saved");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let task = w.start_task(&project, "fix it", Setting::AskMe).await;
    w.state(&task, TaskState::Question).await;
    let call = say(&task, "and this", Some(&crate::time::new_id()));
    assert!(w.try_ask(call.clone()).await.is_none(), "it answered");
    assert_eq!(engine.0.wait().unwrap().code(), Some(9));

    let _engine = p.start("20");
    let mut w = p.window().await;
    for _ in 0..2 {
        let no = w.ask(call.clone()).await.unwrap_err();
        assert!(no.text.contains("back to the message box"), "{no:?}");
    }
    assert_eq!(times(&p, &task, "and this").await, (0, 1, 0));
}

/// The agent of the version that is open never got it, so it doesn't count as sent there.
#[tokio::test]
async fn a_message_in_a_version_you_left_does_not_count_as_sent() {
    let p = Place::new();
    let engine = p.start("20");
    let mut w = p.window().await;
    let task = ready(&p, &mut w).await;
    let call = say(&task, "and this", Some(&crate::time::new_id()));
    w.ask(call.clone()).await.unwrap();
    w.until("the message in the chat", |w| {
        w.events
            .iter()
            .any(|e| matches!(&e.body, Body::User { text, .. } if text == "and this"))
    })
    .await;
    w.allow_all(&task, TaskState::Ready).await;
    crate::back::back(&mut w, &task, "and this", false).await;
    let no = w.ask(call.clone()).await.unwrap_err();
    assert!(no.text.contains("earlier version"), "{no:?}");
    assert_eq!(times(&p, &task, "and this").await, (0, 0, 0));
    drop((w, engine));

    let _engine = p.start("20");
    let mut w = p.window().await;
    let no = w.ask(call.clone()).await.unwrap_err();
    assert!(no.text.contains("earlier version"), "{no:?}");
    // Back in that version it's simply there.
    let kept = w.task(&task).kept[0].id.clone();
    crate::back::bring(&mut w, &task, &kept).await;
    w.ask(call).await.unwrap();
    sleep(Duration::from_millis(500)).await;
    assert_eq!(times(&p, &task, "and this").await, (1, 0, 0));
    // The same words with a number of their own go.
    crate::back::back(&mut w, &task, "and this", false).await;
    let new = crate::time::new_id();
    w.ask(say(&task, "and this", Some(&new))).await.unwrap();
    w.until("the message in the chat", |w| {
        w.events
            .iter()
            .any(|e| matches!(&e.body, Body::User { id, .. } if *id == new))
    })
    .await;
    w.allow_all(&task, TaskState::Ready).await;
    assert_eq!(times(&p, &task, "and this").await, (1, 0, 0));
}

#[tokio::test]
async fn a_version_that_cant_be_read_stops_no_new_message() {
    let p = Place::new();
    let engine = p.start("20");
    let mut w = p.window().await;
    let task = ready(&p, &mut w).await;
    w.ask(say(&task, "and this", Some(&crate::time::new_id())))
        .await
        .unwrap();
    w.until("the message in the chat", |w| {
        w.events
            .iter()
            .any(|e| matches!(&e.body, Body::User { text, .. } if text == "and this"))
    })
    .await;
    w.allow_all(&task, TaskState::Ready).await;
    crate::back::back(&mut w, &task, "and this", false).await;
    let kept = w.task(&task).kept[0].id.clone();
    drop((w, engine));
    // A folder with that name can't be read as a file on any system.
    let file = p.data().join("chats").join(&kept).join("events.jsonl");
    std::fs::remove_file(&file).unwrap();
    std::fs::create_dir(&file).unwrap();

    let _engine = p.start("20");
    let mut w = p.window().await;
    let new = crate::time::new_id();
    w.ask(say(&task, "something new", Some(&new)))
        .await
        .unwrap();
    w.until("the message in the chat", |w| {
        w.events
            .iter()
            .any(|e| matches!(&e.body, Body::User { id, .. } if *id == new))
    })
    .await;
    w.allow_all(&task, TaskState::Ready).await;
    assert_eq!(times(&p, &task, "something new").await, (1, 0, 0));
}

/// The worst fault would be a message that counts as sent and never went.
#[tokio::test]
async fn equal_words_of_two_presses_are_two_messages() {
    let p = Place::new();
    let _engine = p.start("20");
    let mut w = p.window().await;
    let task = ready(&p, &mut w).await;
    let (one, two) = (crate::time::new_id(), crate::time::new_id());
    // The last ones are an older window, and numbers that can't count.
    let numbers = [Some(&*one), Some(&*two), None, None, Some("x"), Some("x")];
    for (n, number) in numbers.into_iter().enumerate() {
        w.ask(say(&task, "again", number)).await.unwrap();
        w.until("it works", |w| w.task(&task).state != TaskState::Ready)
            .await;
        w.allow_all(&task, TaskState::Ready).await;
        assert_eq!(times(&p, &task, "again").await, (n + 1, 0, 0));
    }
}

#[tokio::test]
async fn a_message_you_took_back_does_not_come_again() {
    let p = Place::new();
    let engine = p.start("400");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let task = w.start_task(&project, "fix it", Setting::AskMe).await;
    w.state(&task, TaskState::Question).await;
    let (number, undone) = (crate::time::new_id(), crate::time::new_id());
    let mut call = say(&task, "and this", Some(&number));
    let mut kept = say(&task, "this stays", Some(&undone));
    for call in [&mut call, &mut kept] {
        if let Call::TaskSend { when, .. } = call {
            *when = When::WhenDone;
        }
        w.ask(call.clone()).await.unwrap();
        w.ask(call.clone()).await.unwrap();
    }
    assert_eq!(times(&p, &task, "and this").await, (0, 0, 1));
    for queued in [&number, &undone] {
        let back = Call::TaskUnqueue {
            task: task.clone(),
            queued: queued.clone(),
        };
        w.ask(back).await.unwrap();
    }
    let undo = Call::QueueBack {
        task: task.clone(),
        queued: undone.clone(),
    };
    w.ask(undo).await.unwrap();
    w.ask(kept).await.unwrap();
    assert_eq!(times(&p, &task, "this stays").await, (0, 0, 1));
    let no = w.ask(call.clone()).await.unwrap_err();
    assert!(no.text.contains("took this message back"), "{no:?}");
    drop((w, engine));

    let _engine = p.start("50");
    let mut w = p.window().await;
    let no = w.ask(call).await.unwrap_err();
    assert!(no.text.contains("took this message back"), "{no:?}");
    assert_eq!(times(&p, &task, "and this").await, (0, 0, 0));
}

/// The chat and the list don't have the value, and the window still has it.
#[tokio::test]
async fn a_message_with_a_secret_is_known_again() {
    let p = Place::new();
    std::fs::write(p.project().join(".env"), "API_KEY=pretend-456\n").unwrap();
    let engine = p.start("20");
    let mut w = p.window().await;
    let task = ready(&p, &mut w).await;
    let call = say(&task, "use pretend-456", Some(&crate::time::new_id()));
    w.ask(call.clone()).await.unwrap();
    w.until("it works", |w| w.task(&task).state != TaskState::Ready)
        .await;
    w.allow_all(&task, TaskState::Ready).await;
    w.ask(call.clone()).await.unwrap();
    drop((w, engine));
    let _engine = p.start("20");
    let mut w = p.window().await;
    w.ask(call).await.unwrap();
    assert_eq!(got(&p, &task).await, 2);
}

// A mandatory Windows file lock makes the save fail, as on a full disk.
#[cfg(windows)]
#[tokio::test]
async fn a_message_that_could_not_be_saved_counts_as_new() {
    let p = Place::new();
    let _engine = p.start("20");
    let mut w = p.window().await;
    let task = ready(&p, &mut w).await;
    let call = say(&task, "and this", Some(&crate::time::new_id()));
    let list = std::fs::File::open(p.data().join("list.jsonl")).unwrap();
    list.lock().unwrap();
    assert!(w.ask(call.clone()).await.is_err());
    drop(list);
    w.ask(call.clone()).await.unwrap();
    w.ask(call).await.unwrap();
    // It can still be ready from the message before.
    w.until("it works", |w| w.task(&task).state != TaskState::Ready)
        .await;
    w.allow_all(&task, TaskState::Ready).await;
    assert_eq!(times(&p, &task, "and this").await, (1, 0, 0));
}

/// `SAVRION_OLDER_ENGINE` is the engine of an older version. An update can come between the press and the answer, and the
/// older one can open the data again.
#[tokio::test]
#[ignore = "needs the engine of an older version"]
async fn an_update_in_the_middle_starts_nothing_twice() {
    let older = std::env::var("SAVRION_OLDER_ENGINE").unwrap();
    let p = Place::new();
    let old = |p: &Place| {
        let env = p.command("50", &["--fake"]);
        let mut c = crate::hidden::command(&older);
        c.args(env.get_args());
        for (name, value) in env.get_envs() {
            match value {
                Some(value) => c.env(name, value),
                None => c.env_remove(name),
            };
        }
        c.stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        Engine(c.spawn().unwrap())
    };
    let engine = old(&p);
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let first = started(w.ask(press(&project, "fix it", "one")).await);
    w.allow_all(&first.id, TaskState::Ready).await;
    drop((w, engine));

    let engine = p.start("50");
    let mut w = p.window().await;
    let call = press(&project, "fix it", "one");
    assert_eq!(started(w.ask(call.clone()).await).id, first.id);
    let second = started(w.ask(press(&project, "and this", "two")).await);
    w.allow_all(&second.id, TaskState::Ready).await;
    assert_eq!(all(&p).await.len(), 2);
    assert!(w.once, "a window can't see that this engine knows numbers");
    let more = say(&second.id, "and more", Some(&crate::time::new_id()));
    w.ask(more.clone()).await.unwrap();
    w.until("it works", |w| w.task(&second.id).state != TaskState::Ready)
        .await;
    w.allow_all(&second.id, TaskState::Ready).await;
    drop((w, engine));

    let engine = old(&p);
    let mut w = p.window().await;
    assert!(!w.once, "an older engine can't know numbers");
    assert_eq!(w.task(&second.id).send.as_deref(), Some("two"));
    assert_eq!(w.tasks.len(), 2);
    // It writes this task down in its own way.
    let name = Call::TaskSet {
        task: second.id.clone(),
        title: Some("Another name".into()),
        setting: None,
        model: None,
        effort: None,
    };
    w.ask(name).await.unwrap();
    drop((w, engine));

    let _engine = p.start("50");
    let mut w = p.window().await;
    assert_eq!(started(w.ask(call).await).id, first.id);
    let again = started(w.ask(press(&project, "and this", "two")).await);
    assert_eq!(again.id, second.id);
    assert_eq!(all(&p).await.len(), 2);
    w.ask(more).await.unwrap();
    sleep(Duration::from_millis(500)).await;
    assert_eq!(times(&p, &second.id, "and more").await, (1, 0, 0));
}
