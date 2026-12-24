//! One press of Send starts one task, however often the window asks: twice at the same moment, after a crash, after a full
//! disk. And two presses start two, also with the same words.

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
    drop((w, engine));

    let engine = old(&p);
    let mut w = p.window().await;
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
}
