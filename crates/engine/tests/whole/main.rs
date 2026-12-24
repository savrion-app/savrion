//! Whole tasks, from the first message to the commit, and what happens when the engine is killed.

// The same files that the engine and the window use.
mod accounts;
mod again;
mod ahead;
mod allowed;
mod aside;
mod autohub;
mod autos;
mod awake;
mod away;
mod back;
mod branches;
mod by_hand;
mod calls;
mod caps;
mod chats;
mod chosen;
mod connect;
mod errand;
mod files;
mod find;
mod folder;
#[allow(unused)]
#[path = "../../src/frame.rs"]
mod frame;
mod goes_again;
mod held;
#[allow(unused)]
#[path = "../../src/hidden.rs"]
mod hidden;
mod house;
mod in_terminal;
mod keeping;
mod leaks;
mod loose_chat;
mod meets;
mod missing;
mod offline;
mod once;
mod own_agents;
mod page;
#[allow(unused)]
#[path = "../../src/place.rs"]
mod place;
mod plugins;
mod programs;
mod pulls;
mod ready;
mod resets;
mod self_update;
mod solving;
mod stands;
mod subagents;
mod suggested;
mod tabs;
#[allow(unused)]
#[path = "../../src/time.rs"]
mod time;
mod undone;
mod updates;
mod window;

use protocol::*;
use std::collections::BTreeMap;
use std::process::Stdio;
use std::time::{Duration, Instant};
use tokio::time::sleep;
use window::*;

#[tokio::test]
async fn a_whole_task_ends_as_a_commit_in_the_project() {
    let p = Place::new();
    let _engine = p.start("50");
    let (mut w, mut other) = (p.window().await, p.window().await);
    let project = w.add_project(&p.project()).await;
    assert_eq!(
        (project.name.as_str(), project.base.as_deref()),
        ("shop", Some("main"))
    );

    let task = w
        .start_task(&project, "fix the total on the receipt", Setting::AskMe)
        .await;
    let asked = w.allow_all(&task, TaskState::Ready).await;
    let steps: Vec<&Step> = asked.iter().filter_map(|q| q.step.as_ref()).collect();
    // Every command and every edit. Reading a file of the copy isn't asked.
    let count = |kind| steps.iter().filter(|s| s.kind == kind).count();
    assert_eq!((count(StepKind::Command), count(StepKind::Edit)), (2, 2));
    assert!(
        steps
            .iter()
            .all(|s| s.kind != StepKind::Read || s.file.is_none())
    );
    assert_eq!(w.task(&task).lines.files, 2);
    assert!(w.task(&task).queue.is_empty());

    // The code is saved before the message, and the chat file has exactly what both windows saw.
    let chat = w.chat(&task).await;
    assert!(matches!(chat[0].body, Body::Point { .. }));
    assert!(matches!(chat[1].body, Body::Snapshot { .. }));
    assert!(matches!(chat[2].body, Body::User { .. }));
    assert!(matches!(chat[3].body, Body::TurnStarted {}));
    assert_eq!(chat, w.events);
    assert!(w.written.contains("Found it."), "half sentences arrive too");
    other
        .until("all events", |o| o.events.len() == chat.len())
        .await;
    assert_eq!(other.events, chat);

    // Nothing has reached the project yet.
    assert_eq!(p.git(&["status", "--porcelain"]), "");
    let Ok(Reply::Files { files, .. }) = w
        .ask(Call::TaskFiles {
            task: task.clone(),
            from: None,
        })
        .await
    else {
        panic!()
    };
    assert_eq!(files.len(), 2);
    let diff = w
        .ask(Call::TaskDiff {
            task: task.clone(),
            file: "src/cart.js".into(),
            from: None,
        })
        .await;
    assert!(
        matches!(diff, Ok(Reply::Text { text }) if text.contains("+    sum += item.price * item.quantity;"))
    );

    let message = Some("Count the quantity".into());
    let seen = w.seen(&task).await;
    w.ask(Call::TaskMerge {
        task: task.clone(),
        seen,
        message,
    })
    .await
    .unwrap();
    w.state(&task, TaskState::Merging).await;
    let began = Instant::now();
    assert!(!w.task(&task).merge.as_ref().unwrap().started);
    assert!(w.ask(send_call(&task, "more", When::Now)).await.is_err());
    w.until("the end of the merge", |w| {
        w.task(&task).state != TaskState::Merging
    })
    .await;
    assert_eq!(
        (w.task(&task).state, &w.task(&task).problem),
        (TaskState::Merged, &None)
    );
    assert!(
        began.elapsed() > Duration::from_secs(9),
        "there was no time for Undo"
    );

    assert_eq!(p.git(&["log", "--format=%s"]), "Count the quantity\nStart");
    assert!(
        p.git(&["show", "HEAD:src/cart.js"])
            .contains("item.price * item.quantity")
    );
    assert_eq!(p.git(&["status", "--porcelain"]), "");
    let Some(Body::MergeDone { commit, into, .. }) = w.events.last().map(|e| e.body.clone()) else {
        panic!()
    };
    assert_eq!(
        (commit, into.as_str()),
        (p.git(&["rev-parse", "HEAD"]), "main")
    );
}

#[tokio::test]
async fn a_plan_is_approved_and_then_carried_out() {
    let p = Place::new();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let task = w
        .start_task(&project, "plan discount codes", Setting::PlanFirst)
        .await;
    let asked = w.allow_all(&task, TaskState::Ready).await;
    let plan = asked
        .iter()
        .position(|q| q.kind == QuestionKind::Plan)
        .unwrap();
    for q in &asked[..plan] {
        assert_eq!(
            q.step.as_ref().unwrap().kind,
            StepKind::Read,
            "nothing else before the plan is approved"
        );
    }
    // Only what the plan has a heading for: "Done when", but no list of files.
    let parts = asked[plan].plan.clone().unwrap();
    assert_eq!(
        parts.done_when.as_deref(),
        Some("`npm test` passes, and a known code lowers the total of a cart.")
    );
    assert!(parts.will_change.is_empty());
    assert!(asked[plan + 1..].is_empty(), "{asked:?}");
    // Nothing came before Plan first, so it's the usual one.
    assert_eq!(w.task(&task).setting, Setting::OnItsOwn);
}

#[tokio::test]
async fn to_plan_first_halfway_stops_every_change() {
    let p = Place::new();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let task = w.start_task(&project, "fix it", Setting::AskMe).await;
    w.state(&task, TaskState::Question).await;
    let question = w.task(&task).question.clone().unwrap();
    let setting = Some(Setting::PlanFirst);
    let set = Call::TaskSet {
        task: task.clone(),
        title: Some("Other".into()),
        setting,
        model: None,
        effort: None,
    };
    w.ask(set).await.unwrap();
    w.answer(&task, &question.id, "allow")
        .await
        .unwrap()
        .unwrap();
    w.state(&task, TaskState::Answered).await;
    assert!(w.events.iter().any(|e| e.body
        == Body::Expired {
            question: question.id.clone()
        }));
    assert_eq!(
        (w.task(&task).title.as_str(), w.task(&task).lines),
        ("Other", Lines::default())
    );
}

#[tokio::test]
async fn declining_answering_twice_and_words_instead_of_a_button() {
    let p = Place::new();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let task = w.start_task(&project, "fix it", Setting::AskMe).await;
    let mut last = String::new();
    loop {
        let next = |w: &Window| {
            w.tasks
                .get(&task)?
                .question
                .clone()
                .filter(|q| q.id != last)
        };
        w.until("the next question", |w| next(w).is_some()).await;
        let q = next(&w).unwrap();
        if q.step.as_ref().unwrap().kind != StepKind::Edit {
            w.answer(&task, &q.id, "allow").await.unwrap().unwrap();
            last = q.id;
            continue;
        }
        let call = |given| Call::TaskAnswer {
            task: task.clone(),
            question: q.id.clone(),
            given,
        };
        let both = Given {
            answers: vec!["allow".into(), "deny".into()],
            text: None,
        };
        assert!(w.ask(call(vec![both])).await.is_err());
        let words = Given {
            answers: vec![],
            text: Some("yes, allow it".into()),
        };
        w.ask(call(vec![words])).await.unwrap();
        // Too late: the first answer counts.
        w.answer(&task, &q.id, "allow").await.unwrap().unwrap();
        break;
    }
    w.state(&task, TaskState::Answered).await;
    assert_eq!(
        w.task(&task).lines,
        Lines::default(),
        "words never allowed the edit"
    );
    let answers = w
        .events
        .iter()
        .filter(|e| matches!(e.body, Body::Answered { .. }))
        .count();
    let questions = w
        .events
        .iter()
        .filter(|e| matches!(e.body, Body::Asked { .. }))
        .count();
    assert_eq!(answers, questions);
}

#[tokio::test]
async fn stop_is_quick_and_continue_goes_on() {
    let p = Place::new();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let task = w.start_task(&project, "fix it", Setting::AskMe).await;
    w.state(&task, TaskState::Question).await;
    let question = w.task(&task).question.clone().unwrap();
    w.ask(send_call(&task, "and the tests", When::WhenDone))
        .await
        .unwrap();
    let began = Instant::now();
    w.ask(Call::TaskStop { task: task.clone() }).await.unwrap();
    w.state(&task, TaskState::Stopped).await;
    assert!(
        began.elapsed() < Duration::from_secs(1),
        "{:?}",
        began.elapsed()
    );
    assert!(w.task(&task).question.is_none());
    assert!(w.events.iter().any(|e| e.body
        == Body::Expired {
            question: question.id.clone()
        }));
    // An answer that comes too late allows nothing.
    w.answer(&task, &question.id, "allow")
        .await
        .unwrap()
        .unwrap();

    w.ask(Call::TaskContinue { task: task.clone() })
        .await
        .unwrap();
    w.allow_all(&task, TaskState::Answered).await;
    // What waited when Stop was pressed came back to the user.
    assert!(w.task(&task).queue.is_empty());
    let chat = w.chat(&task).await;
    assert_eq!(
        chat.iter()
            .filter(|e| matches!(e.body, Body::Unsent { .. }))
            .count(),
        1
    );
    let said = chat
        .iter()
        .filter(|e| matches!(e.body, Body::User { .. }))
        .count();
    assert_eq!(
        said, 1,
        "our own words aren't shown as a message of the user"
    );
    assert_eq!(chat.last().unwrap().turn, 2);
}

#[tokio::test]
async fn stop_before_the_agent_is_there() {
    let p = Place::new();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let task = w.start_task(&project, "fix it", Setting::AskMe).await;
    w.ask(Call::TaskStop { task: task.clone() }).await.unwrap();
    w.state(&task, TaskState::Stopped).await;
    sleep(Duration::from_millis(1500)).await;
    let chat = w.chat(&task).await;
    let user = chat
        .iter()
        .filter(|e| matches!(e.body, Body::User { .. }))
        .count();
    assert_eq!(
        (w.task(&task).state, w.task(&task).queue.len() + user),
        (TaskState::Stopped, 1)
    );
    w.ask(Call::TaskContinue { task: task.clone() })
        .await
        .unwrap();
    w.until("the message", |w| {
        w.task(&task).queue.is_empty() && w.task(&task).state != TaskState::Stopped
    })
    .await;
    w.until("the end", |w| {
        !matches!(
            w.task(&task).state,
            TaskState::Starting | TaskState::Working
        )
    })
    .await;
}

#[tokio::test]
async fn the_three_moments_of_a_message() {
    let p = Place::new();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let turn = |w: &Window, t: &str| {
        w.events
            .iter()
            .find(|e| matches!(&e.body, Body::User { text, .. } if text == t))
            .map(|e| e.turn)
    };
    let task = w.start_task(&project, "fix it", Setting::AskMe).await;
    w.state(&task, TaskState::Question).await;
    for (text, when) in [("later", When::WhenDone), ("soon", When::AfterStep)] {
        w.ask(send_call(&task, text, when)).await.unwrap();
    }
    w.until("both in the queue", |w| w.task(&task).queue.len() == 2)
        .await;
    w.allow_all(&task, TaskState::Ready).await;
    assert!(w.task(&task).queue.is_empty());
    assert_eq!((turn(&w, "soon"), turn(&w, "later")), (Some(1), Some(2)));

    let second = w.start_task(&project, "fix it", Setting::AskMe).await;
    w.state(&second, TaskState::Question).await;
    let old = w.task(&second).question.clone().unwrap();
    w.ask(send_call(&second, "now", When::Now)).await.unwrap();
    w.allow_all(&second, TaskState::Answered).await;
    assert!(turn(&w, "now").is_some());
    assert!(w.events.iter().any(|e| e.body
        == Body::Expired {
            question: old.id.clone()
        }));
}

#[tokio::test]
async fn failures_say_what_happened_and_continue_works() {
    let p = Place::new();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    for (text, kind, end) in [
        ("crash", ProblemKind::AgentCrashed, TaskState::Answered),
        ("fail", ProblemKind::PlanLimit, TaskState::Ready),
    ] {
        let task = w.start_task(&project, text, Setting::AskMe).await;
        w.allow_all(&task, TaskState::Failed).await;
        assert_eq!(w.task(&task).problem.as_ref().unwrap().kind, kind);
        w.ask(Call::TaskContinue { task: task.clone() })
            .await
            .unwrap();
        w.until("going on", |w| w.task(&task).problem.is_none())
            .await;
        w.allow_all(&task, end).await;
    }
}

#[tokio::test]
async fn restore_undo_and_delete() {
    let p = Place::new();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let task = w.start_task(&project, "fix it", Setting::AskMe).await;
    w.allow_all(&task, TaskState::Ready).await;
    let snapshots = |w: &Window| -> Vec<String> {
        let commit = |e: &Event| {
            if let Body::Snapshot { commit } = &e.body {
                Some(commit.clone())
            } else {
                None
            }
        };
        w.events.iter().filter_map(commit).collect()
    };
    let first = snapshots(&w)[0].clone();
    for wrong in ["--help", "main", "", "../x"] {
        assert!(
            w.ask(Call::TaskRestore {
                task: task.clone(),
                commit: wrong.into()
            })
            .await
            .is_err()
        );
    }
    w.ask(Call::TaskRestore {
        task: task.clone(),
        commit: first,
    })
    .await
    .unwrap();
    w.state(&task, TaskState::Answered).await;
    let seen = w.seen(&task).await;
    assert!(
        w.ask(Call::TaskMerge {
            task: task.clone(),
            seen,
            message: None
        })
        .await
        .is_err()
    );
    // And the newer work back again.
    let newer = snapshots(&w)[1].clone();
    w.ask(Call::TaskRestore {
        task: task.clone(),
        commit: newer,
    })
    .await
    .unwrap();
    w.state(&task, TaskState::Ready).await;
    assert_eq!(w.task(&task).lines.files, 2);

    let seen = w.seen(&task).await;
    w.ask(Call::TaskMerge {
        task: task.clone(),
        seen,
        message: None,
    })
    .await
    .unwrap();
    w.ask(Call::TaskMergeUndo { task: task.clone() })
        .await
        .unwrap();
    w.state(&task, TaskState::Ready).await;
    assert!(
        w.ask(Call::TaskMergeUndo { task: task.clone() })
            .await
            .is_err()
    );

    // The last window closes in the 10 seconds, so nobody can press Undo anymore.
    let seen = w.seen(&task).await;
    w.ask(Call::TaskMerge {
        task: task.clone(),
        seen,
        message: None,
    })
    .await
    .unwrap();
    drop(w);
    sleep(Duration::from_millis(500)).await;
    let mut w = p.window().await;
    assert_eq!(w.task(&task).state, TaskState::Ready);
    w.ask(Call::TaskDelete { task: task.clone() })
        .await
        .unwrap();
    w.until("the delete", |w| w.task(&task).deleted.is_some())
        .await;
    assert!(w.ask(Call::TaskStop { task }).await.is_err());

    // A project that comes back has its tasks again.
    let kept = w.start_task(&project, "crash", Setting::AskMe).await;
    w.allow_all(&kept, TaskState::Failed).await;
    w.ask(Call::ProjectRemove {
        project: project.id.clone(),
    })
    .await
    .unwrap();
    w.until("no project", |w| {
        w.projects.is_empty() && w.tasks.is_empty()
    })
    .await;
    assert_eq!(w.add_project(&p.project()).await.tasks, 1);
    w.state(&kept, TaskState::Failed).await;

    sleep(Duration::from_secs(10)).await;
    assert_eq!(p.git(&["log", "--format=%s"]), "Start");
}

#[tokio::test]
async fn a_merge_that_waits_ends_with_the_engine() {
    let p = Place::new();
    let engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let task = w.start_task(&project, "fix it", Setting::AskMe).await;
    w.allow_all(&task, TaskState::Ready).await;
    let seen = w.seen(&task).await;
    w.ask(Call::TaskMerge {
        task: task.clone(),
        seen,
        message: None,
    })
    .await
    .unwrap();
    w.state(&task, TaskState::Merging).await;
    drop(engine);
    let _engine = p.start("50");
    let mut w = p.window().await;
    assert_eq!(
        (w.task(&task).state, &w.task(&task).merge),
        (TaskState::Ready, &None)
    );
    // The screen says what happened.
    let said = "The merge stopped because the engine of Savrion stopped. Nothing was merged.";
    assert_eq!(
        w.chat(&task).await.last().unwrap().body,
        Body::MergeStopped { text: said.into() }
    );
    assert_eq!(w.task(&task).problem.as_ref().unwrap().text, said);
    sleep(Duration::from_secs(11)).await;
    assert_eq!(p.git(&["log", "--format=%s"]), "Start");
}

/// The pipe, the secret, only one engine, and an engine that goes when nobody needs it.
#[tokio::test]
async fn the_door() {
    let p = Place::new();
    let mut engine = Engine(p.command("50", &["--fake", "--idle", "1"]).spawn().unwrap());
    let mut w = p.window().await;

    let second = p
        .command("50", &["--fake"])
        .stderr(Stdio::piped())
        .output()
        .unwrap();
    assert!(second.status.success());
    assert!(String::from_utf8_lossy(&second.stderr).contains("already running"));

    let text = std::fs::read_to_string(place::address(&p.data())).unwrap();
    let (name, secret) = text.trim().split_once('\n').unwrap();
    let other_version = Call::Hello {
        v: VERSION + 1,
        secret: secret.into(),
    };
    let wrong_secret = Call::Hello {
        v: VERSION,
        secret: "wrong".into(),
    };
    // The first beta can mistake scheduled drafts for ordinary queued messages.
    let first_beta = Call::Hello {
        v: 1,
        secret: secret.into(),
    };
    for first in [
        first_beta,
        other_version,
        wrong_secret,
        Call::AgentsCheck {},
    ] {
        let mut bad = Window::new(open_pipe(name).await.unwrap());
        assert!(!matches!(bad.try_ask(first).await, Some(Ok(_))));
        assert!(bad.try_ask(Call::AgentsCheck {}).await.is_none() && !bad.ready);
    }
    // What the engine doesn't know still gets a reply.
    frame::write(&mut w.write, br#"{"id":77,"cmd":"task.fly","args":{}}"#)
        .await
        .unwrap();
    w.until("a reply", |w| w.replies.contains_key(&77)).await;
    assert!(w.replies[&77].is_err());

    // It stays while a task works, also without a window.
    let project = w.add_project(&p.project()).await;
    let task = w.start_task(&project, "fix it", Setting::AskMe).await;
    w.state(&task, TaskState::Question).await;
    drop(w);
    sleep(Duration::from_secs(3)).await;
    assert!(engine.0.try_wait().unwrap().is_none());
    let mut w = p.window().await;
    w.allow_all(&task, TaskState::Ready).await;
    sleep(Duration::from_secs(3)).await;
    assert!(
        engine.0.try_wait().unwrap().is_none(),
        "a window is still looking"
    );
    drop(w);
    let began = Instant::now();
    while engine.0.try_wait().unwrap().is_none() {
        assert!(
            began.elapsed() < Duration::from_secs(10),
            "the engine stays"
        );
        sleep(Duration::from_millis(50)).await;
    }
    assert!(!place::address(&p.data()).exists());
}

/// Kills the engine at 20 random moments, each time with one more task that works. Every line a window has seen must
/// be in the chat afterwards, and every task must be in a state that is true.
#[tokio::test]
async fn twenty_crashes_lose_nothing() {
    let p = Place::new();
    let mut seen: BTreeMap<Id, Vec<Event>> = BTreeMap::new();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap();
    let mut random = now.as_nanos() as u64 | 1;
    let mut states = BTreeMap::new();
    for crash in 0..=20 {
        let engine = p.start("8");
        let mut w = p.window().await;
        let project = match w.projects.values().next().cloned() {
            Some(project) => project,
            None => w.add_project(&p.project()).await,
        };
        assert_eq!(w.tasks.len(), seen.len());
        let newest: Vec<Id> = seen.keys().rev().take(3).cloned().collect();
        for id in seen.keys().cloned().collect::<Vec<_>>() {
            let (t, chat) = (w.task(&id).clone(), w.chat(&id).await);
            let old = &seen[&id];
            assert_eq!(
                chat[..old.len()],
                old[..],
                "crash {crash}: a finished line is gone or changed"
            );
            assert!(
                chat.iter().enumerate().all(|(i, e)| e.seq == i as u64 + 1),
                "crash {crash}: a gap"
            );
            assert!(
                t.question.is_none() && t.seq == chat.last().map_or(0, |e| e.seq),
                "crash {crash}"
            );
            let said = chat
                .iter()
                .filter(|e| matches!(e.body, Body::User { .. }))
                .count();
            assert_eq!(
                said + t.queue.len(),
                1,
                "crash {crash}: the message is in the chat or still waits"
            );
            let asked = chat
                .iter()
                .filter(|e| matches!(e.body, Body::Asked { .. }))
                .count();
            let closed = chat
                .iter()
                .filter(|e| matches!(e.body, Body::Answered { .. } | Body::Expired { .. }))
                .count();
            assert_eq!(asked, closed, "crash {crash}: a question stays open");
            let last = chat.last().map(|e| &e.body);
            *states.entry(format!("{:?}", t.state)).or_insert(0) += 1;
            match t.state {
                TaskState::Stopped => {
                    let waits = matches!(
                        last,
                        None | Some(Body::Snapshot { .. } | Body::Point { .. })
                    ) && t.queue.len() == 1;
                    // Said once: as the line that ends the turn, or else as the task's problem.
                    let kind = t.problem.map(|p| p.kind);
                    match last {
                        Some(Body::TurnStopped { text: Some(_), .. }) => {
                            assert_eq!(kind, None, "crash {crash}: said twice")
                        }
                        _ => {
                            assert_eq!(kind, Some(ProblemKind::EngineRestarted));
                            assert!(
                                waits || matches!(last, Some(Body::TurnStopped { .. })),
                                "{last:?}"
                            );
                        }
                    }
                    if newest.contains(&id) {
                        w.ask(Call::TaskContinue { task: id.clone() })
                            .await
                            .unwrap();
                    }
                }
                TaskState::Ready | TaskState::Answered => {
                    assert!(matches!(last, Some(Body::TurnDone { .. })), "{last:?}")
                }
                other => panic!("crash {crash}: {other:?} can't be true: {:?}", t.problem),
            }
            w.events.retain(|e| e.task != id);
            seen.insert(id, chat);
        }
        if crash == 20 {
            // Nothing was too broken to go on.
            for id in &newest {
                // Stopped is what it was before Continue. A reply can be faster than the change that belongs to it.
                let before = [TaskState::Stopped, TaskState::Starting, TaskState::Working];
                w.until("the end", |w| !before.contains(&w.task(id).state))
                    .await;
                assert_ne!(w.task(id).state, TaskState::Failed);
                assert!(
                    w.task(id).queue.is_empty(),
                    "the first message goes out with Continue"
                );
            }
            break;
        }
        seen.insert(
            w.start_task(&project, "fix it", Setting::AskMe).await,
            vec![],
        );

        random ^= random << 13;
        random ^= random >> 7;
        random ^= random << 17;
        // Counted in lines and not only in time, so a slow computer also gets to every part of a task.
        let (lines, rest) = (
            (random % 14) as usize,
            Duration::from_millis((random >> 8) % 400),
        );
        let enough = std::sync::Arc::new(tokio::sync::Notify::new());
        let wait = enough.clone();
        tokio::spawn(async move {
            let _ = tokio::time::timeout(Duration::from_secs(12), wait.notified()).await;
            sleep(rest).await;
            drop(engine);
        });
        // Answers until the engine is gone. Then everything that still reached this window is read too.
        let mut answered = vec![];
        while w.hear().await {
            if w.events.len() >= lines {
                enough.notify_one();
            }
            let open: Vec<_> = w
                .tasks
                .values()
                .filter_map(|t| Some((t.id.clone(), t.question.clone()?.id)))
                .collect();
            for (task, question) in open {
                if !answered.contains(&question) {
                    let _ = w.answer(&task, &question, "allow").await;
                    answered.push(question);
                }
            }
        }
        for e in w.events {
            let chat = seen.get_mut(&e.task).unwrap();
            if chat.last().is_none_or(|l| l.seq < e.seq) {
                chat.push(e);
            }
        }
    }
    let lines: usize = seen.values().map(Vec::len).sum();
    println!("{lines} saved lines, states after a crash: {states:?}");
}

/// A message between Merge and the 10 seconds. The agent may not work while its files are merged.
#[tokio::test]
async fn a_message_during_the_check_of_a_merge_waits() {
    let p = Place::new();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let task = w.start_task(&project, "fix it", Setting::AskMe).await;
    w.allow_all(&task, TaskState::Ready).await;
    let seen = w.seen(&task).await;
    w.send(
        1001,
        Call::TaskMerge {
            task: task.clone(),
            seen,
            message: None,
        },
    )
    .await;
    w.send(
        1002,
        send_call(&task, "also change the footer", When::AfterStep),
    )
    .await;
    w.until("both replies", |w| {
        w.replies.contains_key(&1001) && w.replies.contains_key(&1002)
    })
    .await;
    assert!(w.replies[&1001].is_ok() && w.replies[&1002].is_err());
    w.until("the merge", |w| w.task(&task).state == TaskState::Merged)
        .await;
    assert!(
        w.events.iter().all(|e| e.turn < 2),
        "the agent worked during the merge"
    );
    assert_eq!(p.git(&["log", "--format=%s"]), "fix it\nStart");
}

#[tokio::test]
async fn a_window_that_closes_right_after_merge_merges_nothing() {
    let p = Place::new();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let task = w.start_task(&project, "fix it", Setting::AskMe).await;
    w.allow_all(&task, TaskState::Ready).await;
    let seen = w.seen(&task).await;
    w.send(
        1001,
        Call::TaskMerge {
            task: task.clone(),
            seen,
            message: None,
        },
    )
    .await;
    sleep(Duration::from_millis(30)).await;
    drop(w);
    sleep(Duration::from_secs(16)).await;
    assert_eq!(p.git(&["log", "--format=%s"]), "Start");
    assert_eq!(p.window().await.task(&task).state, TaskState::Ready);
}

// A mandatory Windows file lock makes the first save fail, as on a full disk.
#[cfg(windows)]
#[tokio::test]
async fn privacy_an_unsaved_task_does_not_claim_a_draft_attachment() {
    let p = Place::new();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let dir = p.data().join("files").join("draft");
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("notes.txt");
    std::fs::write(&file, "draft").unwrap();
    let call = Call::TaskStart {
        subagent_model: None,
        project: String::new(),
        text: "read these notes".into(),
        files: vec![file.to_string_lossy().into_owned()],
        agent: AgentKind::Fake,
        model: None,
        effort: None,
        setting: Setting::AskMe,
        works: None,
        after_plan: None,
        account: None,
        send: None,
        from: None,
    };
    let list = std::fs::File::open(p.data().join("list.jsonl")).unwrap();
    list.lock().unwrap();
    assert!(w.ask(call.clone()).await.is_err());
    drop(list);
    let owner = dir.with_extension("task");
    assert!(!owner.exists(), "cleanup would discard this draft");
    assert!(w.tasks.is_empty());
    let Ok(Reply::Task { task }) = w.ask(call).await else {
        panic!()
    };
    assert_eq!(std::fs::read_to_string(owner).unwrap().trim(), task.id);
    assert_eq!(std::fs::read_to_string(file).unwrap(), "draft");
}

/// The window finds the task of a send by its ID after a crash, also once the task is renamed.
#[tokio::test]
async fn the_send_id_comes_back_with_the_task() {
    let p = Place::new();
    let engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let mut call = start_call(&project, "fix it", Setting::AskMe);
    if let Call::TaskStart { send, .. } = &mut call {
        *send = Some("send-now".into());
    }
    let Ok(Reply::Task { task: now }) = w.ask(call).await else {
        panic!()
    };
    assert_eq!(now.send.as_deref(), Some("send-now"));
    let later = crate::time::millis(&crate::time::after(3_600_000)).unwrap();
    let call = Call::TaskSchedule {
        subagent_model: None,
        project: project.id.clone(),
        text: "later".into(),
        files: vec![],
        agent: AgentKind::Fake,
        model: None,
        effort: None,
        setting: Setting::AskMe,
        at: later,
        works: Some(WorksIn::Copy),
        after_plan: None,
        account: Some(String::new()),
        send: Some("send-later".into()),
        from: None,
    };
    let Ok(Reply::Task { task: held }) = w.ask(call).await else {
        panic!()
    };
    assert_eq!(held.send.as_deref(), Some("send-later"));
    let plain = w.start_task(&project, "no id", Setting::AskMe).await;
    w.allow_all(&now.id, TaskState::Ready).await;
    let call = Call::TaskSet {
        task: now.id.clone(),
        title: Some("Another name".into()),
        setting: None,
        model: None,
        effort: None,
    };
    let Ok(Reply::Task { task }) = w.ask(call).await else {
        panic!()
    };
    assert_eq!(
        (task.title.as_str(), task.send.as_deref()),
        ("Another name", Some("send-now"))
    );
    drop((w, engine));
    let _engine = p.start("50");
    let w = p.window().await;
    let send = |id: &Id| w.tasks[id].send.clone();
    assert_eq!(send(&now.id).as_deref(), Some("send-now"));
    assert_eq!(send(&held.id).as_deref(), Some("send-later"));
    assert_eq!(send(&plain), None);
    assert_eq!(w.tasks[&now.id].title, "Another name");
}

#[tokio::test]
async fn privacy_renaming_after_restart() {
    let p = Place::new();
    let engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let task = w.start_task(&project, "fix it", Setting::AskMe).await;
    w.allow_all(&task, TaskState::Ready).await;
    drop((w, engine));
    std::fs::write(p.project().join(".env"), "API_KEY=pretend-456\n").unwrap();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let call = Call::TaskSet {
        task,
        title: Some("Other pretend-456".into()),
        setting: None,
        model: None,
        effort: None,
    };
    let Ok(Reply::Task { task }) = w.ask(call).await else {
        panic!()
    };
    assert_eq!(task.title, "Other [hidden: API_KEY]");
    let list = std::fs::read_to_string(p.data().join("list.jsonl")).unwrap();
    assert!(!list.contains("pretend-456"));
}

#[tokio::test]
async fn privacy_messages_waiting_after_restart() {
    let p = Place::new();
    let engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let task = w.start_task(&project, "fix it", Setting::AskMe).await;
    w.allow_all(&task, TaskState::Ready).await;
    drop((w, engine));
    std::fs::write(p.project().join(".env"), "API_KEY=pretend-321\n").unwrap();
    let engine = p.start("50");
    let mut w = p.window().await;
    let call = Call::TaskSend {
        task: task.clone(),
        text: "later pretend-321".into(),
        files: vec![],
        when: When::WhenDone,
        until: Some(time::after(3_600_000)),
        limit: None,
        send: None,
    };
    let Ok(Reply::Task { task: sent }) = w.ask(call).await else {
        panic!()
    };
    let list = || std::fs::read_to_string(p.data().join("list.jsonl")).unwrap();
    assert!(!list().contains("pretend-321"));
    assert!(list().contains("later [hidden: API_KEY]"));
    drop((w, engine));
    let _engine = p.start("50");
    let mut w = p.window().await;
    w.ask(Call::QueueEdit {
        task,
        queued: sent.queue[0].id.clone(),
        text: "edited pretend-321".into(),
    })
    .await
    .unwrap();
    assert!(!list().contains("pretend-321"));
    assert!(list().contains("edited [hidden: API_KEY]"));
}

/// PowerShell writes UTF-16 with `>`. Then the values have to stay out of the chat file too.
#[tokio::test]
async fn values_of_env_files_are_never_saved() {
    let p = Place::new();
    let long = format!("pretend-long-{}", "1234567890".repeat(7));
    let wide = |t: &str| {
        [0xff, 0xfe]
            .into_iter()
            .chain(t.encode_utf16().flat_map(u16::to_le_bytes))
            .collect::<Vec<u8>>()
    };
    std::fs::write(
        p.project().join(".env"),
        wide(&format!("API_KEY=sk_live_wide0001\r\nLONG_KEY={long}\r\n")),
    )
    .unwrap();
    std::fs::write(
        p.project().join(".env.local"),
        b"NAME=caf\xe9\nAPI_KEY=sk_live_latin002\n",
    )
    .unwrap();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let task = w
        .start_task(
            &project,
            &format!("fix={long}\nfix sk_live_wide0001 and sk_live_latin002"),
            Setting::AskMe,
        )
        .await;
    // Savrion first asks if these files may come along. Also without them their values stay out of the chat.
    w.state(&task, TaskState::Question).await;
    // At this point the queue is already on disk, but the agent hasn't started.
    let list = std::fs::read_to_string(p.data().join("list.jsonl")).unwrap();
    assert!(list.contains(&task));
    assert!(!list.contains("wide0001") && !list.contains("latin002"));
    assert!(
        !list.contains("pretend-long-"),
        "part of the value in a shortened title"
    );
    assert!(w.task(&task).title.contains("[hidden: LONG_KEY]"));
    let first = w.task(&task).question.clone().unwrap().id;
    w.answer(&task, &first, "skip").await.unwrap().unwrap();
    w.until("the agent's question", |w| {
        let q = w.task(&task).question.as_ref();
        q.is_some_and(|q| q.id != first)
    })
    .await;
    let chat = p
        .data()
        .join("chats")
        .join(&w.task(&task).chat)
        .join("events.jsonl");
    let saved = std::fs::read_to_string(chat).unwrap();
    assert!(
        saved.contains("message.user")
            && !saved.contains("pretend-long-")
            && !saved.contains("wide0001")
            && !saved.contains("latin002"),
        "{saved}"
    );
}

/// Kills the engine while it merges. Afterwards the task says the truth: merged with the commit, or ready without it.
#[tokio::test]
async fn a_crash_in_a_merge_leaves_all_or_nothing() {
    // None: as soon as the commit is there.
    let one = async |after: Option<u64>| {
        let p = Place::new();
        let engine = p.start("50");
        let mut w = p.window().await;
        let project = w.add_project(&p.project()).await;
        let task = w.start_task(&project, "fix it", Setting::AskMe).await;
        w.allow_all(&task, TaskState::Ready).await;
        let seen = w.seen(&task).await;
        w.ask(Call::TaskMerge {
            task: task.clone(),
            seen,
            message: None,
        })
        .await
        .unwrap();
        let begun = |w: &Window| {
            w.tasks
                .get(&task)
                .is_some_and(|t| t.merge.as_ref().is_some_and(|m| m.started))
        };
        w.until("the merge", |w| {
            begun(w) || w.task(&task).state == TaskState::Merged
        })
        .await;
        match after {
            Some(ms) => sleep(Duration::from_millis(ms)).await,
            None => {
                while p.git(&["log", "--format=%s"]).lines().count() == 1 {
                    sleep(Duration::from_millis(5)).await;
                }
            }
        }
        drop(engine);
        let _engine = p.start("50");
        let mut w = p.window().await;
        let t = w.task(&task).clone();
        let there = p.git(&["log", "--format=%s"]).lines().count() == 2;
        assert_eq!(
            p.git(&["status", "--porcelain"]),
            "",
            "after {after:?} ms: half a merge"
        );
        assert_eq!(
            t.state,
            if there {
                TaskState::Merged
            } else {
                TaskState::Ready
            },
            "after {after:?} ms: {t:?}"
        );
        let last = w.chat(&task).await.last().unwrap().body.clone();
        assert!(matches!(
            (last, there),
            (Body::MergeDone { .. }, true) | (Body::MergeStopped { .. }, false)
        ));
        if !there {
            // And then it works after all.
            let seen = w.seen(&task).await;
            w.ask(Call::TaskMerge {
                task: task.clone(),
                seen,
                message: None,
            })
            .await
            .unwrap();
            w.state(&task, TaskState::Merged).await;
        }
        there
    };
    let mut there = vec![];
    for moments in [
        [Some(0), Some(300), None],
        [Some(700), Some(1200), None],
        [Some(1800), Some(2500), None],
    ] {
        let (a, b, c) = tokio::join!(one(moments[0]), one(moments[1]), one(moments[2]));
        there.extend([a, b, c]);
    }
    println!("was the commit there after the crash? {there:?}");
}
