//! A new copy gets the project's own files and commands first, with the real engine from window to agent.

use super::*;

fn list(files: &[&str], steps: &[&str]) -> SetupList {
    let all = |l: &[&str]| l.iter().map(|s| s.to_string()).collect();
    SetupList {
        files: all(files),
        steps: all(steps),
    }
}

async fn setup(w: &mut Window, call: Call) -> ProjectSetup {
    match w.ask(call).await {
        Ok(Reply::Setup { setup }) => setup,
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
async fn the_copy_is_ready_before_the_agent_starts() {
    let p = Place::new();
    std::fs::write(p.project().join(".gitignore"), ".env\nout.txt\n").unwrap();
    p.git(&["add", "-A"]);
    p.git(&["commit", "-qm", "Ignore"]);
    std::fs::write(p.project().join(".env"), "API_KEY=sk_live_ready0001\n").unwrap();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let id = project.id.clone();
    let seen = setup(
        &mut w,
        Call::ProjectSetup {
            project: id.clone(),
        },
    )
    .await;
    assert!(seen.saved.is_none() && seen.files[0].path == ".env" && seen.files[0].keys);

    // The first task asks, and the agent hasn't read anything then.
    let first = w.start_task(&project, "fix it", Setting::AskMe).await;
    w.state(&first, TaskState::Question).await;
    let ask = w.task(&first).setup.clone().unwrap().ask.unwrap();
    assert_eq!(ask.list, list(&[".env"], &[]));
    assert_eq!(w.task(&first).queue.len(), 1);
    let copy = |task: &Id| p.data().join("copies").join(task);
    assert!(!copy(&first).join(".env").exists());

    // Changing the list in the window is the answer too.
    let show = if cfg!(windows) {
        "type .env"
    } else {
        "cat .env"
    };
    let new = list(&[".env"], &["echo ready> out.txt", show, "exit 3"]);
    let set = Call::ProjectSetupSet {
        project: id,
        setup: new.clone(),
    };
    assert_eq!(setup(&mut w, set).await.saved, Some(new));
    // The project reply and the task worker's update can arrive in either order.
    // Wait for the worker itself to answer before allowing the agent's questions.
    w.until("saved setup question cleared", |w| {
        w.task(&first)
            .question
            .as_ref()
            .is_none_or(|q| q.id != ask.question)
    })
    .await;
    let asked = w.allow_all(&first, TaskState::Ready).await;
    let answers = w.chat(&first).await;
    assert!(answers.iter().any(|e| matches!(
        &e.body,
        Body::Answered { question, given, .. }
            if question == &ask.question
                && given.first().is_some_and(|g| g.answers == ["saved"])
    )));
    assert!(asked.iter().all(|q| q.id != ask.question));
    assert!(copy(&first).join(".env").exists() && copy(&first).join("out.txt").exists());

    // The second one doesn't ask. Its steps stand before the message, and no value is in the chat.
    let second = w.start_task(&project, "fix it", Setting::AskMe).await;
    w.allow_all(&second, TaskState::Ready).await;
    let events = w.chat(&second).await;
    let at = |is: fn(&Body) -> bool| events.iter().position(|e| is(&e.body)).unwrap();
    let ends: Vec<SetupEnd> = events
        .iter()
        .filter_map(|e| match &e.body {
            Body::SetupDone { end, .. } => Some(*end),
            _ => None,
        })
        .collect();
    use SetupEnd::{Done, Failed};
    assert_eq!(ends, [Done, Done, Done, Done, Failed]);
    assert!(at(|b| matches!(b, Body::SetupDone { .. })) < at(|b| matches!(b, Body::User { .. })));
    let text = serde_json::to_string(&events).unwrap();
    assert!(text.contains("[hidden: API_KEY]") && !text.contains("ready0001"));

    // And nothing of it is in what gets merged.
    let seen = w.seen(&second).await;
    let merge = Call::TaskMerge {
        task: second.clone(),
        seen,
        message: None,
    };
    w.ask(merge).await.unwrap();
    w.state(&second, TaskState::Merged).await;
    let files = p.git(&["ls-files"]);
    assert!(!files.contains(".env") && !files.contains("out.txt"));
}
