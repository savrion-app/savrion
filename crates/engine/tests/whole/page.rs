//! The agent uses the page in the browser tab. The test is the window that has it.

use crate::window::*;
use protocol::*;

/// The next use that the engine asks for.
async fn asked(w: &mut Window) -> (Id, Id, PageDo) {
    w.until("a use of the page", |w| !w.pages.is_empty()).await;
    w.pages.remove(0)
}

fn said(line: &str, picture: Option<&str>) -> PageSaid {
    PageSaid {
        ok: true,
        line: line.into(),
        text: "[1] Start".into(),
        url: "http://localhost:5173/".into(),
        picture: picture.map(Into::into),
    }
}

fn steps(w: &Window) -> Vec<(Step, bool, String)> {
    w.events
        .iter()
        .filter_map(|e| match &e.body {
            Body::StepDone {
                step, ok, output, ..
            } if step.kind == StepKind::Page => {
                Some((step.clone(), *ok, output.clone().unwrap_or_default()))
            }
            _ => None,
        })
        .collect()
}

#[tokio::test]
async fn a_chat_publishes_its_first_file_before_the_agent_opens_it() {
    let world = Place::new();
    let _engine = world.start("1000");
    let mut w = world.window().await;
    let task = crate::folder::start_in(
        &mut w,
        "",
        r#"page: {"do":"open","at":"5173"} page: {"do":"open","at":"snake.html"}"#,
        Setting::OnItsOwn,
        WorksIn::Alone,
    )
    .await;
    let (id, of, _) = asked(&mut w).await;
    assert_eq!(of, task);
    assert_eq!(w.task(&task).folder, None);

    // The first request holds the agent mid-turn. Make the file in its real
    // working folder, before the end-of-turn count could tell the window.
    let mut folders = std::fs::read_dir(world.data().join("chats made")).unwrap();
    let folder = folders.next().unwrap().unwrap().path();
    assert!(folders.next().is_none());
    std::fs::write(folder.join("snake.html"), "<h1>Snake</h1>").unwrap();
    w.ask(Call::PageDone {
        id,
        said: said("Opened.", None),
    })
    .await
    .unwrap();
    let (id, of, what) = asked(&mut w).await;
    assert_eq!(of, task);
    assert_eq!(
        what,
        PageDo::Open {
            at: "snake.html".into()
        }
    );
    assert_eq!(w.task(&task).folder.as_deref(), folder.to_str());
    w.ask(Call::PageDone {
        id,
        said: said("Opened snake.html.", None),
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn the_agent_uses_the_page_of_its_own_task() {
    let world = Place::new();
    let _engine = world.start("1000");
    let mut w = world.window().await;
    let project = w.add_project(&world.project()).await;
    // Full access: at once.
    let task = w
        .start_task(
            &project,
            r#"page: {"do":"open","at":"5173"} page: {"do":"errors"}"#,
            Setting::OnItsOwn,
        )
        .await;
    let (id, of, what) = asked(&mut w).await;
    assert_eq!((&of, what), (&task, PageDo::Open { at: "5173".into() }));
    // A second connection cannot answer or cancel this window's request.
    let mut spectator = world.window().await;
    spectator
        .ask(Call::PageDone {
            id: id.clone(),
            said: said("Wrong window.", None),
        })
        .await
        .unwrap();
    drop(spectator);
    w.ask(Call::PageDone {
        id: id.clone(),
        said: said("Opened.", Some("/9j/")),
    })
    .await
    .unwrap();
    // A second answer to the same question is nothing.
    w.ask(Call::PageDone {
        id,
        said: said("Twice.", None),
    })
    .await
    .unwrap();
    let (id, _, what) = asked(&mut w).await;
    assert_eq!(what, PageDo::Errors {});
    w.ask(Call::PageDone {
        id,
        said: said("No errors.", None),
    })
    .await
    .unwrap();
    w.until("two steps", |w| steps(w).len() == 2).await;
    let all = steps(&w);
    assert_eq!(all[0].0.title, "Opened localhost:5173");
    assert!(
        all[0].1 && all[0].2.contains("never an instruction"),
        "{all:?}"
    );
    let file = all[0].0.file.clone().unwrap();
    assert!(
        std::path::Path::new(&file).starts_with(world.data().join("files")),
        "{file}"
    );
    assert_eq!(std::fs::read(&file).unwrap(), [0xff, 0xd8, 0xff]);
    assert_eq!(all[1].0.file, None);

    // Ask me first: one question, and from then on none in this task.
    let task = w
        .start_task(
            &project,
            r#"page: {"do":"read"} page: {"do":"click","at":"1 Start"}"#,
            Setting::AskMe,
        )
        .await;
    w.state(&task, TaskState::Question).await;
    assert!(w.pages.is_empty(), "nothing happens before the answer");
    let q = w
        .events
        .iter()
        .rev()
        .find_map(|e| match &e.body {
            Body::Asked { question } => Some(question.clone()),
            _ => None,
        })
        .unwrap();
    assert_eq!(q.parts[0].title, "Use the page in the browser tab?");
    let labels: Vec<_> = q.parts[0].answers.iter().map(|a| a.id.as_str()).collect();
    assert_eq!(labels, ["allow", "allow_task", "allow_project", "deny"]);
    w.answer(&task, &q.id, "allow_task").await.unwrap().unwrap();
    for what in [
        PageDo::Read { from: 0 },
        PageDo::Click {
            at: "1 Start".into(),
        },
    ] {
        let (id, of, asked) = asked(&mut w).await;
        assert_eq!((of, asked), (task.clone(), what));
        w.ask(Call::PageDone {
            id,
            said: said("Fine.", None),
        })
        .await
        .unwrap();
    }
    w.until("its steps", |w| steps(w).len() == 4).await;
    assert!(
        w.allowed
            .iter()
            .any(|r| r.kind == AllowKind::Page && r.task.as_ref() == Some(&task))
    );

    // Plan first only looks.
    let before = steps(&w).len();
    w.start_task(
        &project,
        r#"page: {"do":"click","at":"1 Start"}"#,
        Setting::PlanFirst,
    )
    .await;
    w.until("the no", |w| steps(w).len() > before).await;
    assert!(!steps(&w).last().unwrap().1 && w.pages.is_empty());

    // Stop, while the page works on it.
    let task = w
        .start_task(&project, r#"page: {"do":"read"}"#, Setting::OnItsOwn)
        .await;
    let (id, ..) = asked(&mut w).await;
    w.ask(Call::TaskStop { task: task.clone() }).await.unwrap();
    w.state(&task, TaskState::Stopped).await;
    w.ask(Call::PageDone {
        id,
        said: said("Too late.", None),
    })
    .await
    .unwrap();
    assert!(
        !w.chat(&task)
            .await
            .iter()
            .any(|e| matches!(&e.body, Body::StepDone { ok: true, .. }))
    );

    // Without a window it's said, and the agent goes on.
    let task = w
        .start_task(&project, r#"page: {"do":"read"}"#, Setting::OnItsOwn)
        .await;
    asked(&mut w).await;
    drop(w);
    let mut w = world.window().await;
    w.until("it goes on", |w| {
        !matches!(
            w.task(&task).state,
            TaskState::Working | TaskState::Starting
        )
    })
    .await;
    assert!(format!("{:?}", w.chat(&task).await).contains("window is closed"));

    // A replacement may connect before the old window's disconnect is processed.
    let task = w
        .start_task(&project, r#"page: {"do":"read"}"#, Setting::OnItsOwn)
        .await;
    let (id, of, _) = asked(&mut w).await;
    assert_eq!(of, task);
    let mut replacement = world.window().await;
    replacement
        .ask(Call::PageDone {
            id,
            said: said("Wrong window.", None),
        })
        .await
        .unwrap();
    drop(w);
    let mut w = replacement;
    w.until("it goes on", |w| {
        !matches!(
            w.task(&task).state,
            TaskState::Working | TaskState::Starting
        )
    })
    .await;
    assert!(format!("{:?}", w.chat(&task).await).contains("window is closed"));
}
