//! Moments in which the user saw nothing, or the wrong words.

use super::tests::{Alone, alone};
use super::*;

fn told(a: &mut Alone) -> Vec<Out> {
    std::iter::from_fn(|| a.out.try_recv().ok()).collect()
}

fn answers(a: &mut Alone) -> Vec<Value> {
    let all = std::iter::from_fn(|| a.to.try_recv().ok());
    let answer = |v: &Value| v["id"] == 7 && v["method"].is_null();
    all.filter(answer).map(|v| v["result"].clone()).collect()
}

fn asked(a: &mut Alone) -> Option<(Id, Question)> {
    told(a).into_iter().find_map(|o| match o {
        Out::Ask { ask, question, .. } => Some((ask, question)),
        _ => None,
    })
}

fn chose(id: &str) -> Vec<Given> {
    vec![Given {
        answers: vec![id.into()],
        text: None,
    }]
}

/// As the schema of Codex 0.144 has it.
fn form(turn: Value) -> Value {
    let schema = json!({ "type": "object", "properties": { "team": { "type": "string", "enum": ["Web", "App"] } }, "required": ["team"] });
    json!({ "id": 7, "method": "mcpServer/elicitation/request", "params": { "threadId": "t", "turnId": turn,
        "serverName": "tracker", "mode": "form", "message": "Where does it go?", "requestedSchema": schema, "_meta": null } })
}

#[test]
fn overloaded_servers_are_shown_while_codex_tries_again() {
    let mut a = alone(Setting::AskMe);
    told(&mut a);
    for n in 1..=5 {
        let error = json!({ "message": format!("Reconnecting... {n}/5"), "codexErrorInfo": "serverOverloaded" });
        a.says(json!({ "method": "error", "params": { "threadId": "t", "turnId": "turn", "willRetry": true, "error": error } }));
    }
    let wait = |o: Out| match o {
        Out::Body {
            body: Body::ConnectionWaiting { attempt, next },
            ..
        } => Some((attempt, next)),
        _ => None,
    };
    let shown: Vec<_> = told(&mut a).into_iter().filter_map(wait).collect();
    assert_eq!(shown, [(2, None), (3, None), (4, None), (5, None)]);
}

#[test]
fn a_used_up_budget_is_not_a_limit_that_passes() {
    let p = known_problem(&json!({ "message": "x", "codexErrorInfo": "sessionBudgetExceeded" }));
    assert!(
        p.kind == ProblemKind::Other && p.text.contains("budget"),
        "{p:?}"
    );
}

#[test]
fn a_question_of_an_mcp_server_waits_for_the_user() {
    // Codex doesn't always know the turn.
    for turn in [json!("turn"), Value::Null] {
        let mut a = alone(Setting::AskMe);
        told(&mut a);
        a.says(form(turn));
        assert!(answers(&mut a).is_empty());
        let (ask, question) = asked(&mut a).expect("no question");
        assert_eq!(question.parts[0].answers.len(), 3);
        let given = chose("2");
        a.chat.command(In::Answer { ask, given });
        let yes = json!({ "action": "accept", "content": { "team": "App" }, "_meta": null });
        assert_eq!(answers(&mut a), [yes]);
    }
}

#[test]
fn stop_answers_the_server_and_closes_the_question() {
    let mut a = alone(Setting::AskMe);
    a.says(form(json!("turn")));
    let (ask, _) = asked(&mut a).expect("no question");
    a.chat.command(In::Stop);
    let no = json!({ "action": "decline", "content": null, "_meta": null });
    assert_eq!(answers(&mut a), std::slice::from_ref(&no));
    let gone = |o: &Out| matches!(o, Out::Body { body: Body::Expired { question }, .. } if *question == ask);
    assert!(told(&mut a).iter().any(gone));
    let given = chose("1");
    a.chat.command(In::Answer { ask, given });
    assert!(answers(&mut a).is_empty());
    // And no new one comes while it stops.
    a.says(form(json!("turn")));
    assert!(asked(&mut a).is_none());
    assert_eq!(answers(&mut a), [no]);
}

#[test]
fn what_cant_be_shown_is_refused_and_the_chat_says_so() {
    let mut a = alone(Setting::AskMe);
    told(&mut a);
    let mut v = form(json!("turn"));
    v["params"]["requestedSchema"]["properties"]["team"] = json!({ "type": "object" });
    a.says(v);
    assert_eq!(answers(&mut a)[0]["action"], "decline");
    let note = |o: &Out| matches!(o, Out::Body { body: Body::Note { text }, .. } if text.contains("“tracker”"));
    assert!(told(&mut a).iter().any(note));
}

/// `TurnPlanUpdatedNotification` in codex-rs/app-server-protocol/src/protocol/v2/turn.rs, 0.179.
#[test]
fn the_plan_of_codex_is_the_list_in_the_chat() {
    let mut a = alone(Setting::AskMe);
    told(&mut a);
    let plan = |thread: &str, second: &str| {
        json!({ "method": "turn/plan/updated", "params": { "threadId": thread, "turnId": "turn", "explanation": null,
            "plan": [{ "step": "Look", "status": "completed" }, { "step": "Build", "status": second }, { "step": "Test", "status": "pending" }] } })
    };
    a.says(plan("t", "pending"));
    a.says(plan("t", "inProgress"));
    a.says(plan("helper", "completed"));
    let list = |o: Out| match o {
        Out::Body {
            helper: None,
            body: Body::Todo { items },
        } => Some(items.iter().map(|i| i.state).collect::<Vec<_>>()),
        _ => None,
    };
    let lists: Vec<_> = told(&mut a).into_iter().filter_map(list).collect();
    use TodoState::*;
    assert_eq!(lists, [[Done, Open, Open], [Done, Doing, Open]]);
}

/// `ThreadItem` in codex-rs/app-server-protocol/schema/typescript/v2, 0.179: MCP parts as the server sent them, and the parts of
/// a tool of the window.
#[test]
fn a_picture_of_a_tool_comes_with_its_step() {
    let mcp = json!({ "type": "mcpToolCall", "id": "1", "server": "browser", "tool": "shot", "status": "completed", "arguments": {}, "error": null,
        "result": { "content": [{ "type": "text", "text": "Took it." }, { "type": "image", "data": "AAAA", "mimeType": "image/png" }], "structuredContent": null, "_meta": null } });
    let own = json!({ "type": "dynamicToolCall", "id": "1", "namespace": null, "tool": "shot", "status": "completed", "arguments": {}, "success": true,
        "contentItems": [{ "type": "inputText", "text": "Took it." }, { "type": "inputImage", "imageUrl": "data:image/png;base64,AAAA" }, { "type": "inputImage", "imageUrl": "https://x.test/a.png" }] });
    let data = |d: &str| Picture::Data(d.into());
    for (item, pictures) in [
        (mcp, vec![data("AAAA")]),
        (
            own,
            vec![data("data:image/png;base64,AAAA"), Picture::Address],
        ),
    ] {
        let mut a = alone(Setting::AskMe);
        told(&mut a);
        let _answer = a.hook("1", "mcp__browser__shot", json!({}));
        let ask = told(&mut a).into_iter().find_map(|o| match o {
            Out::Step { ask, .. } => Some(ask),
            _ => None,
        });
        a.chat.command(In::Allow {
            ask: ask.expect("nobody was asked"),
        });
        for (method, status) in [
            ("item/started", "inProgress"),
            ("item/completed", "completed"),
        ] {
            let mut item = item.clone();
            item["status"] = status.into();
            a.says(json!({ "method": method, "params": { "threadId": "t", "turnId": "turn", "item": item } }));
        }
        let told = told(&mut a);
        let [
            ..,
            Out::Pictures {
                step: Some(of),
                all,
                ..
            },
            Out::Body {
                body: Body::StepDone { step, output, .. },
                ..
            },
        ] = &told[..]
        else {
            panic!("{told:#?}")
        };
        assert_eq!((of, all), (&step.id, &pictures));
        assert_eq!(output.as_deref(), Some("Took it."));
    }
}
