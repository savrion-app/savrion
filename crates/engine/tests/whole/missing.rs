//! What isn't as we would like: no Git on the computer, a Git that doesn't end, and a project whose folder moved.

use crate::folder::{files, read, say, start_in};
use crate::window::*;
use protocol::*;
use std::time::{Duration, Instant};

/// As if Git isn't installed, for as long as this file is there.
fn without_git(p: &Place) -> (std::path::PathBuf, Engine) {
    let file = p.data().parent().unwrap().join("no git");
    std::fs::write(&file, "").unwrap();
    let mut c = p.command("50", &["--fake"]);
    c.env("SAVRION_NO_GIT", &file);
    (file, Engine(c.spawn().unwrap()))
}

#[tokio::test]
async fn without_git_a_chat_works_and_the_window_knows_what_is_missing() {
    let p = Place::new();
    let (file, _engine) = without_git(&p);
    let mut w = p.window().await;
    w.until("the notice", |w| w.no_git.is_some()).await;
    assert_eq!(w.no_git.as_ref().unwrap().kind, ProblemKind::GitMissing);

    let add = Call::ProjectAdd {
        folder: p.project().to_string_lossy().into(),
    };
    assert_eq!(
        w.ask(add.clone()).await.unwrap_err().kind,
        ProblemKind::GitMissing
    );

    let chat = start_in(
        &mut w,
        "",
        "make a tiny snake game",
        Setting::OnItsOwn,
        WorksIn::Alone,
    )
    .await;
    w.until("the end", |w| {
        !matches!(
            w.task(&chat).state,
            TaskState::Starting | TaskState::Working
        )
    })
    .await;
    assert_eq!(w.task(&chat).problem, None);
    w.until("its folder", |w| w.task(&chat).folder.is_some())
        .await;
    let folder = std::path::PathBuf::from(w.task(&chat).folder.clone().unwrap());
    assert!(folder.join("index.html").is_file());
    let state = w.task(&chat).state;
    say(&mut w, &chat, "append notes.md", state).await;
    assert!(folder.join("notes.md").is_file());
    let undo = Call::TaskUndo {
        task: chat.clone(),
        from: None,
        files: None,
        look: true,
    };
    assert_eq!(w.ask(undo).await.unwrap_err().kind, ProblemKind::GitMissing);
    let sent = w.chat(&chat).await.into_iter().find_map(|e| match e.body {
        Body::Snapshot { commit } => Some(commit),
        _ => None,
    });

    // Installed in the meantime. Nobody has to start Savrion again.
    std::fs::remove_file(file).unwrap();
    w.ask(Call::GitCheck {}).await.unwrap();
    w.until("Git is there", |w| w.no_git.is_none()).await;
    w.ask(add).await.unwrap();
    say(&mut w, &chat, "append later.md", TaskState::Done).await;
    assert!(files(&mut w, &chat).await.contains(&"later.md".to_string()));
    let undo = Call::TaskUndo {
        task: chat,
        from: sent,
        files: None,
        look: true,
    };
    assert!(w.ask(undo).await.unwrap_err().text.contains("no Git"));
}

#[tokio::test]
async fn work_that_waits_for_another_git_is_shown_and_stops() {
    let p = Place::new();
    let mut c = p.command("50", &["--fake"]);
    c.env("SAVRION_SLOW", "300");
    let _engine = Engine(c.spawn().unwrap());
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let task = start_in(
        &mut w,
        &project.id,
        "make a tiny snake game",
        Setting::OnItsOwn,
        WorksIn::Folder,
    )
    .await;
    w.state(&task, TaskState::Done).await;

    // Another program holds the folder of this project.
    let holds = p.data().join("holds");
    let names: Vec<_> = std::fs::read_dir(&holds)
        .unwrap()
        .flatten()
        .map(|f| f.path())
        .collect();
    let mine = names.iter().find(|n| {
        n.to_string_lossy()
            .contains(&format!("desk-{}", project.id))
    });
    let mine = mine.expect("a lock of this folder");
    let opened = Instant::now();
    // The engine can still be busy with it for a moment.
    let held = loop {
        match std::fs::File::options().write(true).open(mine) {
            Ok(held) => break held,
            Err(e) => assert!(opened.elapsed() < Duration::from_secs(20), "{e}"),
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    };
    held.lock().unwrap();
    // Not the list of files: the engine still knows that one.
    w.send(
        9001,
        Call::TaskDiff {
            task: task.clone(),
            file: "script.js".into(),
            from: None,
        },
    )
    .await;
    // At 300 ms an unrelated Git command can have its own notice already.
    let waiting = |wait: &Wait| wait.text.contains("Waiting for other work");
    w.until("the folder lock notice", |w| w.waits.iter().any(waiting))
        .await;
    // Other work can wait for this folder too, with a notice of its own and the same words. Stop ends only its own, and
    // nothing says which one is the diff. So each of them is stopped, until the diff has its answer.
    tokio::time::timeout(Duration::from_secs(20), async {
        loop {
            w.until("the diff stopped, or something that waits", |w| {
                w.replies.contains_key(&9001) || w.waits.iter().any(waiting)
            })
            .await;
            if w.replies.contains_key(&9001) {
                break;
            }
            let id = w.waits.iter().find(|n| waiting(n)).unwrap().id.clone();
            // It can have ended just now.
            let _ = w.ask(Call::WaitStop { id: id.clone() }).await;
            w.until("the stopped work is gone from the list", |w| {
                !w.waits.iter().any(|n| n.id == id)
            })
            .await;
        }
        let error = w.replies.remove(&9001).unwrap().unwrap_err();
        assert!(error.text.contains("You stopped"), "{error:?}");
        w.ask(Call::GitCheck {}).await.unwrap();
    })
    .await
    .expect("Stop took too long");
    drop(held);
    say(&mut w, &task, "append after.md", TaskState::Done).await;
}

#[tokio::test]
async fn a_project_that_moved_keeps_its_tasks() {
    let p = Place::new();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let task = start_in(
        &mut w,
        &project.id,
        "make a tiny snake game",
        Setting::OnItsOwn,
        WorksIn::Folder,
    )
    .await;
    w.state(&task, TaskState::Done).await;

    let new = p.project().with_file_name("shop two");
    let began = Instant::now();
    // The agent may still hold its folder for a moment.
    w.ask(Call::TaskStop { task: task.clone() }).await.ok();
    while let Err(e) = std::fs::rename(p.project(), &new) {
        assert!(began.elapsed() < Duration::from_secs(20), "{e}");
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    let gone = w
        .ask(Call::TaskFiles {
            task: task.clone(),
            from: None,
        })
        .await;
    assert_eq!(gone.unwrap_err().kind, ProblemKind::FolderGone);

    let go = |folder: &std::path::Path| Call::ProjectMove {
        project: project.id.clone(),
        folder: folder.to_string_lossy().into(),
    };
    assert!(w.ask(go(&p.project())).await.is_err(), "nothing is there");
    let Ok(Reply::Project { project: moved }) = w.ask(go(&new)).await else {
        panic!()
    };
    assert_eq!((&moved.id, moved.name.as_str()), (&project.id, "shop two"));
    // Git can expand Windows short names or the /var alias on macOS.
    // Check the physical destination, then the exact path given to the task.
    assert_eq!(
        std::fs::canonicalize(&moved.folder).unwrap(),
        new.canonicalize().unwrap()
    );
    w.until("the task too", |w| {
        w.task(&task).folder.as_deref() == Some(moved.folder.as_str())
    })
    .await;
    let all = ["index.html", "script.js", "style.css"];
    assert_eq!(files(&mut w, &task).await, all);
    say(&mut w, &task, "append src/cart.js", TaskState::Done).await;
    assert!(read(&new, "src/cart.js").contains("one more line"));

    // Adding it again is the same project, also after it was taken out.
    assert_eq!(w.add_project(&new).await.id, project.id);
    w.ask(Call::ProjectRemove {
        project: project.id.clone(),
    })
    .await
    .unwrap();
    assert_eq!(w.add_project(&new).await.id, project.id);
    // Another project in the old place is another one, and stays that.
    std::fs::create_dir(p.project()).unwrap();
    let other = w.add_project(&p.project()).await;
    assert_ne!(other.id, project.id);
    assert_eq!(w.add_project(&p.project()).await.id, other.id);
    // And nobody gets the folder of another.
    assert!(
        w.ask(go(&p.project()))
            .await
            .unwrap_err()
            .text
            .contains("already the folder")
    );
}
