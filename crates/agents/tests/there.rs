//! Agents on another computer, through the made-up `ssh` of `examples/pretend-ssh.rs`. Nothing connects and no real agent runs.
//! First: cargo build -p agents --example pretend-ssh

use agents::there::{Address, Spot, There, Way, Why, folders, look, start_at};
use agents::{In, Out, Session, Start};
use protocol::*;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::time::timeout;

fn pretend() -> PathBuf {
    let me = std::env::current_exe().unwrap();
    let target = me.parent().unwrap().parent().unwrap();
    let exe = target
        .join("examples")
        .join(format!("pretend-ssh{}", std::env::consts::EXE_SUFFIX));
    assert!(
        exe.is_file(),
        "first: cargo build -p agents --example pretend-ssh"
    );
    exe
}

fn way(host: &str) -> Way {
    Way::Ssh(Address::read(&format!("me@{host}")).unwrap())
}

async fn begin(
    kind: AgentKind,
    host: &str,
    setting: Setting,
    resume: Option<&str>,
) -> Result<Session, Problem> {
    let how = Start {
        cwd: PathBuf::new(),
        real: false,
        setting,
        model: None,
        effort: None,
        resume: resume.map(Into::into),
        fork: false,
        at: None,
        aside: false,
        said: vec![],
        env: vec![],
        plugs: Default::default(),
        money: false,
    };
    let there = There {
        way: way(host),
        name: "Studio".into(),
        folder: "/home/me/work".into(),
        program: Some(pretend()),
    };
    start_at(kind, how, Spot::There(there)).await
}

fn say(s: &Session, text: &str) {
    s.tx.send(In::Send {
        id: "m1".into(),
        text: text.into(),
        files: vec![],
        when: When::AfterStep,
    })
    .unwrap();
}

async fn next(s: &mut Session) -> Out {
    timeout(Duration::from_secs(30), s.rx.recv())
        .await
        .expect("silent")
        .expect("closed")
}

/// Everything until the turn is over, and each step is answered.
async fn turn(s: &mut Session, allow: bool) -> Vec<Out> {
    let mut all = vec![];
    loop {
        let out = next(s).await;
        if let Out::Step { ask, step, .. } = &out {
            assert_eq!(step.file, None);
            let ask = ask.clone();
            s.tx.send(if allow {
                In::Allow { ask }
            } else {
                In::Deny {
                    ask,
                    why: "No.".into(),
                }
            })
            .unwrap();
        }
        let over = matches!(&out, Out::Gone { .. })
            || matches!(
                &out,
                Out::Body {
                    body: Body::TurnDone { .. } | Body::TurnFailed { .. },
                    ..
                }
            );
        all.push(out);
        if over {
            return all;
        }
    }
}

fn words(all: &[Out]) -> String {
    let one = |o: &Out| match o {
        Out::Body {
            body: Body::Agent { text, .. },
            ..
        } => Some(text.clone()),
        _ => None,
    };
    all.iter().filter_map(one).collect()
}

#[tokio::test]
async fn claude_there_asks_first_and_goes_on() {
    for (allow, resume, said) in [
        (true, None, "Done there."),
        (false, Some("s"), "Went on there."),
    ] {
        let mut s = begin(AgentKind::Claude, "studio", Setting::AskMe, resume)
            .await
            .unwrap();
        say(&s, "make a file");
        let all = turn(&mut s, allow).await;
        assert!(
            all.iter()
                .any(|o| matches!(o, Out::Step { step, .. } if step.title == "touch new.txt")),
            "{all:#?}"
        );
        assert!(
            all.iter()
                .any(|o| matches!(o, Out::Session { id } if id == "s"))
        );
        assert_eq!(words(&all), said);
        let ended = |o: &Out| matches!(o, Out::Body { body: Body::StepDone { ok, .. }, .. } if *ok == allow);
        assert!(all.iter().any(ended), "{all:#?}");
    }
}

#[tokio::test]
async fn a_connection_that_breaks_says_so() {
    let mut s = begin(AgentKind::Claude, "drops", Setting::AskMe, None)
        .await
        .unwrap();
    say(&s, "go");
    let why = loop {
        if let Out::Gone { problem } = next(&mut s).await {
            break problem.unwrap();
        }
    };
    assert!(
        why.text
            .contains("The connection with Claude Code on Studio was lost"),
        "{why:?}"
    );
    assert!(why.kind == ProblemKind::Other);
}

#[tokio::test]
async fn codex_there_works_and_never_pretends_to_ask() {
    assert!(
        begin(AgentKind::Codex, "studio", Setting::AskMe, None)
            .await
            .is_err()
    );
    let mut s = begin(AgentKind::Codex, "studio", Setting::Automatic, None)
        .await
        .unwrap();
    say(&s, "test it");
    let all = turn(&mut s, true).await;
    assert_eq!(words(&all), "Heard: test it");
    assert!(
        all.iter()
            .any(|o| matches!(o, Out::Read { id } if id == "m1"))
    );
    // The same chat goes on in a new process.
    say(&s, "again");
    assert_eq!(words(&turn(&mut s, true).await), "Went on: again");
}

fn less(s: &Session) {
    let setting = Some(Setting::Automatic);
    let set = In::Set {
        setting,
        model: None,
        effort: None,
    };
    s.tx.send(set).unwrap();
    s.tx.send(In::Stop).unwrap();
}

/// One process keeps what it may do until it ends. So less access is a Stop, and the chat goes on with less.
#[tokio::test]
async fn codex_there_stops_and_goes_on_with_less_access() {
    let mut s = begin(AgentKind::Codex, "busy", Setting::OnItsOwn, None)
        .await
        .unwrap();
    say(&s, "do it all");
    let step = |o: &Out| {
        matches!(
            o,
            Out::Body {
                body: Body::StepStarted { .. },
                ..
            }
        )
    };
    while !step(&next(&mut s).await) {}
    less(&s);
    let over = |o: &Out| {
        matches!(
            o,
            Out::Body {
                body: Body::TurnStopped { .. },
                ..
            }
        )
    };
    while !over(&next(&mut s).await) {}
    say(&s, "go on");
    let all = turn(&mut s, true).await;
    assert_eq!(words(&all), "--sandbox=workspace-write: go on");
}

/// The same while it's still on its way there: the new setting isn't lost with the message that doesn't go.
#[tokio::test]
async fn less_access_counts_before_codex_there_has_begun() {
    let mut s = begin(AgentKind::Codex, "slowly", Setting::OnItsOwn, None)
        .await
        .unwrap();
    say(&s, "do it all");
    tokio::time::sleep(Duration::from_millis(300)).await;
    less(&s);
    assert!(matches!(next(&mut s).await, Out::Dropped { id } if id == "m1"));
    say(&s, "go on");
    let all = turn(&mut s, true).await;
    assert_eq!(words(&all), "--sandbox=workspace-write: go on");
}

#[tokio::test]
async fn each_reason_is_told_in_words() {
    for (host, why) in [
        ("newkey", Why::NewKey),
        ("otherkey", Why::OtherKey),
        ("wantskey", Why::WantsKey),
        ("noname", Why::NoName),
        ("off", Why::NoAnswer),
        ("windows", Why::NoShell),
    ] {
        let (reason, problem) = look(&way(host), "Studio", Some(&pretend()))
            .await
            .unwrap_err();
        assert_eq!(reason, why, "{host}: {problem:?}");
        assert!(problem.text.contains("Studio"));
        let start = begin(AgentKind::Claude, host, Setting::AskMe, None).await;
        assert_eq!(start.err().unwrap().text, problem.text, "{host}");
    }
    for host in ["empty", "nofolder"] {
        let problem = begin(AgentKind::Claude, host, Setting::AskMe, None)
            .await
            .err()
            .unwrap();
        assert!(problem.text.contains("Studio"), "{problem:?}");
    }
}

#[tokio::test]
async fn it_sees_what_is_there() {
    let exe = pretend();
    let seen = look(&way("studio"), "Studio", Some(&exe)).await.unwrap();
    assert_eq!(
        (seen.system.as_str(), seen.home.as_str()),
        ("Linux", "/home/me")
    );
    assert_eq!(
        seen.agents,
        [
            (AgentKind::Claude, "2.1.350".into()),
            (AgentKind::Codex, "0.179.0".to_string())
        ]
    );
    assert!(
        look(&way("empty"), "Studio", Some(&exe))
            .await
            .unwrap()
            .agents
            .is_empty()
    );
    let (here, inside) = folders(&way("studio"), "Studio", Some(Path::new(&exe)), "~/work")
        .await
        .unwrap();
    assert_eq!(here, "/home/me/work");
    assert_eq!(inside, ["it's mine", "shop"]);
}
