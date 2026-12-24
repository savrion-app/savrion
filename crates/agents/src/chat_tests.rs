//! The gates, without a real Claude: what it says is typed in here, and what it would hear is read back.

use super::*;
use tokio::sync::mpsc::unbounded_channel;

pub(super) struct Test {
    pub(super) chat: Chat,
    out: UnboundedReceiver<Out>,
    to: UnboundedReceiver<Value>,
}

impl Test {
    /// Claude is ready and works on a first message.
    pub(super) fn new(setting: Setting) -> Test {
        let (out_tx, out) = unbounded_channel();
        let (to_tx, to) = unbounded_channel();
        let how = Start {
            cwd: std::env::temp_dir(),
            setting,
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
        let chat = Chat::new(out_tx, to_tx, &how, how.cwd.join("plans"), None);
        let mut t = Test { chat, out, to };
        t.send("m1", When::WhenDone);
        assert_eq!(
            t.heard().len(),
            2,
            "a message before Claude said that it will ask"
        );
        t.says(json!({ "type": "control_response", "response": { "subtype": "success", "request_id": "hello" } }));
        let skills = json!({ "skills": [] });
        t.says(json!({ "type": "control_response", "response": { "subtype": "success", "request_id": "skills", "response": skills } }));
        t.begins();
        t.heard();
        t.told();
        t
    }

    pub(super) fn says(&mut self, v: Value) {
        self.chat.line(&v.to_string());
    }

    fn begins(&mut self) {
        self.says(json!({ "type": "system", "subtype": "init", "session_id": "s", "model": "x" }));
    }

    fn send(&mut self, id: &str, when: When) {
        self.chat.command(In::Send {
            id: id.into(),
            text: "hi".into(),
            files: vec![],
            when,
        });
    }

    /// The first question about a step.
    fn hook(&mut self, tool: &str, name: &str, input: Value) {
        let input = json!({ "hook_event_name": "PreToolUse", "tool_name": name, "tool_input": input, "tool_use_id": tool });
        let request = json!({ "subtype": "hook_callback", "callback_id": "step", "input": input });
        self.says(json!({ "type": "control_request", "request_id": format!("h-{tool}"), "request": request }));
    }

    /// The second question about a step.
    fn permission(&mut self, tool: &str, name: &str, input: Value) {
        let request = json!({ "subtype": "can_use_tool", "tool_name": name, "input": input, "tool_use_id": tool });
        self.says(json!({ "type": "control_request", "request_id": format!("p-{tool}"), "request": request }));
    }

    fn done(&mut self, tool: &str, error: bool) {
        let result = json!({ "type": "tool_result", "tool_use_id": tool, "content": "x", "is_error": error });
        self.says(json!({ "type": "user", "parent_tool_use_id": null, "message": { "content": [result] } }));
    }

    fn result(&mut self, reason: &str) {
        self.says(json!({ "type": "result", "is_error": false, "terminal_reason": reason }));
    }

    /// What the first question about a step gets for an answer at once: "ask" goes on, "deny" doesn't. None: it waits.
    pub(super) fn first_answer(&mut self, name: &str, input: Value) -> Option<String> {
        self.heard();
        self.hook("t-side", name, input);
        let all = serde_json::to_string(&self.heard()).unwrap();
        let has = |w: &str| all.contains(&format!("\"permissionDecision\":\"{w}\""));
        ["ask", "deny"]
            .into_iter()
            .find(|w| has(w))
            .map(String::from)
    }
    pub(super) fn on_the_side(&mut self) {
        self.chat.aside = true;
    }

    pub(super) fn heard(&mut self) -> Vec<Value> {
        std::iter::from_fn(|| self.to.try_recv().ok()).collect()
    }

    pub(super) fn told(&mut self) -> Vec<Out> {
        std::iter::from_fn(|| self.out.try_recv().ok()).collect()
    }

    /// Who was asked, if somebody was.
    fn ask(&mut self) -> Option<Id> {
        self.told().into_iter().find_map(|o| match o {
            Out::Step { ask, .. } | Out::Ask { ask, .. } => Some(ask),
            _ => None,
        })
    }

    /// Claude's questions that got an answer: their number and "ask", "allow" or "deny".
    fn answers(&mut self) -> Vec<(String, String)> {
        let read = |v: Value| {
            let r = &v["response"]["response"];
            let said = r["behavior"]
                .as_str()
                .or(r["hookSpecificOutput"]["permissionDecision"].as_str())?;
            Some((
                v["response"]["request_id"].as_str()?.to_string(),
                said.to_string(),
            ))
        };
        self.heard().into_iter().filter_map(read).collect()
    }
}

fn answer(request: &str, said: &str) -> Vec<(String, String)> {
    vec![(request.into(), said.into())]
}

fn bash(command: &str) -> Value {
    json!({ "command": command })
}

fn ends(told: &[Out]) -> Vec<&Body> {
    let mut all = vec![];
    for o in told {
        if let Out::Body { body, .. } = o
            && matches!(
                body,
                Body::TurnDone { .. } | Body::TurnStopped { .. } | Body::TurnFailed { .. }
            )
        {
            all.push(body);
        }
    }
    all
}

#[test]
fn a_step_passes_two_gates_and_only_after_yes() {
    let mut t = Test::new(Setting::OnItsOwn);
    t.hook("a", "Bash", bash("ls"));
    let ask = t.ask().expect("nobody was asked");
    assert_eq!(t.answers(), [], "an answer without the user");
    t.chat.command(In::Allow {
        ask: "something else".into(),
    });
    assert_eq!(t.answers(), []);
    t.chat.command(In::Allow { ask: ask.clone() });
    assert_eq!(t.answers(), answer("h-a", "ask"));
    t.permission("a", "Bash", bash("ls"));
    assert_eq!(t.answers(), answer("p-a", "allow"));
    assert!(matches!(
        &t.told()[..],
        [Out::Body {
            body: Body::StepStarted { .. },
            ..
        }]
    ));
    t.done("a", false);
    assert!(matches!(
        &t.told()[..],
        [Out::Body {
            body: Body::StepDone { ok: true, .. },
            ..
        }]
    ));
    // A yes counts once.
    t.chat.command(In::Allow { ask });
    t.permission("a", "Bash", bash("ls"));
    assert!(t.ask().is_some() && t.answers().is_empty());
}

#[test]
fn another_command_at_the_second_gate_asks_again() {
    let mut t = Test::new(Setting::AskMe);
    t.hook("a", "Bash", bash("ls"));
    let ask = t.ask().unwrap();
    t.chat.command(In::Allow { ask });
    t.answers();
    t.permission("a", "Bash", bash("rm -rf ."));
    let ask = t.ask().expect("a changed command wasn't asked");
    assert_eq!(t.answers(), []);
    t.chat.command(In::Deny {
        ask,
        why: "".into(),
    });
    assert_eq!(t.answers(), answer("p-a", "deny"));
}

#[test]
fn a_yes_for_one_step_doesnt_open_another() {
    let mut t = Test::new(Setting::AskMe);
    t.hook("a", "Bash", bash("ls"));
    let ask = t.ask().unwrap();
    t.chat.command(In::Allow { ask });
    t.answers();
    t.permission("b", "Bash", bash("ls"));
    assert!(t.ask().is_some() && t.answers().is_empty());
}

#[test]
fn a_step_that_didnt_ask_ends_everything() {
    let mut t = Test::new(Setting::AskMe);
    t.hook("a", "Bash", bash("ls"));
    t.done("a", true);
    assert!(t.chat.over.is_none(), "a refused step is fine");
    t.hook("b", "Bash", bash("ls"));
    t.done("b", false);
    assert!(
        t.chat.over.take().is_some(),
        "ran while the question was open"
    );
    t.done("c", false);
    assert!(t.chat.over.is_some(), "ran without any question");
}

#[test]
fn plan_first_only_reads() {
    let mut t = Test::new(Setting::PlanFirst);
    let file = json!({ "file_path": "a.txt", "content": "x" });
    for (tool, name, input) in [
        ("a", "Bash", bash("ls")),
        ("b", "Write", file.clone()),
        ("c", "mcp__x__y", json!({})),
        ("d", "Skill", json!({})),
    ] {
        t.hook(tool, name, input.clone());
        assert_eq!(t.answers(), answer(&format!("h-{tool}"), "deny"), "{name}");
        t.permission(tool, name, input);
        assert_eq!(t.answers(), answer(&format!("p-{tool}"), "deny"), "{name}");
        assert_eq!(t.ask(), None);
    }
    t.hook("e", "Read", json!({ "file_path": "a.txt" }));
    assert!(t.ask().is_some());
    // Its own plan file is fine, but nothing that only looks like it.
    let plans = std::env::temp_dir().join("plans");
    for (path, allowed) in [
        (plans.join("x.md"), "ask"),
        (plans.join("x.exe"), "deny"),
        (plans.join("x:y.md"), "deny"),
        (plans.join("../x.md"), "deny"),
        (plans.join("deep/x.md"), "deny"),
    ] {
        t.hook("p", "Write", json!({ "file_path": path, "content": "x" }));
        assert_eq!(t.answers(), answer("h-p", allowed), "{path:?}");
    }
    // After the plan is accepted, steps ask again.
    let plan =
        json!({ "plan": "# Plan", "allowedPrompts": [{ "tool": "Bash", "prompt": "anything" }] });
    t.streams_leaving("f", &plan);
    t.hook("f", "ExitPlanMode", plan.clone());
    assert_eq!(t.answers(), answer("h-f", "ask"));
    t.permission("f", "ExitPlanMode", plan);
    let ask = t.ask().unwrap();
    t.chat.command(In::Allow { ask: ask.clone() });
    assert!(t.heard().is_empty(), "a plan needs a real answer");
    t.chat.command(In::Answer {
        ask,
        given: vec![Given {
            answers: vec!["start".into()],
            text: None,
        }],
    });
    let heard = t.heard();
    let said = &heard[0]["response"]["response"];
    assert_eq!(
        (&said["behavior"], &said["updatedInput"]),
        (&json!("allow"), &json!({ "plan": "# Plan" }))
    );
    t.hook("g", "Bash", bash("ls"));
    assert!(t.ask().is_some() && t.answers().is_empty());
}

/// Claude says this, or takes a step.
fn block(b: Value) -> Value {
    json!({ "type": "assistant", "parent_tool_use_id": null, "message": { "content": [b] } })
}

fn words(text: &str) -> Value {
    block(json!({ "type": "text", "text": text }))
}

fn a_plan(name: &str) -> String {
    format!("# {name}\n\n1. Look at the boat\n2. Sand it\n3. Paint it")
}

impl Test {
    /// The model writes this, piece by piece.
    fn streams_leaving(&mut self, step: &str, input: &Value) {
        let empty = json!({ "type": "tool_use", "id": step, "name": "ExitPlanMode", "input": {} });
        let input = input.to_string();
        let (a, b) = input.split_at(input.len() / 2);
        let piece = |p: &str| json!({ "type": "content_block_delta", "index": 1, "delta": { "type": "input_json_delta", "partial_json": p } });
        let start = json!({ "type": "content_block_start", "index": 1, "content_block": empty });
        // Another step in the same message isn't part of it.
        let other = json!({ "type": "content_block_delta", "index": 2, "delta": { "type": "input_json_delta", "partial_json": "{}" } });
        for event in [start, piece(a), piece(b), other] {
            self.says(
                json!({ "type": "stream_event", "parent_tool_use_id": null, "event": event }),
            );
        }
    }

    /// Claude leaves Plan first. `gave`: what the model put in the input. `file`: what Claude Code makes of that. When it puts
    /// its file in there, that is also all it says of the step.
    fn leaves_plan(&mut self, step: &str, gave: Value, file: Value) -> (Id, Question) {
        self.streams_leaving(step, &gave);
        let told = if file["planFilePath"].is_null() {
            &gave
        } else {
            &file
        };
        self.says(block(
            json!({ "type": "tool_use", "id": step, "name": "ExitPlanMode", "input": told }),
        ));
        self.hook(step, "ExitPlanMode", file.clone());
        self.permission(step, "ExitPlanMode", file);
        let asked = self.told().into_iter().find_map(|o| match o {
            Out::Ask { ask, question, .. } => Some((ask, question)),
            _ => None,
        });
        asked.expect("nobody was asked")
    }

    /// Claude writes its own plan file.
    fn writes_plan(&mut self, step: &str, plan: &str) {
        let file = std::env::temp_dir().join("plans").join("x.md");
        let input = json!({ "file_path": file, "content": plan });
        self.hook(step, "Write", input.clone());
        self.permission(step, "Write", input);
        self.done(step, false);
    }

    /// Claude Code asks with what is in that file, and Claude hears this at once, without a question to the user.
    fn sent_back(&mut self, step: &str, file: &str) -> String {
        self.streams_leaving(step, &json!({}));
        self.sent_back_unseen(step, file)
    }

    /// The same, when the answer of the model came in one piece.
    fn sent_back_unseen(&mut self, step: &str, file: &str) -> String {
        self.heard();
        self.hook(step, "ExitPlanMode", in_file(file));
        self.permission(step, "ExitPlanMode", in_file(file));
        let asked = self
            .told()
            .into_iter()
            .any(|o| matches!(o, Out::Ask { .. }));
        assert!(!asked, "the user was asked about an old plan");
        self.done(step, true);
        let said = self.heard().pop().unwrap()["response"]["response"].clone();
        assert_eq!(said["behavior"], "deny");
        text(&said["message"]).into()
    }

    fn says_of_plan(&mut self, ask: Id, id: Option<&str>, text: Option<&str>) -> Value {
        self.heard();
        let given = Given {
            answers: id.into_iter().map(Into::into).collect(),
            text: text.map(Into::into),
        };
        let given = vec![given];
        self.chat.command(In::Answer { ask, given });
        self.heard().remove(0)["response"]["response"].clone()
    }
}

fn in_file(plan: &str) -> Value {
    json!({ "plan": plan, "planFilePath": "x.md" })
}

/// The kind, what is shown as the plan, and the answers.
fn plan_of(q: &Question) -> (QuestionKind, Option<&str>, Vec<&str>) {
    let p = &q.parts[0];
    let answers = p.answers.iter().map(|a| a.id.as_str()).collect();
    (q.kind, p.line.as_deref(), answers)
}

fn whole(plan: &str) -> (QuestionKind, Option<&str>, Vec<&str>) {
    (QuestionKind::Plan, Some(plan), vec!["start"])
}

/// An older plan and what came after it, with a line in between that says so.
fn both(old: &str, new: &str) -> String {
    format!("{old}\n\nClaude added this when it asked:\n\n{new}")
}

/// Claude Code leaves out a plan that isn't in a file of its own. The user never gets that question without the plan.
#[test]
fn a_plan_is_shown_before_the_question_about_it() {
    let none = (QuestionKind::Choice, None, vec![AGAIN]);
    let (one, two, three) = (a_plan("One"), a_plan("Two"), a_plan("Three"));
    let mut t = Test::new(Setting::PlanFirst);
    t.says(words(&one));
    let (ask, q) = t.leaves_plan("a", json!({}), json!({}));
    assert_eq!(plan_of(&q), whole(&one));
    // The next one is never the old one.
    let no = t.says_of_plan(ask, None, Some("shorter"));
    assert_eq!(no["message"], "The user wants the plan changed: shorter");
    let (ask, q) = t.leaves_plan("b", json!({}), json!({}));
    assert_eq!(plan_of(&q), none);
    // There is none, so nobody can start with it.
    let no = t.says_of_plan(ask, Some(AGAIN), None);
    assert_eq!(
        (&no["behavior"], &no["message"]),
        (&json!("deny"), &json!(NO_PLAN))
    );
    assert_eq!(t.chat.setting, Setting::PlanFirst);
    // In the input, which an older Claude Code leaves out of its question. It wins from what was said around it.
    t.says(words(&one));
    let (_, q) = t.leaves_plan("c", json!({ "plan": two }), json!({}));
    assert_eq!(plan_of(&q), whole(&two));
    // From the file of Claude Code itself.
    t.writes_plan("w", &three);
    t.says(words("It is in the file."));
    let (ask, q) = t.leaves_plan("d", json!({}), json!({ "plan": three }));
    assert_eq!(plan_of(&q), whole(&three));
    let yes = t.says_of_plan(ask, Some("start"), None);
    assert_eq!(yes["behavior"], "allow");
}

/// Everything that Claude said since its last step is the plan, not only the last line.
#[test]
fn a_short_line_beside_the_plan_doesnt_hide_it() {
    let plan = a_plan("One");
    let line = "Let me know if this looks right.";
    for said in [
        vec![plan.as_str(), line],
        vec![line, plan.as_str()],
        vec![line, plan.as_str(), line],
    ] {
        let mut t = Test::new(Setting::PlanFirst);
        t.says(words("First I read a file."));
        t.hook("r", "Read", json!({ "file_path": "a.txt" }));
        said.iter().for_each(|s| t.says(words(s)));
        // Its own list isn't a step that anybody sees.
        t.hook("l", "TodoWrite", json!({ "todos": [] }));
        let (_, q) = t.leaves_plan("a", json!({}), json!({}));
        let all = said.join("\n\n");
        assert_eq!(
            plan_of(&q),
            (QuestionKind::Plan, Some(all.as_str()), vec!["start"])
        );
    }
    // With a step between, only what came after it: the first piece can be anything. It stays in the chat.
    let mut t = Test::new(Setting::PlanFirst);
    t.says(words(&a_plan("First piece")));
    t.hook("r", "Read", json!({ "file_path": "a.txt" }));
    t.says(words(&plan));
    let (_, q) = t.leaves_plan("a", json!({}), json!({}));
    assert_eq!(
        plan_of(&q),
        (QuestionKind::Plan, Some(plan.as_str()), vec!["start"])
    );
}

/// Too short to be a plan: it shows, the question says so, and the plan can be asked for again.
#[test]
fn a_line_alone_isnt_taken_for_a_plan() {
    let mut t = Test::new(Setting::PlanFirst);
    t.says(words("The plan is ready."));
    let (ask, q) = t.leaves_plan("a", json!({}), json!({}));
    let shown = (
        QuestionKind::Plan,
        Some("The plan is ready."),
        vec!["start", AGAIN],
    );
    assert_eq!(plan_of(&q), shown);
    assert!(q.parts[0].title.contains("short for a plan"));
    let no = t.says_of_plan(ask, Some(AGAIN), None);
    assert_eq!(no["message"], NO_PLAN);
    // Newer ones refuse a plan in the input. What the model says after that is newer. A line can be about it or replace it, so both show.
    let (plan, two) = (a_plan("One"), a_plan("Two"));
    let both = both(&plan, "Again.");
    for (then, line) in [("Again.", both.as_str()), (two.as_str(), two.as_str())] {
        t.says(block(json!({ "type": "tool_use", "id": "b", "name": "ExitPlanMode", "input": { "plan": plan } })));
        t.done("b", true);
        t.says(words(then));
        let (ask, q) = t.leaves_plan("c", json!({}), json!({}));
        assert_eq!(plan_of(&q), whole(line));
        t.says_of_plan(ask, None, Some("no"));
        t.done("c", true);
    }
}

/// Claude Code puts the plan file in its question, whatever its age. What shows is what Start approves.
#[test]
fn an_old_plan_file_never_hides_a_newer_plan() {
    // No other test has these: Savrion says the same words once in a chat, and all tests are the same chat.
    let (one, two) = (a_plan("One in a file"), a_plan("Two in a file"));
    let asked_once = || {
        let mut t = Test::new(Setting::PlanFirst);
        t.writes_plan("w", &one);
        let (ask, q) = t.leaves_plan("a", json!({}), in_file(&one));
        assert_eq!(plan_of(&q), whole(&one));
        t.says_of_plan(ask, None, Some("other"));
        t.done("a", true);
        t
    };
    // A plan that was shown stands in the chat already, so it isn't saved there once more.
    let mut t = asked_once();
    t.streams_leaving("b", &json!({ "plan": two }));
    t.permission("b", "ExitPlanMode", in_file(&one));
    let note = |o: &Out| {
        matches!(
            o,
            Out::Body {
                body: Body::Note { .. },
                ..
            }
        )
    };
    assert!(!t.told().iter().any(note));
    // The new one is an answer. Claude hears that its file is old, and writes it again.
    let mut t = asked_once();
    t.says(words(&two));
    assert!(t.sent_back("b", &one).contains("older plan"));
    t.writes_plan("w", &two);
    let (ask, q) = t.leaves_plan("c", json!({}), in_file(&two));
    assert_eq!(plan_of(&q), whole(&two));
    let yes = t.says_of_plan(ask, Some("start"), None);
    assert_eq!(yes["updatedInput"]["plan"], json!(two));
    // It asks again without writing its file. Only Claude knows if that text was a new plan, so both show and both start.
    let why = "Why?\n\nThe boat is old.\n\nSo it needs both.";
    for (said, then) in [
        (two.as_str(), Some("I can't write that file.")),
        (two.as_str(), Some(why)),
        (why, None),
    ] {
        let mut t = asked_once();
        t.says(words(said));
        t.sent_back("b", &one);
        then.into_iter().for_each(|then| t.says(words(then)));
        let (ask, q) = t.leaves_plan("c", json!({}), in_file(&one));
        let new: Vec<&str> = [said].into_iter().chain(then).collect();
        let all = both(&one, &new.join("\n\n"));
        assert_eq!(plan_of(&q), whole(&all));
        let yes = t.says_of_plan(ask, Some("start"), None);
        assert_eq!(yes["updatedInput"]["plan"], json!(all));
        t.done("c", false);
    }
    // The same text twice stands there once.
    for said in [two.as_str(), why] {
        let mut t = asked_once();
        t.says(words(said));
        t.sent_back("b", &one);
        t.says(words(said));
        let (_, q) = t.leaves_plan("c", json!({}), in_file(&one));
        assert_eq!(plan_of(&q), whole(&both(&one, said)));
    }
    // It says the plan of its file again, with a few words before it. That is no other plan, so it stands there once.
    let again = format!("Here is the plan:\n\n{two}");
    let mut t = asked_once();
    t.writes_plan("w", &two);
    t.says(words(&again));
    let (_, q) = t.leaves_plan("b", json!({}), in_file(&two));
    assert_eq!(plan_of(&q), whole(&again));
    let again = format!("The plan is the same:\n\n{one}");
    let mut t = asked_once();
    t.sent_back_unseen("b", &one);
    t.says(words(&again));
    let (_, q) = t.leaves_plan("c", json!({}), in_file(&one));
    assert_eq!(plan_of(&q), whole(&again));
    // It writes its file and sums it up. The summary never takes the place of the plan.
    let mut t = asked_once();
    t.writes_plan("w", &two);
    t.says(words(why));
    t.sent_back("b", &two);
    t.says(words(why));
    let (_, q) = t.leaves_plan("c", json!({}), in_file(&two));
    assert_eq!(plan_of(&q), whole(&both(&two, why)));
    // A few words can be about the plan, or be the new one. Both show, and both are approved.
    let mut t = asked_once();
    t.says(words("Only wash it."));
    let (ask, q) = t.leaves_plan("b", json!({}), in_file(&one));
    let all = both(&one, "Only wash it.");
    assert_eq!(plan_of(&q), whole(&all));
    let yes = t.says_of_plan(ask, Some("start"), None);
    assert_eq!(yes["updatedInput"]["plan"], json!(all));
    // In the input, while the file is old. Claude Code says nothing of that plan, so it comes from what the model streamed.
    let mut t = asked_once();
    let (ask, q) = t.leaves_plan("b", json!({ "plan": two }), in_file(&one));
    assert_eq!(plan_of(&q), whole(&two));
    let yes = t.says_of_plan(ask, Some("start"), None);
    assert_eq!(yes["updatedInput"]["plan"], json!(two));
    // The user never saw what is in that file. It's saved in the chat before anybody can press Start. After that it's there.
    let mut t = Test::new(Setting::PlanFirst);
    let unseen = "# Shed\n\n1. Clear the ground\n2. Pour the floor\n3. Put up the walls";
    let input = json!({ "plan": "In short:\n\n1. Sand\n2. Paint" });
    for (step, notes) in [("a", 1), ("b", 0)] {
        t.streams_leaving(step, &input);
        t.permission(step, "ExitPlanMode", in_file(unseen));
        let told = t.told();
        let note = |o: &Out| matches!(o, Out::Body { body: Body::Note { text }, .. } if text.ends_with(unseen));
        assert_eq!(told.iter().filter(|o| note(o)).count(), notes);
        let asks = told.iter().position(|o| matches!(o, Out::Ask { .. }));
        assert!(told.iter().position(note) < asks);
        let ask = told.into_iter().find_map(|o| match o {
            Out::Ask { ask, .. } => Some(ask),
            _ => None,
        });
        t.says_of_plan(ask.unwrap(), None, Some("other"));
        t.done(step, true);
    }
    // Its whole plan is in the file, and the input is only about it. Or the other way around: the plan is its answer.
    for words_in in ["See the file.", "In short:\n\n1. Sand\n2. Paint"] {
        let mut t = asked_once();
        t.writes_plan("w", &two);
        let (ask, q) = t.leaves_plan("b", json!({ "plan": words_in }), in_file(&two));
        let all = both(&two, words_in);
        assert_eq!(plan_of(&q), whole(&all));
        let yes = t.says_of_plan(ask, Some("start"), None);
        assert_eq!(yes["updatedInput"]["plan"], json!(all));
    }
    let mut t = Test::new(Setting::PlanFirst);
    t.says(words(&two));
    let (_, q) = t.leaves_plan("a", json!({ "plan": "See above." }), json!({}));
    assert_eq!(plan_of(&q), whole(&format!("{two}\n\nSee above.")));
    // The same plan in both stands there once, also a very short one, and that one is still called short.
    let mut t = Test::new(Setting::PlanFirst);
    t.says(words("Rename x.\n\nRun the tests."));
    let same = json!({ "plan": "Rename x.\n\nRun the tests." });
    let (_, q) = t.leaves_plan("a", same, json!({}));
    let short = (
        QuestionKind::Plan,
        Some("Rename x.\n\nRun the tests."),
        vec!["start", AGAIN],
    );
    assert_eq!(plan_of(&q), short);
    let mut t = asked_once();
    t.writes_plan("w", &two);
    let (_, q) = t.leaves_plan("b", json!({ "plan": two }), in_file(&two));
    assert_eq!(plan_of(&q), whole(&two));
    // What the model wrote for a step is gone with its next message.
    let mut t = Test::new(Setting::PlanFirst);
    t.streams_leaving("a", &json!({ "plan": two }));
    let start = json!({ "type": "message_start", "message": { "usage": {} } });
    t.says(json!({ "type": "stream_event", "parent_tool_use_id": null, "event": start }));
    t.permission("a", "ExitPlanMode", json!({}));
    let shown = t.told().into_iter().find_map(|o| match o {
        Out::Ask { question, .. } => Some(question),
        _ => None,
    });
    assert_eq!(shown.unwrap().parts[0].line, None);
    // No input at all: some send an empty piece for that, and nothing goes back.
    let mut t = asked_once();
    let empty = json!({ "type": "tool_use", "id": "b", "name": "ExitPlanMode", "input": {} });
    let start = json!({ "type": "content_block_start", "index": 1, "content_block": empty });
    t.says(json!({ "type": "stream_event", "parent_tool_use_id": null, "event": start }));
    t.permission("b", "ExitPlanMode", in_file(&one));
    assert!(t.ask().is_some());
    // An answer in one piece: a newer plan in the input would be lost, so it goes back once. Then the title is honest.
    let mut t = asked_once();
    assert!(
        t.sent_back_unseen("b", &one)
            .contains("If your plan changed")
    );
    t.permission("c", "ExitPlanMode", in_file(&one));
    let shown = t.told().into_iter().find_map(|o| match o {
        Out::Ask { ask, question, .. } => Some((ask, question)),
        _ => None,
    });
    let (ask, q) = shown.unwrap();
    let from_file = (QuestionKind::Plan, Some(one.as_str()), vec!["start", AGAIN]);
    assert_eq!(plan_of(&q), from_file);
    assert!(q.parts[0].title.contains("plan file"));
    // There was a plan, so Claude doesn't hear that none came.
    let no = t.says_of_plan(ask, Some(AGAIN), None);
    assert!(text(&no["message"]).contains("the whole plan again"));
    // It says why the plan is the same. Start writes what shows over the file, so the plan stays in there.
    for (said, streams) in [
        ("The plan is the same.", false),
        (why, false),
        ("The plan is the same.", true),
        (why, true),
    ] {
        let mut t = asked_once();
        t.sent_back_unseen("b", &one);
        t.says(words(said));
        if streams {
            t.streams_leaving("c", &json!({}));
        }
        t.permission("c", "ExitPlanMode", in_file(&one));
        let (ask, q) = t
            .told()
            .into_iter()
            .find_map(|o| match o {
                Out::Ask { ask, question, .. } => Some((ask, question)),
                _ => None,
            })
            .unwrap();
        let all = both(&one, said);
        let answers = if streams {
            vec!["start"]
        } else {
            vec!["start", AGAIN]
        };
        assert_eq!(
            plan_of(&q),
            (QuestionKind::Plan, Some(all.as_str()), answers)
        );
        assert_eq!(q.parts[0].title.contains("plan file"), !streams);
        let yes = t.says_of_plan(ask, Some("start"), None);
        assert_eq!(yes["updatedInput"]["plan"], json!(all));
    }
    // A server that gives the whole input at once, without pieces.
    let mut t = asked_once();
    let input = json!({ "plan": two });
    let step = json!({ "type": "tool_use", "id": "b", "name": "ExitPlanMode", "input": input });
    let start = json!({ "type": "content_block_start", "index": 1, "content_block": step });
    t.says(json!({ "type": "stream_event", "parent_tool_use_id": null, "event": start }));
    t.permission("b", "ExitPlanMode", in_file(&one));
    let shown = t.told().into_iter().find_map(|o| match o {
        Out::Ask { question, .. } => Some(question),
        _ => None,
    });
    assert_eq!(plan_of(&shown.unwrap()), whole(&two));
    // It wrote the file, so that is the newest.
    let mut t = asked_once();
    t.sent_back_unseen("b", &one);
    t.writes_plan("w", &two);
    t.permission("c", "ExitPlanMode", in_file(&two));
    assert!(t.ask().is_some());
    // A write that failed left the file as it was.
    let mut t = asked_once();
    let input =
        json!({ "file_path": std::env::temp_dir().join("plans").join("x.md"), "content": two });
    t.permission("w", "Write", input);
    t.done("w", true);
    t.says(words(&two));
    t.sent_back("b", &one);
    // A message of the user, and another setting in which Claude went to plan mode by itself.
    let mut t = Test::new(Setting::OnItsOwn);
    let input =
        json!({ "file_path": std::env::temp_dir().join("plans").join("x.md"), "content": two });
    t.hook("w", "Write", input.clone());
    let ask = t.ask().expect("its own file asks in another setting");
    t.chat.command(In::Allow { ask });
    t.permission("w", "Write", input);
    t.done("w", false);
    let (_, q) = t.leaves_plan("a", json!({}), in_file(&two));
    assert_eq!(plan_of(&q), whole(&two));
}

/// What Claude said before it sent a subagent, or in an earlier turn, isn't its plan.
#[test]
fn only_words_after_the_last_visible_thing_are_the_plan() {
    let plan = a_plan("One");
    let mut t = Test::new(Setting::PlanFirst);
    t.says(words("I'll send a helper."));
    let task = json!({ "description": "look", "prompt": "look" });
    t.hook("h", "Agent", task.clone());
    t.permission("h", "Agent", task);
    t.done("h", false);
    t.says(words(&plan));
    let (_, q) = t.leaves_plan("a", json!({}), json!({}));
    assert_eq!(plan_of(&q), whole(&plan));
    // Something in the background woke it up.
    let mut t = Test::new(Setting::PlanFirst);
    t.says(words(&a_plan("Not this")));
    t.result("completed");
    t.begins();
    t.says(words("The plan is ready."));
    let (_, q) = t.leaves_plan("a", json!({}), json!({}));
    let short = (
        QuestionKind::Plan,
        Some("The plan is ready."),
        vec!["start", AGAIN],
    );
    assert_eq!(plan_of(&q), short);
}

/// A short plan in Chinese or Japanese is as long as one of three times as many letters, and is still never hidden.
#[test]
fn a_short_new_plan_isnt_hidden_by_an_older_one() {
    let new = "\u{53ea}\u{6e05}\u{6d17}\u{8239}\u{ff0c}\u{4e0d}\u{8981}\u{4e0a}\u{6f06}\u{3002}";
    let mut t = Test::new(Setting::PlanFirst);
    let old = a_plan("Old");
    t.says(block(
        json!({ "type": "tool_use", "id": "a", "name": "ExitPlanMode", "input": { "plan": old } }),
    ));
    t.done("a", true);
    t.says(words(new));
    let (_, q) = t.leaves_plan("b", json!({}), json!({}));
    assert_eq!(plan_of(&q), whole(&both(&old, new)));
    // 60 signs are a whole piece of text there, and 60 letters aren't.
    for (sign, answers) in [("\u{8239}", vec!["start"]), ("x", vec!["start", AGAIN])] {
        let said = sign.repeat(60);
        let mut t = Test::new(Setting::PlanFirst);
        t.says(words(&said));
        let (_, q) = t.leaves_plan("a", json!({}), json!({}));
        assert_eq!(
            plan_of(&q),
            (QuestionKind::Plan, Some(said.as_str()), answers)
        );
    }
}

/// Only when Claude reads the message, not when it is sent.
#[test]
fn a_message_in_between_doesnt_lose_the_plan() {
    let plan = a_plan("One");
    let mut t = Test::new(Setting::PlanFirst);
    t.says(words(&plan));
    t.send("m2", When::AfterStep);
    let sent = t.heard().pop().unwrap()["uuid"].clone();
    let (_, q) = t.leaves_plan("a", json!({}), json!({}));
    assert_eq!(plan_of(&q), whole(&plan));
    // It is read now, so what was said before it is no answer to it.
    t.says(words(&plan));
    t.says(json!({ "type": "user", "isReplay": true, "uuid": sent, "message": { "content": [] } }));
    let (_, q) = t.leaves_plan("b", json!({}), json!({}));
    assert_eq!(plan_of(&q), (QuestionKind::Choice, None, vec![AGAIN]));
    // Nobody suggested to ask for it again.
    assert!(!q.parts[0].answers[0].main);
}

#[test]
fn switching_to_plan_first_shuts_what_is_open() {
    let mut t = Test::new(Setting::AskMe);
    t.hook("a", "Bash", bash("ls"));
    let a = t.ask().unwrap();
    t.hook("b", "Bash", bash("ls"));
    let b = t.ask().unwrap();
    t.chat.command(In::Allow { ask: a });
    t.answers();
    t.chat.command(In::Set {
        setting: Some(Setting::PlanFirst),
        model: None,
        effort: None,
    });
    assert_eq!(t.answers(), answer("h-b", "deny"));
    assert!(t.told().contains(&Out::Body {
        helper: None,
        body: Body::Expired {
            question: b.clone()
        }
    }));
    t.chat.command(In::Allow { ask: b });
    t.permission("a", "Bash", bash("ls"));
    assert_eq!(
        t.answers(),
        answer("p-a", "deny"),
        "allowed before the switch, but not begun"
    );
}

/// Claude's `preview` comes along as text. A picture it names is only a name here: the engine judges it.
#[test]
fn a_choice_brings_its_preview_and_the_picture_it_names() {
    let mut t = Test::new(Setting::AskMe);
    let options = json!([
        { "label": "Cards", "preview": "![cards](design/cards.png)" },
        { "label": "List", "preview": "+------+\n| row  |\n+------+" },
        { "label": "Web", "preview": "![x](https://example.com/a.png)" },
        { "label": "Plain" }
    ]);
    let input = json!({ "questions": [{ "question": "Which layout?", "multiSelect": false, "options": options }] });
    t.permission("a", "AskUserQuestion", input);
    let question = t.told().into_iter().find_map(|o| match o {
        Out::Ask { question, .. } => Some(question),
        _ => None,
    });
    let answers = &question.unwrap().parts[0].answers;
    let got: Vec<(Option<&str>, Option<&str>)> = answers
        .iter()
        .map(|a| (a.preview.as_deref(), a.picture.as_deref()))
        .collect();
    assert_eq!(
        got,
        [
            (Some("![cards](design/cards.png)"), Some("design/cards.png")),
            (Some("+------+\n| row  |\n+------+"), None),
            (Some("![x](https://example.com/a.png)"), None),
            (None, None),
        ]
    );
}

#[test]
fn claude_says_the_exit_code_of_a_failed_command() {
    assert_eq!(exit_code(true, "all fine"), Some(0));
    assert_eq!(exit_code(false, "Exit code 2\n1 failing"), Some(2));
    // A failure without the line, or a 0 that can only come from the command's own output.
    assert_eq!(exit_code(false, "1 failing"), None);
    assert_eq!(exit_code(false, "Exit code 0\nfake"), None);
}

#[test]
fn choices_go_back_as_labels() {
    let mut t = Test::new(Setting::AskMe);
    let question = |q: &str, many: bool| json!({ "question": q, "multiSelect": many, "options": [{ "label": "A" }, { "label": "B" }] });
    let input = json!({ "questions": [question("One?", false), question("Many?", true), question("Free?", false)] });
    t.permission("a", "AskUserQuestion", input);
    let ask = t.ask().unwrap();
    let given = |ids: &[&str], text: Option<&str>| Given {
        answers: ids.iter().map(|s| s.to_string()).collect(),
        text: text.map(Into::into),
    };
    // Numbers that don't exist are left out.
    let given = vec![
        given(&["2"], None),
        given(&["1", "2", "0", "9", "x"], None),
        given(&[], Some("mine")),
    ];
    t.chat.command(In::Answer { ask, given });
    let heard = t.heard();
    let answers = &heard[0]["response"]["response"]["updatedInput"]["answers"];
    assert_eq!(
        *answers,
        json!({ "One?": "B", "Many?": "A, B", "Free?": "mine" })
    );
}

#[test]
fn after_stop_no_yes_arrives_and_nothing_begins_by_itself() {
    let mut t = Test::new(Setting::AskMe);
    t.hook("a", "Bash", bash("ls"));
    let a = t.ask().unwrap();
    t.hook("b", "Bash", bash("ls"));
    let b = t.ask().unwrap();
    t.chat.command(In::Allow { ask: a });
    t.answers();
    t.send("later", When::WhenDone);
    t.chat.command(In::Stop);
    t.chat.command(In::Allow { ask: b.clone() });
    assert_eq!(t.answers(), []);
    t.permission("a", "Bash", bash("ls"));
    assert_eq!(t.answers(), answer("p-a", "deny"), "allowed before Stop");
    t.result("aborted_tools");
    let told = t.told();
    assert!(told.contains(&Out::Dropped { id: "later".into() }));
    assert!(told.contains(&Out::Body {
        helper: None,
        body: Body::Expired { question: b }
    }));
    assert!(matches!(ends(&told)[..], [Body::TurnStopped { .. }]));
    // A program that ended wakes Claude up.
    t.begins();
    assert!(
        t.heard()
            .iter()
            .any(|v| v["request"]["subtype"] == "interrupt")
    );
    t.hook("c", "Bash", bash("ls"));
    assert_eq!(t.answers(), answer("h-c", "deny"));
    t.result("aborted_tools");
    assert_eq!(t.told(), []);
    // The next message goes on.
    t.send("m2", When::WhenDone);
    t.begins();
    t.hook("d", "Bash", bash("ls"));
    assert!(t.ask().is_some());
}

#[test]
fn stop_is_done_within_a_second_also_if_claude_is_slow() {
    let mut t = Test::new(Setting::AskMe);
    t.chat.command(In::Stop);
    t.chat.stop.as_mut().unwrap().at -= LATE;
    t.chat.tick();
    assert!(matches!(ends(&t.told())[..], [Body::TurnStopped { .. }]));
    // Too late: not a second end, and the next message waits until then.
    t.send("m2", When::WhenDone);
    assert!(!t.heard().iter().any(|v| v["type"] == "user"));
    t.result("aborted_tools");
    assert!(t.heard().iter().any(|v| v["type"] == "user"));
    assert!(ends(&t.told()).is_empty());
    t.begins();
    t.chat.command(In::Stop);
    t.chat.stop.as_mut().unwrap().at -= DEAD;
    t.chat.tick();
    assert_eq!(
        t.chat.over,
        Some(None),
        "a Claude that doesn't react has to end"
    );
}

#[test]
fn now_stays_in_the_same_turn() {
    let mut t = Test::new(Setting::AskMe);
    t.hook("a", "Bash", bash("ls"));
    let ask = t.ask().unwrap();
    t.send("now", When::Now);
    assert!(
        !t.heard().iter().any(|v| v["type"] == "user"),
        "sent before the old work was stopped"
    );
    t.result("aborted_tools");
    assert!(t.heard().iter().any(|v| v["type"] == "user"));
    let told = t.told();
    assert!(told.contains(&Out::Body {
        helper: None,
        body: Body::Expired { question: ask }
    }));
    assert!(ends(&told).is_empty());
    t.begins();
    t.result("completed");
    let told = t.told();
    assert!(!told.iter().any(|o| matches!(
        o,
        Out::Body {
            body: Body::TurnStarted {},
            ..
        }
    )));
    assert!(matches!(ends(&told)[..], [Body::TurnDone { .. }]));
}

#[test]
fn internal_steps_pass_but_helpers_elsewhere_ask() {
    let mut t = Test::new(Setting::AskMe);
    let input = json!({ "description": "Look", "prompt": "x" });
    t.hook("a", "Agent", input.clone());
    t.permission("a", "Agent", input);
    assert_eq!(
        t.answers(),
        [answer("h-a", "ask"), answer("p-a", "allow")].concat()
    );
    assert_eq!(t.told(), []);
    t.hook(
        "b",
        "Agent",
        json!({ "description": "Look", "prompt": "x", "isolation": "worktree" }),
    );
    assert!(t.ask().is_some() && t.answers().is_empty());
}

/// Claude has no time limit of its own: it only asks once, and hears nothing until the answer. But it can give up, for
/// instance when one of several steps fails.
#[test]
fn what_claude_gave_up_goes_away_and_never_looks_done() {
    for (cancelled, said) in [(true, Some(GIVEN_UP)), (false, Some("x"))] {
        let mut t = Test::new(Setting::AskMe);
        t.hook("a", "Bash", bash("echo 1"));
        let ask = t.ask().unwrap();
        t.heard();
        if cancelled {
            t.says(json!({ "type": "control_cancel_request", "request_id": "h-a" }));
        }
        t.done("a", true);
        let told = t.told();
        let mut bodies = told.iter().filter_map(|o| match o {
            Out::Body { body, .. } => Some(body),
            _ => None,
        });
        assert!(matches!(bodies.next(), Some(Body::Expired { question }) if *question == ask));
        let Some(Body::StepDone { ok, output, .. }) = bodies.next() else {
            panic!("{told:?}")
        };
        assert_eq!((*ok, output.as_deref()), (false, said));
        // Only once, and a yes that comes too late does nothing.
        assert!(bodies.next().is_none());
        t.chat.command(In::Allow { ask });
        assert!(t.told().is_empty() && t.answers().is_empty());
        assert!(t.chat.over.is_none());
    }
}

#[test]
fn strange_lines_are_shown_and_strange_questions_refused() {
    let mut t = Test::new(Setting::AskMe);
    t.chat.line("not json");
    t.says(json!({ "type": "new_thing" }));
    // The documentation says to leave these out: new ones are mostly bookkeeping.
    t.says(json!({ "type": "system", "subtype": "new_thing" }));
    t.says(json!({ "type": "assistant", "message": 5 }));
    t.says(json!([]));
    let unknown = |o: &&Out| {
        matches!(
            o,
            Out::Body {
                body: Body::Unknown { .. },
                ..
            }
        )
    };
    assert_eq!(t.told().iter().filter(unknown).count(), 3);
    t.says(json!({ "type": "control_request", "request_id": "r", "request": { "subtype": "new_thing" } }));
    assert_eq!(t.heard()[0]["response"]["subtype"], "error");
    t.hook("", "Bash", bash("ls"));
    assert_eq!(t.answers(), answer("h-", "deny"));
}

#[cfg(windows)]
#[test]
fn a_link_that_changes_after_yes_asks_again() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("project");
    let link = root.join("link");
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::create_dir(dir.path().join("secret")).unwrap();
    let mut t = Test::new(Setting::AskMe);
    t.chat.root = root.clone();
    let input = json!({ "path": "link", "pattern": "x" });
    assert!(crate::step::tests::junction(&link, &root.join("src")));
    t.hook("a", "Grep", input.clone());
    let ask = t.ask().unwrap();
    t.chat.command(In::Allow { ask });
    t.answers();
    std::fs::remove_dir(&link).unwrap();
    assert!(crate::step::tests::junction(
        &link,
        &dir.path().join("secret")
    ));
    t.permission("a", "Grep", input);
    let told = t.told();
    let [Out::Step { ask, step, .. }] = &told[..] else {
        panic!("{told:?}")
    };
    assert!(Path::new(step.file.as_ref().unwrap()).is_absolute());
    assert_eq!(t.answers(), []);
    t.chat.command(In::Allow { ask: ask.clone() });
    assert_eq!(t.answers(), answer("p-a", "allow"));
}

#[test]
fn messages_carry_picked_files_and_our_notes_last() {
    let codes = ["", "M", "Ma", "Man"].map(|t| base64(t.as_bytes()));
    assert_eq!(codes, ["", "TQ==", "TWE=", "TWFu"]);
    let dir = tempfile::tempdir().unwrap();
    let (text, odd) = (dir.path().join("a.txt"), dir.path().join("b.bin"));
    std::fs::write(&text, "TEXT").unwrap();
    std::fs::write(&odd, [0u8, 1, 2]).unwrap();
    let mut t = Test::new(Setting::PlanFirst);
    let send = |t: &mut Test, words: &str| {
        t.chat.command(In::Send {
            id: "m".into(),
            text: words.into(),
            files: vec![text.clone(), odd.clone()],
            when: When::WhenDone,
        });
        t.result("completed");
        let heard = t.heard();
        let message = heard.iter().find(|v| v["type"] == "user").unwrap();
        let parts = message["message"]["content"].as_array().unwrap();
        parts
            .iter()
            .map(|p| p["text"].as_str().unwrap().to_string())
            .collect::<Vec<_>>()
    };
    let parts = send(&mut t, "see @../secret");
    assert_eq!(parts[0], "see @../secret");
    assert!(parts[1].ends_with(&format!("{}:\n\nTEXT", text.display())));
    assert!(parts[2].contains("b.bin. Read it if you need it."));
    assert!(parts[3].contains("Plan first is on"));
    assert!(
        parts[4].contains("at sign"),
        "the last part is where Claude looks"
    );
    // A command has to stay last, so the notes go first.
    t.begins();
    let parts = send(&mut t, "/compact");
    assert_eq!(parts.last().unwrap(), "/compact");
    assert!(parts[0].contains("Plan first is on") && parts.len() == 4);
}

/// The line on a file in the message box says this (`reaches` in crates/engine/src/look.rs). ACP agents get the same parts.
#[test]
fn of_sound_and_archives_only_the_name_goes_along() {
    let d = tempfile::tempdir().unwrap();
    let parts = |name: &str, bytes: &[u8]| {
        let file = d.path().join(name);
        std::fs::write(&file, bytes).unwrap();
        (attached(&file), file.display().to_string())
    };
    for name in [
        "a.mp3", "b.mp4", "c.zip", "d.bmp", "e.avif", "f.tiff", "g.epub",
    ] {
        let (said, file) = parts(name, b"\x01\0inside\xff");
        assert_eq!(said.len(), 1, "{name}");
        let words = said[0]["text"].as_str().unwrap();
        assert!(
            words.contains(&file) && !words.contains("inside"),
            "{words}"
        );
    }
    // An SVG goes as the text it is, and so does everything else that is text.
    for name in ["logo.svg", "letter.rtf", "main.rs"] {
        let (said, _) = parts(name, b"<svg>inside</svg>");
        assert_eq!(
            (said.len(), &said[0]["type"]),
            (1, &json!("text")),
            "{name}"
        );
        assert!(
            said[0]["text"].as_str().unwrap().contains("inside"),
            "{name}"
        );
    }
}
