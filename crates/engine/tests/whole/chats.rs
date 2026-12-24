//! Chats from other programs, what was said in all of them, and tasks that are pinned, put away or in the archive. The files
//! of the other programs are our own examples.

use crate::window::*;
use protocol::*;
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};

use std::time::{Duration, Instant};
use tokio::time::sleep;

fn old(p: &Place) -> PathBuf {
    p.data().parent().unwrap().join("old")
}

fn start(p: &Place, more: &[(&str, &str)]) -> Engine {
    let mut c = p.command("50", &["--fake"]);
    c.env("SAVRION_OLD_CLAUDE", old(p).join("claude"))
        .env("SAVRION_OLD_CODEX", old(p).join("codex"))
        .envs(more.iter().copied());
    Engine(c.spawn().unwrap())
}

fn session(n: u32) -> String {
    format!("c3f343cc-8b2b-4dde-a07e-{n:012}")
}

fn save(file: &Path, lines: &[Value]) {
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    let text: String = lines.iter().map(|l| format!("{l}\n")).collect();
    fs::write(file, text).unwrap();
}

/// A chat of Claude Code with these messages, the user's first. Gives its file.
fn claude(p: &Place, n: u32, cwd: &Path, said: &[&str]) -> PathBuf {
    let mut lines = vec![];
    for (i, text) in said.iter().enumerate() {
        let (kind, content) = match i % 2 {
            0 => ("user", json!(text)),
            _ => ("assistant", json!([{ "type": "text", "text": text }])),
        };
        lines.push(json!({
            "type": kind, "uuid": format!("{n}-{i}"), "parentUuid": i.checked_sub(1).map(|b| format!("{n}-{b}")),
            "timestamp": format!("2026-11-{:02}T10:00:{:02}.000Z", n % 28 + 1, i.min(59)), "cwd": cwd, "entrypoint": "cli",
            "message": { "role": kind, "content": content },
        }));
    }
    let file = old(p).join(format!("claude/projects/x/{}.jsonl", session(n)));
    save(&file, &lines);
    file
}

fn codex(p: &Place, n: u32, cwd: &Path, text: &str) -> PathBuf {
    let line = |s: u32, kind: &str, payload: Value| json!({ "timestamp": format!("2026-11-30T10:00:{s:02}.000Z"), "type": kind, "payload": payload });
    let file = old(p).join(format!(
        "codex/sessions/2026/11/30/rollout-{}.jsonl",
        session(n)
    ));
    let lines = [
        line(
            0,
            "session_meta",
            json!({ "id": session(n), "cwd": cwd, "originator": "codex_cli_rs", "source": "cli" }),
        ),
        line(
            1,
            "event_msg",
            json!({ "type": "user_message", "message": text }),
        ),
        line(
            2,
            "response_item",
            json!({ "type": "message", "role": "assistant", "content": [{ "type": "output_text", "text": "Codex says yes." }] }),
        ),
    ];
    save(&file, &lines);
    file
}

async fn look(w: &mut Window) -> OldChats {
    match w.ask(Call::OldLook {}).await {
        Ok(Reply::Old { old }) => old,
        other => panic!("{other:?}"),
    }
}

async fn bring(w: &mut Window, projects: &[OldProject]) -> (u32, u32) {
    let keys = projects.iter().map(|p| p.key.clone()).collect();
    match w
        .ask(Call::OldBring {
            keys,
            setting: Setting::OnItsOwn,
        })
        .await
    {
        Ok(Reply::Brought { chats, projects }) => (chats, projects),
        other => panic!("{other:?}"),
    }
}

/// Asks until every chat was looked through.
async fn find(w: &mut Window, text: &str) -> Vec<SaidLine> {
    let began = Instant::now();
    loop {
        match w
            .ask(Call::SaidFind {
                text: text.into(),
                limit: 50,
            })
            .await
        {
            Ok(Reply::Said { said, fresh: true }) => return said,
            Ok(Reply::Said { .. }) => assert!(began.elapsed() < Duration::from_secs(400)),
            other => panic!("{other:?}"),
        }
        sleep(Duration::from_millis(20)).await;
    }
}

fn texts(events: &[Event]) -> Vec<String> {
    let one = |e: &Event| match &e.body {
        Body::User { text, .. } => Some(format!("me: {text}")),
        Body::Agent { text, .. } => Some(format!("agent: {text}")),
        Body::Note { text } => Some(format!("note: {text}")),
        _ => None,
    };
    events.iter().filter_map(one).collect()
}

async fn put(w: &mut Window, call: Call) -> Put {
    match w.ask(call).await {
        Ok(Reply::Task { task }) => task.put,
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
async fn privacy_import_masks_before_shortening_titles() {
    let p = Place::new();
    let value = format!("pretend-{}", "7z".repeat(55));
    fs::write(p.project().join(".env"), format!("SAMPLE_TOKEN={value}\n")).unwrap();
    claude(&p, 1, &p.project(), &[&format!("First {value} here")]);
    codex(&p, 2, &p.project(), &format!("Second {value} here"));
    let file = claude(&p, 3, &p.project(), &["Original Claude message"]);
    let named = json!({"type": "custom-title", "customTitle": format!("Third {value} here")});
    let mut chat = fs::read_to_string(&file).unwrap();
    chat.push_str(&format!("{named}\n"));
    fs::write(file, chat).unwrap();
    codex(&p, 4, &p.project(), "Original Codex message");
    save(
        &old(&p).join("codex/session_index.jsonl"),
        &[json!({"id": session(4), "thread_name": format!("Fourth {value} here")})],
    );
    let long = "x".repeat(200);
    codex(&p, 5, &p.project(), &long);

    let check = |w: &Window| {
        let list = fs::read_to_string(p.data().join("list.jsonl")).unwrap();
        assert!(!list.contains(&value[..32]), "a partial value was saved");
        let titles: Vec<_> = w.tasks.values().map(|t| t.title.as_str()).collect();
        for label in ["First", "Second", "Third", "Fourth"] {
            let expected = format!("{label} [hidden: SAMPLE_TOKEN] here");
            assert!(titles.contains(&expected.as_str()), "{label}");
        }
        assert!(titles.contains(&format!("{}…", &long[..80]).as_str()));
    };
    let engine = start(&p, &[]);
    let mut w = p.window().await;
    let found = look(&mut w).await;
    assert_eq!(bring(&mut w, &found.projects).await, (5, 1));
    w.until("all imported titles", |w| w.tasks.len() == 5).await;
    check(&w);
    drop(engine);
    let _engine = start(&p, &[]);
    check(&p.window().await);
}

#[tokio::test]
async fn old_chats_come_over_once_and_go_on_in_a_copy() {
    let p = Place::new();
    fs::write(p.project().join(".env"), "API_KEY=sk_live_REVIEW0002\n").unwrap();
    let gone = p.data().parent().unwrap().join("gone/app");
    let first = claude(
        &p,
        1,
        &p.project(),
        &["Use sk_live_REVIEW0002 for the till", "The till works."],
    );
    claude(&p, 2, &p.project().join("src"), &["Second chat", "Sure."]);
    claude(&p, 3, &gone, &["About an app that is gone", "Hm."]);
    let cut = claude(&p, 4, &p.project(), &["Half a file", "Yes."]);
    fs::OpenOptions::new()
        .append(true)
        .open(&cut)
        .map(|mut f| std::io::Write::write_all(&mut f, b"{\"type\":\"user\",\"mess"))
        .unwrap()
        .unwrap();
    let theirs = codex(&p, 5, &p.project(), "Ask Codex about pickles");
    let see = |f: &PathBuf| {
        (
            fs::read(f).unwrap(),
            fs::metadata(f).unwrap().modified().unwrap(),
        )
    };
    let before = [&first, &cut, &theirs].map(see);

    let engine = start(&p, &[]);
    let mut w = p.window().await;
    let found = look(&mut w).await;
    let told: Vec<_> = found
        .projects
        .iter()
        .map(|p| (p.name.as_str(), p.claude, p.codex, p.here, p.gone))
        .collect();
    assert_eq!(told, [("shop", 3, 1, 0, false), ("app", 1, 0, 0, true)]);
    assert_eq!(found.programs, [AgentKind::Claude, AgentKind::Codex]);
    assert!(w.tasks.is_empty(), "looking brings nothing");

    assert_eq!(bring(&mut w, &found.projects).await, (5, 1));
    w.until("the tasks", |w| w.tasks.len() == 5).await;
    let by = |w: &Window, title: &str| {
        w.tasks
            .values()
            .find(|t| t.title.contains(title))
            .unwrap()
            .clone()
    };
    let till = by(&w, "for the till");
    assert_eq!(till.title, "Use [hidden: API_KEY] for the till");
    assert_eq!(
        (till.state, till.works, till.agent),
        (TaskState::Answered, WorksIn::Folder, AgentKind::Claude)
    );
    assert_eq!(
        till.since, "2026-11-02T10:00:01.000Z",
        "it stands where it was last used"
    );
    assert_eq!(
        texts(&w.chat(&till.id).await),
        [
            "me: Use [hidden: API_KEY] for the till",
            "agent: The till works."
        ]
    );
    let half = by(&w, "Half a file");
    let half = texts(&w.chat(&half.id).await);
    assert!(
        half[0].contains("1 line of its file can't be read") && half[1] == "me: Half a file",
        "{half:?}"
    );
    let app = by(&w, "app that is gone");
    assert!(
        app.project.is_empty()
            && app.works == WorksIn::Alone
            && app.put.from.as_ref().unwrap().gone
    );

    // Twice makes no doubles, also after a restart.
    assert_eq!(bring(&mut w, &found.projects).await, (0, 0));
    assert_eq!(find(&mut w, "pickles").await.len(), 1);
    drop(engine);
    let _engine = start(&p, &[]);
    let mut w = p.window().await;
    let again = look(&mut w).await;
    assert_eq!(
        again.projects.iter().map(|p| p.here).collect::<Vec<_>>(),
        [4, 1]
    );
    assert_eq!(
        (again.left, bring(&mut w, &again.projects).await),
        (0, (0, 0))
    );
    assert_eq!(w.tasks.len(), 5);

    assert!(
        [&first, &cut, &theirs].map(see) == before,
        "their files are only read"
    );

    // It went on over there, and comes along without asking as soon as it's opened.
    claude(
        &p,
        1,
        &p.project(),
        &[
            "Use it for the till",
            "The till works.",
            "And the drawer?",
            "Also.",
        ],
    );
    assert_eq!(look(&mut w).await.projects[0].here, 3);
    assert_eq!(texts(&w.chat(&till.id).await).len(), 4);
}

#[tokio::test]
async fn an_old_chat_goes_on_here_and_the_file_stays() {
    let p = Place::new();
    let mine = claude(&p, 1, &p.project(), &["First words", "First answer"]);
    let gone = p.data().parent().unwrap().join("gone/app");
    claude(&p, 2, &gone, &["Without a folder", "Yes"]);
    let before = fs::read(&mine).unwrap();
    for lost in [false, true] {
        let _ = fs::remove_dir_all(p.data());
        let more: &[_] = if lost {
            &[("SAVRION_FAKE_LOST", "1")]
        } else {
            &[]
        };
        let _engine = start(&p, more);
        let mut w = p.window().await;
        let found = look(&mut w).await;
        bring(&mut w, &found.projects).await;
        w.until("the tasks", |w| w.tasks.len() == 2).await;
        let by = |w: &Window, title: &str| {
            w.tasks
                .values()
                .find(|t| t.title.contains(title))
                .unwrap()
                .id
                .clone()
        };
        let (id, other) = (by(&w, "First"), by(&w, "Without"));
        w.ask(send_call(&id, "Why?", When::WhenDone)).await.unwrap();
        w.until("an answer", |w| {
            w.events
                .iter()
                .any(|e| e.task == id && matches!(e.body, Body::TurnDone { .. }))
        })
        .await;
        let said = texts(&w.chat(&id).await);
        assert_eq!(said[..2], ["me: First words", "agent: First answer"]);
        assert_eq!(
            said[2].contains("can't go on with this chat anymore"),
            lost,
            "{said:?}"
        );
        assert!(
            said.contains(&"me: Why?".to_string()) && said.last().unwrap().starts_with("agent: "),
            "{said:?}"
        );
        assert_eq!(fs::read(&mine).unwrap(), before, "their file is theirs");
        // It grew over there, but it's ours now.
        claude(
            &p,
            1,
            &p.project(),
            &["First words", "First answer", "Over there", "Okay"],
        );
        assert_eq!(texts(&w.chat(&id).await), said);
        assert_eq!(
            look(&mut w)
                .await
                .projects
                .iter()
                .map(|p| p.here)
                .sum::<u32>(),
            2
        );
        fs::write(&mine, &before).unwrap();
        if !lost {
            w.ask(send_call(&other, "Go on", When::WhenDone))
                .await
                .unwrap();
            w.until("an answer", |w| {
                w.events
                    .iter()
                    .any(|e| e.task == other && matches!(e.body, Body::TurnDone { .. }))
            })
            .await;
            let said = texts(&w.chat(&other).await);
            assert!(
                said[2].contains("isn't there anymore") && said[2].contains("app"),
                "{said:?}"
            );
        }
    }
}

#[tokio::test]
async fn an_original_that_is_deleted_still_opens_once_it_is_copied() {
    let p = Place::new();
    let mine = claude(&p, 1, &p.project(), &["Keep me", "Kept"]);
    let _engine = start(&p, &[]);
    let mut w = p.window().await;
    let found = look(&mut w).await;
    bring(&mut w, &found.projects).await;
    assert_eq!(find(&mut w, "keep").await.len(), 1);
    fs::remove_file(mine).unwrap();
    w.until("the chat in the list", |w| !w.tasks.is_empty())
        .await;
    let id = w.tasks.keys().next().unwrap().clone();
    assert_eq!(texts(&w.chat(&id).await), ["me: Keep me", "agent: Kept"]);
}

#[tokio::test]
async fn what_was_said_is_found_in_every_chat() {
    let p = Place::new();
    claude(
        &p,
        1,
        &p.project(),
        &["Where is the café? In the old town.", "The cafe is closed."],
    );
    let _engine = start(&p, &[]);
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let task = w
        .start_task(&project, "question about the café menu", Setting::AskMe)
        .await;
    w.state(&task, TaskState::Question).await;
    let found = look(&mut w).await;
    bring(&mut w, &found.projects).await;
    let said = find(&mut w, "CAFE").await;
    let told: Vec<_> = said.iter().map(|s| (s.mine, s.text.as_str())).collect();
    assert_eq!(
        told,
        [
            (true, "question about the café menu"),
            (false, "The cafe is closed."),
            (true, "Where is the café?")
        ]
    );
    assert_eq!(said[0].task, task);
    // The answers can come before the chat that was brought.
    w.until("the chat", |w| w.tasks.contains_key(&said[1].task))
        .await;
    let events = w.chat(&said[1].task).await;
    let at = events.iter().find(|e| e.seq == said[1].seq).unwrap();
    assert_eq!(
        texts(std::slice::from_ref(at)),
        ["agent: The cafe is closed."]
    );
    w.ask(Call::TaskDelete { task }).await.unwrap();
    assert_eq!(
        find(&mut w, "menu").await.len(),
        0,
        "a deleted chat isn't searched"
    );
}

#[tokio::test]
async fn tasks_are_pinned_put_away_and_archived() {
    let p = Place::new();
    let engine = p.start("5");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let id = w
        .start_task(&project, "question about the cart", Setting::AskMe)
        .await;
    let task = || id.clone();
    assert!(
        put(
            &mut w,
            Call::TaskPin {
                task: task(),
                pinned: true
            }
        )
        .await
        .pinned
    );
    let until = |until: Option<Time>| {
        Some(LaterUntil {
            until,
            ..LaterUntil::default()
        })
    };
    // It goes on working, and comes back by itself because it asks something.
    assert!(
        put(
            &mut w,
            Call::TaskLater {
                task: task(),
                later: until(None)
            }
        )
        .await
        .later
        .is_some()
    );
    w.state(&id, TaskState::Question).await;
    assert!(w.task(&id).put.later.is_none() && w.task(&id).put.pinned);

    for wrong in [
        until(Some("soon".into())),
        until(Some("2020-01-01T00:00:00.000Z".into())),
        Some(LaterUntil {
            ci: true,
            ..LaterUntil::default()
        }),
        Some(LaterUntil {
            limit: Some("weekly".into()),
            ..LaterUntil::default()
        }),
    ] {
        let wrong = Call::TaskLater {
            task: task(),
            later: wrong,
        };
        assert!(w.ask(wrong).await.is_err());
    }
    let soon = crate::time::after(700);
    let there = put(
        &mut w,
        Call::TaskLater {
            task: task(),
            later: until(Some(soon.clone())),
        },
    )
    .await
    .later
    .unwrap();
    assert_eq!(there.until, Some(soon));
    w.until("it comes back", |w| w.task(&id).put.later.is_none())
        .await;

    // The archive stops it, and keeps that after a restart.
    let there = put(
        &mut w,
        Call::TaskArchive {
            task: task(),
            archived: true,
        },
    )
    .await;
    assert!(there.archived.is_some() && there.later.is_none());
    w.state(&id, TaskState::Stopped).await;
    drop(engine);
    let _engine = p.start("50");
    let mut w = p.window().await;
    assert!(w.task(&id).put.archived.is_some() && w.task(&id).put.pinned);
    assert!(
        put(
            &mut w,
            Call::TaskArchive {
                task: task(),
                archived: false
            }
        )
        .await
        .archived
        .is_none()
    );
    put(
        &mut w,
        Call::TaskArchive {
            task: task(),
            archived: true,
        },
    )
    .await;
    // A message brings it back.
    w.ask(send_call(&id, "go on", When::WhenDone))
        .await
        .unwrap();
    w.until("it's back", |w| w.task(&id).put.archived.is_none())
        .await;
}

/// `cargo test --release -p engine --test whole thousands_of -- --ignored --nocapture`
#[tokio::test]
#[ignore = "measures"]
async fn thousands_of_old_chats() {
    let p = Place::new();
    let body = "The retry waits a little longer each time, so that the bank isn't asked twice. "
        .repeat(12);
    for n in 0..5000 {
        let cwd = p.project().join(format!("part{}", n % 5));
        let said: Vec<String> = (0..20)
            .map(|i| format!("{body} w{} chat{n}", i * n))
            .collect();
        claude(
            &p,
            n,
            &cwd,
            &said.iter().map(String::as_str).collect::<Vec<_>>(),
        );
    }
    let told = |what: &str, from: Instant| println!("{what}: {:?}", from.elapsed());
    let engine = start(&p, &[]);
    let mut w = p.window().await;
    for what in ["the first look at 5000 chats", "the next look"] {
        let from = Instant::now();
        look(&mut w).await;
        told(what, from);
    }
    let found = look(&mut w).await;
    let from = Instant::now();
    let n = bring(&mut w, &found.projects).await;
    told(&format!("{n:?} are in the list"), from);
    w.until("the tasks", |w| w.tasks.len() == 5000).await;
    let id = w
        .tasks
        .values()
        .find(|t| t.title.contains("chat4321") || t.since.contains("11-10"))
        .unwrap()
        .id
        .clone();
    let from = Instant::now();
    assert_eq!(texts(&w.chat(&id).await).len(), 20);
    told("one of them opens while the rest is still copied", from);
    let from = Instant::now();
    find(&mut w, "bank").await;
    told("all are copied and searched", from);
    for text in ["chat4321", "bank", "w99", "retry bank"] {
        let from = Instant::now();
        let n = find(&mut w, text).await.len();
        told(&format!("search {text:?}, {n} found"), from);
    }
    drop(engine);
    let from = Instant::now();
    let _engine = start(&p, &[]);
    let w = p.window().await;
    told("the next start, until the window has the list", from);
    assert_eq!(w.tasks.len(), 5000);
}
