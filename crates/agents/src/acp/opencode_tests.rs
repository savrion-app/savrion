//! The real OpenCode, with an empty home and a pretend model on this computer: no key, no sign-in and no tokens. Needs
//! `opencode.exe` in the first folder of PATH: `cargo test -p agents real_opencode -- --ignored`.

use super::tests::{Chat, dones, how, said};
use super::*;
use std::io::{BufRead, Read, Write};
use std::net::TcpListener;
use std::sync::Arc;

/// What the model does, one for each time it's asked: a tool with its inputs, or words.
type Moves = Arc<Mutex<Vec<(&'static str, Value)>>>;
/// What it was told, and which tools it had.
type Seen = Arc<Mutex<Vec<Value>>>;

fn model(moves: Moves, seen: Seen) -> u16 {
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = server.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for stream in server.incoming().flatten() {
            let (moves, seen) = (moves.clone(), seen.clone());
            std::thread::spawn(move || answer(stream, &moves, &seen));
        }
    });
    port
}

fn answer(mut stream: std::net::TcpStream, moves: &Moves, seen: &Seen) -> Option<()> {
    let mut from = std::io::BufReader::new(stream.try_clone().ok()?);
    let mut size = 0;
    loop {
        let mut line = String::new();
        from.read_line(&mut line).ok()?;
        if let Some(n) = line.to_lowercase().strip_prefix("content-length:") {
            size = n.trim().parse().ok()?;
        }
        if line.trim().is_empty() {
            break;
        }
    }
    let mut body = vec![0; size];
    from.read_exact(&mut body).ok()?;
    let body: Value = serde_json::from_slice(&body).ok()?;
    // Without tools it only wants a title for the chat.
    let tools = body["tools"].as_array().is_some_and(|t| !t.is_empty());
    let next = match tools {
        true => {
            seen.lock().unwrap().push(body);
            let mut moves = moves.lock().unwrap();
            if moves.is_empty() {
                ("", json!("Done."))
            } else {
                moves.remove(0)
            }
        }
        false => ("", json!("A title")),
    };
    let (delta, reason) = match next {
        ("", words) => (json!({ "role": "assistant", "content": words }), "stop"),
        (tool, args) => {
            let call = json!({ "index": 0, "id": format!("call{}", new_id()), "type": "function", "function": { "name": tool, "arguments": args.to_string() } });
            (
                json!({ "role": "assistant", "tool_calls": [call] }),
                "tool_calls",
            )
        }
    };
    let part = |delta: Value, reason: Value| {
        let usage = json!({ "prompt_tokens": 100, "completion_tokens": 5, "total_tokens": 105 });
        let part = json!({ "id": "x", "object": "chat.completion.chunk", "created": 1, "model": "m", "usage": usage,
            "choices": [{ "index": 0, "delta": delta, "finish_reason": reason }] });
        format!("data: {part}\n\n")
    };
    let text = part(delta, Value::Null) + &part(json!({}), reason.into()) + "data: [DONE]\n\n";
    write!(stream, "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{text}", text.len()).ok()
}

struct Home {
    dir: tempfile::TempDir,
    moves: Moves,
    seen: Seen,
}

impl Home {
    fn new() -> Home {
        let (dir, moves, seen) = (
            tempfile::tempdir().unwrap(),
            Moves::default(),
            Seen::default(),
        );
        let port = model(moves.clone(), seen.clone());
        let config = dir.path().join("config/opencode");
        std::fs::create_dir_all(&config).unwrap();
        let maker = json!({ "npm": "@ai-sdk/openai-compatible", "name": "Pretend",
            "options": { "baseURL": format!("http://127.0.0.1:{port}/v1"), "apiKey": "none" },
            "models": { "m": { "name": "M", "limit": { "context": 100_000, "output": 1000 } } } });
        // A user who allows everything in OpenCode itself.
        let settings = json!({ "model": "pretend/m", "provider": { "pretend": maker },
            "permission": { "edit": "allow", "bash": { "*": "allow" } }, "agent": { "build": { "permission": { "bash": "allow" } } } });
        std::fs::write(config.join("opencode.json"), settings.to_string()).unwrap();
        std::fs::create_dir_all(dir.path().join("work")).unwrap();
        Home { dir, moves, seen }
    }

    fn how(&self, setting: Setting) -> Start {
        let mut start = how(&self.dir.path().join("work"), setting);
        let at = |name: &str| {
            let folder = self.dir.path().join(name);
            std::fs::create_dir_all(&folder).unwrap();
            folder.display().to_string()
        };
        start.env = [
            "HOME",
            "USERPROFILE",
            "APPDATA",
            "LOCALAPPDATA",
            "TEMP",
            "TMP",
            "XDG_DATA_HOME",
            "XDG_CACHE_HOME",
            "XDG_STATE_HOME",
        ]
        .map(|n| (n.to_string(), at(n)))
        .into();
        start.env.push(("XDG_CONFIG_HOME".into(), at("config")));
        start
            .env
            .push(("OPENCODE_DISABLE_MODELS_FETCH".into(), "1".into()));
        start
    }

    fn does(&self, all: &[(&'static str, Value)]) {
        *self.moves.lock().unwrap() = all.to_vec();
    }

    fn last(&self) -> String {
        self.seen.lock().unwrap().last().unwrap()["messages"].to_string()
    }
}

#[tokio::test]
#[ignore = "starts the real OpenCode"]
async fn real_opencode_asks_for_every_step_and_hears_why_not() {
    let home = Home::new();
    let work = home.dir.path().join("work");
    std::fs::write(work.join("a.txt"), "one\ntwo\n").unwrap();
    std::fs::write(work.join("AGENTS.md"), "Always be kind.\n").unwrap();
    let mut c = Chat::new(AgentKind::OpenCode, home.how(Setting::AskMe)).await;
    home.does(&[
        ("read", json!({ "filePath": "a.txt" })),
        ("edit", json!({ "filePath": "a.txt", "oldString": "two", "newString": "three" })),
        ("write", json!({ "filePath": "../out.txt", "content": "x" })),
        ("grep", json!({ "pattern": "one" })),
        ("bash", json!({ "command": "Write-Output hi > b.txt", "description": "Says hi" })),
        ("todowrite", json!({ "todos": [{ "content": "Build", "status": "in_progress", "priority": "high" }] })),
    ]);
    let all = c.turn("Do it.").await;
    let steps: Vec<(StepKind, String, Place)> = c
        .all
        .iter()
        .filter_map(|o| match o {
            Out::Step { step, place, .. } => Some((
                step.kind,
                step.file.clone().unwrap_or(step.title.clone()),
                *place,
            )),
            _ => None,
        })
        .collect();
    assert_eq!(steps.len(), 5, "{steps:#?}");
    assert_eq!(steps[0], (StepKind::Read, "a.txt".into(), Place::Inside));
    assert_eq!(steps[1], (StepKind::Edit, "a.txt".into(), Place::Inside));
    assert_eq!((steps[2].0, steps[2].2), (StepKind::Edit, Place::Outside));
    assert_eq!((steps[3].0, steps[3].2), (StepKind::Read, Place::Inside));
    assert_eq!(
        steps[4],
        (
            StepKind::Command,
            "Write-Output hi > b.txt".into(),
            Place::Unknown
        )
    );
    let shell = c
        .all
        .iter()
        .any(|o| matches!(o, Out::Step { step, .. } if step.more == [crate::POWERSHELL]));
    assert!(shell && work.join("b.txt").is_file());
    assert_eq!(
        std::fs::read_to_string(work.join("a.txt")).unwrap(),
        "one\nthree\n"
    );
    assert_eq!(dones(&all).len(), 5);
    assert!(dones(&all).iter().all(|d| d.1), "{all:#?}");
    assert!(
        all.iter()
            .any(|b| matches!(b, Body::Todo { items } if items[0].state == TodoState::Doing))
    );
    assert_eq!(said(&all), "Done.");
    assert!(home.last().contains("Always be kind."));
    // Its helpers can't ask anybody, so the model doesn't have them.
    let tools = home.seen.lock().unwrap()[0]["tools"].to_string();
    assert!(
        tools.contains("\"bash\"") && !tools.contains("\"name\":\"task\""),
        "{tools}"
    );

    // A no keeps the file, and the model hears why.
    c.all.clear();
    home.does(&[
        (
            "bash",
            json!({ "command": "Remove-Item a.txt", "description": "x" }),
        ),
        ("", json!("I see.")),
    ]);
    c.send("Go on.", When::WhenDone);
    let (ask, ..) = c.step().await;
    assert!(work.join("a.txt").is_file());
    c.tell(In::Deny {
        ask,
        why: "Write the names out.".into(),
    });
    assert_eq!(said(&c.over(false).await), "I see.");
    assert!(work.join("a.txt").is_file() && home.last().contains("Write the names out."));

    // And the chat goes on after it was closed.
    let id = c.session();
    c.tell(In::Close);
    c.gone().await;
    let mut start = home.how(Setting::PlanFirst);
    (start.resume, start.said) = (Some(id), vec!["I see.".into(), "lost words".into()]);
    let mut c = Chat::new(AgentKind::OpenCode, start).await;
    home.does(&[("", json!("Looked.\n\n# Plan\n1. Go"))]);
    c.send("Plan it.", When::WhenDone);
    c.until(|o| matches!(o, Out::Ask { .. })).await;
    let told = home.last();
    assert!(
        told.contains("Write the names out.")
            && told.contains("lost words")
            && told.contains("Plan first is on")
    );
    let tools = home.seen.lock().unwrap().last().unwrap()["tools"].to_string();
    assert!(
        !tools.contains("\"name\":\"bash\"") && !tools.contains("\"name\":\"edit\""),
        "{tools}"
    );
    c.tell(In::Close);
    c.gone().await;
    let mut start = home.how(Setting::AskMe);
    start.resume = Some("ses_nope".into());
    let mut c = Chat::new(AgentKind::OpenCode, start).await;
    assert_eq!(c.gone().await.unwrap().kind, ProblemKind::ChatLost);
}

#[tokio::test]
#[ignore = "starts the real OpenCode"]
async fn real_opencode_stops_at_once() {
    let home = Home::new();
    let mut c = Chat::new(AgentKind::OpenCode, home.how(Setting::OnItsOwn)).await;
    home.does(&[(
        "bash",
        json!({ "command": "Start-Sleep 60; Set-Content late.txt x", "description": "x" }),
    )]);
    c.send("Wait.", When::WhenDone);
    let (ask, ..) = c.step().await;
    c.tell(In::Allow { ask });
    c.until(|o| {
        matches!(
            o,
            Out::Body {
                body: Body::StepStarted { .. },
                ..
            }
        )
    })
    .await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    let began = std::time::Instant::now();
    c.tell(In::Stop);
    let all = c.over(false).await;
    assert!(
        matches!(all.last(), Some(Body::TurnStopped { .. }))
            && began.elapsed() < Duration::from_secs(3)
    );
    home.does(&[("", json!("Still here."))]);
    assert_eq!(said(&c.turn("And now?").await), "Still here.");
    c.tell(In::Close);
    c.gone().await;
}

#[tokio::test]
#[ignore = "starts the real OpenCode"]
async fn real_opencode_tells_its_version_and_models() {
    let info = check(unasked(AgentKind::OpenCode, None, true), true).await;
    println!("{:?} {:?} {}", info.version, info.old, info.models.len());
    assert!(info.found && info.version.is_some());
    assert!(info.models.len() > 1 && info.models[0].default);
}
