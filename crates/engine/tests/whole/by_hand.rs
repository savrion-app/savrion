//! Searching and changing files as a window does, with the real engine.

use crate::folder::{files, start_in};
use crate::window::*;
use protocol::*;
use std::fs;
use std::time::Duration;
use tokio::time::sleep;

async fn search(w: &mut Window, task: &Id, text: &str) -> (Vec<(String, u32)>, SearchEnd) {
    let id = format!("search {text}");
    let call = Call::TaskSearch {
        task: task.clone(),
        id: id.clone(),
        text: text.into(),
        exact: false,
        word: false,
    };
    assert_eq!(w.ask(call).await, Ok(Reply::Done));
    let over = |w: &Window| w.found.iter().any(|f| f.0 == id && f.2.is_some());
    w.until("the end of the search", over).await;
    let (mut lines, mut end) = (vec![], SearchEnd::default());
    for (_, files, e) in w.found.iter().filter(|f| f.0 == id) {
        for f in files {
            lines.extend(f.lines.iter().map(|l| (f.path.clone(), l.line)));
        }
        end = e.clone().unwrap_or(end);
    }
    (lines, end)
}

async fn text(w: &mut Window, task: &Id, path: &str) -> TextFile {
    let (task, path) = (task.clone(), path.into());
    match w.ask(Call::TaskText { task, path }).await {
        Ok(Reply::TextFile { file }) => file,
        other => panic!("{other:?}"),
    }
}

fn save(task: &Id, path: &str, text: &str, f: &TextFile) -> Call {
    Call::TaskWrite {
        task: task.clone(),
        path: path.into(),
        text: text.into(),
        form: f.form,
        state: Some(f.state.clone()),
    }
}

#[tokio::test]
async fn text_is_searched_and_changed_in_the_folder_of_the_user() {
    let p = Place::new();
    let top = p.project();
    fs::write(top.join(".gitignore"), "dist/\n").unwrap();
    for d in ["dist", "node_modules/x", "new"] {
        fs::create_dir_all(top.join(d)).unwrap();
        fs::write(top.join(d).join("a.js"), "// Zebra crossing\n").unwrap();
    }
    fs::write(top.join(".env"), "ZEBRA=1\n").unwrap();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&top).await;
    let task = start_in(
        &mut w,
        &project.id,
        "say hi",
        Setting::AskMe,
        WorksIn::Folder,
    )
    .await;
    w.allow_all(&task, TaskState::Done).await;

    // New files too. Not what Git ignores, packages and secrets.
    let (found, end) = search(&mut w, &task, "zebra").await;
    assert_eq!(found, [("new/a.js".to_string(), 1)]);
    assert!(end.problem.is_none() && end.looked >= 4, "{end:?}");
    let nothing = Call::TaskSearch {
        task: task.clone(),
        id: "x".into(),
        text: " ".into(),
        exact: false,
        word: false,
    };
    assert!(w.ask(nothing).await.is_err());

    // A save, then somebody else, then a save that knows nothing of that.
    let f = text(&mut w, &task, "new/a.js").await;
    let saved = w.ask(save(&task, "new/a.js", "mine\n", &f)).await;
    assert!(matches!(saved, Ok(Reply::Written { .. })), "{saved:?}");
    fs::write(top.join("new/a.js"), "the agent\n").unwrap();
    match w.ask(save(&task, "new/a.js", "mine again\n", &f)).await {
        Ok(Reply::Differs { now: Some(now) }) => assert_eq!(now.text, "the agent\n"),
        other => panic!("{other:?}"),
    }
    assert_eq!(fs::read(top.join("new/a.js")).unwrap(), b"the agent\n");
    // What the user does is not the work of the agent.
    assert!(!files(&mut w, &task).await.contains(&"new/a.js".to_string()));
}

#[tokio::test]
async fn files_are_made_moved_and_deleted_in_a_copy_and_nowhere_else() {
    let p = Place::new();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let (task, copy) = crate::tabs::ready(&p, &mut w).await;
    let id = || task.clone();
    let make = |path: &str| Call::TaskMake {
        task: id(),
        path: path.into(),
        folder: false,
    };
    assert_eq!(w.ask(make("docs/plan.md")).await, Ok(Reply::Done));
    assert!(copy.join("docs/plan.md").is_file());
    let rename = |from: &str, to: &str| Call::TaskRename {
        task: id(),
        from: from.into(),
        to: to.into(),
    };
    assert_eq!(
        w.ask(rename("docs/plan.md", "docs/idea.md")).await,
        Ok(Reply::Done)
    );
    // It counts as a change of the task.
    let mut seen = vec![];
    for _ in 0..50 {
        seen = files(&mut w, &task).await;
        if seen.contains(&"docs/idea.md".to_string()) {
            break;
        }
        sleep(Duration::from_millis(100)).await;
    }
    assert!(seen.contains(&"docs/idea.md".to_string()), "{seen:?}");

    let outside = p.project().to_string_lossy().into_owned();
    for path in [
        "../out.txt",
        "../../out.txt",
        ".git",
        "docs/../../out.txt",
        &format!("{outside}/out.txt"),
    ] {
        assert!(w.ask(make(path)).await.is_err(), "{path}");
        assert!(w.ask(rename("docs/idea.md", path)).await.is_err(), "{path}");
    }
    assert!(!p.project().join("out.txt").exists());
    let remove = |paths: &[&str]| Call::TaskRemove {
        task: id(),
        paths: paths.iter().map(|p| p.to_string()).collect(),
        forever: true,
    };
    match w.ask(remove(&["docs", "../copies", ".git"])).await {
        Ok(Reply::Removed { gone, left, no_bin }) => {
            assert_eq!((gone.len(), left.len(), no_bin.len()), (1, 2, 0));
        }
        other => panic!("{other:?}"),
    }
    assert!(!copy.join("docs").exists());

    // Nothing changes in a task that is deleted.
    w.ask(Call::TaskDelete { task: id() }).await.unwrap();
    assert!(w.ask(make("late.txt")).await.is_err());
    assert!(!copy.join("late.txt").exists());
}
