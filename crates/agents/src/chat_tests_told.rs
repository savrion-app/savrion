//! What Claude tells besides its answer, and what it costs. The shapes are those of the Agent SDK for 2.1.347.

use super::tests::Test;
use super::*;

fn bodies(t: &mut Test) -> Vec<Body> {
    let body = |o| match o {
        Out::Body { body, .. } => Some(body),
        _ => None,
    };
    t.told().into_iter().filter_map(body).collect()
}

fn notes(t: &mut Test) -> Vec<String> {
    let note = |b| match b {
        Body::Note { text } => Some(text),
        _ => None,
    };
    bodies(t).into_iter().filter_map(note).collect()
}

fn system(subtype: &str, more: Value) -> Value {
    let mut v = json!({ "type": "system", "subtype": subtype, "uuid": "u", "session_id": "s" });
    for (k, x) in more.as_object().unwrap() {
        v[k] = x.clone();
    }
    v
}

fn skills(t: &mut Test, names: &[&str]) {
    let one = |n: &&str| json!({ "name": n, "description": "does it" });
    let all: Vec<Value> = names.iter().map(one).collect();
    t.says(json!({ "type": "control_response", "response": { "subtype": "success", "request_id": "skills", "response": { "skills": all } } }));
}

/// Sends a message and gives what Claude gets.
fn message(t: &mut Test, text: &str) -> String {
    t.heard();
    t.chat.command(In::Send {
        id: new_id(),
        text: text.into(),
        files: vec![],
        when: When::AfterStep,
    });
    let heard = t.heard();
    let user = heard.iter().find(|v| v["type"] == "user");
    user.expect("no message").to_string()
}

const TOLD: &str = "available for use with the Skill tool";

#[test]
fn skills_are_told_again_only_when_they_changed_or_were_summed_up() {
    let mut t = Test::new(Setting::AskMe);
    skills(&mut t, &["a"]);
    assert!(message(&mut t, "one").contains(TOLD));
    skills(&mut t, &["a"]);
    assert!(
        !message(&mut t, "two").contains(TOLD),
        "the same list again"
    );
    skills(&mut t, &["a", "b"]);
    assert!(message(&mut t, "three").contains(TOLD));
    t.says(system(
        "compact_boundary",
        json!({ "compact_metadata": { "trigger": "auto" } }),
    ));
    skills(&mut t, &["a", "b"]);
    assert!(message(&mut t, "four").contains(TOLD));
}

fn listed(t: &mut Test) -> Option<Vec<String>> {
    let names = |o| match o {
        Out::Skills { skills } => Some(skills.into_iter().map(|s| s.name).collect()),
        _ => None,
    };
    t.told().into_iter().filter_map(names).next_back()
}

#[test]
fn its_commands_are_in_the_list_with_a_slash_and_skills_stay_skills() {
    let mut t = Test::new(Setting::AskMe);
    t.told();
    // As the answer to `initialize`, in the words of Claude Code 2.1.206. A skill is a command too.
    let commands = json!([
        { "name": "goal", "description": "Set a goal", "argumentHint": "[<condition> | clear]" },
        { "name": "init", "description": "Make CLAUDE.md", "argumentHint": "" },
        { "name": "a", "description": "does it", "argumentHint": "" },
    ]);
    let hello = json!({ "subtype": "success", "request_id": "hello", "response": { "commands": commands } });
    t.says(json!({ "type": "control_response", "response": hello }));
    assert_eq!(listed(&mut t).unwrap(), ["/goal", "/init", "/a"]);
    skills(&mut t, &["a"]);
    assert_eq!(listed(&mut t).unwrap(), ["a", "/goal", "/init"]);
    // A new command of a plugin or a server, by the name Claude Code 2.1.206 shows for it.
    let commands = json!([{ "name": "init" }, { "name": "a" }, { "name": "srv:ask (MCP)", "description": "x" }]);
    t.says(system("commands_changed", json!({ "commands": commands })));
    assert_eq!(listed(&mut t).unwrap(), ["a", "/init", "/mcp__srv__ask"]);
    // The names at each start only count when nothing else said them. The same list isn't told again.
    t.says(system(
        "init",
        json!({ "model": "x", "slash_commands": ["other"] }),
    ));
    assert_eq!(listed(&mut t), None);
}

#[test]
fn before_the_skills_its_commands_wait() {
    let (out_tx, mut out) = tokio::sync::mpsc::unbounded_channel();
    let (to_tx, _to) = tokio::sync::mpsc::unbounded_channel();
    let how = Start {
        cwd: std::env::temp_dir(),
        setting: Setting::AskMe,
        model: None,
        effort: None,
        real: false,
        resume: None,
        fork: false,
        aside: false,
        at: None,
        plugs: Default::default(),
        money: false,
        said: vec![],
        env: vec![],
    };
    let mut chat = Chat::new(out_tx, to_tx, &how, how.cwd.join("plans"), None);
    let hello = json!({ "subtype": "success", "request_id": "hello", "response": { "commands": [{ "name": "init" }] } });
    chat.line(&json!({ "type": "control_response", "response": hello }).to_string());
    let skills = |o: &Out| matches!(o, Out::Skills { .. });
    assert!(!std::iter::from_fn(|| out.try_recv().ok()).any(|o| skills(&o)));
    // A version that can't tell its skills.
    let no = json!({ "subtype": "error", "request_id": "skills", "error": "unknown" });
    chat.line(&json!({ "type": "control_response", "response": no }).to_string());
    let all: Vec<Out> = std::iter::from_fn(|| out.try_recv().ok()).collect();
    assert!(
        all.iter()
            .any(|o| matches!(o, Out::Skills { skills } if skills[0].name == "/init"))
    );
}

#[test]
fn warnings_are_words_and_bookkeeping_is_silent() {
    let mut t = Test::new(Setting::AskMe);
    for v in [
        system(
            "informational",
            json!({ "content": "only for a transcript", "level": "info" }),
        ),
        system("memory_recall", json!({ "mode": "select", "memories": [] })),
        system("mirror_error", json!({ "error": "x" })),
        system("plugin_install", json!({ "status": "started" })),
        system("something_new", json!({ "numbers": [1] })),
        system(
            "notification",
            json!({ "key": "k", "text": "tip", "priority": "low" }),
        ),
    ] {
        t.says(v.clone());
        assert!(t.told().is_empty(), "{v}");
    }
    t.says(system(
        "informational",
        json!({ "content": "Skill x is broken", "level": "warning" }),
    ));
    t.says(system(
        "notification",
        json!({ "key": "k", "text": "The server y is gone", "priority": "high" }),
    ));
    t.says(system(
        "session_writes_lost",
        json!({ "error_code": "ENOSPC", "lost": ["transcript"] }),
    ));
    t.says(system("model_refusal_fallback", json!({ "original_model": "claude-opus-5-5", "fallback_model": "claude-sonnet-5", "content": "x", "direction": "retry" })));
    t.says(system(
        "model_refusal_no_fallback",
        json!({ "content": "Claude can't help with this." }),
    ));
    let said = notes(&mut t);
    assert_eq!(said.len(), 5, "{said:?}");
    for (said, word) in said.iter().zip([
        "Skill x is broken",
        "server y is gone",
        "disk is full",
        "claude-sonnet-5",
        "can't help",
    ]) {
        assert!(said.contains(word), "{said}");
    }
    t.says(system(
        "informational",
        json!({ "content": "Skill x is broken", "level": "warning" }),
    ));
    assert!(notes(&mut t).is_empty(), "the same again");
}

fn fails(error: &str, more: Value) -> Problem {
    let mut t = Test::new(Setting::AskMe);
    let words = more["result"].as_str().unwrap_or("x").to_string();
    if !error.is_empty() {
        t.says(json!({ "type": "assistant", "error": error, "parent_tool_use_id": null, "message": { "content": [{ "type": "text", "text": words }] } }));
    }
    let mut v = json!({ "type": "result", "is_error": true });
    for (k, x) in more.as_object().unwrap() {
        v[k] = x.clone();
    }
    t.says(v);
    bodies(&mut t)
        .into_iter()
        .find_map(|b| match b {
            Body::TurnFailed { problem } => Some(problem),
            _ => None,
        })
        .expect("it didn't fail")
}

#[test]
fn every_known_end_says_what_to_do() {
    use ProblemKind::{Offline, Other, SignedOut};
    for (error, more, kind, word) in [
        (
            "invalid_request",
            json!({ "result": "Prompt is too long", "terminal_reason": "prompt_too_long" }),
            Other,
            "Compact",
        ),
        (
            "invalid_request",
            json!({ "result": "Prompt is too long" }),
            Other,
            "Compact",
        ),
        (
            "",
            json!({ "result": "Context limit reached · /compact or /clear to continue", "terminal_reason": "blocking_limit" }),
            Other,
            "Compact",
        ),
        (
            "",
            json!({ "result": "x", "terminal_reason": "image_error" }),
            Other,
            "picture",
        ),
        (
            "invalid_request",
            json!({ "result": "Image was too large. Try again" }),
            Other,
            "picture",
        ),
        (
            "account_on_hold",
            json!({ "result": "Your account is on hold" }),
            Other,
            "claude.ai/restricted",
        ),
        ("verification_required", json!({}), Other, "claude.ai"),
        (
            "max_output_tokens",
            json!({ "result": "Claude's response exceeded the 32000 output token maximum" }),
            Other,
            "smaller parts",
        ),
        ("cloud_credential_error", json!({}), Other, "cloud"),
        (
            "authentication_failed",
            json!({ "result": "Failed to authenticate. API Error: 403 <html>Blocked</html>", "api_error_status": 403 }),
            Offline,
            "firewall",
        ),
        (
            "authentication_failed",
            json!({ "result": "API Error: 403 {\"error\":{\"type\":\"permission_error\",\"message\":\"OAuth token has been revoked\"}}", "api_error_status": 403 }),
            SignedOut,
            "Sign in",
        ),
        (
            "authentication_failed",
            json!({ "result": "Invalid API key", "api_error_status": 401 }),
            SignedOut,
            "Sign in",
        ),
        (
            "invalid_request",
            json!({ "result": "API Error: 400 odd" }),
            Other,
            "refused",
        ),
    ] {
        let p = fails(error, more.clone());
        assert!(
            p.kind == kind && p.text.contains(word),
            "{error} {more}: {p:?}"
        );
    }
}

#[test]
fn a_known_reason_not_to_start_is_said() {
    for (reason, kind, word) in [
        ("resume_target_not_found", ProblemKind::ChatLost, "anymore"),
        (
            "session_held_by_background",
            ProblemKind::Other,
            "open in another",
        ),
        (
            "cli_version_too_old",
            ProblemKind::Other,
            "Update Claude Code",
        ),
        (
            "config_file_invalid",
            ProblemKind::Other,
            "C:\\x\\.claude.json",
        ),
        (
            "consumer_terms_review_in_terminal",
            ProblemKind::Other,
            "terms",
        ),
        (
            "consumer_terms_accept_on_web",
            ProblemKind::Other,
            "claude.ai",
        ),
        ("org_signin_ended", ProblemKind::SignedOut, "Sign in"),
        ("shell_tool_missing", ProblemKind::Other, "Git"),
        ("temp_dir_unusable", ProblemKind::Other, "temporary"),
        ("proxy_invalid", ProblemKind::Other, "proxy"),
        ("something_new", ProblemKind::Other, "THE WORDS"),
    ] {
        let mut t = Test::new(Setting::AskMe);
        t.says(json!({ "type": "result", "subtype": "error_during_execution", "is_error": true, "startup_failure_reason": reason,
            "invalid_config_file": { "path": "C:\\x\\.claude.json" }, "errors": ["THE WORDS"] }));
        let p = t.chat.over.take().flatten().expect(reason);
        let all = format!("{} {:?}", p.text, p.detail);
        assert!(p.kind == kind && all.contains(word), "{reason}: {p:?}");
        assert!(
            p.detail.is_some_and(|d| d.contains("THE WORDS")),
            "{reason}"
        );
    }
}

/// Sums of everything since the process began, helpers too.
fn used(t: &mut Test, input: u64, main: u64) -> Vec<(u64, u64, u64)> {
    let of = |n: u64| json!({ "inputTokens": n, "cacheCreationInputTokens": 1, "cacheReadInputTokens": 10, "outputTokens": 2, "contextWindow": 200_000 });
    t.says(json!({ "type": "result", "is_error": false, "usage": { "input_tokens": main, "output_tokens": 1 },
        "modelUsage": { "x": of(input), "haiku": of(5) } }));
    let usage = |b| match b {
        Body::Usage {
            input,
            cached,
            output,
            ..
        } => Some((input, cached, output)),
        _ => None,
    };
    bodies(t).into_iter().filter_map(usage).collect()
}

#[test]
fn helpers_count_in_what_a_turn_used() {
    let mut t = Test::new(Setting::AskMe);
    assert_eq!(used(&mut t, 100, 40), [(107, 20, 4)]);
    // Only what came on top.
    assert_eq!(used(&mut t, 150, 50), [(50, 0, 0)]);
}

#[test]
fn background_work_goes_on_after_the_answer() {
    let mut t = Test::new(Setting::AskMe);
    let kinds = [
        "local_agent",
        "local_workflow",
        "mcp_task",
        "remote_agent",
        "local_bash",
    ];
    let tasks: Vec<Value> = kinds
        .iter()
        .map(|k| json!({ "task_id": k, "task_type": k, "description": k }))
        .collect();
    t.says(system("task_started", json!({ "task_id": "local_workflow", "task_type": "local_workflow", "tool_use_id": "w", "description": "Check all pages" })));
    t.says(system(
        "background_tasks_changed",
        json!({ "tasks": tasks }),
    ));
    let shown =
        |b: &Body| matches!(b, Body::HelperStarted { title, .. } if title == "Check all pages");
    assert!(bodies(&mut t).iter().any(shown), "nobody sees it");
    t.heard();
    t.says(json!({ "type": "result", "is_error": false }));
    let stopped: Vec<_> = t
        .heard()
        .iter()
        .filter(|v| v["request"]["subtype"] == "stop_task")
        .map(|v| v["request"]["task_id"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(stopped, ["local_bash"]);
}

#[test]
fn a_key_that_is_paid_per_use_is_said_once() {
    let mut t = Test::new(Setting::AskMe);
    let begins = |source: &str| json!({ "type": "system", "subtype": "init", "session_id": "keyed", "model": "x", "apiKeySource": source });
    t.says(begins("none"));
    t.says(begins("/login managed key"));
    assert!(notes(&mut t).is_empty());
    t.says(begins("apiKeyHelper"));
    let said = notes(&mut t);
    assert!(
        said.len() == 1 && said[0].contains("not your plan"),
        "{said:?}"
    );
    t.says(begins("apiKeyHelper"));
    assert!(notes(&mut t).is_empty());
}

#[test]
fn how_full_the_chat_is_isnt_guessed() {
    let mut t = Test::new(Setting::AskMe);
    let stream = |event: Value| json!({ "type": "stream_event", "parent_tool_use_id": null, "event": event });
    let size = |t: &mut Test| {
        let all = bodies(t);
        all.into_iter().find_map(|b| match b {
            Body::ContextSize { context } => Some((context.used, context.max)),
            _ => None,
        })
    };
    let start = |t: &mut Test, model: &str| {
        t.says(json!({ "type": "system", "subtype": "init", "session_id": "s", "model": model }));
        t.says(stream(
            json!({ "type": "message_start", "message": { "usage": { "input_tokens": 1000 } } }),
        ));
        t.says(stream(
            json!({ "type": "message_delta", "usage": { "output_tokens": 10 } }),
        ));
    };
    start(&mut t, "never-seen");
    assert_eq!(size(&mut t), None);
    t.says(json!({ "type": "result", "is_error": false, "modelUsage": { "never-seen": { "contextWindow": 1_000_000 } } }));
    assert_eq!(size(&mut t), Some((1010, 1_000_000)));
    // The next chat with that model knows it from the beginning.
    let mut t = Test::new(Setting::AskMe);
    start(&mut t, "never-seen");
    assert_eq!(size(&mut t), Some((1010, 1_000_000)));
}

#[test]
fn malformed_limits_live_events_cannot_replace_the_last_percentage() {
    let mut t = Test::new(Setting::AskMe);
    for part in [-0.1, 1.01, 1e100] {
        t.says(json!({"type":"rate_limit_event","rate_limit_info":{"status":"allowed","utilization":part}}));
    }
    assert!(
        bodies(&mut t)
            .iter()
            .all(|b| !matches!(b, Body::PlanLimit { .. }))
    );
}

#[test]
fn malformed_limits_live_reset_keeps_zero_usage_without_an_invalid_date() {
    let mut t = Test::new(Setting::AskMe);
    for at in [u64::MAX, 1_800_000_000_000] {
        t.says(json!({"type":"rate_limit_event","rate_limit_info":{"status":"allowed","utilization":0,"resetsAt":at}}));
        let row = bodies(&mut t)
            .into_iter()
            .find_map(|b| match b {
                Body::PlanLimit { mut limits } => limits.pop(),
                _ => None,
            })
            .unwrap();
        assert_eq!(row.used, 0.0);
        assert_eq!(row.resets, None);
    }
}

#[test]
fn claude_usage_existing_reports_reach_the_plan_meter() {
    let report = json!({"rate_limits":{"limits":[{"kind":"weekly_all","percent":24.5}]}});
    for event in [
        json!({"type":"assistant","message":{"content":[]},"usage_report":report}),
        json!({"type":"control_response","response":{"request_id":"cost","subtype":"success","response":report}}),
    ] {
        let mut t = Test::new(Setting::AskMe);
        t.says(event);
        let rows: Vec<_> = bodies(&mut t)
            .into_iter()
            .filter_map(|b| match b {
                Body::PlanLimit { limits } => Some(limits),
                _ => None,
            })
            .collect();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0][0].name, "Week");
        assert_eq!(rows[0][0].used, 24.5);
    }
}

#[test]
fn claude_usage_live_events_do_not_require_a_window_name() {
    let mut t = Test::new(Setting::AskMe);
    t.says(json!({"type":"rate_limit_event","rate_limit_info":{"status":"allowed"}}));
    assert!(
        bodies(&mut t)
            .iter()
            .all(|b| !matches!(b, Body::PlanLimit { .. }))
    );
    t.says(json!({"type":"rate_limit_event","rate_limit_info":{"status":"allowed_warning","utilization":0.825,"resetsAt":1800000000}}));
    let row = bodies(&mut t)
        .into_iter()
        .find_map(|b| match b {
            Body::PlanLimit { mut limits } => limits.pop(),
            _ => None,
        })
        .unwrap();
    assert_eq!(row.name, "Plan");
    assert_eq!(row.used, 82.5);
    assert_eq!(row.resets, Some(time_text(1_800_000_000_000)));
}

#[test]
fn paying_for_more_than_the_plan_is_said_once() {
    let mut t = Test::new(Setting::AskMe);
    let event = |more: Value| {
        let mut info = json!({ "status": "allowed", "rateLimitType": "seven_day_overage_included", "utilization": 0.5 });
        for (k, x) in more.as_object().unwrap() {
            info[k] = x.clone();
        }
        json!({ "type": "rate_limit_event", "rate_limit_info": info })
    };
    t.says(event(json!({})));
    let all = bodies(&mut t);
    let name = all.iter().find_map(|b| match b {
        Body::PlanLimit { limits } => Some(limits[0].name.clone()),
        _ => None,
    });
    assert_eq!(name.as_deref(), Some("Week, with extra usage"));
    t.says(event(
        json!({ "isUsingOverage": true, "overageStatus": "allowed" }),
    ));
    let said = notes(&mut t);
    assert!(
        said.len() == 1 && said[0].contains("extra usage"),
        "{said:?}"
    );
    t.says(event(
        json!({ "isUsingOverage": true, "overageStatus": "allowed" }),
    ));
    assert!(notes(&mut t).is_empty());
}

#[test]
fn tools_that_do_nothing_dont_ask() {
    for tool in [
        "CronList",
        "ListAgents",
        "WaitForMcpServers",
        "SubagentHandback",
    ] {
        assert!(internal(tool, &json!({})), "{tool}");
    }
    assert!(!internal("CronCreate", &json!({})));
}

#[test]
fn a_question_of_a_helper_is_shown_as_its_own() {
    let mut t = Test::new(Setting::AskMe);
    t.says(system("task_started", json!({ "task_id": "agent-7", "task_type": "local_agent", "tool_use_id": "a", "description": "Look" })));
    let id = bodies(&mut t).into_iter().find_map(|b| match b {
        Body::HelperStarted { id, .. } => Some(id),
        _ => None,
    });
    assert!(id.is_some());
    let input = json!({ "hook_event_name": "PreToolUse", "tool_name": "Bash", "tool_input": { "command": "make" }, "tool_use_id": "b", "agent_id": "agent-7", "agent_type": "x" });
    let request = json!({ "subtype": "hook_callback", "callback_id": "step", "input": input });
    t.says(json!({ "type": "control_request", "request_id": "h", "request": request }));
    let asked = t.told().into_iter().find_map(|o| match o {
        Out::Step { helper, .. } => Some(helper),
        _ => None,
    });
    assert_eq!(asked.expect("no question"), id);
}
