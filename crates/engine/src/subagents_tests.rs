use super::*;
use serde_json::{Value, json};

fn put(store: &Store, helper: Option<&str>, body: Value) -> Event {
    let (t, c) = ("t".to_string(), "c".to_string());
    let body = serde_json::from_value(body).unwrap();
    store
        .append(&t, &c, 1, helper.map(Into::into), body)
        .unwrap()
}

fn started(id: &str, more: Value) -> Value {
    let mut data = json!({ "id": id, "title": id });
    data.as_object_mut()
        .unwrap()
        .extend(more.as_object().unwrap().clone());
    json!({ "type": "helper.started", "data": data })
}

fn step(id: &str, kind: &str, file: &str) -> Value {
    json!({ "id": id, "kind": kind, "title": file, "why": null, "file": file, "diff": "long" })
}

fn store() -> (tempfile::TempDir, Store) {
    let tmp = tempfile::tempdir().unwrap();
    let store = Store::open(tmp.path()).unwrap();
    (tmp, store)
}

#[test]
fn subagent_launchers_survive_handoffs() {
    let (_tmp, s) = store();
    put(&s, None, started("a", json!({"model":"gpt"})));
    put(
        &s,
        None,
        json!({"type":"agent.moved","data":{"from":"claude","to":"codex","model":null,"handover":"","notes":""}}),
    );
    put(&s, None, started("b", json!({"model":"opus"})));
    put(&s, None, started("a", json!({"role":"review"})));
    put(
        &s,
        None,
        json!({"type":"chat.point","data":{"agent":"claude","model":null,"effort":null,"session":null,"at":null,"whole":true}}),
    );
    put(&s, None, started("c", json!({})));
    let list = Subagents::read(&s, &"c".into(), AgentKind::Claude, false)
        .unwrap()
        .list(true);
    let rows = serde_json::to_value(list).unwrap();
    assert_eq!(rows[0]["agent"], "claude");
    assert_eq!(rows[1]["agent"], "codex");
    assert_eq!(rows[2]["agent"], "claude");
    let mut legacy = rows[0].clone();
    legacy.as_object_mut().unwrap().remove("agent");
    let old: Subagent = serde_json::from_value(legacy).unwrap();
    assert_eq!(old.agent, None);
    let fake = Subagents::read(&s, &"c".into(), AgentKind::Claude, true).unwrap();
    assert!(fake.list(true).iter().all(|row| row.agent.is_none()));
}

#[test]
fn subagent_launchers_match_live_and_saved_events() {
    let (_tmp, s) = store();
    let mut live = Subagents::default();
    let first = put(&s, None, started("a", json!({})));
    let agent = AgentKind::Codex;
    assert_eq!(live.add(&first, agent, false).unwrap().agent, Some(agent));
    let unknown = put(
        &s,
        None,
        json!({"type":"helper.done","data":{"id":"b","ok":true}}),
    );
    assert_eq!(live.add(&unknown, agent, false).unwrap().agent, None);
    let saved = Subagents::read(&s, &"c".into(), agent, false).unwrap();
    assert_eq!(saved.list(true), live.list(true));
    let mut fake = Subagents::default();
    assert_eq!(fake.add(&first, agent, true).unwrap().agent, None);
    assert_eq!(
        fake.add(&first, AgentKind::Fake, false).unwrap().agent,
        None
    );
}

#[test]
fn the_list_says_what_each_one_does() {
    let (_tmp, s) = store();
    let begin = |id: &str, kind: &str, f: &str| json!({ "type": "step.started", "data": { "step": step(id, kind, f) } });
    let end = |id: &str, kind: &str, f: &str, ok: bool| json!({ "type": "step.done", "data": { "step": step(id, kind, f), "ok": ok, "ms": 1, "output": null, "full": null } });
    put(
        &s,
        None,
        started(
            "a",
            json!({ "asked": "Do it", "stop": true, "role": "Explore" }),
        ),
    );
    put(&s, None, started("b", json!({ "parent": "a" })));
    put(&s, Some("a"), begin("1", "edit", "x.js"));
    put(&s, Some("a"), begin("2", "read", "y.js"));
    put(&s, Some("a"), end("2", "read", "y.js", true));
    put(&s, Some("b"), begin("3", "edit", "z.js"));
    put(&s, Some("b"), end("3", "edit", "z.js", false));
    put(
        &s,
        None,
        json!({ "type": "helper.info", "data": { "id": "a", "model": "claude-opus-5-5", "tokens": 900, "stop": null } }),
    );
    let question = json!({ "id": "q", "kind": "choice", "asked": "", "parts": [], "step": null });
    put(
        &s,
        Some("b"),
        json!({ "type": "question.asked", "data": { "question": question } }),
    );

    let all = Subagents::read(&s, &"c".into(), AgentKind::Claude, false).unwrap();
    assert_eq!(all.working().count(), 2);
    let list = all.list(true);
    let (a, b) = (&list[0], &list[1]);
    // One of its two steps goes on, and that's the one to show.
    assert_eq!(
        (a.steps, a.files, a.doing, a.tokens),
        (2, 0, true, Some(900))
    );
    let shown = a.step.as_ref().unwrap();
    assert_eq!((shown.id.as_str(), &shown.diff), ("1", &None));
    assert_eq!(
        (a.role.as_deref(), a.model.as_deref(), a.can_stop),
        (Some("Explore"), Some("claude-opus-5-5"), true)
    );
    assert_eq!(
        (b.parent.as_deref(), b.files, b.doing, b.can_stop),
        (Some("a"), 0, false, false)
    );
    assert_eq!(b.asks.as_deref(), Some("q"));

    put(
        &s,
        None,
        json!({ "type": "question.answered", "data": { "question": "q", "given": [], "by": "you" } }),
    );
    put(&s, Some("a"), end("1", "edit", "x.js", true));
    put(
        &s,
        Some("b"),
        json!({ "type": "message.agent", "data": { "id": "m", "text": "Found it.\n\nMore words." } }),
    );
    put(
        &s,
        None,
        json!({ "type": "helper.done", "data": { "id": "b", "ok": true } }),
    );
    put(
        &s,
        None,
        json!({ "type": "helper.done", "data": { "id": "a", "ok": false, "end": "failed", "why": "No connection" } }),
    );
    let list = Subagents::read(&s, &"c".into(), AgentKind::Claude, false)
        .unwrap()
        .list(true);
    assert_eq!((list[0].state, list[0].files), (SubagentState::Failed, 1));
    assert_eq!(list[0].said.as_deref(), Some("No connection"));
    assert_eq!((list[1].state, &list[1].asks), (SubagentState::Done, &None));
    assert_eq!(list[1].said.as_deref(), Some("Found it."));

    // It goes on later, with the same number.
    put(&s, None, started("b", json!({})));
    let again = Subagents::read(&s, &"c".into(), AgentKind::Claude, false).unwrap();
    assert_eq!(
        again.working().map(|s| s.id.as_str()).collect::<Vec<_>>(),
        ["b"]
    );
    // Savrion ended before it was done.
    assert_eq!(again.list(false)[1].state, SubagentState::Stopped);
}

#[test]
fn the_chat_can_be_read_without_what_they_did() {
    let (_tmp, s) = store();
    let say = |id: &str| json!({ "type": "message.agent", "data": { "id": id, "text": id } });
    let asked = |id: &str| json!({ "type": "question.asked", "data": { "question": { "id": id, "kind": "choice", "asked": "", "parts": [], "step": null } } });
    let expired = |id: &str| json!({ "type": "question.expired", "data": { "question": id } });
    put(&s, None, say("first"));
    put(&s, None, started("a", json!({})));
    put(&s, Some("a"), asked("of a"));
    put(&s, None, expired("of a"));
    put(&s, None, asked("main"));
    put(&s, None, expired("main"));
    for n in 0..5000 {
        put(&s, Some(if n % 2 == 0 { "a" } else { "b" }), say("work"));
    }
    put(&s, None, say("last"));
    let c = "c".to_string();
    let (main, more) = read_part(&s, &c, None, 300, None).unwrap();
    assert_eq!((main.len(), more), (7, false));
    assert!(main.windows(2).all(|w| w[0].seq < w[1].seq));
    let (two, more) = read_part(&s, &c, None, 2, None).unwrap();
    assert_eq!((two.len(), more, two[1].seq), (2, true, main[6].seq));
    let (before, _) = read_part(&s, &c, Some(two[0].seq), 2, None).unwrap();
    assert_eq!(before[1].seq, main[4].seq);
    let a = "a".to_string();
    let (of_a, more) = read_part(&s, &c, None, 5000, Some(&a)).unwrap();
    assert_eq!(
        (of_a.len(), more),
        (2503, false),
        "its start, its question, that it closed, and its work"
    );
}
