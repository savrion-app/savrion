//! The settings of a repository can send Git to another folder. An agent, a terminal, Undo and a merge stay in the folder
//! that the user chose.

use crate::branches::open;
use crate::folder::{files, read, start_in, undo};
use crate::window::*;
use protocol::*;
use std::path::Path;

fn all(top: &Path) -> Vec<(String, Vec<u8>)> {
    let mut found = vec![];
    for e in std::fs::read_dir(top).unwrap().flatten() {
        let name = e.path().to_string_lossy().into_owned();
        if e.file_type().unwrap().is_dir() {
            found.extend(all(&e.path()));
            found.push((name, vec![]));
        } else {
            found.push((name, std::fs::read(e.path()).unwrap()));
        }
    }
    found.sort();
    found
}

fn notes(events: &[Event]) -> Vec<&str> {
    let notes = events.iter().filter_map(|e| match &e.body {
        Body::Note { text } => Some(text.as_str()),
        _ => None,
    });
    notes.collect()
}

#[tokio::test]
async fn everything_stays_in_the_folder_that_was_chosen() {
    let p = Place::new();
    let top = p.project();
    let private = top.with_file_name("private");
    // The same files with the same bytes, so Git would see no reason to stop there.
    for f in ["src/cart.js", "test/cart.test.js", "package.json"] {
        let to = private.join(f);
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::copy(top.join(f), to).unwrap();
    }
    std::fs::write(private.join("letter.txt"), "private\n").unwrap();
    let to = private.to_string_lossy().replace('\\', "/");
    let was = read(&top, "src/cart.js");
    let _engine = p.start("50");
    let mut w = p.window().await;

    // It isn't added, and nothing in the list changes.
    p.git(&["config", "core.worktree", &to]);
    let add = Call::ProjectAdd {
        folder: top.to_string_lossy().into_owned(),
    };
    let no = w.ask(add).await.unwrap_err();
    assert!(no.text.contains("point to another folder"), "{no:?}");
    assert!(w.projects.is_empty());
    p.git(&["config", "--unset", "core.worktree"]);
    let project = w.add_project(&top).await;
    let quiet = start_in(
        &mut w,
        &project.id,
        "fix it",
        Setting::OnItsOwn,
        WorksIn::Folder,
    )
    .await;
    w.state(&quiet, TaskState::Done).await;
    let events = w.chat(&quiet).await;
    assert!(notes(&events).iter().all(|n| !n.contains("point to")));
    undo(&mut w, &quiet, None, None, false).await;
    assert_eq!(read(&top, "src/cart.js"), was);

    // Now it comes later. The agent works, and Undo puts back, in the chosen folder.
    p.git(&["config", "core.worktree", &to]);
    let before = all(&private);
    let task = start_in(
        &mut w,
        &project.id,
        "fix it",
        Setting::OnItsOwn,
        WorksIn::Folder,
    )
    .await;
    w.state(&task, TaskState::Done).await;
    let events = w.chat(&task).await;
    let said = notes(&events);
    let told = said
        .iter()
        .filter(|n| n.contains("point to another folder"));
    assert_eq!(told.count(), 1, "{said:?}");
    assert_ne!(read(&top, "src/cart.js"), was);
    assert_eq!(
        files(&mut w, &task).await,
        ["src/cart.js", "test/cart.test.js"]
    );
    undo(&mut w, &task, None, None, false).await;
    assert_eq!(read(&top, "src/cart.js"), was);
    assert_eq!(all(&private), before);

    // A terminal begins there.
    let call = Call::TermOpen {
        task: task.clone(),
        cols: 200,
        rows: 30,
        runs: true,
    };
    let Ok(Reply::Term { term }) = w.ask(call).await else {
        panic!("no terminal")
    };
    let attach = Call::TermAttach {
        term: term.id.clone(),
    };
    w.ask(attach).await.unwrap();
    let data = "echo here > from-terminal.txt\r".to_string();
    let term = term.id;
    w.ask(Call::TermInput {
        term: term.clone(),
        data,
    })
    .await
    .unwrap();
    w.until("the file of the terminal", |_| {
        top.join("from-terminal.txt").is_file()
    })
    .await;
    w.ask(Call::TermClose { term }).await.unwrap();
    assert_eq!(all(&private), before);
    // A shell that closes gets time to save, so on Windows it can hold the file for a moment.
    let since = std::time::Instant::now();
    while let Err(e) = std::fs::remove_file(top.join("from-terminal.txt")) {
        assert!(
            since.elapsed().as_secs() < 10,
            "from-terminal.txt, long after its terminal closed: {e}"
        );
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }

    // And a merge from a copy goes there.
    let copy = start_in(
        &mut w,
        &project.id,
        "fix it",
        Setting::OnItsOwn,
        WorksIn::Copy,
    )
    .await;
    w.state(&copy, TaskState::Ready).await;
    let seen = w.seen(&copy).await;
    let merge = Call::TaskMerge {
        task: copy.clone(),
        seen,
        message: None,
    };
    p.git(&["branch", "side"]);
    w.ask(merge).await.unwrap();
    w.until("the end of the merge", |w| {
        !matches!(w.task(&copy).state, TaskState::Ready | TaskState::Merging)
    })
    .await;
    let t = w.task(&copy);
    assert_eq!((t.state, &t.problem), (TaskState::Merged, &None));
    let merged = read(&top, "src/cart.js");
    assert_ne!(merged, was);
    assert_eq!(all(&private), before);

    // Another branch opens there too, and so does the one before it.
    let opened = open(&mut w, &project.id, "side").await.unwrap();
    assert!(opened.stuck.is_empty(), "{opened:?}");
    assert_eq!(read(&top, "src/cart.js"), was);
    open(&mut w, &project.id, "main").await.unwrap();
    assert_eq!(read(&top, "src/cart.js"), merged);
    assert_eq!(all(&private), before);
}
