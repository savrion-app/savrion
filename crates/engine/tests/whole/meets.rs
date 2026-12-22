//! Features that were made apart, where they meet: a task somewhere else, an update of an agent, and what an agent is asked
//! beside a chat.

use crate::window::*;
use protocol::*;
use std::time::Duration;
use tokio::time::sleep;

#[tokio::test]
async fn beside_a_task_somewhere_else_no_agent_starts_here() {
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
    let start = Call::TaskStartAt {
        on: computers.all[0].id.clone(),
        folder: "/home/me/work".into(),
        text: "what do you know?".into(),
        files: vec![],
        agent: AgentKind::Claude,
        model: None,
        effort: None,
        setting: Setting::AskMe,
        account: None,
        send: None,
    };
    let task = match w.ask(start).await {
        Ok(Reply::Task { task }) => task.id,
        other => panic!("{other:?}"),
    };
    w.until("the answer", |w| {
        let done = |e: &Event| matches!(e.body, Body::TurnDone { .. });
        w.events.iter().any(done)
    })
    .await;
    let calls = [
        Call::AsideAsk {
            id: "one".into(),
            task: task.clone(),
            text: "why?".into(),
            before: vec![],
        },
        Call::TaskReview {
            task: task.clone(),
            agent: AgentKind::Codex,
            model: None,
        },
        Call::TaskCommitWrite {
            task: task.clone(),
            leave: vec![],
        },
        // The window doesn't show these there, and a file made here would never reach that computer.
        Call::TaskMake {
            task: task.clone(),
            path: "notes.txt".into(),
            folder: false,
        },
    ];
    for call in calls {
        let no = w.ask(call).await.unwrap_err();
        assert!(no.text.contains("somewhere else"), "{no:?}");
    }
}

#[tokio::test]
async fn an_agent_isnt_updated_while_it_answers_on_the_side() {
    let line = "echo 9.9.9>updated";
    let update = || Call::AgentUpdate {
        agent: AgentKind::Claude,
        command: line.into(),
    };
    let p = Place::new();
    let engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let mut call = start_call(&project, "fix it", Setting::OnItsOwn);
    if let Call::TaskStart { agent, .. } = &mut call {
        *agent = AgentKind::Claude;
    }
    let task = match w.ask(call).await {
        Ok(Reply::Task { task }) => task.id,
        other => panic!("{other:?}"),
    };
    w.state(&task, TaskState::Ready).await;
    drop((w, engine));

    // Slow from here on, so that it surely still answers.
    let mut c = p.command("0.05", &["--fake"]);
    let _engine = Engine(c.env("SAVRION_FAKE_OLD", line).spawn().unwrap());
    let mut w = p.window().await;
    w.ask(Call::AgentsCheck {}).await.unwrap();
    let ask = Call::AsideAsk {
        id: "one".into(),
        task,
        text: "fix it".into(),
        before: vec![],
    };
    w.send(900, ask).await;
    sleep(Duration::from_millis(600)).await;
    let no = w.ask(update()).await.unwrap_err();
    assert!(no.text.contains("still works on"), "{no:?}");
    assert!(!p.data().join("updated").exists());

    w.ask(Call::AsideStop { id: "one".into() }).await.unwrap();
    w.until("the end", |w| w.replies.contains_key(&900)).await;
    let done = w.ask(update()).await;
    assert!(
        matches!(&done, Ok(Reply::AgentUpdated { ended: None, after: Some(v), .. }) if v == "9.9.9"),
        "{done:?}"
    );
}

/// A model of OpenRouter is only reached through this computer, with a connection of the user. Nothing is connected here, so
/// whatever starts an agent with it has to say that, and never start it as if the model were its own.
#[tokio::test]
async fn a_model_of_openrouter_goes_its_own_way_beside_a_chat_too() {
    let p = Place::new();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let mut call = start_call(&project, "fix it", Setting::OnItsOwn);
    if let Call::TaskStart { works, .. } = &mut call {
        *works = Some(WorksIn::Folder);
    }
    let task = match w.ask(call).await {
        Ok(Reply::Task { task }) => task.id,
        other => panic!("{other:?}"),
    };
    w.state(&task, TaskState::Done).await;
    let far = "openrouter:some/model".to_string();
    w.ask(Call::TaskSet {
        task: task.clone(),
        title: None,
        setting: None,
        model: Some(far.clone()),
        effort: None,
    })
    .await
    .unwrap();
    for call in [
        Call::AsideAsk {
            id: "one".into(),
            task: task.clone(),
            text: "what do you know?".into(),
            before: vec![],
        },
        Call::TaskCommitWrite {
            task: task.clone(),
            leave: vec![],
        },
    ] {
        let no = w.ask(call).await.unwrap_err();
        assert!(no.text.contains("OpenRouter isn’t connected"), "{no:?}");
    }

    let add = Call::ComputerAdd {
        kind: SpotKind::Ssh,
        name: "Studio".into(),
        address: "me@studio.invalid".into(),
    };
    let Ok(Reply::Computers { computers }) = w.ask(add).await else {
        panic!("no list")
    };
    let start = Call::TaskStartAt {
        on: computers.all[0].id.clone(),
        folder: "/home/me/work".into(),
        text: "what do you know?".into(),
        files: vec![],
        agent: AgentKind::Codex,
        model: Some(far),
        effort: None,
        setting: Setting::AskMe,
        account: None,
        send: None,
    };
    let _ = w.ask(start).await;
    w.until("the reason", |w| {
        let says =
            |e: &Event| format!("{:?}", e.body).contains("the models of OpenRouter only work here");
        w.events.iter().any(says)
    })
    .await;
}
