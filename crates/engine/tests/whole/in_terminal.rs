//! A chat that goes on in the agent's own terminal and comes back, with the pretend program of
//! `crates/agents/examples/pretend-terminal.rs`. First: cargo build -p agents --example pretend-terminal

use crate::window::*;
use protocol::*;
use std::path::PathBuf;
use std::time::Duration;
use tokio::time::sleep;

fn pretend() -> PathBuf {
    let me = std::env::current_exe().unwrap();
    let exe = format!("pretend-terminal{}", std::env::consts::EXE_SUFFIX);
    let exe = me
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("examples")
        .join(exe);
    assert!(
        exe.is_file(),
        "first: cargo build -p agents --example pretend-terminal"
    );
    exe
}

fn start(p: &Place) -> Engine {
    let mut c = p.command("50", &["--fake"]);
    // Set here so that a test inside Claude Code doesn't pass or fail by what that left behind.
    c.env("CLAUDE_CODE_ENTRYPOINT", "cli")
        .env("CLAUDECODE", "1");
    Engine(c.env("SAVRION_FAKE_TERMINAL", pretend()).spawn().unwrap())
}

/// A finished chat, and the agent's own file of it.
async fn ready(p: &Place, w: &mut Window) -> (Id, PathBuf) {
    let project = w.add_project(&p.project()).await;
    let task = w.start_task(&project, "fix it", Setting::AskMe).await;
    w.allow_all(&task, TaskState::Ready).await;
    let list = std::fs::read_to_string(p.data().join("list.jsonl")).unwrap();
    let session = list
        .rsplit("\"session\":\"")
        .next()
        .unwrap()
        .split('"')
        .next()
        .unwrap();
    let folder = p.data().join("pretend/projects/elsewhere");
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join(format!("{session}.jsonl"));
    let first = serde_json::json!({
        "type": "user", "uuid": "first", "parentUuid": null, "isSidechain": false, "timestamp": "2026-11-16T03:00:00.000Z",
        "entrypoint": "savrion", "message": { "role": "user", "content": "fix it" }
    });
    std::fs::write(&file, format!("{first}\n")).unwrap();
    (task, file)
}

fn call(task: &Id) -> Call {
    Call::TaskTerminal {
        task: task.clone(),
        cols: 100,
        rows: 30,
    }
}

async fn open(w: &mut Window, task: &Id) -> Id {
    match w.ask(call(task)).await {
        Ok(Reply::Term { term }) => {
            assert!(term.agent && term.alive && term.task == *task);
            assert_eq!(term.shell, "Claude Code");
            term.id
        }
        other => panic!("{other:?}"),
    }
}

async fn type_in(w: &mut Window, term: &Id, line: &str) {
    let (term, data) = (term.clone(), format!("{line}\r"));
    assert_eq!(w.ask(Call::TermInput { term, data }).await, Ok(Reply::Done));
}

/// What was said in the chat and what Savrion notes there, in short.
fn told(chat: &[Event]) -> Vec<String> {
    let one = |e: &Event| match &e.body {
        Body::User { text, .. } => Some(format!("you: {text}")),
        Body::Agent { text, .. } => Some(format!("agent: {text}")),
        Body::Note { text } => Some(format!("note: {text}")),
        _ => None,
    };
    chat.iter().filter_map(one).collect()
}

/// Reads the chat until it has these last lines.
async fn ends(w: &mut Window, task: &Id, want: &[&str]) {
    let mut last = vec![];
    for _ in 0..200 {
        last = told(&w.chat(task).await);
        if last.ends_with(&want.iter().map(|s| s.to_string()).collect::<Vec<_>>()) {
            return;
        }
        sleep(Duration::from_millis(100)).await;
    }
    panic!("{last:#?}");
}

/// Reads the chat until the agent here got this message.
async fn has(w: &mut Window, task: &Id, line: &str) {
    let mut last = vec![];
    for _ in 0..200 {
        last = told(&w.chat(task).await);
        if last.iter().any(|l| l == line) {
            return;
        }
        sleep(Duration::from_millis(100)).await;
    }
    panic!("{last:#?}");
}

const FROM: &str = "note: From here this chat went on in The agent's own terminal.";

#[tokio::test]
async fn a_chat_goes_on_in_the_terminal_and_comes_back() {
    let p = Place::new();
    let _engine = start(&p);
    let mut w = p.window().await;
    let (task, file) = ready(&p, &mut w).await;
    let term = open(&mut w, &task).await;

    // Nothing else talks to this agent meanwhile, and nothing that was typed gets lost.
    let refused = w
        .ask(send_call(&task, "from here", When::WhenDone))
        .await
        .unwrap_err();
    assert!(refused.text.contains("own terminal"), "{}", refused.text);
    assert!(w.ask(call(&task)).await.is_err(), "not twice");
    assert!(w.task(&task).queue.is_empty());
    let stop = w.ask(Call::EngineStop {}).await.unwrap_err();
    assert!(stop.text.contains("own terminal"), "{}", stop.text);

    // A turn that is over comes here while the terminal is still open, so a crash can't lose it.
    type_in(&mut w, &term, "edit new.txt words").await;
    ends(
        &mut w,
        &task,
        &[FROM, "you: edit new.txt words", "agent: Changed new.txt."],
    )
    .await;
    // One that isn't over comes when the terminal closes.
    type_in(&mut w, &term, "slow").await;
    for _ in 0..100 {
        if std::fs::read_to_string(&file).unwrap().contains("\"slow\"") {
            break;
        }
        sleep(Duration::from_millis(50)).await;
    }
    assert!(!told(&w.chat(&task).await).contains(&"you: slow".to_string()));
    w.ask(Call::TermClose { term: term.clone() }).await.unwrap();
    // The first message after it can come while the program is still leaving. It waits for that.
    w.ask(send_call(&task, "and here again", When::WhenDone))
        .await
        .unwrap();
    has(&mut w, &task, "you: and here again").await;
    let chat = w.chat(&task).await;
    let said = told(&chat);
    let at = |t: &str| {
        said.iter()
            .position(|s| s == t)
            .unwrap_or_else(|| panic!("{t}: {said:#?}"))
    };
    assert!(at("you: slow") < at("you: and here again"));
    assert_eq!(
        said.iter()
            .filter(|s| *s == "you: edit new.txt words")
            .count(),
        1
    );
    assert_eq!(said.iter().filter(|s| *s == FROM).count(), 1);
    // Its changes are among those of the task, and each turn has a number of its own.
    let turns: Vec<u32> = chat.iter().map(|e| e.turn).collect();
    assert!(turns.is_sorted(), "{turns:?}");
    let ids: Vec<&Id> = chat
        .iter()
        .filter_map(|e| match &e.body {
            Body::User { id, .. } | Body::Agent { id, .. } => Some(id),
            _ => None,
        })
        .collect();
    let once: std::collections::HashSet<_> = ids.iter().collect();
    assert_eq!(once.len(), ids.len());
    let files = w
        .ask(Call::TaskFiles {
            task: task.clone(),
            from: None,
        })
        .await;
    let Ok(Reply::Files { files, .. }) = files else {
        panic!("{files:?}")
    };
    assert!(files.iter().any(|f| f.path == "new.txt"), "{files:?}");
}

#[tokio::test]
async fn leaving_the_program_comes_back_by_itself_and_an_error_stays_to_be_read() {
    let p = Place::new();
    let _engine = start(&p);
    let mut w = p.window().await;
    let (task, _) = ready(&p, &mut w).await;
    let term = open(&mut w, &task).await;
    type_in(&mut w, &term, "hello").await;
    type_in(&mut w, &term, "/exit").await;
    w.until("it closed", |w| !w.terms.contains_key(&term)).await;
    ends(
        &mut w,
        &task,
        &[FROM, "you: hello", "agent: You said: hello"],
    )
    .await;

    let term = open(&mut w, &task).await;
    type_in(&mut w, &term, "first").await;
    type_in(&mut w, &term, "back").await;
    type_in(&mut w, &term, "break 3").await;
    w.until("it ended", |w| w.terms.get(&term).is_some_and(|t| !t.alive))
        .await;
    assert_eq!(w.terms[&term].code, Some(3));
    ends(&mut w, &task, &["you: back", "agent: Another way."]).await;
    // It's over there, so the chat goes on here also while those words are still on the screen.
    w.ask(send_call(&task, "go on", When::WhenDone))
        .await
        .unwrap();
    has(&mut w, &task, "you: go on").await;
    w.ask(Call::TermClose { term }).await.unwrap();
}

#[tokio::test]
async fn a_chat_that_cant_come_back_doesnt_leave() {
    let p = Place::new();
    let _engine = start(&p);
    let mut w = p.window().await;
    let (task, file) = ready(&p, &mut w).await;
    let whole = std::fs::read(&file).unwrap();
    // A file that Savrion doesn't understand, or none at all.
    std::fs::write(&file, "{\"new\":\"way\"}\n").unwrap();
    let no = w.ask(call(&task)).await.unwrap_err();
    assert!(no.text.contains("couldn't come back"), "{}", no.text);
    std::fs::remove_file(&file).unwrap();
    assert!(w.ask(call(&task)).await.is_err());
    assert!(w.terms.is_empty());
    // It still works here, and with the file it goes.
    std::fs::write(&file, whole).unwrap();
    w.ask(send_call(&task, "still here", When::WhenDone))
        .await
        .unwrap();
    let busy = w.ask(call(&task)).await.unwrap_err();
    assert!(busy.text.contains("still working"), "{}", busy.text);
    w.allow_all(&task, TaskState::Ready).await;
    let term = open(&mut w, &task).await;
    // Delete ends it too.
    w.ask(Call::TaskDelete { task: task.clone() })
        .await
        .unwrap();
    w.until("it closed", |w| !w.terms.contains_key(&term)).await;
}
