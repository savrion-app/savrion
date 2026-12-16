//! A task goes on after its merge: message, merge, message, merge, in the same chat.

use crate::window::*;
use protocol::*;

fn merge(task: &Id, seen: String, message: &str) -> Call {
    Call::TaskMerge {
        task: task.clone(),
        seen,
        message: Some(message.into()),
    }
}

async fn merged(w: &mut Window, task: &Id, message: &str) {
    let seen = w.seen(task).await;
    w.ask(merge(task, seen, message)).await.unwrap();
    w.ask(Call::TaskMergeNow { task: task.clone() })
        .await
        .unwrap();
    w.state(task, TaskState::Merged).await;
}

async fn files(w: &mut Window, task: &Id) -> Vec<String> {
    let all = Call::TaskFiles {
        task: task.clone(),
        from: None,
    };
    match w.ask(all).await {
        Ok(Reply::Files { files, .. }) => files.into_iter().map(|f| f.path).collect(),
        other => panic!("{other:?}"),
    }
}

/// The next round: the agent adds a line to this file, and nothing else counts.
async fn goes_on(w: &mut Window, task: &Id, file: &str) {
    w.ask(send_call(task, &format!("append {file}"), When::AfterStep))
        .await
        .unwrap();
    w.until("the next round", |w| {
        w.task(task).state != TaskState::Merged
    })
    .await;
    assert_eq!(
        w.task(task).lines,
        Lines::default(),
        "what is merged doesn't count anymore"
    );
    w.allow_all(task, TaskState::Ready).await;
    assert_eq!(files(w, task).await, [file]);
    let lines = w.task(task).lines;
    assert_eq!((lines.files, lines.added, lines.removed), (1, 1, 0));
}

/// Deletes the copy, as a user does who cleans up. On Windows a folder stays while a program stands in it, and a killed
/// engine can leave a `git` behind that only reads. It ends by itself within a moment.
async fn clean_up(copy: &std::path::Path) {
    const IN_USE: i32 = 32;
    let began = std::time::Instant::now();
    while let Err(e) = std::fs::remove_dir_all(copy) {
        assert_eq!(e.raw_os_error(), Some(IN_USE), "{e}");
        assert!(
            began.elapsed().as_secs() < 5,
            "something stays in the copy: {e}"
        );
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    assert!(!copy.exists());
}

fn last_commit(p: &Place) -> String {
    p.git(&["show", "--format=%s", "--name-only", "HEAD"])
}

#[tokio::test]
async fn three_rounds_in_one_chat_are_three_commits() {
    let p = Place::new();
    let engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let task = w.start_task(&project, "fix it", Setting::AskMe).await;
    w.allow_all(&task, TaskState::Ready).await;
    merged(&mut w, &task, "One").await;
    assert_eq!(
        files(&mut w, &task).await.len(),
        2,
        "still there to look at"
    );
    assert!(last_commit(&p).contains("src/cart.js"));

    // Round two, with Undo in between. The count stays that of this round.
    goes_on(&mut w, &task, "two.js").await;
    let seen = w.seen(&task).await;
    w.ask(merge(&task, seen, "No")).await.unwrap();
    w.state(&task, TaskState::Merging).await;
    w.ask(Call::TaskMergeUndo { task: task.clone() })
        .await
        .unwrap();
    w.state(&task, TaskState::Ready).await;
    assert_eq!(files(&mut w, &task).await, ["two.js"]);
    // And one more message before it goes in after all.
    w.ask(send_call(&task, "append two.js", When::AfterStep))
        .await
        .unwrap();
    w.until("more work", |w| w.task(&task).state != TaskState::Ready)
        .await;
    w.allow_all(&task, TaskState::Ready).await;
    merged(&mut w, &task, "Two").await;
    assert_eq!(last_commit(&p), "Two\n\ntwo.js");
    assert_eq!(p.git(&["show", "HEAD:two.js"]).lines().count(), 2);

    // Someone else works on main, and the engine starts again.
    std::fs::write(p.project().join("theirs.js"), "theirs\n").unwrap();
    let cart = std::fs::read_to_string(p.project().join("src/cart.js")).unwrap();
    std::fs::write(
        p.project().join("src/cart.js"),
        format!("// theirs\n{cart}"),
    )
    .unwrap();
    p.git(&["add", "-A"]);
    p.git(&["commit", "-q", "-m", "Theirs"]);
    drop(w);
    drop(engine);
    let engine = p.start("50");
    let mut w = p.window().await;
    assert_eq!(w.task(&task).state, TaskState::Merged);
    assert_eq!(files(&mut w, &task).await, ["two.js"]);
    goes_on(&mut w, &task, "src/cart.js").await;
    let copy = p.data().join("copies").join(&task);
    assert!(
        copy.join("theirs.js").is_file(),
        "it goes on from the newest code"
    );
    assert!(w.events.iter().any(
        |e| matches!(&e.body, Body::Note { text } if text == "Goes on from the newest main. 2 files changed there since.")
    ));
    merged(&mut w, &task, "Three").await;
    assert_eq!(last_commit(&p), "Three\n\nsrc/cart.js");
    assert!(
        p.git(&["show", "HEAD:src/cart.js"])
            .starts_with("// theirs\n")
    );

    // The copy was cleaned up.
    drop(w);
    drop(engine);
    clean_up(&copy).await;
    let _engine = p.start("50");
    let mut w = p.window().await;
    assert_eq!(files(&mut w, &task).await, ["src/cart.js"]);
    goes_on(&mut w, &task, "four.js").await;
    merged(&mut w, &task, "Four").await;
    assert_eq!(last_commit(&p), "Four\n\nfour.js");
    assert_eq!(
        p.git(&["log", "--format=%s"]),
        "Four\nThree\nTheirs\nTwo\nOne\nStart"
    );
    assert_eq!(p.git(&["status", "--porcelain"]), "");
    let said = w.chat(&task).await;
    let said = said.iter().filter(|e| matches!(e.body, Body::User { .. }));
    assert_eq!(said.count(), 5, "one chat, with only the user's own words");
}

/// The engine is killed right after the message, before the agent has it. The round before still doesn't count again.
#[tokio::test]
async fn a_crash_between_the_message_and_the_agent_keeps_the_rounds_apart() {
    for wait in [0, 60, 250, 600] {
        let p = Place::new();
        let engine = p.start("50");
        let mut w = p.window().await;
        let project = w.add_project(&p.project()).await;
        let task = w.start_task(&project, "fix it", Setting::AskMe).await;
        w.allow_all(&task, TaskState::Ready).await;
        merged(&mut w, &task, "One").await;
        w.ask(send_call(&task, "append two.js", When::AfterStep))
            .await
            .unwrap();
        tokio::time::sleep(std::time::Duration::from_millis(wait)).await;
        drop(w);
        drop(engine);
        let _engine = p.start("50");
        let mut w = p.window().await;
        w.until("the end of the work", |w| {
            !matches!(
                w.task(&task).state,
                TaskState::Starting | TaskState::Working | TaskState::Question
            )
        })
        .await;
        w.ask(send_call(&task, "append three.js", When::AfterStep))
            .await
            .unwrap();
        w.until("the work", |w| {
            matches!(
                w.task(&task).state,
                TaskState::Working | TaskState::Question
            )
        })
        .await;
        w.allow_all(&task, TaskState::Ready).await;
        assert_eq!(files(&mut w, &task).await, ["three.js"], "after {wait} ms");
    }
}

/// Only an answer, and then it isn't merged work anymore that shows as a change.
#[tokio::test]
async fn a_question_after_the_merge_changes_nothing() {
    let p = Place::new();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let task = w.start_task(&project, "fix it", Setting::AskMe).await;
    w.allow_all(&task, TaskState::Ready).await;
    merged(&mut w, &task, "One").await;
    w.ask(send_call(&task, "why like this?", When::AfterStep))
        .await
        .unwrap();
    w.allow_all(&task, TaskState::Answered).await;
    assert_eq!(w.task(&task).lines, Lines::default());
    assert!(files(&mut w, &task).await.is_empty());
    let seen = w.seen(&task).await;
    assert!(w.ask(merge(&task, seen, "No")).await.is_err());
    goes_on(&mut w, &task, "two.js").await;
    merged(&mut w, &task, "Two").await;
    assert_eq!(last_commit(&p), "Two\n\ntwo.js");
}

/// Git looks during the 10 seconds if the merge can be done. Undo doesn't wait for that, and neither does the user.
#[tokio::test]
async fn a_message_right_after_undo_is_never_refused() {
    let p = Place::new();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let task = w.start_task(&project, "fix it", Setting::AskMe).await;
    w.allow_all(&task, TaskState::Ready).await;
    let seen = w.seen(&task).await;
    w.ask(merge(&task, seen, "No")).await.unwrap();
    w.ask(Call::TaskMergeUndo { task: task.clone() })
        .await
        .unwrap();
    w.ask(send_call(&task, "append two.js", When::AfterStep))
        .await
        .unwrap();
    w.until("more work", |w| w.task(&task).state != TaskState::Ready)
        .await;
    w.allow_all(&task, TaskState::Ready).await;
    assert!(files(&mut w, &task).await.contains(&"two.js".to_string()));
}

/// Another window that asks for the list all the time.
async fn looks(p: &Place, task: &Id) -> tokio::task::JoinHandle<()> {
    let (mut other, task) = (p.window().await, task.clone());
    tokio::spawn(async move {
        loop {
            files(&mut other, &task).await;
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
    })
}

/// Windows ask for the list all the time, and the engine then looks at the files behind their back. None of that may stop
/// a message, an undo or a merge, or make a merge take half of the work.
#[tokio::test]
async fn looks_at_the_files_never_stand_in_the_way() {
    let p = Place::new();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let task = w.start_task(&project, "fix it", Setting::AskMe).await;
    w.allow_all(&task, TaskState::Ready).await;
    let looks = looks(&p, &task).await;
    merged(&mut w, &task, "One").await;
    for round in 0..4 {
        let file = format!("round{round}.js");
        w.ask(send_call(&task, &format!("append {file}"), When::AfterStep))
            .await
            .unwrap();
        w.until("the next round", |w| {
            w.task(&task).state != TaskState::Merged
        })
        .await;
        w.allow_all(&task, TaskState::Ready).await;
        let seen = w.seen(&task).await;
        w.ask(merge(&task, seen, "No")).await.unwrap();
        w.ask(Call::TaskMergeUndo { task: task.clone() })
            .await
            .unwrap();
        w.state(&task, TaskState::Ready).await;
        let name = format!("Round {round}");
        merged(&mut w, &task, &name).await;
        assert_eq!(last_commit(&p), format!("{name}\n\n{file}"));
        assert!(!looks.is_finished(), "a list failed");
    }
    looks.abort();
    assert_eq!(p.git(&["status", "--porcelain"]), "");
}

/// The same in the user's own folder, with a commit and an undo.
#[tokio::test]
async fn looks_at_the_files_never_stand_in_the_way_of_a_commit() {
    let p = Place::new();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let (setting, works) = (Setting::OnItsOwn, WorksIn::Folder);
    let task = crate::folder::start_in(&mut w, &project.id, "fix it", setting, works).await;
    w.state(&task, TaskState::Done).await;
    let looks = looks(&p, &task).await;
    for round in 0..6 {
        let file = format!("round{round}.js");
        let gone = format!("gone{round}.js");
        for file in [&file, &gone] {
            crate::folder::say(&mut w, &task, &format!("append {file}"), TaskState::Done).await;
        }
        let undo = Call::TaskUndo {
            task: task.clone(),
            from: None,
            files: Some(vec![gone.clone()]),
            look: false,
        };
        let undo = w.ask(undo).await;
        assert!(
            matches!(&undo, Ok(Reply::Undo { undo }) if undo.back == [gone.clone()]),
            "{undo:?}"
        );
        assert!(!p.project().join(gone).exists());
        let draft = match w.ask(Call::TaskCommitDraft { task: task.clone() }).await {
            Ok(Reply::CommitDraft { draft }) => draft,
            other => panic!("{other:?}"),
        };
        let name = format!("Round {round}");
        w.ask(Call::TaskCommit {
            task: task.clone(),
            seen: draft.state,
            message: name.clone(),
            leave: vec![],
        })
        .await
        .unwrap();
        let first = "\nsrc/cart.js\ntest/cart.test.js";
        let rest = if round == 0 { first } else { "" };
        assert_eq!(last_commit(&p), format!("{name}\n\n{file}{rest}"));
        assert!(!looks.is_finished(), "a list failed");
    }
    looks.abort();
    assert_eq!(p.git(&["status", "--porcelain"]), "");
}
