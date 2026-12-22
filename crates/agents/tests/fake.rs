//! The fake agent, the way the engine uses it.

use agents::{In, Out, Session, Start};
use protocol::*;
use std::path::Path;
use std::time::Duration;

async fn fake(cwd: &Path, text: &str) -> Session {
    fake_at(cwd, text, "200").await
}

async fn fake_at(cwd: &Path, text: &str, speed: &str) -> Session {
    let env = vec![("SAVRION_FAKE_SPEED".into(), speed.into())];
    let how = Start {
        cwd: cwd.into(),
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
        env,
    };
    let s = agents::start(AgentKind::Fake, how).await.unwrap();
    send(&s, "m1", text, When::WhenDone);
    s
}

fn send(s: &Session, id: &str, text: &str, when: When) {
    s.tx.send(In::Send {
        id: id.into(),
        text: text.into(),
        files: vec![],
        when,
    })
    .unwrap();
}

fn shop() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("src")).unwrap();
    std::fs::write(
        dir.path().join("src/cart.js"),
        include_str!("../../../fixtures/shop/src/cart.js"),
    )
    .unwrap();
    dir
}

/// Everything until `last` says it's enough. `say` answers what comes by.
async fn until(
    s: &mut Session,
    mut say: impl FnMut(&Out) -> Option<In>,
    last: impl Fn(&Out) -> bool,
) -> Vec<Out> {
    let mut all = vec![];
    loop {
        let wait = tokio::time::timeout(Duration::from_secs(10), s.rx.recv()).await;
        let out = wait
            .unwrap_or_else(|_| panic!("silent after {:?}", all.last()))
            .expect("closed");
        if let Some(answer) = say(&out) {
            s.tx.send(answer).unwrap();
        }
        let end = last(&out);
        all.push(out);
        if end {
            return all;
        }
    }
}

fn yes(out: &Out) -> Option<In> {
    match out {
        Out::Step { ask, .. } => Some(In::Allow { ask: ask.clone() }),
        _ => None,
    }
}

fn ended(out: &Out) -> bool {
    matches!(
        out,
        Out::Body {
            body: Body::TurnDone { .. } | Body::TurnStopped { .. } | Body::TurnFailed { .. },
            ..
        } | Out::Gone { .. }
    )
}

#[tokio::test]
async fn a_bug_fix_changes_files_only_after_yes() {
    let dir = shop();
    let file = dir.path().join("src/cart.js");
    let mut s = fake(dir.path(), "Fix the total").await;
    let before = std::fs::read_to_string(&file).unwrap();
    let is_edit = |o: &Out| matches!(o, Out::Step { step, .. } if step.kind == StepKind::Edit);
    let all = until(&mut s, |o| if is_edit(o) { None } else { yes(o) }, is_edit).await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        before,
        "changed before the answer"
    );
    let Some(Out::Step { ask, step, .. }) = all.last() else {
        unreachable!()
    };
    assert!(
        step.diff
            .as_ref()
            .unwrap()
            .contains("+    sum += item.price * item.quantity;"),
        "{step:?}"
    );
    s.tx.send(In::Allow { ask: ask.clone() }).unwrap();
    let rest = until(&mut s, yes, ended).await;
    assert!(matches!(
        rest.last(),
        Some(Out::Body {
            body: Body::TurnDone { .. },
            ..
        })
    ));
    assert!(
        std::fs::read_to_string(&file)
            .unwrap()
            .contains("item.price * item.quantity")
    );
    let commands = all
        .iter()
        .chain(&rest)
        .filter(|o| matches!(o, Out::Step { step, .. } if step.kind == StepKind::Command));
    assert_eq!(commands.count(), 2);
}

#[tokio::test]
async fn no_means_no_and_the_agent_hears_why() {
    let dir = shop();
    let mut s = fake(dir.path(), "Fix the total").await;
    let no = |o: &Out| match o {
        Out::Step { ask, step, .. } if step.kind == StepKind::Edit => Some(In::Deny {
            ask: ask.clone(),
            why: "not now".into(),
        }),
        o => yes(o),
    };
    let all = until(&mut s, no, ended).await;
    assert!(all.iter().any(|o| matches!(o, Out::Body { body: Body::StepDone { ok: false, output: Some(w), .. }, .. } if w == "not now")));
    assert!(
        !std::fs::read_to_string(dir.path().join("src/cart.js"))
            .unwrap()
            .contains("item.price * item.quantity")
    );
}

#[tokio::test]
async fn choices_and_plans_wait_for_an_answer() {
    let dir = shop();
    for (text, kind) in [
        ("a question please", QuestionKind::Choice),
        ("plan discounts", QuestionKind::Plan),
    ] {
        let mut s = fake(dir.path(), text).await;
        let mut asked = 0;
        let answer = |o: &Out| match o {
            Out::Ask { ask, question, .. } => {
                assert_eq!(question.kind, kind);
                asked += 1;
                // The first answer to a plan asks for a change. Then it has to ask again.
                let id = if kind == QuestionKind::Choice {
                    "1"
                } else {
                    "start"
                };
                let given = match asked {
                    1 if kind == QuestionKind::Plan => Given {
                        answers: vec![],
                        text: Some("without tests".into()),
                    },
                    _ => Given {
                        answers: vec![id.into()],
                        text: None,
                    },
                };
                Some(In::Answer {
                    ask: ask.clone(),
                    given: vec![given],
                })
            }
            o => yes(o),
        };
        let all = until(&mut s, answer, ended).await;
        assert!(matches!(
            all.last(),
            Some(Out::Body {
                body: Body::TurnDone { .. },
                ..
            })
        ));
        assert_eq!(asked, if kind == QuestionKind::Plan { 2 } else { 1 });
    }
}

/// Ids repeat between parts, so each part's answer is named with that part's own labels.
#[tokio::test]
async fn each_part_of_an_answer_keeps_its_own_labels() {
    let dir = shop();
    let mut s = fake(dir.path(), "a question please").await;
    let given = |ids: &[&str]| Given {
        answers: ids.iter().map(|&i| i.into()).collect(),
        text: None,
    };
    let answer = |o: &Out| match o {
        Out::Ask { ask, .. } => Some(In::Answer {
            ask: ask.clone(),
            given: vec![given(&["2"]), given(&["2", "3"])],
        }),
        o => yes(o),
    };
    let all = until(&mut s, answer, ended).await;
    let said: Vec<&str> = all
        .iter()
        .filter_map(|o| match o {
            Out::Body {
                body: Body::Agent { text, .. },
                ..
            } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert!(
        said.contains(
            &"Good: On the server, Discount codes, Delivery address. I'll build it that way."
        ),
        "{said:?}"
    );
}

#[tokio::test]
async fn failing_and_crashing() {
    let dir = shop();
    let mut s = fake(dir.path(), "fail").await;
    let all = until(&mut s, yes, ended).await;
    assert!(
        matches!(all.last(), Some(Out::Body { body: Body::TurnFailed { problem }, .. }) if problem.kind == ProblemKind::PlanLimit)
    );
    let mut s = fake(dir.path(), "crash").await;
    let all = until(&mut s, yes, ended).await;
    assert!(
        matches!(all.last(), Some(Out::Gone { problem: Some(p) }) if p.kind == ProblemKind::AgentCrashed)
    );
}

#[tokio::test]
async fn stop_expires_the_question_and_the_chat_goes_on() {
    let dir = shop();
    let mut s = fake(dir.path(), "fix").await;
    let all = until(&mut s, |_| None, |o| matches!(o, Out::Step { .. })).await;
    let Some(Out::Step { ask, .. }) = all.last() else {
        unreachable!()
    };
    send(&s, "m2", "waits", When::WhenDone);
    send(&s, "m3", "is taken back", When::WhenDone);
    s.tx.send(In::Drop { id: "m3".into() }).unwrap();
    s.tx.send(In::Stop).unwrap();
    s.tx.send(In::Allow { ask: ask.clone() }).unwrap();
    let all = until(&mut s, |_| None, ended).await;
    assert!(
        all.contains(&Out::Body {
            helper: None,
            body: Body::Expired {
                question: ask.clone()
            }
        }),
        "{all:?}"
    );
    assert!(
        all.contains(&Out::Dropped { id: "m3".into() })
            && all.contains(&Out::Dropped { id: "m2".into() })
    );
    assert!(matches!(
        all.last(),
        Some(Out::Body {
            body: Body::TurnStopped { .. },
            ..
        })
    ));
    send(&s, "m4", "go on", When::WhenDone);
    let all = until(&mut s, yes, ended).await;
    assert!(all.contains(&Out::Read { id: "m4".into() }));
    s.tx.send(In::Close).unwrap();
    assert_eq!(
        until(&mut s, yes, ended).await,
        [Out::Gone { problem: None }]
    );
}

#[tokio::test]
async fn messages_now_and_after_a_step() {
    let dir = shop();
    let mut s = fake(dir.path(), "fix").await;
    until(&mut s, |_| None, |o| matches!(o, Out::Step { .. })).await;
    send(&s, "after", "also this", When::AfterStep);
    send(&s, "now", "no, this", When::Now);
    let all = until(&mut s, yes, ended).await;
    let read: Vec<_> = all
        .iter()
        .filter_map(|o| {
            if let Out::Read { id } = o {
                Some(id.as_str())
            } else {
                None
            }
        })
        .collect();
    assert_eq!(read, ["now", "after"]);
    assert!(
        !all.iter().any(|o| matches!(
            o,
            Out::Body {
                body: Body::TurnStarted {},
                ..
            }
        )),
        "Now stays in the same turn"
    );
}

#[tokio::test]
async fn denial_after_undo_reads_after_step_messages_before_finishing() {
    let dir = shop();
    let mut s = fake(dir.path(), "fix").await;
    until(&mut s, |_| None, |o| matches!(o, Out::Step { .. })).await;
    s.tx.send(In::Stop).unwrap();
    until(&mut s, |_| None, ended).await;

    // Queue all three before yielding to the agent. Only the last one belongs to a later turn.
    let no =
        "The user took back their answer to your last question. The user doesn't want that step.";
    send(&s, "replacement", no, When::AfterStep);
    send(&s, "more", "also this", When::AfterStep);
    send(&s, "later", "after the reply", When::WhenDone);
    let all = until(&mut s, |_| None, ended).await;
    let read = all.iter().filter_map(|out| match out {
        Out::Read { id } => Some(id.as_str()),
        _ => None,
    });
    assert_eq!(read.collect::<Vec<_>>(), ["replacement", "more"]);
    assert!(!all.iter().any(|o| matches!(o, Out::Step { .. })));
    let next = until(&mut s, |_| None, |o| matches!(o, Out::Read { .. })).await;
    assert!(matches!(next.last(), Some(Out::Read { id }) if id == "later"));
}

/// What the user answers again after Undo is followed, and edits the folder already has aren't offered again.
#[tokio::test]
async fn an_answer_given_again_and_the_folder_are_followed() {
    let dir = shop();
    let cart = || std::fs::read_to_string(dir.path().join("src/cart.js")).unwrap();
    let original = cart();
    let mut s = fake(dir.path(), "fix").await;
    // Yes until it asks for the tests after the edit of the cart. Then the Undo stops it. (This shop has no test file,
    // so that edit doesn't fit and is left out.)
    let edited = std::cell::Cell::new(false);
    let second = |o: &Out| {
        let Out::Step { step, .. } = o else {
            return false;
        };
        edited.set(edited.get() || step.title == "src/cart.js" && step.kind == StepKind::Edit);
        edited.get() && step.title == "npm test"
    };
    let say = |o: &Out| if second(o) { None } else { yes(o) };
    until(&mut s, say, |o| {
        matches!(o, Out::Step { step, .. } if step.title == "npm test") && edited.get()
    })
    .await;
    s.tx.send(In::Stop).unwrap();
    until(&mut s, |_| None, ended).await;
    assert_ne!(cart(), original);
    // The engine puts the cart back, and the user allows the step again.
    std::fs::write(dir.path().join("src/cart.js"), &original).unwrap();
    let words = "The user took back their answer to your last question, so you were stopped. This is their answer now, \
                 and it replaces the earlier one.\n";
    send(
        &s,
        "m2",
        &format!(
            "{words}The user allows that step now. Do it again if you still need it, and then go on."
        ),
        When::WhenDone,
    );
    let all = until(&mut s, yes, ended).await;
    let asked: Vec<&str> = all
        .iter()
        .filter_map(|o| match o {
            Out::Step { step, .. } => Some(step.title.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(asked.first(), Some(&"src/cart.js"), "{asked:?}");
    assert!(cart().contains("quantity"));

    // No, after Undo: it's left out.
    send(
        &s,
        "m3",
        &format!("{words}The user doesn't want that step. Don't do it, and go on without it."),
        When::WhenDone,
    );
    let all = until(&mut s, yes, ended).await;
    assert!(!all.iter().any(|o| matches!(o, Out::Step { .. })));
    assert!(all.iter().any(|o| matches!(o, Out::Body { body: Body::Agent { text, .. }, .. } if text.starts_with("Okay, I left that out"))));

    // The shop is fixed now, so a new "fix" changes nothing and says so.
    let mut s = fake(dir.path(), "fix").await;
    let all = until(&mut s, yes, ended).await;
    assert!(
        !all.iter().any(|o| matches!(o, Out::Step { .. })),
        "{all:?}"
    );
    assert!(all.iter().any(|o| matches!(o, Out::Body { body: Body::Agent { text, .. }, .. } if text.contains("already"))));
}

/// An edit allowed, taken back after the turn ended and allowed again is made again, not the command before it.
#[tokio::test]
async fn an_edit_allowed_again_after_undo_is_made_again() {
    let dir = shop();
    let cart = || std::fs::read_to_string(dir.path().join("src/cart.js")).unwrap();
    let original = cart();
    let mut s = fake(dir.path(), "fix").await;
    until(&mut s, yes, ended).await;
    assert_ne!(cart(), original);
    // The engine puts the cart back, and the user allows the edit again.
    std::fs::write(dir.path().join("src/cart.js"), &original).unwrap();
    let words = "The user took back their answer to your last question, so you were stopped. This is their answer now, \
                 and it replaces the earlier one.\nWhat happened with the earlier answer: 1 file was put back.\nThe \
                 user allows that step now. Do it again if you still need it, and then go on.";
    send(&s, "m2", words, When::WhenDone);
    let all = until(&mut s, yes, ended).await;
    let asked: Vec<(&str, StepKind)> = all
        .iter()
        .filter_map(|o| match o {
            Out::Step { step, .. } => Some((step.title.as_str(), step.kind)),
            _ => None,
        })
        .collect();
    assert_eq!(
        asked.first(),
        Some(&("src/cart.js", StepKind::Edit)),
        "{asked:?}"
    );
    assert!(cart().contains("quantity"));
}

/// While the pretend plan is used up, each turn ends so, and the message is kept for later.
#[tokio::test]
async fn a_used_up_plan_ends_each_turn_until_it_starts_again() {
    let dir = shop();
    let soon = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64
        + 60_000;
    let limits = r#"[{"name":"5 hours","used":100,"resets":"2030-01-01T00:00:00.000Z"}]"#;
    for (ends, full) in [(soon.to_string(), true), ("1".into(), false)] {
        let how = Start {
            cwd: dir.path().into(),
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
            env: vec![
                ("SAVRION_FAKE_SPEED".into(), "200".into()),
                (
                    "SAVRION_FAKE_FULL".into(),
                    format!(r#"{{"until":{ends},"limits":{limits}}}"#),
                ),
            ],
        };
        let mut s = agents::start(AgentKind::Fake, how).await.unwrap();
        send(&s, "m1", "fix", When::WhenDone);
        let all = until(&mut s, yes, ended).await;
        let failed = all.iter().any(|o| matches!(o, Out::Body { body: Body::TurnFailed { problem }, .. } if problem.kind == ProblemKind::PlanLimit));
        let told = all.iter().any(|o| matches!(o, Out::Body { body: Body::PlanLimit { limits }, .. } if limits[0].used == 100.0));
        assert_eq!((failed, told), (full, full), "{all:?}");
    }
}

/// Seven subagents, one of them of another subagent. One asks, one is stopped, one fails, and two go on after the answer.
#[tokio::test]
async fn several_subagents_at_once() {
    let dir = shop();
    // Slow enough that the order is the one of the recording.
    let mut s = fake_at(dir.path(), "subagents please", "20").await;
    let mut stop = None;
    let say = |o: &Out| match o {
        Out::Body {
            body: Body::HelperStarted { id, title, .. },
            ..
        } if title == "Test the cart" => {
            stop = Some(id.clone());
            Some(In::StopHelper { helper: id.clone() })
        }
        Out::Ask { ask, helper, .. } => {
            assert!(helper.is_some(), "a question says whose it is");
            let given = vec![Given {
                answers: vec!["1".into()],
                text: None,
            }];
            let ask = ask.clone();
            Some(In::Answer { ask, given })
        }
        o => yes(o),
    };
    let all = until(&mut s, say, ended).await;
    let ends = |all: &[Out]| {
        let end = |o: &Out| match o {
            Out::Body {
                body: Body::HelperDone { id, end, .. },
                ..
            } => Some((id.clone(), end.unwrap())),
            _ => None,
        };
        all.iter().filter_map(end).collect::<Vec<_>>()
    };
    let before = ends(&all);
    assert!(before.contains(&(stop.clone().unwrap(), HelperEnd::Stopped)));
    assert!(before.iter().any(|(_, e)| *e == HelperEnd::Failed));
    let begun = all.iter().filter(|o| {
        matches!(
            o,
            Out::Body {
                body: Body::HelperStarted { .. },
                ..
            }
        )
    });
    let left = begun.count() - before.len();
    assert!(left > 0, "some go on after the answer");
    // What they do after it still comes, and each ends.
    let over = std::cell::Cell::new(0);
    let last = |o: &Out| {
        let end = matches!(
            o,
            Out::Body {
                body: Body::HelperDone { .. },
                ..
            }
        );
        over.set(over.get() + usize::from(end));
        over.get() == left
    };
    let rest = until(&mut s, yes, last).await;
    assert!(ends(&rest).iter().all(|(_, e)| *e == HelperEnd::Done));
}
