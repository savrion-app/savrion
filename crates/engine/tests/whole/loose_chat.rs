//! A chat without a project: its own folder, getting a project later, and losing it again.

use crate::folder::{files, place, read, say, start_in};
use crate::window::*;
use protocol::*;
use std::path::PathBuf;

#[tokio::test]
async fn startup_keeps_loose_and_attached_tasks_until_a_removed_project_returns() {
    let p = Place::new();
    let removed = p.data().parent().unwrap().join("detached");
    std::fs::create_dir(&removed).unwrap();
    let engine = p.start("50");
    let mut w = p.window().await;
    let kept = w.add_project(&p.project()).await;
    let gone = w.add_project(&removed).await;
    let mut ids = Vec::new();
    for (project, works) in [
        ("", WorksIn::Alone),
        (kept.id.as_str(), WorksIn::Folder),
        (gone.id.as_str(), WorksIn::Folder),
    ] {
        let id = start_in(
            &mut w,
            project,
            "make a tiny snake game",
            Setting::OnItsOwn,
            works,
        )
        .await;
        w.state(&id, TaskState::Done).await;
        ids.push(id);
    }
    w.ask(Call::ProjectRemove { project: gone.id })
        .await
        .unwrap();
    w.until("removed task hidden", |w| !w.tasks.contains_key(&ids[2]))
        .await;
    drop(w);
    drop(engine);

    let _engine = p.start("50");
    let mut w = p.window().await;
    assert_eq!(w.tasks.len(), 2);
    assert_eq!(w.task(&ids[0]).works, WorksIn::Alone);
    assert_eq!(w.task(&ids[1]).project, kept.id);
    assert!(!w.tasks.contains_key(&ids[2]));
    let back = w.add_project(&removed).await;
    w.state(&ids[2], TaskState::Done).await;
    assert_eq!(w.task(&ids[2]).project, back.id);
    assert_eq!(w.tasks.len(), 3);
}

#[tokio::test]
async fn a_chat_without_a_folder_makes_files_where_you_can_find_them() {
    let p = Place::new();
    let engine = p.start("50");
    let mut w = p.window().await;
    let chat = start_in(
        &mut w,
        "",
        "make a tiny snake game",
        Setting::OnItsOwn,
        WorksIn::Alone,
    )
    .await;
    w.state(&chat, TaskState::Done).await;
    w.until("its folder", |w| w.task(&chat).folder.is_some())
        .await;
    let folder = PathBuf::from(w.task(&chat).folder.clone().unwrap());
    assert_eq!(folder.file_name().unwrap(), "make a tiny snake game");
    assert_eq!(
        files(&mut w, &chat).await,
        ["index.html", "script.js", "style.css"]
    );
    assert!(!folder.join(".git").exists());

    // Save as, and never over something else by accident.
    let to = p.data().parent().unwrap().join("saved.html");
    let save = |over| Call::TaskSave {
        task: chat.clone(),
        path: "index.html".into(),
        to: to.to_string_lossy().into(),
        over,
    };
    w.ask(save(false)).await.unwrap();
    assert_eq!(
        std::fs::read(&to).unwrap(),
        std::fs::read(folder.join("index.html")).unwrap()
    );
    std::fs::write(&to, "mine").unwrap();
    assert!(w.ask(save(false)).await.is_err());
    assert_eq!(std::fs::read_to_string(&to).unwrap(), "mine");
    // Replace this name only. An in-place copy also truncates the other name.
    let other = to.with_file_name("original.html");
    std::fs::hard_link(&to, &other).unwrap();
    w.ask(save(true)).await.unwrap();
    assert_eq!(std::fs::read_to_string(other).unwrap(), "mine");
    assert_eq!(
        std::fs::read(&to).unwrap(),
        std::fs::read(folder.join("index.html")).unwrap()
    );
    let out = Call::TaskSave {
        task: chat.clone(),
        path: "../../x".into(),
        to: to.to_string_lossy().into(),
        over: true,
    };
    assert!(w.ask(out).await.is_err());

    // It's still there after a restart, and the chat goes on.
    drop(engine);
    let _engine = p.start("50");
    let mut w = p.window().await;
    assert_eq!(w.task(&chat).state, TaskState::Done);
    say(&mut w, &chat, "append notes.md", TaskState::Done).await;
    assert!(folder.join("notes.md").is_file());
}

#[tokio::test]
async fn a_chat_that_makes_nothing_shows_no_folder() {
    let p = Place::new();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let chat = start_in(
        &mut w,
        "",
        "make a tiny snake game",
        Setting::PlanFirst,
        WorksIn::Alone,
    )
    .await;
    w.until("a question or the end", |w| {
        !matches!(
            w.task(&chat).state,
            TaskState::Starting | TaskState::Working
        )
    })
    .await;
    assert_eq!(w.task(&chat).folder, None);
    assert!(files(&mut w, &chat).await.is_empty());
}

#[tokio::test]
async fn a_chat_gets_a_project_and_loses_it_again() {
    let p = Place::new();
    let top = p.project();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&top).await;
    std::fs::write(top.join("style.css"), "mine\n").unwrap();
    let chat = start_in(
        &mut w,
        "",
        "make a tiny snake game",
        Setting::OnItsOwn,
        WorksIn::Alone,
    )
    .await;
    w.state(&chat, TaskState::Done).await;
    w.until("its folder", |w| w.task(&chat).folder.is_some())
        .await;
    let old = PathBuf::from(w.task(&chat).folder.clone().unwrap());
    let style = read(&old, "style.css");

    let t = place(&mut w, &chat, &project.id, WorksIn::Folder, true)
        .await
        .unwrap();
    assert_eq!(
        (t.project, t.works, t.folder),
        (
            project.id.clone(),
            WorksIn::Folder,
            Some(project.folder.clone())
        )
    );
    w.until("the project counts it", |w| {
        w.projects[&project.id].tasks == 1
    })
    .await;
    assert!(top.join("index.html").is_file() && top.join("script.js").is_file());
    // Yours is never overwritten, and its own is still in the old folder.
    assert_eq!(
        (read(&top, "style.css").as_str(), read(&old, "style.css")),
        ("mine\n", style)
    );
    let placed = w
        .chat(&chat)
        .await
        .into_iter()
        .rev()
        .find_map(|e| match e.body {
            Body::Placed {
                brought, stayed, ..
            } => Some((brought, stayed)),
            _ => None,
        });
    let (brought, stayed) = placed.unwrap();
    assert_eq!(
        (brought, stayed[0].path.as_str()),
        (
            vec!["index.html".to_string(), "script.js".into()],
            "style.css"
        )
    );
    let began = std::time::Instant::now();
    while old.join("index.html").exists() {
        assert!(
            began.elapsed().as_secs() < 30,
            "what came along is still there"
        );
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }

    say(&mut w, &chat, "append src/cart.js", TaskState::Done).await;
    assert!(read(&top, "src/cart.js").contains("one more line"));
    assert_eq!(
        files(&mut w, &chat).await,
        ["index.html", "script.js", "src/cart.js"]
    );

    // Without a project again: what it did in the project stays there.
    let t = place(&mut w, &chat, "", WorksIn::Alone, false)
        .await
        .unwrap();
    assert_eq!(
        (t.project.as_str(), t.works, t.folder),
        ("", WorksIn::Alone, None)
    );
    assert!(
        read(&top, "src/cart.js").contains("one more line") && top.join("index.html").is_file()
    );
    w.state(&chat, TaskState::Answered).await;
    say(&mut w, &chat, "append fresh.txt", TaskState::Done).await;
    assert!(!top.join("fresh.txt").exists());
    assert_eq!(files(&mut w, &chat).await, ["fresh.txt"]);
}

#[tokio::test]
async fn a_chat_gets_its_own_copy_of_a_project() {
    let p = Place::new();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let chat = start_in(
        &mut w,
        "",
        "make a tiny snake game",
        Setting::OnItsOwn,
        WorksIn::Alone,
    )
    .await;
    w.state(&chat, TaskState::Done).await;
    let t = place(&mut w, &chat, &project.id, WorksIn::Copy, true)
        .await
        .unwrap();
    assert_eq!((t.works, t.folder), (WorksIn::Copy, None));
    w.state(&chat, TaskState::Ready).await;
    assert!(!p.project().join("index.html").exists());
    assert_eq!(
        files(&mut w, &chat).await,
        ["index.html", "script.js", "style.css"]
    );
    assert!(
        p.data()
            .join("copies")
            .join(&chat)
            .join("src/cart.js")
            .is_file()
    );

    // Moving to a different project would discard the copy, including any files left behind.
    let copy = p.data().join("copies").join(&chat);
    let paths = ["index.html", "script.js", "style.css"];
    let before = paths.map(|name| std::fs::read(copy.join(name)).unwrap());
    let other = Place::new();
    let dest = other.project();
    std::fs::write(dest.join("index.html"), "mine").unwrap();
    let target = w.add_project(&dest).await;
    let problem = place(&mut w, &chat, &target.id, WorksIn::Folder, true)
        .await
        .unwrap_err();
    assert!(problem.text.contains("index.html"), "{problem:?}");
    assert_eq!(read(&dest, "index.html"), "mine");
    assert!(!dest.join("script.js").exists());
    assert!(!dest.join("style.css").exists());
    assert_eq!(
        paths.map(|name| std::fs::read(copy.join(name)).unwrap()),
        before
    );
    assert_eq!(w.task(&chat).works, WorksIn::Copy);
    assert_eq!(w.task(&chat).project, project.id);
    assert_eq!(w.task(&chat).state, TaskState::Ready);
}
