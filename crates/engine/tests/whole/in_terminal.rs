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

fn start_with(p: &Place, more: &[(&str, &str)]) -> Engine {
    let mut c = p.command("50", &["--fake"]);
    let home = home(p);
    std::fs::create_dir_all(&home).unwrap();
    // Set here so that a test inside Claude Code doesn't pass or fail by what that left behind.
    c.env("CLAUDE_CODE_ENTRYPOINT", "cli")
        .env("CLAUDECODE", "1");
    // Whoever writes in a chat has a lock there, and nobody begins when another one has it.
    c.env("SAVRION_FAKE_WRITER", &home);
    c.env("SAVRION_OLD_CLAUDE", &home)
        .env("SAVRION_OLD_CODEX", &home);
    c.env("SAVRION_FAKE_TERMINAL", pretend())
        .envs(more.iter().copied());
    Engine(c.spawn().unwrap())
}

fn start(p: &Place) -> Engine {
    start_with(p, &[])
}

/// Where the pretend programs keep their chats, and where Savrion looks for old ones.
fn home(p: &Place) -> PathBuf {
    p.data().join("pretend")
}

/// The number that the agent gave this chat.
fn session(p: &Place) -> String {
    let list = std::fs::read_to_string(p.data().join("list.jsonl")).unwrap();
    let last = list.rsplit("\"session\":\"").next().unwrap();
    last.split('"').next().unwrap().into()
}

/// A finished chat, and the agent's own file of it.
async fn ready(p: &Place, w: &mut Window) -> (Id, PathBuf) {
    let project = w.add_project(&p.project()).await;
    let task = w.start_task(&project, "fix it", Setting::AskMe).await;
    w.allow_all(&task, TaskState::Ready).await;
    let folder = home(p).join("projects/elsewhere");
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join(format!("{}.jsonl", session(p)));
    let first = serde_json::json!({
        "type": "user", "uuid": "first", "parentUuid": null, "isSidechain": false, "timestamp": "2026-11-16T03:00:00.000Z",
        "cwd": p.project(), "entrypoint": "savrion", "message": { "role": "user", "content": "fix it" }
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
    open_in(w, task, "Claude Code").await
}

async fn open_in(w: &mut Window, task: &Id, name: &str) -> Id {
    match w.ask(call(task)).await {
        Ok(Reply::Term { term }) => {
            assert!(term.agent && term.alive && term.task == *task);
            assert_eq!(term.shell, name);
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
    // The state of before can still be on its way out, so the chat says when this turn is done.
    let done = |e: &Event| matches!(e.body, Body::TurnDone { .. });
    for _ in 0..200 {
        w.allow_all(&task, TaskState::Ready).await;
        if w.chat(&task).await.into_iter().filter(done).count() > 1 {
            break;
        }
        sleep(Duration::from_millis(100)).await;
    }
    w.allow_all(&task, TaskState::Ready).await;
    let term = open(&mut w, &task).await;
    // Delete ends it too.
    w.ask(Call::TaskDelete { task: task.clone() })
        .await
        .unwrap();
    w.until("it closed", |w| !w.terms.contains_key(&term)).await;
}

fn notes(chat: &[Event]) -> Vec<String> {
    let mut all = told(chat);
    all.retain(|l| l.starts_with("note: ") && l != FROM);
    all
}

/// Waits until the window knows this about the chat in the terminal.
async fn same(w: &mut Window, term: &Id, want: Option<bool>) {
    w.until("which chat is open", |w| {
        w.terms.get(term).is_some_and(|t| t.same == want)
    })
    .await;
}

#[tokio::test]
async fn another_chat_in_the_terminal_is_noticed_and_said() {
    let p = Place::new();
    let _engine = start(&p);
    let mut w = p.window().await;
    let (task, file) = ready(&p, &mut w).await;
    let own = file.file_stem().unwrap().to_string_lossy().into_owned();
    let term = open(&mut w, &task).await;
    same(&mut w, &term, Some(true)).await;
    type_in(&mut w, &term, "hello").await;
    ends(&mut w, &task, &["you: hello", "agent: You said: hello"]).await;
    assert_eq!(w.terms[&term].same, Some(true));

    type_in(&mut w, &term, "/clear").await;
    same(&mut w, &term, Some(false)).await;
    type_in(&mut w, &term, "secret plan").await;
    // Back in this one: from then on it comes here again.
    type_in(&mut w, &term, &format!("/resume {own}")).await;
    same(&mut w, &term, Some(true)).await;
    type_in(&mut w, &term, "here again").await;
    ends(
        &mut w,
        &task,
        &["you: here again", "agent: You said: here again"],
    )
    .await;
    type_in(&mut w, &term, "/branch").await;
    same(&mut w, &term, Some(false)).await;
    w.ask(Call::TermClose { term }).await.unwrap();
    let note = "note: You also used another chat in The agent's own terminal. What you said in that one stayed there.";
    ends(&mut w, &task, &[note]).await;
    let all = told(&w.chat(&task).await);
    assert!(!all.iter().any(|l| l.contains("secret plan")), "{all:#?}");
    assert_eq!(all.iter().filter(|l| *l == "you: hello").count(), 1);

    // Another chat in which nothing was said needs no words.
    let term = open(&mut w, &task).await;
    same(&mut w, &term, Some(true)).await;
    type_in(&mut w, &term, "/clear").await;
    same(&mut w, &term, Some(false)).await;
    w.ask(Call::TermClose { term }).await.unwrap();
    w.ask(send_call(&task, "go on", When::WhenDone))
        .await
        .unwrap();
    has(&mut w, &task, "you: go on").await;
    assert_eq!(notes(&w.chat(&task).await), [note]);
    assert_eq!(
        std::fs::read_dir(p.data().join("in-terminal"))
            .unwrap()
            .count(),
        0
    );
}

#[tokio::test]
async fn without_a_word_of_the_agent_nothing_is_promised() {
    let p = Place::new();
    let _engine = start_with(&p, &[("SAVRION_PRETEND_MUTE", "1")]);
    let mut w = p.window().await;
    let (task, _) = ready(&p, &mut w).await;
    let term = open(&mut w, &task).await;
    type_in(&mut w, &term, "hello").await;
    ends(&mut w, &task, &["you: hello", "agent: You said: hello"]).await;
    assert_eq!(w.terms[&term].same, None);
    type_in(&mut w, &term, "/clear").await;
    type_in(&mut w, &term, "secret plan").await;
    type_in(&mut w, &term, "/exit").await;
    w.until("it closed", |w| !w.terms.contains_key(&term)).await;
    let note = "note: The agent was used in another chat in this folder while its own terminal was open. That chat isn't shown here.";
    ends(&mut w, &task, &[note]).await;
}

#[tokio::test]
async fn undo_after_a_visit_takes_back_only_what_was_done_there() {
    let p = Place::new();
    let _engine = start(&p);
    let mut w = p.window().await;
    let (task, _) = ready(&p, &mut w).await;
    let before = crate::folder::files(&mut w, &task).await;
    assert!(!before.is_empty());
    let term = open(&mut w, &task).await;
    type_in(&mut w, &term, "edit new.txt words").await;
    type_in(&mut w, &term, "edit src/cart.js broken").await;
    type_in(&mut w, &term, "/exit").await;
    ends(
        &mut w,
        &task,
        &[
            "you: edit src/cart.js broken",
            "agent: Changed src/cart.js.",
        ],
    )
    .await;
    w.until("it closed", |w| !w.terms.contains_key(&term)).await;
    let mut after = crate::folder::files(&mut w, &task).await;
    assert!(after.contains(&"new.txt".into()), "{after:?}");

    let chat = w.chat(&task).await;
    let from = chat
        .iter()
        .position(|e| matches!(&e.body, Body::Note { text } if format!("note: {text}") == FROM));
    let Body::Snapshot { commit } = &chat[from.unwrap() + 1].body else {
        panic!("the moment before the visit isn't in the chat")
    };
    let undo = crate::folder::undo(&mut w, &task, Some(commit.clone()), None, false).await;
    let mut back = undo.back.clone();
    back.sort();
    assert_eq!(back, ["new.txt", "src/cart.js"], "{undo:?}");
    after = crate::folder::files(&mut w, &task).await;
    assert_eq!(
        after, before,
        "what the agent did before the visit is still there"
    );
    let read = Call::TaskRead {
        task: task.clone(),
        path: "src/cart.js".into(),
    };
    let cart = format!("{:?}", w.ask(read).await.unwrap());
    assert!(
        cart.contains("quantity") && !cart.contains("broken"),
        "{cart}"
    );
}

#[tokio::test]
async fn a_chat_that_was_in_the_terminal_isnt_offered_as_an_old_one() {
    let p = Place::new();
    let _engine = start(&p);
    let mut w = p.window().await;
    let (task, file) = ready(&p, &mut w).await;
    let term = open(&mut w, &task).await;
    type_in(&mut w, &term, "hello").await;
    // One that isn't of Savrion: it stays in the list.
    type_in(&mut w, &term, "/clear").await;
    type_in(&mut w, &term, "only over there").await;
    type_in(&mut w, &term, "/exit").await;
    w.until("it closed", |w| !w.terms.contains_key(&term)).await;
    has(&mut w, &task, "you: hello").await;
    // Its last line is of the program itself now, so the file alone doesn't say that it's ours.
    let last = std::fs::read_to_string(&file).unwrap();
    assert!(
        last.lines()
            .last()
            .unwrap()
            .contains("\"entrypoint\":\"cli\"")
    );
    let old = match w.ask(Call::OldLook {}).await {
        Ok(Reply::Old { old }) => old,
        other => panic!("{other:?}"),
    };
    let chats: u32 = old.projects.iter().map(|p| p.claude + p.codex).sum();
    assert_eq!(chats, 1, "{old:?}");
    let keys = old.projects.iter().map(|p| p.key.clone()).collect();
    let bring = Call::OldBring {
        keys,
        setting: Setting::AskMe,
    };
    match w.ask(bring).await {
        Ok(Reply::Brought { chats, .. }) => assert_eq!(chats, 1),
        other => panic!("{other:?}"),
    }
}

/// If nothing that can write in this chat is left. Everyone who can has a lock on this file.
fn nobody_writes(p: &Place, session: &str) -> bool {
    let file = std::fs::File::create(home(p).join(format!("writer-{session}"))).unwrap();
    file.try_lock().is_ok()
}

#[tokio::test]
async fn codex_goes_there_and_back_and_never_has_two_writers() {
    let p = Place::new();
    let _engine = start(&p);
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let mut begin = start_call(&project, "fix it", Setting::AskMe);
    if let Call::TaskStart { agent, .. } = &mut begin {
        *agent = AgentKind::Codex;
    }
    let task = match w.ask(begin).await {
        Ok(Reply::Task { task }) => task.id,
        other => panic!("{other:?}"),
    };
    w.allow_all(&task, TaskState::Ready).await;
    let session = session(&p);
    assert!(
        !nobody_writes(&p, &session),
        "our agent waits for the next message"
    );
    let folder = home(&p).join("sessions/2026/12/22");
    std::fs::create_dir_all(&folder).unwrap();
    let line = |kind: &str, payload: serde_json::Value| {
        serde_json::json!({ "timestamp": "2026-11-16T03:00:00.000Z", "type": kind, "payload": payload }).to_string()
    };
    let meta = serde_json::json!({ "id": session, "cwd": p.project(), "originator": "savrion", "source": "vscode" });
    let first = serde_json::json!({ "type": "user_message", "message": "fix it" });
    let file = folder.join(format!("rollout-2026-12-22T09-00-00-{session}.jsonl"));
    std::fs::write(
        &file,
        [
            line("session_meta", meta),
            line("event_msg", first),
            String::new(),
        ]
        .join("\n"),
    )
    .unwrap();

    // It opens only when our agent is gone, or the pretend Codex says that there is a writer already and leaves.
    let term = open_in(&mut w, &task, "Codex").await;
    let from = "note: From here this chat went on in Codex's own terminal.";
    type_in(&mut w, &term, "edit new.txt words").await;
    ends(
        &mut w,
        &task,
        &[from, "you: edit new.txt words", "agent: Changed new.txt."],
    )
    .await;
    assert_eq!(
        w.terms[&term].same, None,
        "Codex doesn't say which chat is open"
    );
    assert!(
        w.ask(send_call(&task, "from here", When::WhenDone))
            .await
            .is_err()
    );
    // Something that it started stays behind, and could write in the chat too.
    type_in(&mut w, &term, "helper").await;
    ends(&mut w, &task, &["you: helper", "agent: It goes on."]).await;
    assert!(!nobody_writes(&p, &session));
    w.ask(Call::TermClose { term }).await.unwrap();
    w.ask(send_call(&task, "here again", When::WhenDone))
        .await
        .unwrap();
    // Our agent refuses to begin when there is another writer.
    has(&mut w, &task, "you: here again").await;
    let state = w.task(&task).clone();
    assert!(state.problem.is_none(), "{state:?}");
    assert!(
        crate::folder::files(&mut w, &task)
            .await
            .contains(&"new.txt".into())
    );

    // Left by itself, after a new chat: that one stays there.
    w.allow_all(&task, TaskState::Ready).await;
    let term = open_in(&mut w, &task, "Codex").await;
    type_in(&mut w, &term, "/clear").await;
    type_in(&mut w, &term, "secret plan").await;
    type_in(&mut w, &term, "/exit").await;
    w.until("it closed", |w| !w.terms.contains_key(&term)).await;
    let note = "note: Codex was used in another chat in this folder while its own terminal was open. That chat isn't shown here.";
    ends(&mut w, &task, &[note]).await;
    assert!(nobody_writes(&p, &session));
}
