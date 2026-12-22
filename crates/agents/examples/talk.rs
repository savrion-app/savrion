//! Talk to an agent in a terminal: `cargo run -p agents --example talk -- [fake|claude] [folder] [plan]`
//! Type `/stop`, `/now text` or `/quit`. This uses your own Claude and your own plan, except with `fake`.

use agents::{In, Out, Start};
use protocol::*;
use std::io::Write;
use tokio::io::{AsyncBufReadExt, BufReader, stdin};

enum Open {
    Step(Id),
    Parts {
        ask: Id,
        parts: Vec<Part>,
        given: Vec<Given>,
    },
}

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let kind = if args.first().is_some_and(|a| a == "claude") {
        AgentKind::Claude
    } else {
        AgentKind::Fake
    };
    let how = Start {
        cwd: args.get(1).map_or_else(|| ".".into(), Into::into),
        setting: if args.get(2).is_some_and(|a| a == "plan") {
            Setting::PlanFirst
        } else {
            Setting::AskMe
        },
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
    let mut session = match agents::start(kind, how).await {
        Ok(s) => s,
        Err(p) => return println!("{} {}", p.text, p.detail.unwrap_or_default()),
    };
    println!("Talking to {kind:?}. Type a message.");
    let mut lines = BufReader::new(stdin()).lines();
    let mut open: std::collections::VecDeque<Open> = Default::default();
    let mut n = 0;
    loop {
        tokio::select! {
            line = lines.next_line() => {
                let Ok(Some(line)) = line else { break };
                let line = line.trim().to_string();
                let send = match (line.as_str(), open.pop_front()) {
                    ("/quit", _) => In::Close,
                    ("/stop", _) => In::Stop,
                    ("", Some(o)) => { open.push_front(o); continue }
                    ("", None) => continue,
                    ("y", Some(Open::Step(ask))) => In::Allow { ask },
                    (why, Some(Open::Step(ask))) => In::Deny { ask, why: why.into() },
                    (text, Some(Open::Parts { ask, parts, mut given })) => {
                        let known: Vec<String> = text.split(',').map(|s| s.trim().to_string()).collect();
                        let part = &parts[given.len()];
                        let chosen = known.iter().all(|k| part.answers.iter().any(|a| a.id == *k));
                        given.push(if chosen { Given { answers: known, text: None } } else { Given { answers: vec![], text: Some(text.into()) } });
                        if given.len() < parts.len() {
                            show(&parts[given.len()]);
                            open.push_front(Open::Parts { ask, parts, given });
                            continue;
                        }
                        In::Answer { ask, given }
                    }
                    (text, None) => {
                        n += 1;
                        let (text, when) = text.strip_prefix("/now ").map_or((text, When::AfterStep), |t| (t, When::Now));
                        In::Send { id: format!("m{n}"), text: text.into(), files: vec![], when }
                    }
                };
                let _ = session.tx.send(send);
            }
            out = session.rx.recv() => match out {
                None => break,
                Some(Out::Delta { add, .. }) => { print!("{add}"); let _ = std::io::stdout().flush(); }
                Some(Out::Step { ask, step, .. }) => {
                    println!("\n? {:?}: {}{}", step.kind, step.title, step.why.map(|w| format!("  ({w})")).unwrap_or_default());
                    if let Some(d) = step.diff { println!("{d}") }
                    println!("  y, or why not:");
                    open.push_back(Open::Step(ask));
                }
                Some(Out::Ask { ask, question, .. }) => {
                    if let Some(p) = question.parts.first() { show(p) }
                    open.push_back(Open::Parts { ask, parts: question.parts, given: vec![] });
                }
                Some(Out::Gone { problem }) => { println!("\nGone. {}", problem.map(|p| format!("{} {}", p.text, p.detail.unwrap_or_default())).unwrap_or_default()); break }
                Some(Out::Body { body: Body::Agent { .. } | Body::Thinking { .. }, .. }) => println!(),
                Some(Out::Body { body: Body::StepDone { step, ok, output, .. }, .. }) => println!("{} {}\n{}", if ok { "done:" } else { "not done:" }, step.title, output.unwrap_or_default()),
                Some(Out::Body { body: Body::Expired { question }, .. }) => open.retain(|o| !matches!(o, Open::Step(a) | Open::Parts { ask: a, .. } if *a == question)),
                Some(other) => println!("[{other:?}]"),
            }
        }
    }
}

fn show(p: &Part) {
    println!("\n? {}\n{}", p.title, p.line.clone().unwrap_or_default());
    for a in &p.answers {
        println!(
            "  {}  {}  {}",
            a.id,
            a.label,
            a.line.clone().unwrap_or_default()
        );
    }
    println!(
        "  {}{}",
        if p.many {
            "one or more, with commas"
        } else {
            "one"
        },
        if p.free {
            ", or type something else"
        } else {
            ""
        }
    );
}
