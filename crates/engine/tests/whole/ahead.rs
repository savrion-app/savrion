//! The agent of a chat starts while the user types, and Send finds it ready.

use crate::window::*;
use protocol::*;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use tokio::time::sleep;

fn list(p: &Place) -> PathBuf {
    p.data().with_file_name("starts.txt")
}

/// `slow`: how long the pretend agent needs to start. `rest`: how long it stays without anything to do. In milliseconds.
fn start(p: &Place, slow: u32, rest: u32) -> Engine {
    let mut c = p.command("50", &["--fake"]);
    c.env("SAVRION_FAKE_STARTS", list(p))
        .env("SAVRION_FAKE_START", slow.to_string())
        .env("SAVRION_FAKE_SLEEP", rest.to_string());
    Engine(c.spawn().unwrap())
}

/// How many agents started and ended until now.
fn seen(p: &Place) -> (usize, usize) {
    let all = std::fs::read_to_string(list(p)).unwrap_or_default();
    let n = |what| all.lines().filter(|l| *l == what).count();
    (n("start"), n("end"))
}

async fn until(p: &Place, wanted: (usize, usize)) {
    let began = Instant::now();
    while seen(p) != wanted {
        let at = seen(p);
        assert!(
            began.elapsed() < Duration::from_secs(20),
            "{at:?}, not {wanted:?}"
        );
        sleep(Duration::from_millis(20)).await;
    }
}

async fn types(w: &mut Window, task: &Id) {
    let warm = Call::TaskWarm { task: task.clone() };
    assert!(matches!(w.ask(warm).await, Ok(Reply::Done)));
}

/// A task that is ready and whose agent was closed.
async fn asleep(p: &Place, w: &mut Window, works: WorksIn) -> Id {
    let project = w.add_project(&p.project()).await;
    let before = seen(p);
    let mut call = start_call(&project, "fix it", Setting::OnItsOwn);
    if let Call::TaskStart { works: at, .. } = &mut call {
        *at = Some(works);
    }
    let Ok(Reply::Task { task }) = w.ask(call).await else {
        panic!()
    };
    w.until("the end", |w| rests(w, &task.id)).await;
    until(p, (before.0 + 1, before.1 + 1)).await;
    task.id
}

fn rests(w: &Window, task: &Id) -> bool {
    let done = [TaskState::Ready, TaskState::Answered, TaskState::Done];
    w.tasks.get(task).is_some_and(|t| done.contains(&t.state))
}

fn turns(w: &Window, task: &Id) -> usize {
    let done = |e: &&Event| e.task == *task && matches!(e.body, Body::TurnDone { .. });
    w.events.iter().filter(done).count()
}

/// How long it took from Send until its first word or step.
async fn send(w: &mut Window, task: &Id, text: &str) -> Duration {
    let (began, was, turns_were) = (Instant::now(), w.events.len(), turns(w, task));
    w.ask(send_call(task, text, When::AfterStep)).await.unwrap();
    w.until("the first word", |w| {
        w.events[was..]
            .iter()
            .any(|e| matches!(e.body, Body::Agent { .. } | Body::StepStarted { .. }))
    })
    .await;
    let took = began.elapsed();
    w.until("the end of the turn", |w| {
        turns(w, task) > turns_were && rests(w, task)
    })
    .await;
    took
}

#[tokio::test]
async fn typing_starts_the_agent_once_and_send_finds_it() {
    for works in [WorksIn::Copy, WorksIn::Folder] {
        let p = Place::new();
        let _engine = start(&p, 300, 2500);
        let mut w = p.window().await;
        let task = asleep(&p, &mut w, works).await;

        // Opening it starts nothing.
        let chat = w.chat(&task).await;
        sleep(Duration::from_millis(300)).await;
        assert_eq!(seen(&p), (1, 1));

        let before = w.task(&task).clone();
        for _ in 0..5 {
            types(&mut w, &task).await;
        }
        sleep(Duration::from_millis(800)).await;
        types(&mut w, &task).await;
        assert_eq!(seen(&p), (2, 1), "one, however much is typed");
        assert_eq!(w.chat(&task).await, chat, "nothing is said about it");
        let now = Task {
            // Looking at the folder has nothing to do with this.
            head: before.head.clone(),
            behind: before.behind,
            ..w.task(&task).clone()
        };
        assert_eq!(now, before, "and nothing shows it");

        send(&mut w, &task, "append src/cart.js").await;
        assert_eq!(seen(&p), (2, 1), "the same one answered");
        until(&p, (2, 2)).await;

        // Nothing is sent: it goes, as always.
        types(&mut w, &task).await;
        until(&p, (3, 2)).await;
        until(&p, (3, 3)).await;
        assert_eq!(w.task(&task).problem, None);
    }
}

#[tokio::test]
async fn a_message_during_the_start_waits_for_that_same_agent() {
    let p = Place::new();
    let _engine = start(&p, 800, 2500);
    let mut w = p.window().await;
    let task = asleep(&p, &mut w, WorksIn::Copy).await;
    types(&mut w, &task).await;
    send(&mut w, &task, "append src/cart.js").await;
    assert_eq!(seen(&p).0, 2);
}

#[tokio::test]
async fn an_agent_that_cant_start_says_so_only_after_send() {
    let p = Place::new();
    let _engine = start(&p, 100, 2500);
    let mut w = p.window().await;
    let task = asleep(&p, &mut w, WorksIn::Copy).await;
    let broken = PathBuf::from(format!("{}.broken", list(&p).display()));
    std::fs::write(&broken, "").unwrap();
    let chat = w.chat(&task).await;
    types(&mut w, &task).await;
    until(&p, (2, 2)).await;
    sleep(Duration::from_millis(200)).await;
    // Not again and again.
    types(&mut w, &task).await;
    sleep(Duration::from_millis(300)).await;
    assert_eq!(seen(&p), (2, 2));
    assert!(rests(&w, &task) && w.task(&task).problem.is_none());
    assert_eq!(w.chat(&task).await, chat);

    // As without typing first.
    w.ask(send_call(&task, "append src/cart.js", When::AfterStep))
        .await
        .unwrap();
    w.state(&task, TaskState::Failed).await;
    assert!(w.task(&task).problem.is_some());
    let tried = seen(&p);
    // One with a problem doesn't start before the message.
    types(&mut w, &task).await;
    sleep(Duration::from_millis(300)).await;
    // One that dies during the look at the files is tried again, so the number isn't always the same.
    assert!(tried.0 > 2 && seen(&p) == tried, "{tried:?}");
    std::fs::remove_file(&broken).unwrap();
    send(&mut w, &task, "append src/cart.js").await;
    assert_eq!(seen(&p).0, tried.0 + 1);
}

#[tokio::test]
async fn it_starts_with_what_the_user_chose_last_and_ends_with_the_task() {
    let p = Place::new();
    let _engine = start(&p, 700, 60_000);
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let task = w.start_task(&project, "fix it", Setting::OnItsOwn).await;
    w.until("the end", |w| rests(w, &task)).await;
    // Closes the first one.
    let stop = Call::TaskStop { task: task.clone() };
    w.ask(stop).await.unwrap();
    until(&p, (1, 1)).await;

    types(&mut w, &task).await;
    until(&p, (2, 1)).await;
    let set = Call::TaskSet {
        task: task.clone(),
        title: None,
        setting: Some(Setting::AskMe),
        model: None,
        effort: None,
    };
    w.ask(set).await.unwrap();
    w.ask(send_call(&task, "append src/cart.js", When::AfterStep))
        .await
        .unwrap();
    w.state(&task, TaskState::Question).await;
    assert_eq!(seen(&p), (2, 1));
    w.allow_all(&task, TaskState::Ready).await;
    w.ask(Call::TaskStop { task: task.clone() }).await.unwrap();
    until(&p, (2, 2)).await;

    // Deleted while it starts: nothing is left.
    types(&mut w, &task).await;
    until(&p, (3, 2)).await;
    w.ask(Call::TaskDelete { task: task.clone() })
        .await
        .unwrap();
    until(&p, (3, 3)).await;
}

#[tokio::test]
async fn nothing_starts_for_a_chat_that_waits_or_is_put_away() {
    let p = Place::new();
    let _engine = start(&p, 0, 400);
    let mut w = p.window().await;
    let task = asleep(&p, &mut w, WorksIn::Copy).await;
    let t = || task.clone();
    async fn quiet(p: &Place, w: &mut Window, task: &Id, why: &str) {
        let before = seen(p);
        types(w, task).await;
        sleep(Duration::from_millis(250)).await;
        assert_eq!(seen(p), before, "{why}");
    }
    let archive = |archived| Call::TaskArchive {
        task: t(),
        archived,
    };
    w.ask(archive(true)).await.unwrap();
    quiet(&p, &mut w, &task, "archived").await;
    w.ask(archive(false)).await.unwrap();

    let later = |later| Call::TaskLater { task: t(), later };
    w.ask(later(Some(LaterUntil::default()))).await.unwrap();
    quiet(&p, &mut w, &task, "put away").await;
    w.ask(later(None)).await.unwrap();

    let mut held = send_call(&task, "tomorrow", When::AfterStep);
    if let Call::TaskSend { until, .. } = &mut held {
        *until = Some("2999-01-01T00:00:00.000Z".into());
    }
    w.ask(held).await.unwrap();
    w.until("the held message", |w| w.task(&task).queue.len() == 1)
        .await;
    quiet(&p, &mut w, &task, "a message waits").await;
    let queued = w.task(&task).queue[0].id.clone();
    let unqueue = Call::TaskUnqueue { task: t(), queued };
    w.ask(unqueue).await.unwrap();

    let money = Cap {
        id: Id::new(),
        agent: None,
        unit: CapUnit::Money,
        per: CapPer::Day,
        limit: None,
        amount: 5.0,
        used: None,
        more: 0.0,
    };
    w.ask(Call::CapSet { cap: money }).await.unwrap();
    w.until("the limit", |w| !w.caps.is_empty()).await;
    quiet(&p, &mut w, &task, "money is counted").await;
    let id = w.caps[0].id.clone();
    w.ask(Call::CapRemove { id }).await.unwrap();

    let seen_now = w.seen(&task).await;
    let merge = Call::TaskMerge {
        task: t(),
        seen: seen_now,
        message: Some("Fix".into()),
    };
    w.ask(merge).await.unwrap();
    w.state(&task, TaskState::Merging).await;
    quiet(&p, &mut w, &task, "it's being merged").await;
    w.ask(Call::TaskMergeUndo { task: t() }).await.unwrap();
    w.state(&task, TaskState::Ready).await;

    // Now nothing is in the way.
    types(&mut w, &task).await;
    until(&p, (2, 1)).await;
    until(&p, (2, 2)).await;
    w.ask(Call::TaskDelete { task: t() }).await.unwrap();
    quiet(&p, &mut w, &task, "deleted").await;
}

/// Not a test of the code: it says what typing saves, with an agent that needs 3 seconds.
#[tokio::test]
#[ignore = "only measures"]
async fn how_long_until_the_first_word() {
    for (slow, works) in [
        (3000, WorksIn::Copy),
        (3000, WorksIn::Folder),
        (0, WorksIn::Copy),
        (0, WorksIn::Folder),
    ] {
        let p = Place::new();
        let _engine = start(&p, slow, 5000);
        let mut w = p.window().await;
        let task = asleep(&p, &mut w, works).await;
        let cold = send(&mut w, &task, "append src/cart.js").await;
        let n = seen(&p).0;
        until(&p, (n, n)).await;
        types(&mut w, &task).await;
        sleep(Duration::from_millis(3300)).await;
        let warm = send(&mut w, &task, "append src/cart.js").await;
        until(&p, (n + 1, n + 1)).await;
        println!("{slow} ms, {works:?}: {cold:?} without typing first, {warm:?} with it");
    }
}
