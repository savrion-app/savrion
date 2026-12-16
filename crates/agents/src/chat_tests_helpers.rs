//! Subagents, with the messages as Claude Code writes them.

use super::tests::Test;
use super::*;

fn system(subtype: &str, more: Value) -> Value {
    let mut v = json!({ "type": "system", "subtype": subtype, "session_id": "s" });
    v.as_object_mut()
        .unwrap()
        .extend(more.as_object().unwrap().clone());
    v
}

fn begins(task: &str, tool: &str, title: &str, parent: Option<&str>) -> Value {
    system(
        "task_started",
        json!({ "task_id": task, "tool_use_id": tool, "description": title, "task_type": "local_agent",
        "subagent_type": "Explore", "prompt": format!("{title}, all of it"), "parent_task_id": parent }),
    )
}

fn over(task: &str, tool: &str, status: &str, tokens: u64) -> Value {
    system(
        "task_notification",
        json!({ "task_id": task, "tool_use_id": tool, "status": status, "summary": "It broke",
        "output_file": "", "usage": { "total_tokens": tokens, "tool_uses": 3, "duration_ms": 9 } }),
    )
}

fn result() -> Value {
    json!({ "type": "result", "is_error": false, "terminal_reason": "completed" })
}

fn bodies(t: &mut Test) -> Vec<Body> {
    let body = |o| match o {
        Out::Body { body, .. } => Some(body),
        _ => None,
    };
    t.told().into_iter().filter_map(body).collect()
}

fn started(all: &[Body]) -> Vec<(Id, String, Option<Id>)> {
    let one = |b: &Body| match b {
        Body::HelperStarted {
            id, title, parent, ..
        } => Some((id.clone(), title.clone(), parent.clone())),
        _ => None,
    };
    all.iter().filter_map(one).collect()
}

fn ended(all: &[Body]) -> Vec<(Id, Option<HelperEnd>, Option<String>)> {
    let one = |b: &Body| match b {
        Body::HelperDone { id, end, why, .. } => Some((id.clone(), *end, why.clone())),
        _ => None,
    };
    all.iter().filter_map(one).collect()
}

fn stops(t: &mut Test) -> Vec<String> {
    let stop = |v: Value| {
        let r = &v["request"];
        (r["subtype"] == "stop_task").then(|| text(&r["task_id"]).to_string())
    };
    t.heard().into_iter().filter_map(stop).collect()
}

#[test]
fn what_claude_tells_of_each_subagent() {
    let mut t = Test::new(Setting::AskMe);
    t.says(begins("a", "tool-a", "Look", None));
    t.says(begins("b", "tool-b", "Look deeper", Some("a")));
    let all = bodies(&mut t);
    let new = started(&all);
    assert_eq!(new.len(), 2);
    assert_eq!(
        (new[1].1.as_str(), &new[1].2),
        ("Look deeper", &Some(new[0].0.clone()))
    );
    let Some(Body::HelperStarted {
        asked, role, stop, ..
    }) = all.first()
    else {
        panic!("{all:?}")
    };
    assert_eq!(
        (asked.as_deref(), role.as_deref(), *stop),
        (Some("Look, all of it"), Some("Explore"), true)
    );

    // What it used is told at once, and then not after every step: each time is a line in the chat's file.
    for n in 1..=20 {
        let usage = json!({ "total_tokens": n * 1000, "tool_uses": n, "duration_ms": 1 });
        t.says(system(
            "task_progress",
            json!({ "task_id": "a", "tool_use_id": "tool-a", "description": "x", "usage": usage }),
        ));
    }
    assert_eq!(bodies(&mut t).len(), 1);
    t.says(over("b", "tool-b", "failed", 70));
    t.says(over("a", "tool-a", "completed", 21_000));
    let all = bodies(&mut t);
    assert_eq!(
        ended(&all),
        [
            (
                new[1].0.clone(),
                Some(HelperEnd::Failed),
                Some("It broke".into())
            ),
            (new[0].0.clone(), Some(HelperEnd::Done), None)
        ]
    );
    assert!(all.iter().any(|b| matches!(
        b,
        Body::HelperInfo {
            tokens: Some(21_000),
            ..
        }
    )));
    // Once is enough.
    t.says(over("a", "tool-a", "completed", 21_000));
    assert!(ended(&bodies(&mut t)).is_empty());
}

#[test]
fn one_is_stopped_with_those_it_started() {
    let mut t = Test::new(Setting::AskMe);
    for (task, parent) in [("a", None), ("b", Some("a")), ("c", None)] {
        t.says(begins(task, &format!("tool-{task}"), task, parent));
    }
    let new = started(&bodies(&mut t));
    t.heard();
    t.chat.command(In::StopHelper {
        helper: new[0].0.clone(),
    });
    assert_eq!(stops(&mut t), ["b", "a"]);
    assert!(
        ended(&bodies(&mut t)).is_empty(),
        "only Claude knows when it has ended"
    );
    t.says(over("b", "tool-b", "stopped", 0));
    t.says(over("a", "tool-a", "stopped", 0));
    let done = ended(&bodies(&mut t));
    assert!(
        done.iter()
            .all(|d| d.1 == Some(HelperEnd::Stopped) && d.2.is_none())
            && done.len() == 2
    );
    // It has ended, so there is nothing to stop.
    t.chat.command(In::StopHelper {
        helper: new[0].0.clone(),
    });
    assert!(stops(&mut t).is_empty());
}

#[test]
fn one_in_the_background_outlives_the_answer_and_can_go_on_again() {
    let mut t = Test::new(Setting::AskMe);
    t.says(begins("a", "tool-a", "Look", None));
    t.says(result());
    let all = bodies(&mut t);
    assert!(
        matches!(all.last(), Some(Body::TurnDone { .. })) && ended(&all).is_empty(),
        "{all:?}"
    );
    let id = started(&all)[0].0.clone();
    t.says(over("a", "tool-a", "completed", 0));
    assert_eq!(
        ended(&bodies(&mut t)),
        [(id.clone(), Some(HelperEnd::Done), None)]
    );
    // Claude gives it more to do: the same one, under the same number.
    t.says(begins("a", "tool-later", "Look", None));
    let again = started(&bodies(&mut t));
    assert_eq!((again.len(), &again[0].0), (1, &id));
}
