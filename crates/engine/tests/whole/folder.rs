//! Tasks that work in the user's own folder, and the way between that folder and an own copy.

use crate::window::*;
use protocol::*;
use std::path::Path;
use std::time::{Duration, Instant};
use tokio::time::sleep;

pub async fn start_in(
    w: &mut Window,
    project: &str,
    text: &str,
    setting: Setting,
    works: WorksIn,
) -> Id {
    let call = Call::TaskStart {
        subagent_model: None,
        project: project.into(),
        text: text.into(),
        files: vec![],
        agent: AgentKind::Fake,
        model: None,
        effort: None,
        setting,
        works: Some(works),
        after_plan: None,
        account: None,
        send: None,
        from: None,
    };
    let id = match w.ask(call).await {
        Ok(Reply::Task { task }) => task.id,
        other => panic!("{other:?}"),
    };
    // The answer can be here before the news of it.
    w.until("the task", |w| w.tasks.contains_key(&id)).await;
    id
}

/// How many turns of this task are over.
fn turns(w: &Window, task: &Id) -> usize {
    let done = |e: &&Event| e.task == *task && matches!(e.body, Body::TurnDone { .. });
    w.events.iter().filter(done).count()
}

/// Sends a message and waits until that turn is over.
pub async fn say(w: &mut Window, task: &Id, text: &str, end: TaskState) {
    let before = turns(w, task);
    w.ask(send_call(task, text, When::WhenDone)).await.unwrap();
    w.until("the end of the turn", |w| turns(w, task) > before)
        .await;
    w.state(task, end).await;
}

pub async fn files(w: &mut Window, task: &Id) -> Vec<String> {
    let call = Call::TaskFiles {
        task: task.clone(),
        from: None,
    };
    match w.ask(call).await {
        Ok(Reply::Files { files, .. }) => files.into_iter().map(|f| f.path).collect(),
        other => panic!("{other:?}"),
    }
}

pub async fn undo(
    w: &mut Window,
    task: &Id,
    from: Option<String>,
    files: Option<&[&str]>,
    look: bool,
) -> Undo {
    let files = files.map(|f| f.iter().map(|f| f.to_string()).collect());
    match w
        .ask(Call::TaskUndo {
            task: task.clone(),
            from,
            files,
            look,
        })
        .await
    {
        Ok(Reply::Undo { undo }) => undo,
        other => panic!("{other:?}"),
    }
}

pub async fn place(
    w: &mut Window,
    task: &Id,
    project: &str,
    works: WorksIn,
    bring: bool,
) -> Result<Task, Problem> {
    let call = Call::TaskPlace {
        task: task.clone(),
        project: project.into(),
        works,
        bring,
    };
    match w.ask(call).await {
        Ok(Reply::Task { task }) => Ok(task),
        Err(p) => Err(p),
        other => panic!("{other:?}"),
    }
}

pub fn read(folder: &Path, file: &str) -> String {
    std::fs::read_to_string(folder.join(file)).unwrap_or_default()
}

async fn snapshots(w: &mut Window, task: &Id) -> Vec<String> {
    let chat = w.chat(task).await;
    let moment = |e: Event| match e.body {
        Body::Snapshot { commit } => Some(commit),
        _ => None,
    };
    chat.into_iter().filter_map(moment).collect()
}

#[tokio::test]
async fn work_in_your_own_folder_is_there_at_once_and_undo_gives_every_byte_back() {
    let p = Place::new();
    let top = p.project();
    // What was there already: changed, staged and new.
    std::fs::write(
        top.join("package.json"),
        read(&top, "package.json") + "\n\n",
    )
    .unwrap();
    std::fs::write(top.join("staged.txt"), "mine\n").unwrap();
    p.git(&["add", "staged.txt"]);
    std::fs::write(top.join("notes.txt"), "my notes\n").unwrap();
    let names = [
        "package.json",
        "staged.txt",
        "notes.txt",
        "src/cart.js",
        "test/cart.test.js",
    ];
    let before = names.map(|f| read(&top, f));
    let git = |p: &Place| {
        let all = [
            &["status", "--porcelain"][..],
            &["diff", "--cached"],
            &["log", "--all", "--oneline"],
            &["stash", "list"],
            &["branch"],
        ];
        all.map(|args| p.git(args))
    };
    let was = git(&p);

    let _engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&top).await;
    let task = start_in(
        &mut w,
        &project.id,
        "fix it",
        Setting::AskMe,
        WorksIn::Folder,
    )
    .await;
    assert_eq!(
        w.task(&task).folder.as_deref(),
        Some(project.folder.as_str())
    );
    w.allow_all(&task, TaskState::Done).await;
    assert!(read(&top, "src/cart.js").contains("item.price * item.quantity"));
    assert_eq!(
        files(&mut w, &task).await,
        ["src/cart.js", "test/cart.test.js"]
    );
    assert!(
        w.task(&task).setup.is_none(),
        "there is nothing to get ready"
    );
    // The last choice counts for the next one.
    assert_eq!(w.projects[&project.id].works, Some(WorksIn::Folder));
    let merge = Call::TaskMerge {
        task: task.clone(),
        seen: String::new(),
        message: None,
    };
    let p2 = w.ask(merge).await.unwrap_err();
    assert!(p2.text.contains("your own folder"), "{}", p2.text);

    let goes = undo(&mut w, &task, None, None, true).await;
    assert_eq!(goes.back, ["src/cart.js", "test/cart.test.js"]);
    assert!(
        read(&top, "src/cart.js").contains("item.quantity"),
        "a look changed something"
    );
    assert_eq!(undo(&mut w, &task, None, None, false).await, goes);
    assert_eq!(names.map(|f| read(&top, f)), before);
    assert_eq!(git(&p), was);
    w.state(&task, TaskState::Answered).await;

    // And back again.
    let again = w
        .chat(&task)
        .await
        .into_iter()
        .rev()
        .find_map(|e| match e.body {
            Body::Undone { commit, .. } => Some(commit),
            _ => None,
        });
    undo(&mut w, &task, again, None, false).await;
    assert!(read(&top, "src/cart.js").contains("item.quantity"));
    w.state(&task, TaskState::Done).await;
}

#[tokio::test]
async fn undo_of_one_message_leaves_what_you_typed_afterwards() {
    let p = Place::new();
    let top = p.project();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&top).await;
    let task = start_in(
        &mut w,
        &project.id,
        "fix it",
        Setting::OnItsOwn,
        WorksIn::Folder,
    )
    .await;
    w.state(&task, TaskState::Done).await;
    say(&mut w, &task, "append src/cart.js", TaskState::Done).await;
    say(&mut w, &task, "append other.js", TaskState::Done).await;
    let fixed = read(&top, "src/cart.js");
    assert!(fixed.contains("one more line"));
    std::fs::write(top.join("src/cart.js"), format!("// mine\n{fixed}")).unwrap();

    let moments = snapshots(&mut w, &task).await;
    assert_eq!(moments.len(), 3);
    // Only one file of everything since the second message.
    let u = undo(
        &mut w,
        &task,
        Some(moments[1].clone()),
        Some(&["src/cart.js"]),
        false,
    )
    .await;
    assert_eq!(
        (u.back.len(), u.part, u.left.len()),
        (0, vec!["src/cart.js".to_string()], 0)
    );
    let now = read(&top, "src/cart.js");
    assert!(
        now.starts_with("// mine\n")
            && now.contains("item.quantity")
            && !now.contains("one more line"),
        "{now}"
    );
    assert!(top.join("other.js").exists());

    // You rewrote what it did: that stays, and it says so.
    std::fs::write(top.join("other.js"), "all mine\n").unwrap();
    let u = undo(&mut w, &task, None, Some(&["other.js"]), false).await;
    assert_eq!(
        (u.back.len(), u.part.len(), u.left[0].path.as_str()),
        (0, 0, "other.js")
    );
    assert_eq!(read(&top, "other.js"), "all mine\n");
}

#[tokio::test]
async fn two_tasks_in_one_folder_hear_of_each_other() {
    let p = Place::new();
    let top = p.project();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&top).await;
    let one = start_in(
        &mut w,
        &project.id,
        "fix it",
        Setting::OnItsOwn,
        WorksIn::Folder,
    )
    .await;
    w.state(&one, TaskState::Done).await;
    let two = start_in(
        &mut w,
        &project.id,
        "fix it",
        Setting::OnItsOwn,
        WorksIn::Folder,
    )
    .await;
    w.state(&two, TaskState::Answered).await;
    assert!(w.task(&one).also.is_empty());
    say(&mut w, &two, "append src/cart.js", TaskState::Done).await;
    let both = |w: &Window| {
        [&one, &two].map(|t| {
            w.task(t)
                .also
                .iter()
                .map(|a| a.task.clone())
                .collect::<Vec<_>>()
        })
    };
    w.until("both know", |w| {
        both(w) == [vec![two.clone()], vec![one.clone()]]
    })
    .await;
    assert_eq!(files(&mut w, &two).await, ["src/cart.js"]);
    // Only the part of the first goes out.
    let u = undo(&mut w, &one, None, None, false).await;
    assert_eq!(
        (u.back, u.part),
        (
            vec!["test/cart.test.js".to_string()],
            vec!["src/cart.js".to_string()]
        )
    );
    let now = read(&top, "src/cart.js");
    assert!(
        now.contains("one more line") && now.contains("sum += item.price;"),
        "{now}"
    );
}

#[tokio::test]
async fn a_second_task_hears_that_another_one_works_there() {
    let p = Place::new();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let one = start_in(
        &mut w,
        &project.id,
        "fix it",
        Setting::AskMe,
        WorksIn::Folder,
    )
    .await;
    w.state(&one, TaskState::Question).await;
    assert!(w.task(&one).beside.is_empty());
    let two = start_in(
        &mut w,
        &project.id,
        "hello",
        Setting::AskMe,
        WorksIn::Folder,
    )
    .await;
    assert_eq!(w.task(&two).beside, std::slice::from_ref(&one));
    let three = start_in(&mut w, &project.id, "hello", Setting::AskMe, WorksIn::Copy).await;
    assert!(
        w.task(&three).beside.is_empty(),
        "a copy is in nobody's way"
    );
}

#[tokio::test]
async fn it_says_before_something_goes_what_would_be_lost_for_good() {
    let p = Place::new();
    let top = p.project();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&top).await;
    let task = start_in(
        &mut w,
        &project.id,
        "fix it",
        Setting::OnItsOwn,
        WorksIn::Folder,
    )
    .await;
    w.state(&task, TaskState::Done).await;
    std::fs::File::create(top.join("film.mov"))
        .unwrap()
        .set_len(101_000_000)
        .unwrap();
    let ask = |paths: &[&str]| Call::TaskLost {
        task: task.clone(),
        paths: paths.iter().map(|p| p.to_string()).collect(),
    };
    let Ok(Reply::Lost { lost }) = w.ask(ask(&["src", "*.mov"])).await else {
        panic!()
    };
    assert_eq!(
        (lost.count, lost.bytes, lost.files[0].path.as_str()),
        (1, 101_000_000, "film.mov")
    );
    let Ok(Reply::Lost { lost }) = w.ask(ask(&["src", "package.json"])).await else {
        panic!()
    };
    assert_eq!(lost.count, 0);
    let Ok(Reply::Held { held }) = w.ask(Call::HeldRead {}).await else {
        panic!()
    };
    assert!(held.is_empty());
    assert!(
        w.ask(Call::HeldDelete {
            id: "nothing".into()
        })
        .await
        .is_err()
    );
}

#[tokio::test]
async fn after_a_crash_in_the_middle_nothing_is_lost_and_undo_still_works() {
    let p = Place::new();
    let top = p.project();
    let before = read(&top, "src/cart.js");
    let engine = p.start("3");
    let mut w = p.window().await;
    let project = w.add_project(&top).await;
    let task = start_in(
        &mut w,
        &project.id,
        "fix it",
        Setting::OnItsOwn,
        WorksIn::Folder,
    )
    .await;
    // Its first edit is done, and it's still working.
    let began = Instant::now();
    while read(&top, "src/cart.js") == before {
        assert!(began.elapsed() < Duration::from_secs(30), "no edit came");
        sleep(Duration::from_millis(2)).await;
    }
    drop(engine);
    std::fs::write(top.join("mine.txt"), "typed while Savrion was gone\n").unwrap();
    let _engine = p.start("50");
    let mut w = p.window().await;
    w.state(&task, TaskState::Stopped).await;
    let changed = files(&mut w, &task).await;
    assert!(
        changed.contains(&"src/cart.js".to_string()) && !changed.contains(&"mine.txt".to_string()),
        "{changed:?}"
    );
    let u = undo(&mut w, &task, None, None, false).await;
    if !u.left.is_empty() {
        // It ended before the agent said that the edit was done, so it could be yours. You can say that it isn't.
        assert_eq!((u.left.len(), u.left[0].path.as_str()), (1, "src/cart.js"));
        assert_ne!(read(&top, "src/cart.js"), before);
        let u = undo(&mut w, &task, None, Some(&["src/cart.js"]), false).await;
        assert_eq!((u.back.len(), u.left.len()), (1, 0), "{u:?}");
    }
    assert_eq!(read(&top, "src/cart.js"), before);
    assert_eq!(read(&top, "mine.txt"), "typed while Savrion was gone\n");
    // And the chat goes on.
    say(&mut w, &task, "append src/cart.js", TaskState::Done).await;
}

#[tokio::test]
async fn a_commit_has_only_this_task_and_your_staged_files_stay() {
    let p = Place::new();
    let top = p.project();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&top).await;
    std::fs::write(top.join("staged.txt"), "mine\n").unwrap();
    p.git(&["add", "staged.txt"]);
    std::fs::write(top.join("notes.txt"), "mine too\n").unwrap();
    let task = start_in(
        &mut w,
        &project.id,
        "fix the total",
        Setting::OnItsOwn,
        WorksIn::Folder,
    )
    .await;
    w.state(&task, TaskState::Done).await;
    let draft = match w.ask(Call::TaskCommitDraft { task: task.clone() }).await {
        Ok(Reply::CommitDraft { draft }) => draft,
        other => panic!("{other:?}"),
    };
    assert_eq!(
        (draft.branch.as_str(), draft.files.len(), draft.left.len()),
        ("main", 2, 0)
    );
    assert!(
        draft
            .message
            .starts_with("fix the total\n\n- src/cart.js: Count the quantity"),
        "{}",
        draft.message
    );
    let call = Call::TaskCommit {
        task: task.clone(),
        seen: draft.state,
        message: draft.message,
        leave: vec![],
    };
    w.ask(call).await.unwrap();
    let changed = p.git(&["show", "--name-only", "--format=%s", "HEAD"]);
    assert_eq!(changed, "fix the total\n\nsrc/cart.js\ntest/cart.test.js");
    assert_eq!(
        p.git(&["status", "--porcelain"]),
        "A  staged.txt\n?? notes.txt"
    );
    assert!(
        w.chat(&task)
            .await
            .iter()
            .any(|e| matches!(&e.body, Body::Committed { branch, .. } if branch == "main"))
    );
}

#[tokio::test]
async fn it_works_in_a_folder_without_git() {
    let p = Place::new();
    let top = p.data().parent().unwrap().join("plain");
    std::fs::create_dir_all(top.join("src")).unwrap();
    std::fs::write(top.join("src/cart.js"), "let a = 1;\n").unwrap();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&top).await;
    let task = start_in(
        &mut w,
        &project.id,
        "make a tiny snake game",
        Setting::OnItsOwn,
        WorksIn::Folder,
    )
    .await;
    w.state(&task, TaskState::Done).await;
    assert!(!top.join(".git").exists());
    say(&mut w, &task, "append src/cart.js", TaskState::Done).await;
    let draft = w.ask(Call::TaskCommitDraft { task: task.clone() }).await;
    assert!(draft.is_err(), "{draft:?}");
    let u = undo(&mut w, &task, None, None, false).await;
    assert_eq!((u.back.len(), u.left.len()), (4, 0), "{u:?}");
    let left: Vec<_> = std::fs::read_dir(&top)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(
        (left.len(), read(&top, "src/cart.js").as_str()),
        (1, "let a = 1;\n"),
        "{left:?}"
    );
}

#[tokio::test]
async fn from_the_folder_to_a_copy_and_back() {
    let p = Place::new();
    let top = p.project();
    let before = read(&top, "src/cart.js");
    let _engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&top).await;
    let task = start_in(
        &mut w,
        &project.id,
        "fix it",
        Setting::OnItsOwn,
        WorksIn::Folder,
    )
    .await;
    w.state(&task, TaskState::Done).await;
    let fixed = read(&top, "src/cart.js");

    let t = place(&mut w, &task, &project.id, WorksIn::Copy, true)
        .await
        .unwrap();
    assert_eq!((t.works, t.folder), (WorksIn::Copy, None));
    w.state(&task, TaskState::Ready).await;
    w.until("the folder is clean", |_| {
        read(&top, "src/cart.js") == before
    })
    .await;
    assert_eq!(p.git(&["status", "--porcelain"]), "");
    let copy = p.data().join("copies").join(&task);
    assert_eq!(read(&copy, "src/cart.js"), fixed);
    assert_eq!(
        files(&mut w, &task).await,
        ["src/cart.js", "test/cart.test.js"]
    );

    // In the same chat, and now in the copy.
    say(&mut w, &task, "append src/cart.js", TaskState::Ready).await;
    assert_eq!(read(&top, "src/cart.js"), before);
    let more = read(&copy, "src/cart.js");
    // Without its work it can't leave the copy.
    assert!(
        place(&mut w, &task, &project.id, WorksIn::Folder, false)
            .await
            .is_err()
    );
    // You changed the same lines in the meantime: then nothing moves at all.
    std::fs::write(top.join("src/cart.js"), "all mine\n").unwrap();
    let no = place(&mut w, &task, &project.id, WorksIn::Folder, true)
        .await
        .unwrap_err();
    assert!(no.text.contains("src/cart.js"), "{}", no.text);
    assert_eq!(
        (
            read(&top, "src/cart.js").as_str(),
            read(&copy, "src/cart.js")
        ),
        ("all mine\n", more.clone())
    );
    std::fs::write(top.join("src/cart.js"), &before).unwrap();

    place(&mut w, &task, &project.id, WorksIn::Folder, true)
        .await
        .unwrap();
    w.state(&task, TaskState::Done).await;
    assert_eq!(read(&top, "src/cart.js"), more);
    w.until("the copy is gone", |_| !copy.exists()).await;
    let u = undo(&mut w, &task, None, None, false).await;
    assert!(u.left.is_empty(), "{u:?}");
    assert_eq!(
        (read(&top, "src/cart.js"), p.git(&["status", "--porcelain"])),
        (before, String::new())
    );
    let moves = w
        .chat(&task)
        .await
        .into_iter()
        .filter(|e| matches!(e.body, Body::Placed { .. }))
        .count();
    assert_eq!(moves, 2);
}

/// You type in the same files while the agent works in them, again and again.
#[tokio::test]
async fn nothing_you_type_while_it_works_is_ever_lost() {
    let p = Place::new();
    let top = p.project();
    let _engine = p.start("20");
    let mut w = p.window().await;
    let project = w.add_project(&top).await;
    let task = start_in(
        &mut w,
        &project.id,
        "fix it",
        Setting::OnItsOwn,
        WorksIn::Folder,
    )
    .await;
    w.state(&task, TaskState::Done).await;
    let mut mine = vec![];
    for n in 0..12 {
        let (shared, own) = (top.join("src/cart.js"), top.join(format!("mine {n}.txt")));
        let before = turns(&w, &task);
        w.ask(send_call(&task, "append src/cart.js", When::WhenDone))
            .await
            .unwrap();
        sleep(Duration::from_millis(n * 7)).await;
        std::fs::write(&own, format!("{n}")).unwrap();
        mine.push((own, format!("{n}")));
        w.until("the end of the turn", |w| turns(w, &task) > before)
            .await;
        w.state(&task, TaskState::Done).await;
        let line = format!("// typed by me {n}\n");
        std::fs::write(&shared, line + &std::fs::read_to_string(&shared).unwrap()).unwrap();
    }
    w.until("it's quiet", |w| {
        w.task(&task).queue.is_empty() && w.task(&task).state == TaskState::Done
    })
    .await;
    let u = undo(&mut w, &task, None, None, false).await;
    for (file, text) in mine {
        assert_eq!(
            std::fs::read_to_string(&file).unwrap_or_default(),
            text,
            "{file:?}: {u:?}"
        );
    }
    let now = read(&top, "src/cart.js");
    for n in 0..12 {
        assert!(
            now.contains(&format!("// typed by me {n}\n")),
            "{n} is gone: {now}\n{u:?}"
        );
    }
}

/// How long it takes until the agent has the message, in a copy of nothing and in a large folder.
/// `cargo test -p engine -j 4 --release --test whole how_fast -- --ignored --nocapture`
#[tokio::test]
#[ignore = "makes 100,000 files"]
async fn how_fast_a_message_starts_in_a_large_folder() {
    let p = Place::new();
    let top = p.project();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&top).await;
    for round in ["small folder", "large folder"] {
        if round == "large folder" {
            for d in 0..1000 {
                let dir = top.join(format!("many/{}/{d}", d % 10));
                std::fs::create_dir_all(&dir).unwrap();
                for f in 0..100 {
                    std::fs::write(dir.join(format!("{f}.txt")), format!("{d} {f}\n")).unwrap();
                }
            }
        }
        for what in ["first message", "second message", "third message"] {
            let began = Instant::now();
            let task = start_in(
                &mut w,
                &project.id,
                "make a tiny snake game",
                Setting::OnItsOwn,
                WorksIn::Folder,
            )
            .await;
            let read = |w: &Window| {
                w.events
                    .iter()
                    .any(|e| e.task == task && matches!(e.body, Body::User { .. }))
            };
            while !read(&w) {
                assert!(began.elapsed() < Duration::from_secs(600));
                w.hear().await;
            }
            println!("{round}, {what}: {} ms", began.elapsed().as_millis());
            w.until("the end", |w| {
                !matches!(
                    w.task(&task).state,
                    TaskState::Working | TaskState::Starting
                )
            })
            .await;
        }
    }
}
