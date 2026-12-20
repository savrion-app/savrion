//! Subagents, with the messages of Codex' own schema. Ours is the conversation "t" with the turn "turn".

use super::tests::{Alone, alone};
use super::*;

fn bodies(a: &mut Alone) -> Vec<Body> {
    let body = |o| match o {
        Out::Body { body, .. } => Some(body),
        _ => None,
    };
    std::iter::from_fn(|| a.out.try_recv().ok())
        .filter_map(body)
        .collect()
}

fn turn(thread: &str, id: &str, status: Option<&str>) -> Value {
    let method = if status.is_some() {
        "turn/completed"
    } else {
        "turn/started"
    };
    let turn =
        json!({ "id": id, "items": [], "status": status.unwrap_or("inProgress"), "error": null });
    json!({ "method": method, "params": { "threadId": thread, "turn": turn } })
}

fn spawn(by: &str, turn: &str, thread: &str, prompt: &str) -> Value {
    let item = json!({ "type": "collabAgentToolCall", "id": format!("call-{thread}"), "tool": "spawnAgent", "status": "completed",
        "senderThreadId": by, "receiverThreadIds": [thread], "prompt": prompt, "model": "gpt-6-mini", "agentsStates": {} });
    json!({ "method": "item/completed", "params": { "threadId": by, "turnId": turn, "item": item } })
}

/// Its id, title, parent, what it was asked and its model.
type Known = (Id, String, Option<Id>, Option<String>, Option<String>);

/// The newest that was told of each.
fn known(all: &[Body]) -> Vec<Known> {
    let mut out: Vec<Known> = vec![];
    for b in all {
        if let Body::HelperStarted {
            id,
            title,
            parent,
            asked,
            model,
            ..
        } = b
        {
            let new = (
                id.clone(),
                title.clone(),
                parent.clone(),
                asked.clone(),
                model.clone(),
            );
            match out.iter_mut().find(|o| o.0 == *id) {
                Some(old) => *old = new,
                None => out.push(new),
            }
        }
    }
    out
}

fn interrupts(a: &mut Alone) -> Vec<(String, String)> {
    let one = |v: Value| {
        let p = &v["params"];
        (v["method"] == "turn/interrupt")
            .then(|| (text(&p["threadId"]).into(), text(&p["turnId"]).into()))
    };
    std::iter::from_fn(|| a.to.try_recv().ok())
        .filter_map(one)
        .collect()
}

#[test]
fn what_codex_tells_of_each_subagent() {
    let mut a = alone(Setting::AskMe);
    bodies(&mut a);
    a.says(spawn(
        "t",
        "turn",
        "one",
        "Read the whole cart.\nThen say what is wrong.",
    ));
    a.says(turn("one", "turn-1", None));
    a.says(spawn("one", "turn-1", "two", "Read the tests"));
    a.says(turn("two", "turn-2", None));
    let all = known(&bodies(&mut a));
    assert_eq!(all.len(), 2, "{all:?}");
    assert_eq!(
        (all[0].1.as_str(), &all[0].2),
        ("Read the whole cart.", &None)
    );
    assert!(
        all[0].3.as_deref().unwrap().ends_with("wrong.")
            && all[0].4.as_deref() == Some("gpt-6-mini")
    );
    assert_eq!(all[1].2.as_ref(), Some(&all[0].0), "one of its own");

    let total = json!({ "inputTokens": 900, "cachedInputTokens": 600, "outputTokens": 50, "reasoningOutputTokens": 0, "totalTokens": 950 });
    a.says(json!({ "method": "thread/tokenUsage/updated", "params": { "threadId": "one", "turnId": "turn-1", "tokenUsage": { "total": total, "last": total, "modelContextWindow": 1 } } }));
    let used =
        |b: &Body| matches!(b, Body::HelperInfo { tokens: Some(350), id, .. } if *id == all[0].0);
    assert!(bodies(&mut a).iter().any(used));

    a.says(turn("two", "turn-2", Some("failed")));
    a.says(turn("one", "turn-1", Some("completed")));
    let end = |b: Body| match b {
        Body::HelperDone { id, end, .. } => Some((id, end)),
        _ => None,
    };
    let ends: Vec<_> = bodies(&mut a).into_iter().filter_map(end).collect();
    let wanted = [
        (all[1].0.clone(), Some(HelperEnd::Failed)),
        (all[0].0.clone(), Some(HelperEnd::Done)),
    ];
    assert_eq!(ends, wanted);
}

#[test]
fn codex_reports_a_reroute_for_only_the_active_subagent_turn() {
    let mut a = alone(Setting::AskMe);
    a.says(spawn("t", "turn", "one", "First"));
    a.says(turn("one", "turn-1", None));
    a.says(spawn("one", "turn-1", "two", "Second"));
    a.says(turn("two", "turn-2", None));
    let helpers = known(&bodies(&mut a));
    let reroute = |thread: &str, turn: &str, to: &str| {
        json!({ "method": "model/rerouted", "params": {
            "threadId": thread, "turnId": turn, "fromModel": "gpt-6-mini",
            "toModel": to, "reason": "highRiskCyberActivity"
        } })
    };
    let updates = |all: &[Body]| {
        all.iter()
            .filter_map(|b| match b {
                Body::HelperInfo {
                    id, model: Some(m), ..
                } => Some((id.clone(), m.clone())),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    a.says(reroute("two", "turn-2", "fixture-replacement"));
    let all = bodies(&mut a);
    assert_eq!(
        updates(&all),
        [(helpers[1].0.clone(), "fixture-replacement".to_string())]
    );
    assert!(all.iter().any(|b| matches!(b, Body::Note { text }
        if text.contains("subagent") && text.contains("risky security work"))));
    a.says(reroute("two", "turn-2", "fixture-replacement"));
    a.says(reroute("two", "turn-1", "wrong-turn"));
    a.says(reroute("two", "turn-2", "  "));
    a.says(reroute("t", "turn", "main-only"));
    a.says(reroute("unknown", "turn-2", "unknown"));
    assert!(updates(&bodies(&mut a)).is_empty());
    assert_eq!(a.chat.helpers.len(), 2);
    assert_eq!(a.chat.helpers[0].model.as_deref(), Some("gpt-6-mini"));
    assert_eq!(
        a.chat.helpers[1].model.as_deref(),
        Some("fixture-replacement")
    );
    a.says(turn("two", "turn-2", Some("completed")));
    a.says(reroute("two", "turn-2", "late"));
    assert!(updates(&bodies(&mut a)).is_empty());
}

#[test]
fn one_is_stopped_with_those_it_started() {
    let mut a = alone(Setting::AskMe);
    a.says(spawn("t", "turn", "one", "First"));
    a.says(turn("one", "turn-1", None));
    a.says(spawn("one", "turn-1", "two", "Second"));
    a.says(turn("two", "turn-2", None));
    a.says(spawn("t", "turn", "three", "Third"));
    let all = known(&bodies(&mut a));
    interrupts(&mut a);
    a.chat.command(In::StopHelper {
        helper: all[0].0.clone(),
    });
    let both = [
        ("two".to_string(), "turn-2".to_string()),
        ("one".into(), "turn-1".into()),
    ];
    assert_eq!(interrupts(&mut a), both);
    a.says(turn("two", "turn-2", Some("interrupted")));
    a.says(turn("one", "turn-1", Some("interrupted")));
    let stopped = |b: &Body| {
        matches!(
            b,
            Body::HelperDone {
                end: Some(HelperEnd::Stopped),
                ..
            }
        )
    };
    assert_eq!(bodies(&mut a).iter().filter(|b| stopped(b)).count(), 2);
}
