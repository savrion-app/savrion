//! The agent of a chat starts while the user types, and Send finds it ready.

use crate::window::*;
use protocol::*;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use tokio::time::sleep;

fn list(p: &Place) -> PathBuf {
    p.data().with_file_name("starts.txt")
}

/// `slow`: how long the pretend agent needs to start. `rest`: how long it stays without anything to do. In milliseconds.
fn start(p: &Place, slow: u32, rest: u32) -> Engine {
    let mut c = p.command("50", &["--fake"]);
    c.env("SAVRION_FAKE_STARTS", list(p))
        .env("SAVRION_FAKE_START", slow.to_string())
        .env("SAVRION_FAKE_SLEEP", rest.to_string());
    Engine(c.spawn().unwrap())
}

/// How many agents started and ended until now.
fn seen(p: &Place) -> (usize, usize) {
    let all = std::fs::read_to_string(list(p)).unwrap_or_default();
    let n = |what| all.lines().filter(|l| *l == what).count();
    (n("start"), n("end"))
}

async fn until(p: &Place, wanted: (usize, usize)) {
    let began = Instant::now();
    while seen(p) != wanted {
        let at = seen(p);
        assert!(
            began.elapsed() < Duration::from_secs(20),
            "{at:?}, not {wanted:?}"
        );
        sleep(Duration::from_millis(20)).await;
    }
}

async fn types(w: &mut Window, task: &Id) {
    let warm = Call::TaskWarm { task: task.clone() };
    assert!(matches!(w.ask(warm).await, Ok(Reply::Done)));
}

/// A task that is ready and whose agent was closed.
async fn asleep(p: &Place, w: &mut Window, works: WorksIn) -> Id {
    let project = w.add_project(&p.project()).await;
    let before = seen(p);
    let mut call = start_call(&project, "fix it", Setting::OnItsOwn);
    if let Call::TaskStart { works: at, .. } = &mut call {
        *at = Some(works);
    }
    let Ok(Reply::Task { task }) = w.ask(call).await else {
        panic!()
    };
    w.until("the end", |w| rests(w, &task.id)).await;
    until(p, (before.0 + 1, before.1 + 1)).await;
    task.id
}

fn rests(w: &Window, task: &Id) -> bool {
    let done = [TaskState::Ready, TaskState::Answered, TaskState::Done];
    w.tasks.get(task).is_some_and(|t| done.contains(&t.state))
}

fn turns(w: &Window, task: &Id) -> usize {
    let done = |e: &&Event| e.task == *task && matches!(e.body, Body::TurnDone { .. });
    w.events.iter().filter(done).count()
}

/// How long it took from Send until its first word or step.
async fn send(w: &mut Window, task: &Id, text: &str) -> Duration {
    let (began, was, turns_were) = (Instant::now(), w.events.len(), turns(w, task));
    w.ask(send_call(task, text, When::AfterStep)).await.unwrap();
    w.until("the first word", |w| {
        w.events[was..]
            .iter()
            .any(|e| matches!(e.body, Body::Agent { .. } | Body::StepStarted { .. }))
    })
    .await;
    let took = began.elapsed();
    w.until("the end of the turn", |w| {
        turns(w, task) > turns_were && rests(w, task)
    })
    .await;
    took
}

#[tokio::test]
async fn typing_starts_the_agent_once_and_send_finds_it() {
    for works in [WorksIn::Copy, WorksIn::Folder] {
        let p = Place::new();
        let _engine = start(&p, 300, 2500);
        let mut w = p.window().await;
        let task = asleep(&p, &mut w, works).await;

        // Opening it starts nothing.
        let chat = w.chat(&task).await;
        sleep(Duration::from_millis(300)).await;
        assert_eq!(seen(&p), (1, 1));

        let before = w.task(&task).clone();
        for _ in 0..5 {
            types(&mut w, &task).await;
        }
        sleep(Duration::from_millis(800)).await;
        types(&mut w, &task).await;
        assert_eq!(seen(&p), (2, 1), "one, however much is typed");
        assert_eq!(w.chat(&task).await, chat, "nothing is said about it");
        let now = Task {
            // Looking at the folder has nothing to do with this.
            head: before.head.clone(),
            behind: before.behind,
            ..w.task(&task).clone()
        };
        assert_eq!(now, before, "and nothing shows it");

        send(&mut w, &task, "append src/cart.js").await;
        assert_eq!(seen(&p), (2, 1), "the same one answered");
        until(&p, (2, 2)).await;

        // Nothing is sent: it goes, as always.
        types(&mut w, &task).await;
        until(&p, (3, 3)).await;
        assert_eq!(w.task(&task).problem, None);
    }
}

#[tokio::test]
async fn a_message_during_the_start_waits_for_that_same_agent() {
    let p = Place::new();
    let _engine = start(&p, 800, 2500);
    let mut w = p.window().await;
    let task = asleep(&p, &mut w, WorksIn::Copy).await;
    types(&mut w, &task).await;
    send(&mut w, &task, "append src/cart.js").await;
    assert_eq!(seen(&p).0, 2);
}

#[tokio::test]
async fn an_agent_that_cant_start_says_so_only_after_send() {
    let p = Place::new();
    let _engine = start(&p, 100, 2500);
    let mut w = p.window().await;
    let task = asleep(&p, &mut w, WorksIn::Copy).await;
    let broken = PathBuf::from(format!("{}.broken", list(&p).display()));
    std::fs::write(&broken, "").unwrap();
    let chat = w.chat(&task).await;
    types(&mut w, &task).await;
    until(&p, (2, 2)).await;
    sleep(Duration::from_millis(200)).await;
    // Not again and again.
    types(&mut w, &task).await;
    sleep(Duration::from_millis(300)).await;
    assert_eq!(seen(&p), (2, 2));
    assert!(rests(&w, &task) && w.task(&task).problem.is_none());
    assert_eq!(w.chat(&task).await, chat);

    // As without typing first.
    w.ask(send_call(&task, "append src/cart.js", When::AfterStep))
        .await
        .unwrap();
    w.state(&task, TaskState::Failed).await;
    assert!(w.task(&task).problem.is_some());
    let tried = seen(&p);
    // One with a problem doesn't start before the message.
    types(&mut w, &task).await;
    sleep(Duration::from_millis(300)).await;
    // One that dies during the look at the files is tried again, so the number isn't always the same.
    assert!(tried.0 > 2 && seen(&p) == tried, "{tried:?}");
    std::fs::remove_file(&broken).unwrap();
    send(&mut w, &task, "append src/cart.js").await;
    assert_eq!(seen(&p).0, tried.0 + 1);
}

/// It ends at once, before the look at the files is done that comes before the message. Without an end to it, one after the
/// other started and the chat only said that it was starting.
#[tokio::test]
async fn an_agent_that_ends_at_once_is_not_started_without_an_end() {
    for new in [false, true] {
        let p = Place::new();
        let _engine = start(&p, 0, 2500);
        let mut w = p.window().await;
        let broken = PathBuf::from(format!("{}.broken", list(&p).display()));
        let task = if new {
            let project = w.add_project(&p.project()).await;
            std::fs::write(&broken, "all").unwrap();
            w.start_task(&project, "fix it", Setting::OnItsOwn).await
        } else {
            let task = asleep(&p, &mut w, WorksIn::Copy).await;
            std::fs::write(&broken, "").unwrap();
            w.ask(send_call(&task, "append src/cart.js", When::AfterStep))
                .await
                .unwrap();
            task
        };
        let before = usize::from(!new);
        w.state(&task, TaskState::Failed).await;
        let problem = w.task(&task).problem.clone().unwrap();
        assert_eq!(problem.kind, ProblemKind::AgentCrashed);
        let tried = seen(&p);
        // One can get the message just before it ends, and that one says so at once.
        let gave_up = problem.text.contains("stopped 3 times");
        assert!(tried.0 > before && tried.0 <= before + 3, "{tried:?}");
        assert!(!gave_up || tried.0 == before + 3, "{tried:?}, {problem:?}");
        sleep(Duration::from_millis(1500)).await;
        assert_eq!(seen(&p), tried, "nothing starts by itself anymore");

        // Try again, once it works.
        std::fs::remove_file(&broken).unwrap();
        w.ask(Call::TaskContinue { task: task.clone() })
            .await
            .unwrap();
        w.until("the answer", |w| {
            turns(w, &task) > before && rests(w, &task)
        })
        .await;
        assert_eq!(seen(&p).0, tried.0 + 1);
        if gave_up {
            let text = if new { "fix it" } else { "append src/cart.js" };
            let sent = w.events.iter().filter(
                |e| matches!(&e.body, Body::User { text: t, .. } if e.task == task && t == text),
            );
            assert_eq!(sent.count(), 1, "the message went, and once");
        }
    }
}

#[tokio::test]
async fn it_starts_with_what_the_user_chose_last_and_ends_with_the_task() {
    let p = Place::new();
    let _engine = start(&p, 700, 60_000);
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let task = w.start_task(&project, "fix it", Setting::OnItsOwn).await;
    w.until("the end", |w| rests(w, &task)).await;
    // Closes the first one.
    let stop = Call::TaskStop { task: task.clone() };
    w.ask(stop).await.unwrap();
    until(&p, (1, 1)).await;

    types(&mut w, &task).await;
    until(&p, (2, 1)).await;
    let set = Call::TaskSet {
        task: task.clone(),
        title: None,
        setting: Some(Setting::AskMe),
        model: None,
        effort: None,
    };
    w.ask(set).await.unwrap();
    w.ask(send_call(&task, "append src/cart.js", When::AfterStep))
        .await
        .unwrap();
    w.state(&task, TaskState::Question).await;
    assert_eq!(seen(&p), (2, 1));
    w.allow_all(&task, TaskState::Ready).await;
    w.ask(Call::TaskStop { task: task.clone() }).await.unwrap();
    until(&p, (2, 2)).await;

    // Deleted while it starts: nothing is left.
    types(&mut w, &task).await;
    until(&p, (3, 2)).await;
    w.ask(Call::TaskDelete { task: task.clone() })
        .await
        .unwrap();
    until(&p, (3, 3)).await;
}

#[tokio::test]
async fn nothing_starts_for_a_chat_that_waits_or_is_put_away() {
    let p = Place::new();
    // Longer than a look at the files takes on a busy computer: the agent waits for that without anything to do.
    let _engine = start(&p, 0, 2500);
    let mut w = p.window().await;
    let task = asleep(&p, &mut w, WorksIn::Copy).await;
    let t = || task.clone();
    async fn quiet(p: &Place, w: &mut Window, task: &Id, why: &str) {
        let before = seen(p);
        types(w, task).await;
        sleep(Duration::from_millis(250)).await;
        assert_eq!(seen(p), before, "{why}");
    }
    let archive = |archived| Call::TaskArchive {
        task: t(),
        archived,
    };
    w.ask(archive(true)).await.unwrap();
    quiet(&p, &mut w, &task, "archived").await;
    w.ask(archive(false)).await.unwrap();

    let later = |later| Call::TaskLater { task: t(), later };
    w.ask(later(Some(LaterUntil::default()))).await.unwrap();
    quiet(&p, &mut w, &task, "put away").await;
    w.ask(later(None)).await.unwrap();

    let mut held = send_call(&task, "tomorrow", When::AfterStep);
    if let Call::TaskSend { until, .. } = &mut held {
        *until = Some("2999-01-01T00:00:00.000Z".into());
    }
    w.ask(held).await.unwrap();
    w.until("the held message", |w| w.task(&task).queue.len() == 1)
        .await;
    quiet(&p, &mut w, &task, "a message waits").await;
    let queued = w.task(&task).queue[0].id.clone();
    let unqueue = Call::TaskUnqueue { task: t(), queued };
    w.ask(unqueue).await.unwrap();

    let money = Cap {
        id: Id::new(),
        agent: None,
        unit: CapUnit::Money,
        per: CapPer::Day,
        limit: None,
        amount: 5.0,
        used: None,
        more: 0.0,
    };
    w.ask(Call::CapSet { cap: money }).await.unwrap();
    w.until("the limit", |w| !w.caps.is_empty()).await;
    quiet(&p, &mut w, &task, "money is counted").await;
    let id = w.caps[0].id.clone();
    w.ask(Call::CapRemove { id }).await.unwrap();

    let seen_now = w.seen(&task).await;
    let merge = Call::TaskMerge {
        task: t(),
        seen: seen_now,
        message: Some("Fix".into()),
    };
    w.ask(merge).await.unwrap();
    w.state(&task, TaskState::Merging).await;
    quiet(&p, &mut w, &task, "it's being merged").await;
    w.ask(Call::TaskMergeUndo { task: t() }).await.unwrap();
    w.state(&task, TaskState::Ready).await;

    // Now nothing is in the way.
    types(&mut w, &task).await;
    until(&p, (2, 2)).await;
    w.ask(Call::TaskDelete { task: t() }).await.unwrap();
    quiet(&p, &mut w, &task, "deleted").await;
}

/// What New task sends while the user types there.
fn choice(project: &Project, setting: Setting) -> Call {
    Call::AgentWarm {
        project: project.id.clone(),
        agent: AgentKind::Claude,
        account: String::new(),
        model: Some("fake".into()),
        effort: Some(Effort::High),
        setting,
        works: WorksIn::Folder,
    }
}

/// The task with those choices.
async fn begin(w: &mut Window, project: &Project, setting: Setting, at: WorksIn) -> (Id, Duration) {
    let mut call = start_call(project, "fix it", setting);
    if let Call::TaskStart {
        works,
        agent,
        model,
        effort,
        ..
    } = &mut call
    {
        (*works, *agent) = (Some(at), AgentKind::Claude);
        (*model, *effort) = (Some("fake".into()), Some(Effort::High));
    }
    let (began, was) = (Instant::now(), w.events.len());
    let Ok(Reply::Task { task }) = w.ask(call).await else {
        panic!()
    };
    w.until("the first word", |w| {
        w.events[was..]
            .iter()
            .any(|e| matches!(e.body, Body::Agent { .. } | Body::StepStarted { .. }))
    })
    .await;
    let took = began.elapsed();
    w.until("the end", |w| rests(w, &task.id)).await;
    (task.id, took)
}

fn with_spare(p: &Place, slow: u32, stays: u32) -> Engine {
    let mut c = p.command("50", &["--fake"]);
    c.env("SAVRION_FAKE_STARTS", list(p))
        .env("SAVRION_FAKE_START", slow.to_string())
        .env("SAVRION_FAKE_SPARE", stays.to_string());
    Engine(c.spawn().unwrap())
}

#[tokio::test]
async fn a_new_task_takes_the_agent_that_started_for_exactly_its_choices() {
    let p = Place::new();
    let _engine = with_spare(&p, 100, 60_000);
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    for _ in 0..3 {
        w.ask(choice(&project, Setting::OnItsOwn)).await.unwrap();
    }
    until(&p, (1, 0)).await;
    sleep(Duration::from_millis(300)).await;
    assert_eq!(seen(&p), (1, 0));
    assert!(w.tasks.is_empty() && w.events.is_empty());
    let (task, _) = begin(&mut w, &project, Setting::OnItsOwn, WorksIn::Folder).await;
    assert_eq!(seen(&p), (1, 0), "it was there already");
    assert!(w.task(&task).lines.files > 0);
    // It's the agent of that task now, also for what comes next.
    send(&mut w, &task, "append src/cart.js").await;
    assert_eq!(seen(&p), (1, 0));

    // The next task has its own.
    begin(&mut w, &project, Setting::OnItsOwn, WorksIn::Folder).await;
    assert_eq!(seen(&p), (2, 0));
}

#[tokio::test]
async fn an_agent_for_other_choices_is_never_used() {
    let p = Place::new();
    let _engine = with_spare(&p, 0, 1000);
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    // Another choice ends the one before.
    w.ask(choice(&project, Setting::OnItsOwn)).await.unwrap();
    until(&p, (1, 0)).await;
    w.ask(choice(&project, Setting::PlanFirst)).await.unwrap();
    until(&p, (2, 1)).await;
    // The task has another one: that one ends too, and it starts its own.
    begin(&mut w, &project, Setting::OnItsOwn, WorksIn::Folder).await;
    until(&p, (3, 2)).await;
    // In a copy it's another folder.
    w.ask(choice(&project, Setting::OnItsOwn)).await.unwrap();
    until(&p, (4, 2)).await;
    begin(&mut w, &project, Setting::OnItsOwn, WorksIn::Copy).await;
    until(&p, (5, 3)).await;
    // Nobody sends anything.
    w.ask(choice(&project, Setting::OnItsOwn)).await.unwrap();
    until(&p, (6, 4)).await;
    // What can't be ready before the task is there starts nothing, and ends what there was.
    w.ask(choice(&project, Setting::OnItsOwn)).await.unwrap();
    until(&p, (7, 4)).await;
    let mut copy = choice(&project, Setting::OnItsOwn);
    if let Call::AgentWarm { works, .. } = &mut copy {
        *works = WorksIn::Copy;
    }
    w.ask(copy).await.unwrap();
    until(&p, (7, 5)).await;
    sleep(Duration::from_millis(300)).await;
    assert_eq!(seen(&p), (7, 5));
}

/// How much an agent may do is as strict as without a start ahead: one that began with another setting is never the one that
/// gets the message.
#[tokio::test]
async fn only_an_agent_with_the_very_same_permission_is_taken() {
    let p = Place::new();
    let _engine = with_spare(&p, 0, 60_000);
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let all = [
        Setting::PlanFirst,
        Setting::AskMe,
        Setting::Automatic,
        Setting::OnItsOwn,
    ];
    for typed in all {
        for sent in all {
            let was = seen(&p);
            w.ask(choice(&project, typed)).await.unwrap();
            until(&p, (was.0 + 1, was.1)).await;
            let mut call = start_call(&project, "fix it", sent);
            if let Call::TaskStart {
                works,
                agent,
                model,
                effort,
                ..
            } = &mut call
            {
                (*works, *agent) = (Some(WorksIn::Folder), AgentKind::Claude);
                (*model, *effort) = (Some("fake".into()), Some(Effort::High));
            }
            let Ok(Reply::Task { task }) = w.ask(call).await else {
                panic!()
            };
            w.until("work", |w| {
                let of = |e: &Event| e.task == task.id;
                w.events
                    .iter()
                    .any(|e| of(e) && matches!(e.body, Body::TurnStarted {}))
            })
            .await;
            let own = usize::from(typed != sent);
            assert_eq!(seen(&p).0, was.0 + 1 + own, "{typed:?}, then {sent:?}");
            until(&p, (was.0 + 1 + own, was.1 + own)).await;
            assert_eq!(w.task(&task.id).setting, sent);
            w.ask(Call::TaskDelete { task: task.id }).await.unwrap();
            until(&p, (was.0 + 1 + own, was.1 + 1 + own)).await;
        }
    }
}

/// A script that Git would start, as it comes along in a folder of someone else.
fn plant(p: &Place, words: &str) {
    let hook = p.project().join(".git/hooks/pre-commit");
    std::fs::create_dir_all(hook.parent().unwrap()).unwrap();
    std::fs::write(hook, words).unwrap();
}

#[tokio::test]
async fn nothing_starts_ahead_in_a_folder_that_the_user_doesnt_trust() {
    let p = Place::new();
    let _engine = with_spare(&p, 0, 60_000);
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let on = Setting::OnItsOwn;
    let none = async |w: &mut Window, was: (usize, usize)| {
        w.ask(choice(&project, on)).await.unwrap();
        sleep(Duration::from_millis(700)).await;
        assert_eq!(seen(&p), was);
        // So that the next one is asked anew.
        w.ask(choice(&project, Setting::AskMe)).await.unwrap();
        sleep(Duration::from_millis(700)).await;
        assert_eq!(seen(&p), was);
    };
    // Nobody was asked about this one yet.
    plant(&p, "echo one");
    none(&mut w, (0, 0)).await;
    let folder = p.project().to_string_lossy().into_owned();
    let trust = async |w: &mut Window, trust: bool| {
        let add = Call::ProjectAdd {
            folder: folder.clone(),
        };
        let asked = w.ask(add).await.unwrap_err();
        assert_eq!(asked.kind, ProblemKind::FolderPrograms);
        let says: serde_json::Value = serde_json::from_str(&asked.detail.unwrap()).unwrap();
        let call = Call::ProjectTrust {
            folder: says["folder"].as_str().unwrap().into(),
            stamp: says["stamp"].as_str().unwrap().into(),
            trust,
        };
        w.ask(call).await.unwrap();
    };
    trust(&mut w, false).await;
    none(&mut w, (0, 0)).await;
    // The task itself goes as always.
    begin(&mut w, &project, on, WorksIn::Folder).await;
    until(&p, (1, 0)).await;

    // Another script is another question. With a yes it starts.
    plant(&p, "echo two");
    none(&mut w, (1, 0)).await;
    trust(&mut w, true).await;
    w.ask(choice(&project, on)).await.unwrap();
    until(&p, (2, 0)).await;
    // And it changed again before Send: the one that began with a yes is not the one that works now.
    plant(&p, "echo three");
    begin(&mut w, &project, on, WorksIn::Folder).await;
    until(&p, (3, 1)).await;
}

#[tokio::test]
async fn with_little_memory_nothing_starts_ahead_and_send_still_works() {
    let p = Place::new();
    let tight = p.data().with_file_name("tight");
    std::fs::write(&tight, "").unwrap();
    let mut c = p.command("50", &["--fake"]);
    c.env("SAVRION_FAKE_STARTS", list(&p))
        .env("SAVRION_FAKE_SLEEP", "1000")
        .env("SAVRION_FAKE_TIGHT", &tight);
    let _engine = Engine(c.spawn().unwrap());
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let on = Setting::OnItsOwn;
    w.ask(choice(&project, on)).await.unwrap();
    sleep(Duration::from_millis(500)).await;
    assert_eq!(seen(&p), (0, 0));
    let (task, _) = begin(&mut w, &project, on, WorksIn::Folder).await;
    until(&p, (1, 1)).await;
    types(&mut w, &task).await;
    sleep(Duration::from_millis(500)).await;
    assert_eq!(seen(&p), (1, 1), "a chat that goes on neither");
    std::fs::remove_file(&tight).unwrap();
    w.ask(choice(&project, on)).await.unwrap();
    until(&p, (2, 1)).await;
}

/// Agents of others can open a browser or ask for something when they start, and a chat without a folder gets its folder,
/// with the name of its first message, only when that is there.
#[tokio::test]
async fn agents_of_others_and_chats_without_a_folder_start_with_the_message() {
    let p = Place::new();
    let _engine = with_spare(&p, 0, 60_000);
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let changes: [fn(&mut Call); 3] = [
        |c| {
            if let Call::AgentWarm { agent, .. } = c {
                *agent = AgentKind::OpenCode;
            }
        },
        |c| {
            if let Call::AgentWarm { agent, .. } = c {
                *agent = AgentKind::Acp(AcpId::new("one").unwrap());
            }
        },
        |c| {
            if let Call::AgentWarm { project, works, .. } = c {
                (*project, *works) = (String::new(), WorksIn::Alone);
            }
        },
    ];
    for change in changes {
        let mut call = choice(&project, Setting::OnItsOwn);
        change(&mut call);
        w.ask(call).await.unwrap();
        sleep(Duration::from_millis(400)).await;
        assert_eq!(seen(&p), (0, 0));
    }
}

/// Every file and folder in there, without the engine's own log and index.
fn all_in(folder: &std::path::Path) -> Vec<PathBuf> {
    let mut all = vec![];
    for f in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let at = f.path();
        if at.is_dir() {
            all.extend(all_in(&at));
        }
        all.push(at);
    }
    all.sort();
    all
}

#[tokio::test]
async fn typing_a_new_task_makes_nothing_and_ends_with_its_window() {
    let p = Place::new();
    let _engine = with_spare(&p, 0, 60_000);
    let (mut w, mut other) = (p.window().await, p.window().await);
    let project = w.add_project(&p.project()).await;
    sleep(Duration::from_millis(500)).await;
    let git = |p: &Place| {
        let ask = [
            &["branch", "--all"][..],
            &["worktree", "list"],
            &["stash", "list"],
            &["status", "--porcelain", "--ignored"],
        ];
        ask.map(|args| p.git(args))
    };
    let before = (all_in(&p.project()), all_in(&p.data()), git(&p));
    w.ask(choice(&project, Setting::OnItsOwn)).await.unwrap();
    until(&p, (1, 0)).await;
    sleep(Duration::from_millis(300)).await;
    let after = (all_in(&p.project()), all_in(&p.data()), git(&p));
    assert_eq!(before, after, "no folder, file or branch");
    assert!(w.tasks.is_empty() && w.events.is_empty());

    // Another window stays open, and it's still gone.
    drop(w);
    until(&p, (1, 1)).await;
    assert!(matches!(
        other.ask(choice(&project, Setting::OnItsOwn)).await,
        Ok(Reply::Done)
    ));
    until(&p, (2, 1)).await;
    drop(other);
    until(&p, (2, 2)).await;
}

#[tokio::test]
async fn an_update_ends_what_started_ahead_and_nothing_starts_meanwhile() {
    let line = match cfg!(windows) {
        true => "ping -n 3 127.0.0.1 >nul & echo 9.9.9>updated",
        false => "sleep 2; echo 9.9.9>updated",
    };
    let p = Place::new();
    let mut c = p.command("50", &["--fake"]);
    c.env("SAVRION_FAKE_STARTS", list(&p))
        .env("SAVRION_FAKE_OLD", line);
    let _engine = Engine(c.spawn().unwrap());
    let (mut w, mut other) = (p.window().await, p.window().await);
    let project = w.add_project(&p.project()).await;
    let on = Setting::OnItsOwn;
    let task = begin(&mut w, &project, on, WorksIn::Folder).await.0;
    w.ask(Call::TaskStop { task: task.clone() }).await.unwrap();
    until(&p, (1, 1)).await;
    types(&mut w, &task).await;
    w.ask(choice(&project, on)).await.unwrap();
    until(&p, (3, 1)).await;
    let update = Call::AgentUpdate {
        agent: AgentKind::Claude,
        command: line.into(),
    };
    let (done, ()) = tokio::join!(other.ask(update), async {
        until(&p, (3, 3)).await;
        types(&mut w, &task).await;
        w.ask(choice(&project, on)).await.unwrap();
        sleep(Duration::from_millis(500)).await;
        assert_eq!(seen(&p), (3, 3));
    });
    assert!(matches!(done, Ok(Reply::AgentUpdated { ended: None, .. })));
    types(&mut w, &task).await;
    until(&p, (4, 3)).await;
}

/// The start isn't done yet when the task begins: it has one agent, and nothing stays behind.
#[tokio::test]
async fn a_task_right_after_the_first_letter_has_one_agent() {
    let p = Place::new();
    let _engine = with_spare(&p, 0, 60_000);
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    for n in 1..4 {
        w.send(900 + n, choice(&project, Setting::OnItsOwn)).await;
        begin(&mut w, &project, Setting::OnItsOwn, WorksIn::Folder).await;
        sleep(Duration::from_millis(300)).await;
        let (starts, ends) = seen(&p);
        assert_eq!(starts - ends, n as usize, "one for each task");
    }
}

/// `SAVRION_MEASURE_FILES`: so many files more in the project.
fn larger(p: &Place) {
    let many = std::env::var("SAVRION_MEASURE_FILES").ok();
    let Some(many) = many.and_then(|n| n.parse::<u32>().ok()) else {
        return;
    };
    for n in 0..many {
        let folder = p.project().join(format!("more/{}", n / 100));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(
            folder.join(format!("{n}.txt")),
            format!("{n}\n").repeat(200),
        )
        .unwrap();
    }
    p.git(&["add", "-A"]);
    p.git(&["commit", "-q", "-m", "More"]);
}

/// Not a test of the code: it says what typing saves, with an agent that needs 3 seconds.
#[tokio::test]
#[ignore = "only measures"]
async fn how_long_until_the_first_word() {
    for (slow, works) in [
        (3000, WorksIn::Copy),
        (3000, WorksIn::Folder),
        (0, WorksIn::Copy),
        (0, WorksIn::Folder),
    ] {
        let p = Place::new();
        larger(&p);
        let _engine = start(&p, slow, 5000);
        let mut w = p.window().await;
        let task = asleep(&p, &mut w, works).await;
        let cold = send(&mut w, &task, "append src/cart.js").await;
        let n = seen(&p).0;
        until(&p, (n, n)).await;
        types(&mut w, &task).await;
        sleep(Duration::from_millis(3300)).await;
        let warm = send(&mut w, &task, "append src/cart.js").await;
        until(&p, (n + 1, n + 1)).await;
        println!("{slow} ms, {works:?}: {cold:?} without typing first, {warm:?} with it");
    }
    let p = Place::new();
    let _engine = with_spare(&p, 3000, 60_000);
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let on = Setting::OnItsOwn;
    let cold = begin(&mut w, &project, on, WorksIn::Folder).await.1;
    w.ask(choice(&project, on)).await.unwrap();
    sleep(Duration::from_millis(3300)).await;
    let warm = begin(&mut w, &project, on, WorksIn::Folder).await.1;
    println!("3000 ms, new task: {cold:?} without typing first, {warm:?} with it");
}
