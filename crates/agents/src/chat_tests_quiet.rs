//! Moments in which the user saw nothing, or the wrong words.

use super::tests::Test;
use super::*;

fn waits(out: &[Out]) -> Vec<(u32, bool)> {
    let waits = |o: &Out| match o {
        Out::Body {
            body: Body::ConnectionWaiting { attempt, next },
            ..
        } => Some((*attempt, next.is_some())),
        _ => None,
    };
    out.iter().filter_map(waits).collect()
}

/// As Claude Code 2.1 writes it. It tries ten times, up to half a minute apart.
fn retry(attempt: u64, status: Value, error: &str) -> Value {
    json!({ "type": "system", "subtype": "api_retry", "attempt": attempt, "max_retries": 10,
        "retry_delay_ms": 1000 * attempt, "error_status": status, "error": error })
}

#[test]
fn overloaded_servers_are_shown_while_claude_tries_again() {
    let mut t = Test::new(Setting::AskMe);
    for attempt in 1..=10 {
        t.says(retry(attempt, json!(529), "overloaded"));
    }
    let told = t.told();
    // The first try is over before anyone could read it.
    let shown: Vec<_> = (2..=10).map(|n| (n, true)).collect();
    assert_eq!(waits(&told), shown);
    assert_eq!(told.len(), shown.len(), "{told:?}");
    assert!(t.heard().is_empty(), "Claude goes on by itself");
    // A short gap in the network doesn't cost the turn. After about a minute it ends.
    t.says(retry(5, Value::Null, "unknown"));
    assert_eq!(waits(&t.told()), [(5, true)]);
    assert!(t.heard().is_empty());
    t.says(retry(8, Value::Null, "unknown"));
    assert!(waits(&t.told()).is_empty());
    assert!(!t.heard().is_empty());
}

#[test]
fn no_credit_is_not_a_limit_that_passes() {
    for (kind, said, is) in [
        ("billing_error", "credit", ProblemKind::Other),
        ("rate_limit", "for now", ProblemKind::PlanLimit),
    ] {
        let p = known_problem(kind, Some("Credit balance is too low".into()));
        assert!(p.kind == is && p.text.contains(said), "{kind}: {p:?}");
    }
}

fn form(t: &mut Test, id: &str) -> Option<Id> {
    let schema = json!({ "type": "object", "properties": { "team": { "type": "string", "enum": ["Web", "App"] } }, "required": ["team"] });
    let request = json!({ "subtype": "elicitation", "mcp_server_name": "tracker", "message": "Where does it go?",
        "mode": "form", "requested_schema": schema });
    t.says(json!({ "type": "control_request", "request_id": id, "request": request }));
    t.told().into_iter().find_map(|o| match o {
        Out::Ask { ask, .. } => Some(ask),
        _ => None,
    })
}

fn chose(id: &str) -> Vec<Given> {
    vec![Given {
        answers: vec![id.into()],
        text: None,
    }]
}

fn expired(out: &[Out], ask: &Id) -> bool {
    let gone = |o: &Out| matches!(o, Out::Body { body: Body::Expired { question }, .. } if question == ask);
    out.iter().any(gone)
}

#[test]
fn a_question_of_an_mcp_server_reaches_the_user() {
    let mut t = Test::new(Setting::AskMe);
    let ask = form(&mut t, "e1").expect("no question");
    assert!(t.heard().is_empty(), "no answer before the user gave one");
    // Another setting is about what Claude may do, not about this.
    t.chat.command(In::Set {
        setting: Some(Setting::PlanFirst),
        model: None,
        effort: None,
    });
    t.heard();
    assert!(!expired(&t.told(), &ask));
    let given = chose("2");
    t.chat.command(In::Answer { ask, given });
    let heard = t.heard();
    assert_eq!(heard.len(), 1);
    let said = &heard[0]["response"];
    assert_eq!(said["request_id"], "e1");
    let yes = json!({ "action": "accept", "content": { "team": "App" } });
    assert_eq!(said["response"], yes);
}

#[test]
fn a_question_of_an_mcp_server_goes_away_with_claude_or_with_stop() {
    let mut t = Test::new(Setting::AskMe);
    let ask = form(&mut t, "e1").expect("no question");
    t.says(json!({ "type": "control_cancel_request", "request_id": "e1" }));
    assert!(expired(&t.told(), &ask));
    let given = chose("1");
    t.chat.command(In::Answer { ask, given });
    assert!(t.heard().is_empty(), "an answer nobody waits for");
    let ask = form(&mut t, "e2").expect("no question");
    t.chat.command(In::Stop);
    assert!(expired(&t.told(), &ask));
    t.heard();
    assert!(form(&mut t, "e3").is_none());
    assert_eq!(t.heard()[0]["response"]["response"]["action"], "decline");
}

/// As Claude 5 sends them: its real thinking and a note for the user, each a block of its own, and then the step.
#[test]
fn a_note_before_a_step_stays_apart_from_the_thinking() {
    let mut t = Test::new(Setting::AskMe);
    for (n, said) in ["Long thinking.", "Found it. Now I fix it."]
        .iter()
        .enumerate()
    {
        let event =
            |v: Value| json!({ "type": "stream_event", "parent_tool_use_id": null, "event": v });
        t.says(event(json!({ "type": "content_block_start", "index": n, "content_block": { "type": "thinking", "thinking": "" } })));
        t.says(event(json!({ "type": "content_block_delta", "index": n, "delta": { "type": "thinking_delta", "thinking": said } })));
        let block = json!({ "type": "thinking", "thinking": said, "signature": "x" });
        t.says(json!({ "type": "assistant", "parent_tool_use_id": null, "message": { "content": [block] } }));
    }
    let said = |o: Out| match o {
        Out::Body {
            body: Body::Thinking { id, text, .. },
            ..
        } => Some((id, text)),
        _ => None,
    };
    let said: Vec<_> = t.told().into_iter().filter_map(said).collect();
    assert_eq!(said.len(), 2);
    assert_ne!(said[0].0, said[1].0);
    assert_eq!(said[1].1, "Found it. Now I fix it.");
}

#[test]
fn a_guess_about_the_next_message_is_told_after_the_turn_and_never_sent() {
    let mut t = Test::new(Setting::AskMe);
    let guess = |words: &str| json!({ "type": "prompt_suggestion", "suggestion": words, "uuid": "u", "session_id": "s" });
    let guesses = |t: &mut Test| -> Vec<String> {
        let told = t.told().into_iter();
        told.filter_map(|o| match o {
            Out::Suggests { text } => Some(text),
            _ => None,
        })
        .collect()
    };
    // Claude works on something: a guess from before is too late.
    t.says(guess("run the tests"));
    assert_eq!(guesses(&mut t), Vec::<String>::new());
    t.says(json!({ "type": "result", "is_error": false, "terminal_reason": "completed" }));
    t.heard();
    t.says(guess(" run the tests "));
    t.says(guess("  "));
    assert_eq!(guesses(&mut t), ["run the tests"]);
    assert_eq!(t.heard(), Vec::<Value>::new(), "nothing goes to Claude");
}

/// A question on the side starts nothing: its subagents would use the plan, and nobody waits for them.
#[test]
fn a_question_on_the_side_starts_no_subagents() {
    let helper =
        || json!({ "description": "look", "prompt": "look around", "run_in_background": true });
    let answer = |aside: bool, name: &str| {
        let mut t = Test::new(Setting::OnItsOwn);
        if aside {
            t.on_the_side();
        }
        t.first_answer(name, helper())
    };
    assert_eq!(answer(false, "Agent").as_deref(), Some("ask"));
    assert_eq!(answer(true, "Agent").as_deref(), Some("deny"));
    assert_eq!(answer(true, "Task").as_deref(), Some("deny"));
    assert_eq!(answer(true, "ToolSearch").as_deref(), Some("ask"));
}
