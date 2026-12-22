//! A question that waits for a long time, or that nobody needs anymore. Nothing here waits for real.

use super::tests::{Alone, alone};
use super::*;

const PATCH: &str = "*** Begin Patch\n*** Add File: page.html\n+<p>\n*** Add File: look.css\n+p {}\n\
                     *** Add File: clock.js\n+1\n*** End Patch";

/// What Codex does with a script of the model, on a pretend clock: after 10 seconds it tells the model that the script
/// still runs, but not as long as somebody is being asked. From `code_mode/execute_handler.rs` of Codex 0.144.4.
#[derive(Default)]
struct Script {
    asked: i64,
    ms: u64,
    /// When the model heard that its script still runs.
    heard: Option<u64>,
}

impl Script {
    fn pass(&mut self, a: &mut Alone, ms: u64) {
        while let Ok(v) = a.to.try_recv() {
            self.asked += match text(&v["method"]) {
                "thread/increment_elicitation" => 1,
                "thread/decrement_elicitation" => -1,
                _ => continue,
            };
            assert_eq!(v["params"]["threadId"], "t");
            assert!(self.asked >= 0, "let go twice");
        }
        self.ms += ms;
        if self.ms >= 10_000 && self.asked == 0 {
            self.heard.get_or_insert(self.ms);
        }
    }
}

fn hook(a: &mut Alone, step: Value) -> mpsc::Receiver<String> {
    let (answer, rx) = mpsc::channel();
    a.chat.hook(Hook {
        step,
        call: None,
        answer,
    });
    rx
}

fn patch(item: &str) -> Value {
    json!({ "hook_event_name": "PreToolUse", "tool_use_id": item, "tool_name": "apply_patch", "turn_id": "turn",
            "tool_input": { "command": PATCH } })
}

fn all(a: &mut Alone) -> Vec<Out> {
    std::iter::from_fn(|| a.out.try_recv().ok()).collect()
}

fn question(seen: &[Out]) -> (Id, usize) {
    let mut asks = seen.iter().filter_map(|o| match o {
        Out::Step { ask, also, .. } => Some((ask.clone(), 1 + also.len())),
        _ => None,
    });
    let one = asks.next().expect("no question");
    assert!(asks.next().is_none(), "more than one question");
    one
}

#[test]
fn an_answer_after_ten_minutes_is_as_good_as_one_at_once() {
    let mut a = alone(Setting::AskMe);
    let mut script = Script::default();
    let answer = hook(&mut a, patch("exec-1"));
    let seen = all(&mut a);
    let (ask, files) = question(&seen);
    assert_eq!(files, 3);
    for _ in 0..600 {
        script.pass(&mut a, 1000);
        a.chat.tick();
    }
    assert_eq!(script.heard, None, "the model heard that it takes long");
    assert!(all(&mut a).is_empty(), "something happened by itself");
    assert!(answer.try_recv().is_err());
    a.chat.command(In::Allow { ask });
    assert_eq!(answer.try_recv().as_deref(), Ok("{}"));
    script.pass(&mut a, 1);
    assert_eq!((script.asked, script.heard), (0, Some(600_001)));
}

#[test]
fn the_model_waits_until_the_last_of_several_questions_has_an_answer() {
    let mut a = alone(Setting::AskMe);
    let mut script = Script::default();
    let first = hook(&mut a, patch("exec-1"));
    let one = question(&all(&mut a)).0;
    let second = hook(&mut a, patch("exec-2"));
    let two = question(&all(&mut a)).0;
    a.chat.command(In::Allow { ask: one });
    script.pass(&mut a, 60_000);
    assert_eq!((script.asked, script.heard), (1, None));
    let why = "no".into();
    a.chat.command(In::Deny { ask: two, why });
    script.pass(&mut a, 1);
    assert_eq!(script.asked, 0);
    assert!(first.try_recv().is_ok() && second.try_recv().unwrap().contains("deny"));
    // A step that isn't in a script never made the model wait less, so nothing is said about it.
    hook(&mut a, patch("call_3"));
    script.pass(&mut a, 1);
    assert_eq!(script.asked, 0);
}

/// Made up, in the shape of what happened on 15 December: the model gave up two edits before their answers came.
#[test]
fn what_codex_gave_up_goes_away_and_never_looks_done() {
    let mut a = alone(Setting::AskMe);
    let (mut asks, mut hooks) = (HashMap::new(), HashMap::new());
    let mut script = Script::default();
    let mut told = vec![];
    for line in include_str!("../../../fixtures/codex/slow.jsonl").lines() {
        let mut v: Value = serde_json::from_str(line).unwrap();
        if let Some(step) = v.get("hook") {
            hooks.insert(
                text(&step["tool_use_id"]).to_string(),
                hook(&mut a, step.clone()),
            );
        } else if let Some(item) = v["gone"].as_str() {
            a.chat.given_up(item);
        } else if let Some(item) = v["allow"].as_str() {
            let ask: &Id = &asks[item];
            a.chat.command(In::Allow { ask: ask.clone() });
        } else {
            if let Some(change) = v["line"].pointer_mut("/params/item/changes/0/path") {
                *change = json!(a.chat.how.cwd.join("try.txt"));
            }
            a.chat.line(&v["line"].to_string());
        }
        script.pass(&mut a, 0);
        for o in all(&mut a) {
            told.push(match o {
                Out::Step {
                    ask, step, also, ..
                } => {
                    let item = text(&v["hook"]["tool_use_id"]).to_string();
                    asks.insert(item, ask);
                    format!("{} asks {} and {}", v["at"], step.title, also.len())
                }
                Out::Body { body, .. } => match body {
                    Body::Expired { .. } => format!("{} gone", v["at"]),
                    Body::StepStarted { step } => format!("{} begins {}", v["at"], step.title),
                    Body::StepDone {
                        step, ok, output, ..
                    } => {
                        let given_up = output.as_deref() == Some(GIVEN_UP);
                        format!("{} {} {ok} {given_up}", v["at"], step.title)
                    }
                    Body::TurnDone { .. } => format!("{} end", v["at"]),
                    _ => continue,
                },
                _ => continue,
            });
        }
    }
    assert_eq!(
        told,
        [
            "48000 asks page.html and 2",
            "95500 gone",
            "95500 page.html false true",
            "95500 look.css false true",
            "95500 clock.js false true",
            "118000 asks page.html and 0",
            "140000 gone",
            "140000 page.html false true",
            "146000 asks try.txt and 0",
            // The answers to the first two came too late and did nothing.
            "181100 begins try.txt",
            "181110 try.txt true false",
            "220010 end",
        ]
    );
    assert_eq!(script.asked, 0);
    assert!(a.chat.over.is_none());
}

#[test]
fn stop_while_a_question_waits_says_no_and_changes_nothing() {
    let mut a = alone(Setting::AskMe);
    let mut script = Script::default();
    let answer = hook(&mut a, patch("exec-1"));
    let ask = question(&all(&mut a)).0;
    script.pass(&mut a, 600_000);
    a.chat.command(In::Stop);
    assert!(answer.try_recv().unwrap().contains("pressed Stop"));
    a.chat.command(In::Allow { ask: ask.clone() });
    assert!(answer.try_recv().is_err());
    // The model isn't woken up for it: this Codex ends.
    script.pass(&mut a, 1);
    assert_eq!(script.heard, None);
    std::thread::sleep(LATE);
    a.chat.tick();
    assert!(a.chat.restart && a.chat.turn.is_none());
    let seen = all(&mut a);
    let expired = |o: &Out| matches!(o, Out::Body { body: Body::Expired { question }, .. } if *question == ask);
    assert_eq!(seen.iter().filter(|o| expired(o)).count(), 1);
    assert!(!seen.iter().any(|o| matches!(
        o,
        Out::Body {
            body: Body::StepStarted { .. } | Body::StepDone { ok: true, .. },
            ..
        }
    )));
}

#[test]
fn an_answer_at_the_moment_codex_gives_up_goes_nowhere() {
    let soon = Duration::from_millis(1);
    let (tx, rx) = mpsc::channel();
    tx.send("{}".to_string()).unwrap();
    assert_eq!(wait_for(&rx, || true, soon), None);
    tx.send("{}".to_string()).unwrap();
    assert_eq!(wait_for(&rx, || false, soon).as_deref(), Some("{}"));
    // It looks again and again, and stops when there is nobody left.
    let looks = std::cell::Cell::new(0);
    let gone = || {
        looks.set(looks.get() + 1);
        looks.get() == 1000
    };
    assert_eq!(wait_for(&rx, gone, Duration::ZERO), None);
    drop(tx);
    assert_eq!(wait_for(&rx, || false, soon), None);
}

#[test]
fn it_shows_when_a_program_ends() {
    let (program, args): (&str, &[&str]) = match cfg!(windows) {
        true => ("cmd", &["/d", "/c", "pause"]),
        // It waits for a word that never comes.
        false => ("sh", &["-c", "read word"]),
    };
    let mut c = crate::job::command(program).into_std();
    c.args(args).stdin(Stdio::piped());
    let mut child = c.stdout(Stdio::null()).spawn().unwrap();
    let alive = Alive::of(child.id()).unwrap();
    assert!(!alive.ended());
    child.kill().unwrap();
    alive.wait();
    child.wait().unwrap();
    // Also when it's asked again.
    assert!(alive.ended() && alive.ended());
    #[cfg(unix)]
    assert!(Alive::of(child.id()).is_none());
}
