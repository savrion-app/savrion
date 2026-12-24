//! Going back to an earlier message, bringing the newer part back, and a new chat that goes on from a message.

use crate::folder::{files, read, say, start_in};
use crate::window::*;
use protocol::*;
use std::collections::BTreeMap;
use std::path::Path;

/// The numbers of the messages of the user in this chat, by their text.
async fn messages(w: &mut Window, task: &Id) -> Vec<(String, Id)> {
    let said = |e: Event| match e.body {
        Body::User { id, text, .. } => Some((text, id)),
        _ => None,
    };
    w.chat(task).await.into_iter().filter_map(said).collect()
}

async fn message(w: &mut Window, task: &Id, text: &str) -> Id {
    let all = messages(w, task).await;
    all.iter()
        .find(|m| m.0 == text)
        .unwrap_or_else(|| panic!("no {text} in {all:?}"))
        .1
        .clone()
}

async fn look(w: &mut Window, task: &Id, message: &Id) -> BackLook {
    match w
        .ask(Call::TaskBackLook {
            task: task.clone(),
            message: message.clone(),
        })
        .await
    {
        Ok(Reply::Back { look }) => look,
        other => panic!("{other:?}"),
    }
}

fn changes(look: &BackLook) -> Vec<String> {
    look.undo
        .iter()
        .flat_map(|u| u.back.iter().chain(&u.part).cloned())
        .collect()
}

/// What the window does: look, and then go back with exactly that.
pub async fn back(w: &mut Window, task: &Id, text: &str, files: bool) -> Task {
    let message = message(w, task, text).await;
    let mut seen = changes(&look(w, task, &message).await);
    // While it works there can be more files a moment later. Then the user sees those first.
    for _ in 0..3 {
        let call = Call::TaskBack {
            task: task.clone(),
            message: message.clone(),
            files,
            seen,
            leave: vec![],
        };
        match w.ask(call).await {
            Ok(Reply::Task { task }) => return swapped(w, task).await,
            Ok(Reply::Back { look }) => seen = changes(&look),
            other => panic!("{other:?}"),
        }
    }
    panic!("the files never stayed the same");
}

/// The reply can be here before the news of it.
async fn swapped(w: &mut Window, t: Task) -> Task {
    // The first update can switch chats before the last queued message is returned.
    w.until("the other chat through the last reported event", |w| {
        w.tasks
            .get(&t.id)
            .is_some_and(|x| x.chat == t.chat && x.seq >= t.seq)
    })
    .await;
    t
}

pub async fn bring(w: &mut Window, task: &Id, kept: &Id) -> Task {
    match w
        .ask(Call::TaskBackUndo {
            task: task.clone(),
            kept: kept.clone(),
        })
        .await
    {
        Ok(Reply::Task { task }) => swapped(w, task).await,
        other => panic!("{other:?}"),
    }
}

async fn branch(w: &mut Window, task: &Id, upto: Option<Id>) -> Id {
    let made = match w
        .ask(Call::TaskBranch {
            task: task.clone(),
            upto,
        })
        .await
    {
        Ok(Reply::Task { task }) => task.id,
        other => panic!("{other:?}"),
    };
    w.until("the branch", |w| w.tasks.contains_key(&made)).await;
    made
}

/// Asks the test agent what it remembers.
async fn knows(w: &mut Window, task: &Id, end: TaskState) -> String {
    say(w, task, "what do you know?", end).await;
    let words = |e: &Event| match &e.body {
        Body::Agent { text, .. }
            if e.task == *task
                && (text.starts_with("I know") || text.starts_with("I don't know")) =>
        {
            Some(text.clone())
        }
        _ => None,
    };
    w.events.iter().rev().find_map(words).unwrap()
}

/// Everything in a folder, without what Git keeps.
fn all(top: &Path) -> BTreeMap<String, Vec<u8>> {
    fn add(top: &Path, dir: &Path, all: &mut BTreeMap<String, Vec<u8>>) {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let (path, name) = (e.path(), e.file_name());
            match path.is_dir() {
                true if name == ".git" => {}
                true => add(top, &path, all),
                false => {
                    let name = path
                        .strip_prefix(top)
                        .unwrap()
                        .to_string_lossy()
                        .replace('\\', "/");
                    all.insert(name, std::fs::read(&path).unwrap());
                }
            }
        }
    }
    let mut found = BTreeMap::new();
    add(top, top, &mut found);
    found
}

fn bodies(chat: &[Event]) -> Vec<&Body> {
    chat.iter().map(|e| &e.body).collect()
}

#[tokio::test]
async fn going_back_takes_the_files_the_chat_and_the_memory_along_and_all_of_it_comes_back() {
    let p = Place::new();
    let top = p.project();
    let engine = p.start("50");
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
    let then = all(&top);
    say(&mut w, &task, "append one.js", TaskState::Done).await;
    say(&mut w, &task, "append src/cart.js", TaskState::Done).await;
    // The user's own work from after that message.
    std::fs::write(top.join("mine.txt"), "mine\n").unwrap();
    let fixed = read(&top, "src/cart.js");
    std::fs::write(top.join("src/cart.js"), format!("// mine\n{fixed}")).unwrap();
    let (newest, old) = (all(&top), w.chat(&task).await);

    let id = message(&mut w, &task, "append one.js").await;
    let seen = look(&mut w, &task, &id).await;
    assert_eq!(
        (seen.messages, seen.forgets, seen.busy),
        (2, Forgets::Cut, false)
    );
    let mut files = changes(&seen);
    files.sort();
    assert_eq!(files, ["one.js", "src/cart.js"]);
    assert_eq!(all(&top), newest, "a look changes nothing");

    // With another list than the user saw nothing happens either.
    let call = Call::TaskBack {
        task: task.clone(),
        message: id,
        files: true,
        seen: vec!["one.js".into()],
        leave: vec![],
    };
    assert!(matches!(w.ask(call).await, Ok(Reply::Back { .. })));
    assert_eq!(
        (all(&top), w.chat(&task).await),
        (newest.clone(), old.clone())
    );

    let t = back(&mut w, &task, "append one.js", true).await;
    assert_eq!(
        (t.kept.len(), t.kept[0].messages, t.kept[0].files),
        (1, 2, 2)
    );
    assert_eq!(t.kept[0].text, "append one.js");
    assert_eq!(read(&top, "mine.txt"), "mine\n");
    assert_eq!(
        read(&top, "src/cart.js"),
        format!("// mine\n{}", String::from_utf8_lossy(&then["src/cart.js"]))
    );
    assert!(!top.join("one.js").exists());
    let chat = w.chat(&task).await;
    assert!(matches!(
        chat.last().unwrap().body,
        Body::Back {
            messages: 2,
            brought: false,
            problem: None,
            ..
        }
    ));
    assert_eq!(messages(&mut w, &task).await.len(), 1);

    // Also after a restart.
    drop(engine);
    let _engine = p.start("50");
    let mut w = p.window().await;
    let kept = w.task(&task).kept[0].id.clone();
    let t = bring(&mut w, &task, &kept).await;
    assert!(
        t.kept.is_empty(),
        "nothing was said in between, so there is nothing to keep: {:?}",
        t.kept
    );
    assert_eq!(all(&top), newest);
    let chat = w.chat(&task).await;
    assert_eq!(
        bodies(&chat)[..old.len()],
        bodies(&old)[..],
        "every word is back"
    );
    assert!(matches!(
        chat.last().unwrap().body,
        Body::Back { brought: true, .. }
    ));
}

#[tokio::test]
async fn the_agent_does_not_know_what_was_taken_out_and_knows_it_again_after() {
    let p = Place::new();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let task = w.start_task(&project, "fix it", Setting::OnItsOwn).await;
    w.state(&task, TaskState::Ready).await;
    for text in ["apple", "pear", "cherry"] {
        say(&mut w, &task, text, TaskState::Ready).await;
    }
    let fixed = files(&mut w, &task).await;
    back(&mut w, &task, "pear", false).await;
    let words = knows(&mut w, &task, TaskState::Ready).await;
    assert!(
        words.contains("fix it") && words.contains("apple"),
        "{words}"
    );
    assert!(
        !words.contains("pear") && !words.contains("cherry"),
        "{words}"
    );
    assert_eq!(files(&mut w, &task).await, fixed, "only the chat");

    // Something was said in between, so both stay.
    let kept = w.task(&task).kept[0].id.clone();
    let t = bring(&mut w, &task, &kept).await;
    assert_eq!(
        (t.kept.len(), t.kept[0].text.as_str(), t.kept[0].messages),
        (1, "what do you know?", 1)
    );
    let words = knows(&mut w, &task, TaskState::Ready).await;
    assert!(
        words.contains("pear") && words.contains("cherry"),
        "{words}"
    );
    // And the other way around.
    let t = bring(&mut w, &task, &t.kept[0].id).await;
    assert_eq!(t.kept.len(), 1);
    let words = knows(&mut w, &task, TaskState::Ready).await;
    assert!(
        words.contains("apple") && !words.contains("pear"),
        "{words}"
    );
}

#[tokio::test]
async fn twice_back_is_one_newer_part() {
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
    for text in ["append a.js", "append b.js"] {
        say(&mut w, &task, text, TaskState::Done).await;
    }
    let (newest, old) = (all(&top), w.chat(&task).await);
    back(&mut w, &task, "append b.js", true).await;
    assert!(!top.join("b.js").exists() && top.join("a.js").exists());
    let t = back(&mut w, &task, "append a.js", true).await;
    assert!(!top.join("a.js").exists());
    assert_eq!(
        (t.kept.len(), t.kept[0].messages, t.kept[0].text.as_str()),
        (1, 2, "append a.js")
    );
    // To the very first message: an empty chat, and the folder as the user had it.
    let t = back(&mut w, &task, "fix it", true).await;
    assert_eq!((t.kept.len(), t.kept[0].messages), (1, 3));
    assert_eq!(p.git(&["status", "--porcelain"]), "");
    let t = bring(&mut w, &task, &t.kept[0].id).await;
    assert!(t.kept.is_empty());
    assert_eq!(all(&top), newest);
    let chat = w.chat(&task).await;
    assert_eq!(bodies(&chat)[..old.len()], bodies(&old)[..]);
}

#[tokio::test]
async fn while_it_works_it_stops_first_and_what_waits_comes_back_to_you() {
    let p = Place::new();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let task = w.start_task(&project, "fix it", Setting::AskMe).await;
    w.allow_all(&task, TaskState::Ready).await;
    w.ask(send_call(&task, "append x.js", When::WhenDone))
        .await
        .unwrap();
    w.state(&task, TaskState::Question).await;
    w.ask(send_call(&task, "this still waits", When::WhenDone))
        .await
        .unwrap();
    w.until("the queue", |w| w.task(&task).queue.len() == 1)
        .await;
    let id = message(&mut w, &task, "append x.js").await;
    assert!(look(&mut w, &task, &id).await.busy);
    let t = back(&mut w, &task, "append x.js", true).await;
    assert_eq!(
        (t.state, t.queue.len(), t.question.is_none()),
        (TaskState::Ready, 0, true)
    );
    let kept = t.kept[0].id.clone();
    let words = knows(&mut w, &task, TaskState::Ready).await;
    assert!(
        words.contains("fix it") && !words.contains("x.js"),
        "{words}"
    );

    bring(&mut w, &task, &kept).await;
    let chat = w.chat(&task).await;
    let unsent = |b: &&Body| matches!(b, Body::Unsent { text, .. } if text == "this still waits");
    assert_eq!(bodies(&chat).into_iter().filter(unsent).count(), 1);
    assert!(w.task(&task).queue.is_empty());
    // It was stopped in the middle, and Continue goes on there.
    assert!(
        chat.iter()
            .any(|e| matches!(e.body, Body::TurnStopped { .. }))
    );
}

#[tokio::test]
async fn after_a_merge_only_the_chat_goes_back() {
    let p = Place::new();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let task = w.start_task(&project, "fix it", Setting::OnItsOwn).await;
    w.state(&task, TaskState::Ready).await;
    say(&mut w, &task, "append more.js", TaskState::Ready).await;
    let seen = w.seen(&task).await;
    w.ask(Call::TaskMerge {
        task: task.clone(),
        seen,
        message: None,
    })
    .await
    .unwrap();
    let id = message(&mut w, &task, "append more.js").await;
    let call = Call::TaskBack {
        task: task.clone(),
        message: id.clone(),
        files: false,
        seen: vec![],
        leave: vec![],
    };
    assert!(w.ask(call).await.unwrap_err().text.contains("merged"));
    w.state(&task, TaskState::Merged).await;
    let seen = look(&mut w, &task, &id).await;
    assert!(
        seen.undo.is_none() && seen.stay.as_ref().unwrap().contains("merged"),
        "{seen:?}"
    );
    back(&mut w, &task, "append more.js", false).await;
    assert_eq!(messages(&mut w, &task).await.len(), 1);
    assert_eq!(
        p.git(&["log", "--format=%s"]).lines().count(),
        2,
        "the commit stays"
    );
}

#[tokio::test]
async fn a_crash_at_any_moment_leaves_one_whole_chat_with_its_files() {
    let p = Place::new();
    let top = p.project();
    let start = || {
        let mut c = p.command("100", &["--fake"]);
        Engine(
            c.env("SAVRION_FAKE_MEMORY", p.data().join("memory"))
                .spawn()
                .unwrap(),
        )
    };
    let mut engine = start();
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
    let older = all(&top);
    for text in ["append a.js", "append src/cart.js"] {
        say(&mut w, &task, text, TaskState::Done).await;
    }
    let newest = all(&top);
    let (mut went, mut stayed, mut rounds) = (0, 0, vec![]);
    // Kills from 0 to 585 ms after the call. When a busy or quick machine puts them all on one side of the go-back,
    // a finer sweep follows near the start, where the go-back begins.
    for n in 0..28u64 {
        if n >= 14 && went > 0 && stayed > 0 {
            break;
        }
        let wait = if n < 14 { n * 45 } else { (n - 14) * 5 };
        let message = message(&mut w, &task, "append a.js").await;
        let seen = changes(&look(&mut w, &task, &message).await);
        w.send(
            90_000 + n,
            Call::TaskBack {
                task: task.clone(),
                message,
                files: true,
                seen,
                leave: vec![],
            },
        )
        .await;
        tokio::time::sleep(std::time::Duration::from_millis(wait)).await;
        drop(engine);
        engine = start();
        w = p.window().await;
        // The files follow by themselves after the start.
        let is = |e: &Event| matches!(e.body, Body::Back { .. });
        let mut t = w.task(&task).clone();
        if !t.kept.is_empty() {
            let began = std::time::Instant::now();
            while !w.chat(&task).await.last().is_some_and(is) {
                assert!(began.elapsed().as_secs() < 30, "the files never followed");
                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
            }
            assert_eq!(all(&top), older, "round {n}");
            t = w.task(&task).clone();
            assert_eq!(t.kept.len(), 1);
            bring(&mut w, &task, &t.kept[0].id).await;
            went += 1;
            rounds.push(format!("{wait} ms: went"));
        } else {
            stayed += 1;
            rounds.push(format!("{wait} ms: stayed"));
        }
        assert_eq!(all(&top), newest, "round {n}");
        assert_eq!(messages(&mut w, &task).await.len(), 3, "round {n}");
    }
    assert!(
        went > 0 && stayed > 0,
        "it never crashed in between: {went} and {stayed}. {rounds:?}"
    );
    let words = knows(&mut w, &task, TaskState::Done).await;
    assert!(
        words.contains("a.js") && words.contains("cart.js"),
        "{words}"
    );
}

#[tokio::test]
async fn a_branch_in_the_same_folder_goes_on_beside_the_old_chat() {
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
    say(&mut w, &task, "append a.js", TaskState::Done).await;
    say(&mut w, &task, "cherry", TaskState::Done).await;
    let (old, now) = (w.chat(&task).await, all(&top));
    let from = message(&mut w, &task, "cherry").await;
    let new = branch(&mut w, &task, Some(from)).await;
    let t = w.task(&new).clone();
    assert_eq!(
        (t.works, t.folder.clone()),
        (WorksIn::Folder, w.task(&task).folder.clone())
    );
    assert_eq!(t.title, format!("{} (2)", w.task(&task).title));
    assert_eq!(all(&top), now, "the files stay");
    let words = knows(&mut w, &new, TaskState::Answered).await;
    assert!(
        words.contains("a.js") && !words.contains("cherry"),
        "{words}"
    );
    assert_eq!(w.chat(&task).await, old, "the old chat is as it was");
    let words = knows(&mut w, &task, TaskState::Done).await;
    assert!(words.contains("cherry"), "{words}");
    // Undo of the branch is only about what the branch did.
    say(&mut w, &new, "append c.js", TaskState::Done).await;
    assert_eq!(files(&mut w, &new).await, ["c.js"]);
    let mut both = files(&mut w, &task).await;
    both.retain(|f| f == "c.js");
    assert!(both.is_empty());
}

#[tokio::test]
async fn an_idle_branch_does_not_block_project_removal() {
    let p = Place::new();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let task = w.start_task(&project, "fix it", Setting::OnItsOwn).await;
    w.state(&task, TaskState::Ready).await;
    let new = branch(&mut w, &task, None).await;
    assert_eq!(w.task(&new).state, TaskState::Ready);
    // The branch only needs setup if the user sends it a message.
    w.ask(Call::ProjectRemove {
        project: project.id,
    })
    .await
    .unwrap();
    w.until("no project", |w| {
        w.projects.is_empty() && w.tasks.is_empty()
    })
    .await;
}

#[tokio::test]
async fn a_branch_of_a_task_with_its_own_copy_gets_a_copy_as_it_was_then() {
    let p = Place::new();
    let engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let task = w.start_task(&project, "fix it", Setting::OnItsOwn).await;
    w.state(&task, TaskState::Ready).await;
    say(&mut w, &task, "append a.js", TaskState::Ready).await;
    say(&mut w, &task, "append b.js", TaskState::Ready).await;
    let from = message(&mut w, &task, "append b.js").await;
    let new = branch(&mut w, &task, Some(from)).await;
    assert_eq!(
        files(&mut w, &new).await,
        ["a.js", "src/cart.js", "test/cart.test.js"]
    );
    assert_eq!(w.task(&new).works, WorksIn::Copy);
    let words = knows(&mut w, &new, TaskState::Ready).await;
    assert!(words.contains("a.js") && !words.contains("b.js"), "{words}");
    say(&mut w, &new, "append c.js", TaskState::Ready).await;
    assert_eq!(
        files(&mut w, &task).await,
        ["a.js", "b.js", "src/cart.js", "test/cart.test.js"]
    );

    // The whole chat, and after a restart both are there.
    let last = branch(&mut w, &new, None).await;
    assert_eq!(
        files(&mut w, &last).await,
        ["a.js", "c.js", "src/cart.js", "test/cart.test.js"]
    );
    drop(engine);
    let _engine = p.start("50");
    let mut w = p.window().await;
    assert_eq!(w.tasks.len(), 3);
    let said = messages(&mut w, &last).await;
    assert_eq!(said.len(), 4, "{said:?}");
    // It merges like any other.
    let seen = w.seen(&new).await;
    w.ask(Call::TaskMerge {
        task: new.clone(),
        seen,
        message: None,
    })
    .await
    .unwrap();
    w.until("the end of the merge", |w| {
        !matches!(w.task(&new).state, TaskState::Ready | TaskState::Merging)
    })
    .await;
    assert_eq!(w.task(&new).state, TaskState::Merged);
    assert!(p.project().join("c.js").exists() && !p.project().join("b.js").exists());
}

#[tokio::test]
async fn the_summary_for_another_agent_can_be_changed_first() {
    let p = Place::new();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let task = w.start_task(&project, "fix it", Setting::OnItsOwn).await;
    w.state(&task, TaskState::Ready).await;
    let Ok(Reply::Text { text }) = w.ask(Call::TaskHandover { task: task.clone() }).await else {
        panic!()
    };
    assert!(text.contains("1. fix it"), "{text}");
    assert_eq!(w.task(&task).agent, AgentKind::Fake, "nothing moved yet");
    let moves = Call::TaskMove {
        task: task.clone(),
        agent: AgentKind::Claude,
        model: None,
        until: None,
        limit: None,
        account: None,
        handover: Some(format!("{text}\nUse tabs, please.")),
    };
    w.ask(moves).await.unwrap();
    let chat = w.chat(&task).await;
    let given = chat.iter().find_map(|e| match &e.body {
        Body::Moved { handover, .. } => Some(handover.clone()),
        _ => None,
    });
    let given = given.unwrap();
    assert!(
        given.contains("Use tabs, please.") && given.contains("handover notes.md"),
        "{given}"
    );

    // Back to before the move: the old agent goes on, with what it knew.
    say(&mut w, &task, "append x.js", TaskState::Ready).await;
    let t = back(&mut w, &task, "fix it", false).await;
    assert_eq!(t.agent, AgentKind::Fake);
}

#[tokio::test]
async fn after_a_limit_it_goes_on_by_itself_also_after_a_restart() {
    let p = Place::new();
    let start = || {
        let mut c = p.command("50", &["--fake"]);
        Engine(
            c.env("SAVRION_FAKE_LIMITS", "5 hours=100@25s;Week=40")
                .spawn()
                .unwrap(),
        )
    };
    let engine = start();
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let task = w.start_task(&project, "fix it", Setting::OnItsOwn).await;
    w.state(&task, TaskState::Failed).await;
    assert!(
        w.task(&task).goes_on.is_none(),
        "only when the user says so"
    );
    let on = |on| Call::TaskGoesOn {
        task: task.clone(),
        on,
    };
    let Ok(Reply::Task { task: t }) = w.ask(on(true)).await else {
        panic!()
    };
    let at = t
        .goes_on
        .unwrap()
        .at
        .expect("the moment that it starts again");
    // Off and on again gives the same moment.
    let Ok(Reply::Task { task: t }) = w.ask(on(false)).await else {
        panic!()
    };
    assert!(t.goes_on.is_none());
    let Ok(Reply::Task { task: t }) = w.ask(on(true)).await else {
        panic!()
    };
    assert_eq!(t.goes_on.unwrap().at.as_ref(), Some(&at));
    drop(engine);
    let _engine = p.start("50");
    let mut w = p.window().await;
    assert_eq!(
        w.task(&task).goes_on.as_ref().unwrap().at.as_ref(),
        Some(&at)
    );
    w.until("it goes on", |w| w.task(&task).state != TaskState::Failed)
        .await;
    w.state(&task, TaskState::Answered).await;
    let chat = w.chat(&task).await;
    assert_eq!(
        chat.iter()
            .filter(|e| matches!(e.body, Body::WentOn {}))
            .count(),
        1
    );
    let t = w.task(&task);
    assert_eq!(
        t.goes_on,
        Some(GoesOn { at: None }),
        "it stays switched on for the next time"
    );
}

#[tokio::test]
async fn a_file_that_you_leave_out_stays_and_subagents_stop() {
    let p = Place::new();
    let top = p.project();
    let _engine = p.start("5");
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
    say(&mut w, &task, "append a.js", TaskState::Done).await;
    say(&mut w, &task, "append b.js", TaskState::Done).await;
    let id = message(&mut w, &task, "append a.js").await;
    let seen = changes(&look(&mut w, &task, &id).await);
    let leave = vec!["b.js".to_string()];
    let reply = w
        .ask(Call::TaskBack {
            task: task.clone(),
            message: id,
            files: true,
            seen,
            leave,
        })
        .await
        .unwrap();
    let Reply::Task { task: changed } = reply else {
        panic!("expected the changed task, got {reply:?}");
    };
    swapped(&mut w, changed).await;
    assert!(top.join("b.js").exists() && !top.join("a.js").exists());
    let kept = w.task(&task).kept[0].id.clone();
    bring(&mut w, &task, &kept).await;
    assert!(top.join("b.js").exists() && top.join("a.js").exists());

    let task = w
        .start_task(&project, "subagents please", Setting::OnItsOwn)
        .await;
    w.until("five at once", |w| {
        w.tasks.get(&task).is_some_and(|t| t.subagents >= 5)
    })
    .await;
    let t = back(&mut w, &task, "subagents please", true).await;
    assert_eq!(
        (t.subagents, t.question.is_none(), t.kept.len()),
        (0, true, 1)
    );
    let t = bring(&mut w, &task, &t.kept[0].id).await;
    assert!(t.subagents == 0 && t.kept.is_empty());
}

#[tokio::test]
async fn a_chat_of_ten_thousand_messages_goes_back_fast() {
    let p = Place::new();
    let engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let task = start_in(
        &mut w,
        &project.id,
        "fix it",
        Setting::OnItsOwn,
        WorksIn::Folder,
    )
    .await;
    w.state(&task, TaskState::Done).await;
    let last = w.chat(&task).await.last().unwrap().clone();
    let file = p
        .data()
        .join("chats")
        .join(&w.task(&task).chat)
        .join("events.jsonl");
    drop(engine);
    let mut text = std::fs::read_to_string(&file).unwrap();
    let mut e = last;
    for n in 0..10_000 {
        e.body = match n % 2 {
            0 => Body::User {
                id: format!("u{n}"),
                text: format!("number {n}"),
                files: vec![],
            },
            _ => Body::Agent {
                id: format!("a{n}"),
                text: format!("answer {n} {}", "word ".repeat(60)),
            },
        };
        (e.seq, e.turn) = (e.seq + 1, e.turn + (n % 2 == 0) as u32);
        text += &(serde_json::to_string(&e).unwrap() + "\n");
    }
    std::fs::write(&file, text).unwrap();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let message: Id = "u9000".into();
    let began = std::time::Instant::now();
    let seen = look(&mut w, &task, &message).await;
    assert_eq!(seen.messages, 500);
    let looked = began.elapsed();
    let call = Call::TaskBack {
        task: task.clone(),
        message,
        files: false,
        seen: vec![],
        leave: vec![],
    };
    let Ok(Reply::Task { task: t }) = w.ask(call).await else {
        panic!()
    };
    let went = began.elapsed() - looked;
    println!("look {looked:?}, go back {went:?}");
    assert!(began.elapsed().as_secs() < 5, "{looked:?} and {went:?}");
    assert_eq!(t.kept[0].messages, 500);
    let words = knows(&mut w, &task, TaskState::Done).await;
    assert!(
        words.contains("number 8998") && !words.contains("number 9000"),
        "{}",
        &words[..words.len().min(300)]
    );
}
