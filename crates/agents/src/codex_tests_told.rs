//! What Codex tells besides its answer: a lost connection, a chat it can't open, its own warnings, and why it stopped.
//! The words are those of Codex 0.144 and 0.177.

use super::tests::{Alone, alone};
use super::*;

fn heard(a: &mut Alone) -> Vec<Body> {
    let all = std::iter::from_fn(|| a.out.try_recv().ok());
    all.filter_map(|o| match o {
        Out::Body { body, .. } => Some(body),
        _ => None,
    })
    .collect()
}

fn notes(a: &mut Alone) -> Vec<String> {
    let note = |b| match b {
        Body::Note { text } => Some(text),
        _ => None,
    };
    heard(a).into_iter().filter_map(note).collect()
}

/// Everything it asked Codex since the last time.
fn asked(a: &mut Alone) -> Vec<Value> {
    let all = std::iter::from_fn(|| a.to.try_recv().ok());
    all.filter(|v| v["method"].is_string()).collect()
}

fn again(a: &mut Alone, error: Value) {
    a.says(json!({ "method": "error", "params": { "threadId": "t", "turnId": "turn", "willRetry": true, "error": error } }));
}

/// Goes on with a chat that Codex has, up to the answer on `thread/resume`.
fn opening(said: &str) -> Alone {
    let mut a = alone(Setting::AskMe);
    asked(&mut a);
    heard(&mut a);
    a.chat.main = None;
    a.chat.how.resume = Some(format!("chat {said}"));
    open(&mut a);
    a
}

fn open(a: &mut Alone) {
    let hook = json!({ "key": "k", "source": "sessionFlags", "command": HOOK, "currentHash": "h" });
    a.chat.begin(&json!({ "data": [{ "hooks": [hook] }] }));
}

fn fails(a: &mut Alone, message: &str) {
    let id = a.chat.requests;
    a.says(json!({ "id": id, "error": { "code": -32600, "message": message } }));
}

#[test]
fn a_lost_connection_doesnt_end_the_turn() {
    let mut a = alone(Setting::AskMe);
    heard(&mut a);
    asked(&mut a);
    let cut = "stream disconnected before completion: error sending request for url (http://x)";
    for n in 1..=5 {
        again(
            &mut a,
            json!({ "message": format!("Reconnecting... {n}/5"), "additionalDetails": cut }),
        );
    }
    // Newer ones say this at once, and go on for as long as it takes.
    for _ in 0..3 {
        again(
            &mut a,
            json!({ "message": "Reconnecting... waiting for network", "additionalDetails": cut }),
        );
    }
    assert!(
        asked(&mut a)
            .iter()
            .all(|v| v["method"] != "turn/interrupt"),
        "the turn was stopped"
    );
    let shown = heard(&mut a);
    let waits = shown
        .iter()
        .filter(|b| matches!(b, Body::ConnectionWaiting { .. }));
    assert_eq!(waits.count(), 8, "{shown:?}");
    a.says(json!({ "method": "turn/completed", "params": { "threadId": "t", "turn": { "id": "turn", "status": "completed" } } }));
    let end = heard(&mut a);
    assert!(
        end.iter().any(|b| matches!(b, Body::TurnDone { .. })),
        "{end:?}"
    );
}

#[test]
fn only_a_chat_that_is_really_gone_is_lost() {
    let gone = [
        "no rollout found for thread id 0199",
        "thread not found: 0199",
        "failed to load rollout `C:\\x.jsonl`: empty session file",
    ];
    for said in gone {
        let mut a = opening(said);
        fails(&mut a, said);
        assert_eq!(
            a.chat.over.as_ref().map(|p| p.kind),
            Some(ProblemKind::ChatLost),
            "{said}"
        );
    }
    for said in [
        "failed to read thread: thread-store internal error: No space left on device",
        "error loading config: invalid type: string",
    ] {
        let mut a = opening(said);
        fails(&mut a, said);
        let over = a.chat.over.as_ref().expect("no problem");
        assert_eq!(over.kind, ProblemKind::Other, "{said}");
        assert_eq!(over.detail.as_deref(), Some(said));
        assert!(!over.text.contains("Update"), "{over:?}");
    }
}

#[test]
fn a_chat_that_is_open_elsewhere_is_tried_again_and_then_said() {
    let said = "failed to resume thread: thread 0199 already has an active writer";
    let mut a = opening(said);
    let mut tries = 0;
    while a.chat.over.is_none() && tries < 100 {
        tries += 1;
        fails(&mut a, said);
        let until = Instant::now() + Duration::from_secs(5);
        while a.chat.over.is_none() && a.chat.asked.is_empty() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(20));
            a.chat.tick();
        }
    }
    let over = a.chat.over.as_ref().expect("no problem");
    assert_eq!(over.kind, ProblemKind::Other);
    assert!(over.text.contains("open in another program"), "{over:?}");
    assert!(tries > 1, "it wasn't tried again");
}

#[test]
fn a_chat_put_away_in_codex_is_brought_back() {
    let mut a = opening("away");
    fails(
        &mut a,
        "session 0199 is archived. Run `codex unarchive 0199` to unarchive it first.",
    );
    assert!(a.chat.over.is_none());
    let ask = asked(&mut a).pop().expect("nothing asked");
    assert_eq!(ask["method"], "thread/unarchive");
    a.says(json!({ "id": ask["id"], "result": {} }));
    let ask = asked(&mut a).pop().expect("nothing asked");
    assert_eq!(ask["method"], "thread/resume");
    a.says(json!({ "id": ask["id"], "result": { "thread": { "id": "t" } } }));
    assert!(notes(&mut a).iter().any(|n| n.contains("archived")));
    assert_eq!(a.chat.main.as_deref(), Some("t"));
}

#[test]
fn warnings_of_codex_are_shown_once() {
    let mut a = opening("warnings");
    let broken = json!({ "method": "configWarning", "params": {
        "summary": "Invalid configuration; using defaults.", "details": "C:\\Users\\x\\.codex\\config.toml:3:9: expected `=`", "path": "C:\\Users\\x\\.codex\\config.toml" } });
    a.says(broken.clone());
    // About the empty folder we start it in, not about the user.
    a.says(json!({ "method": "configWarning", "params": { "summary": "Project-local config, hooks, and exec policies are disabled in the following folders until the project is trusted" } }));
    let id = a.chat.requests;
    a.says(json!({ "id": id, "result": { "thread": { "id": "warned" } } }));
    a.says(json!({ "method": "warning", "params": { "threadId": "warned", "message": "Skill x is broken" } }));
    a.says(json!({ "method": "warning", "params": { "message": "Falling back from WebSockets to HTTPS transport. x" } }));
    a.says(json!({ "method": "deprecationNotice", "params": { "summary": "`old` is deprecated. Use `new` instead.", "details": null } }));
    // About what we switch off ourselves, in the words of 0.179.0.
    for f in ["shell_zsh_fork", "unified_exec_zsh_fork"] {
        a.says(json!({ "method": "deprecationNotice", "params": { "summary": format!("`[features].{f}` is deprecated and ignored. The patched zsh backend has been removed."), "details": format!("Remove `{f}` from [features] in config.toml or profile configuration files.") } }));
    }
    a.says(json!({ "method": "model/rerouted", "params": { "threadId": "warned", "turnId": "turn", "fromModel": "big", "toModel": "small", "reason": "highRiskCyberActivity" } }));
    let all = notes(&mut a);
    assert_eq!(all.len(), 4, "{all:?}");
    assert!(
        all[0].contains("config.toml") && all[0].contains("expected `=`"),
        "{all:?}"
    );
    assert!(all[1].contains("Skill x is broken"), "{all:?}");
    assert!(all[2].contains("Use `new` instead"), "{all:?}");
    assert!(
        all[3].contains("small") && all[3].contains("big"),
        "{all:?}"
    );
    a.says(broken);
    assert!(notes(&mut a).is_empty());
}

#[test]
fn every_reason_to_stop_has_its_own_words() {
    let told = |v: Value| known_problem(&v);
    for (info, kind, word) in [
        ("rateLimitExceeded", ProblemKind::Other, "too fast"),
        (
            "apiKeySpendLimitExceeded",
            ProblemKind::PlanLimit,
            "API key",
        ),
        (
            "projectSpendLimitExceeded",
            ProblemKind::PlanLimit,
            "project",
        ),
        (
            "organizationSpendLimitExceeded",
            ProblemKind::PlanLimit,
            "organization",
        ),
        ("modelNotFound", ProblemKind::Other, "model"),
        ("policyCapacityUnavailable", ProblemKind::Other, "busy"),
        ("flexUnavailable", ProblemKind::Other, "busy"),
        ("cyberPolicy", ProblemKind::Other, "rules"),
        ("bioPolicy", ProblemKind::Other, "rules"),
        ("misalignmentPolicyViolation", ProblemKind::Other, "rules"),
        ("tooManyDenials", ProblemKind::Other, "no"),
        ("sandboxError", ProblemKind::Other, "this computer"),
    ] {
        let p = told(json!({ "message": "x", "codexErrorInfo": info }));
        assert!(
            p.kind == kind && p.text.contains(word) && p.text != "Codex stopped with an error.",
            "{info}: {p:?}"
        );
    }
    // A firewall, and not the sign-in.
    let wall = json!({ "httpConnectionFailed": { "httpStatusCode": 403 } });
    let p = told(
        json!({ "message": "unexpected status 403 Forbidden: <html>", "codexErrorInfo": wall }),
    );
    assert!(
        p.kind == ProblemKind::Offline && p.text.contains("blocks"),
        "{p:?}"
    );
}

#[test]
fn a_start_that_is_refused_says_what_to_do() {
    let p = crashed("exit code: 1\nError: approval_policy = \"untrusted\" is no longer supported; remove this setting".into());
    assert!(p.text.contains("approval_policy"), "{p:?}");
    let p = crashed(
        "exit code: 1\nError: unknown configuration field `features.x` for -c/--config.".into(),
    );
    assert!(p.text.contains("version of Codex"), "{p:?}");
    assert_eq!(crashed("x".into()).kind, ProblemKind::AgentCrashed);
}

#[test]
fn pictures_go_along_and_other_files_by_name() {
    let mut a = alone(Setting::AskMe);
    a.says(json!({ "method": "turn/completed", "params": { "threadId": "t", "turn": { "id": "turn", "status": "completed" } } }));
    a.chat.skills = Some(HashSet::new());
    asked(&mut a);
    let dir = a.chat.how.cwd.clone();
    let files = ["a.PNG", "b.txt", "gone.png"].map(|f| dir.join(f));
    std::fs::write(&files[0], "x").unwrap();
    std::fs::write(&files[1], "x").unwrap();
    a.chat.command(In::Send {
        id: "m".into(),
        text: "LOOK".into(),
        files: files.to_vec(),
        when: When::Now,
    });
    let start = asked(&mut a)
        .into_iter()
        .find(|v| v["method"] == "turn/start")
        .expect("no turn");
    let input = &start["params"]["input"];
    let picture = json!({ "type": "localImage", "path": files[0] });
    assert!(list(input).any(|i| *i == picture), "{input}");
    let said = text(&input[0]["text"]);
    // By name too: the model can be asked to change the file.
    assert!(
        files.iter().all(|f| said.contains(&*f.to_string_lossy())),
        "{said}"
    );
    assert_eq!(list(input).count(), 2, "{input}");
}

#[test]
fn compact_is_asked_the_way_codex_has_it() {
    let mut a = alone(Setting::AskMe);
    a.chat.told = true;
    let send = |id: &str| In::Send {
        id: id.into(),
        text: "/compact".into(),
        files: vec![],
        when: When::AfterStep,
    };
    asked(&mut a);
    // While it works it waits its turn.
    a.chat.command(send("early"));
    assert!(asked(&mut a).iter().all(|v| v["method"] != "turn/steer"));
    a.says(json!({ "method": "turn/completed", "params": { "threadId": "t", "turn": { "id": "turn", "status": "completed" } } }));
    let all = asked(&mut a);
    let ask = all.iter().find(|v| v["method"] == "thread/compact/start");
    let ask = ask.expect("compact wasn't asked");
    assert_eq!(ask["params"], json!({ "threadId": "t" }));
    assert!(all.iter().all(|v| v["method"] != "turn/start"));
    a.says(json!({ "id": ask["id"], "result": {} }));
    let read = std::iter::from_fn(|| a.out.try_recv().ok())
        .any(|o| matches!(o, Out::Read { id } if id == "early"));
    assert!(read, "the message wasn't read");
    a.says(
        json!({ "method": "turn/started", "params": { "threadId": "t", "turn": { "id": "sum" } } }),
    );
    a.says(json!({ "method": "item/started", "params": { "threadId": "t", "turnId": "sum", "item": { "type": "contextCompaction", "id": "c" } } }));
    let begins = heard(&mut a);
    assert!(
        begins.iter().any(|b| matches!(b, Body::Compacting {})),
        "{begins:?}"
    );
    a.says(json!({ "method": "item/completed", "params": { "threadId": "t", "turnId": "sum", "item": { "type": "contextCompaction", "id": "c" } } }));
    a.says(json!({ "method": "turn/completed", "params": { "threadId": "t", "turn": { "id": "sum", "status": "completed" } } }));
    let end = heard(&mut a);
    assert!(
        end.iter().any(|b| matches!(b, Body::Compacted {})),
        "{end:?}"
    );
    assert!(
        end.iter().any(|b| matches!(b, Body::TurnDone { .. })),
        "{end:?}"
    );
}

#[test]
fn small_tools_of_codex_dont_ask() {
    for tool in [
        "clocksleep",
        "clockcurr_time",
        "get_context_remaining",
        "list_agent_models",
        "stop_agent",
    ] {
        assert!(internal(tool), "{tool}");
    }
    assert!(!internal("mcp__clock__sleep"));
}

#[test]
fn a_codex_that_takes_long_to_start_says_so_once() {
    let mut a = alone(Setting::AskMe);
    heard(&mut a);
    a.chat.main = None;
    a.chat.opening.began(Duration::from_secs(59));
    a.chat.tick();
    assert!(notes(&mut a).is_empty());
    a.chat.opening.began(Duration::from_secs(61));
    a.chat.tick();
    a.chat.tick();
    let said = notes(&mut a);
    assert!(
        said.len() == 1 && said[0].contains("takes long"),
        "{said:?}"
    );
    assert!(a.chat.over.is_none());
}

#[test]
fn all_limits_show_before_the_first_message() {
    let one = |used: u32, name: Value, id: &str| json!({ "limitId": id, "limitName": name, "primary": { "usedPercent": used, "windowDurationMins": 300 } });
    let all = limits(&json!({
        "rateLimits": one(10, Value::Null, "codex"),
        "rateLimitsByLimitId": { "codex": one(10, Value::Null, "codex"), "codex_big": one(90, json!("Big"), "codex_big") },
    }));
    let all: Vec<_> = all.iter().map(|l| (l.name.as_str(), l.used)).collect();
    assert_eq!(all, [("5 hours", 10.0), ("5 hours, Big", 90.0)]);
    let old = limits(&json!({ "rateLimits": one(10, Value::Null, "codex") }));
    assert_eq!(old.len(), 1);
}
