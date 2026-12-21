//! Claude's own list, with the messages as its documentation has them:
//! https://code.claude.com/docs/en/agent-sdk/typescript and `/todo-tracking`.

use super::tests::Test;
use super::*;
use TodoState::{Doing, Done, Open as Waiting};

fn call(id: &str, name: &str, input: Value, parent: Value) -> Value {
    json!({ "type": "assistant", "parent_tool_use_id": parent, "session_id": "s", "uuid": format!("a-{id}"),
        "message": { "role": "assistant", "content": [{ "type": "tool_use", "id": id, "name": name, "input": input }] } })
}

fn done(id: &str, error: bool, result: Value) -> Value {
    json!({ "type": "user", "parent_tool_use_id": null, "session_id": "s", "uuid": format!("u-{id}"), "tool_use_result": result,
        "message": { "role": "user", "content": [{ "type": "tool_result", "tool_use_id": id, "content": "ok", "is_error": error }] } })
}

/// A tool that Claude may use by itself, from the call to its result.
fn uses(t: &mut Test, id: &str, name: &str, input: Value, result: Value) {
    t.says(call(id, name, input.clone(), Value::Null));
    let ask =
        json!({ "subtype": "can_use_tool", "tool_name": name, "input": input, "tool_use_id": id });
    t.says(json!({ "type": "control_request", "request_id": format!("p-{id}"), "request": ask }));
    t.says(done(id, false, result));
}

fn lists(t: &mut Test) -> Vec<Vec<(String, TodoState)>> {
    let list = |o| match o {
        Out::Body {
            helper: None,
            body: Body::Todo { items },
        } => Some(items.into_iter().map(|i| (i.text, i.state)).collect()),
        Out::Body {
            body: Body::Unknown { raw },
            ..
        } => panic!("{raw}"),
        _ => None,
    };
    t.told().into_iter().filter_map(list).collect()
}

fn list(all: &[(&str, TodoState)]) -> Vec<(String, TodoState)> {
    all.iter().map(|(t, s)| (t.to_string(), *s)).collect()
}

fn made(id: &str, subject: &str) -> Value {
    json!({ "task": { "id": id, "subject": subject } })
}

#[test]
fn a_whole_list_is_shown_each_time() {
    let mut t = Test::new(Setting::AskMe);
    let todos = |b: &str| {
        json!({ "todos": [
            { "content": "Look", "status": "completed", "activeForm": "Looking" },
            { "content": "Build", "status": b, "activeForm": "Building" },
        ] })
    };
    uses(&mut t, "1", "TodoWrite", todos("pending"), json!({}));
    uses(&mut t, "2", "TodoWrite", todos("in_progress"), json!({}));
    let one = |s| list(&[("Look", Done), ("Build", s)]);
    assert_eq!(lists(&mut t), [one(Waiting), one(Doing)]);
    assert!(t.chat.over.is_none());

    // The list of a helper isn't the one of this chat.
    t.says(call("3", "TodoWrite", todos("completed"), json!("tool")));
    assert!(lists(&mut t).is_empty());
}

#[test]
fn single_changes_become_the_whole_list() {
    let mut t = Test::new(Setting::AskMe);
    let new = |s: &str| json!({ "subject": s, "description": "All of it", "activeForm": "Busy" });
    let changed = |id: &str| json!({ "success": true, "taskId": id, "updatedFields": ["status"] });
    uses(&mut t, "1", "TaskCreate", new("Look"), made("1", "Look"));
    uses(&mut t, "2", "TaskCreate", new("Build"), made("2", "Build"));
    assert_eq!(
        lists(&mut t),
        [
            list(&[("Look", Waiting)]),
            list(&[("Look", Waiting), ("Build", Waiting)])
        ]
    );
    let to = |id: &str, s: &str| json!({ "taskId": id, "status": s });
    uses(
        &mut t,
        "3",
        "TaskUpdate",
        to("1", "completed"),
        changed("1"),
    );
    // As the model sometimes writes it.
    let odd = json!({ "task_id": "2", "status": "in_progress", "subject": "Build it" });
    uses(&mut t, "4", "TaskUpdate", odd, changed("2"));
    assert_eq!(
        lists(&mut t),
        [
            list(&[("Look", Done), ("Build", Waiting)]),
            list(&[("Look", Done), ("Build it", Doing)])
        ]
    );

    // What changes nothing on the list, what failed and what nobody knows is no news.
    let blocks = json!({ "taskId": "2", "addBlockedBy": ["1"] });
    uses(&mut t, "5", "TaskUpdate", blocks, changed("2"));
    let failed = json!({ "success": false, "taskId": "2", "updatedFields": [], "error": "x" });
    uses(&mut t, "6", "TaskUpdate", to("2", "completed"), failed);
    uses(
        &mut t,
        "7",
        "TaskUpdate",
        to("9", "completed"),
        changed("9"),
    );
    uses(&mut t, "8", "TaskCreate", new("Lost"), Value::Null);
    t.says(call("9", "TaskCreate", new("Refused"), Value::Null));
    t.says(done("9", true, json!("Error: no")));
    assert!(lists(&mut t).is_empty());

    // Claude's own look at all of it is what counts.
    let all = json!({ "tasks": [
        { "id": "2", "subject": "Build it", "status": "completed", "blockedBy": [] },
        { "id": "3", "subject": "Test", "status": "pending", "blockedBy": ["2"] },
    ] });
    uses(&mut t, "10", "TaskList", json!({}), all);
    uses(&mut t, "11", "TaskUpdate", to("3", "deleted"), changed("3"));
    assert_eq!(
        lists(&mut t),
        [
            list(&[("Build it", Done), ("Test", Waiting)]),
            list(&[("Build it", Done)])
        ]
    );
}

/// The file has `toolUseResult` where the stream has `tool_use_result`.
#[test]
fn a_chat_that_goes_on_still_has_its_list() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("ab-12.jsonl");
    let mut before = String::new();
    let mut last = Value::Null;
    let mut put = |mut v: Value| {
        v["parentUuid"] = std::mem::replace(&mut last, v["uuid"].clone());
        v["isSidechain"] = false.into();
        if let Some(r) = v.as_object_mut().unwrap().remove("tool_use_result") {
            v["toolUseResult"] = r;
        }
        before.push_str(&format!("{v}\n"));
    };
    for (id, name) in [("1", "Look"), ("2", "Build")] {
        put(call(
            id,
            "TaskCreate",
            json!({ "subject": name }),
            Value::Null,
        ));
        put(done(id, false, made(id, name)));
    }
    put(call(
        "3",
        "TaskUpdate",
        json!({ "taskId": "1", "status": "completed" }),
        Value::Null,
    ));
    put(done("3", false, json!({ "success": true, "taskId": "1" })));
    std::fs::write(&file, before).unwrap();

    let mut t = Test::new(Setting::AskMe);
    t.chat.todos = old::tasks(&file, None).unwrap();
    let doing = json!({ "taskId": "2", "status": "in_progress" });
    uses(
        &mut t,
        "4",
        "TaskUpdate",
        doing,
        json!({ "success": true, "taskId": "2" }),
    );
    assert_eq!(lists(&mut t), [list(&[("Look", Done), ("Build", Doing)])]);

    // It went back to an earlier place.
    let earlier = old::tasks(&file, Some("u-2")).unwrap().items();
    assert!(earlier.len() == 2 && earlier.iter().all(|i| i.state == Waiting));
}

/// A helper in the background can change the list after the turn. That must not begin a turn that nobody ends.
#[test]
fn a_change_after_the_turn_is_kept_and_not_shown() {
    let mut t = Test::new(Setting::AskMe);
    t.says(json!({ "type": "result", "is_error": false, "terminal_reason": "completed" }));
    t.told();
    let new = json!({ "subject": "Look", "description": "" });
    uses(&mut t, "1", "TaskCreate", new, made("1", "Look"));
    assert!(lists(&mut t).is_empty());
    assert_eq!(t.chat.todos.items().len(), 1);
}
