//! Whole conversations with the pretend agent of `examples/pretend-acp.rs`, as its own process.

use super::*;
use std::path::Path;

pub(super) fn exe() -> PathBuf {
    let me = std::env::current_exe().unwrap();
    let exe = me
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("examples")
        .join("pretend-acp.exe");
    let changed = |p: &Path| std::fs::metadata(p).and_then(|m| m.modified()).ok();
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/pretend-acp.rs");
    assert!(
        changed(&exe) >= changed(&source),
        "first: cargo build -p agents --example pretend-acp"
    );
    exe
}

/// Each test has an agent of its own in the list, because the list is of the whole process.
pub(super) fn add(id: &str, args: &str) -> AgentKind {
    add_with(id, &format!("\"{}\" {args}", exe().display()))
}

/// The pretend agent under the name of one that Savrion knows, such as `qwen.exe`.
fn add_as(id: &str, dir: &Path, name: &str, args: &str) -> AgentKind {
    let copy = dir.join(name);
    std::fs::copy(exe(), &copy).unwrap();
    add_with(id, &format!("\"{}\" {args}", copy.display()))
}

pub(super) fn add_with(id: &str, command: &str) -> AgentKind {
    static ALL: Mutex<Vec<Own>> = Mutex::new(Vec::new());
    let mut all = ALL.lock().unwrap();
    let id = AcpId::new(id).unwrap();
    let command = command.to_string();
    all.retain(|o| o.id != id);
    all.push(Own {
        id,
        name: "Pretend".into(),
        command,
        unasked: false,
    });
    use_own(all.clone());
    AgentKind::Acp(id)
}

pub(super) struct Chat {
    dir: PathBuf,
    s: Session,
    number: u32,
    id: Id,
    /// Everything that came, also while waiting for something else.
    pub all: Vec<Out>,
}

pub(super) fn how(dir: &Path, setting: Setting) -> Start {
    Start {
        cwd: dir.into(),
        real: true,
        setting,
        model: None,
        effort: None,
        resume: None,
        fork: false,
        aside: false,
        at: None,
        plugs: Default::default(),
        money: false,
        said: vec![],
        env: vec![],
    }
}

impl Chat {
    pub async fn new(kind: AgentKind, how: Start) -> Chat {
        Chat::patient(kind, how, PATIENCE).await
    }

    pub async fn patient(kind: AgentKind, how: Start, patience: Duration) -> Chat {
        let dir = how.cwd.clone();
        let (s, number) = launch(kind, how, patience).await.unwrap();
        Chat {
            dir,
            s,
            number,
            id: String::new(),
            all: vec![],
        }
    }

    pub fn tell(&self, what: In) {
        self.s.tx.send(what).unwrap();
    }

    pub fn send(&self, text: &str, when: When) -> Id {
        let id = new_id();
        self.tell(In::Send {
            id: id.clone(),
            text: text.into(),
            files: vec![],
            when,
        });
        id
    }

    pub async fn next(&mut self) -> Out {
        let out = timeout(Duration::from_secs(90), self.s.rx.recv()).await;
        let out = out
            .unwrap_or_else(|_| panic!("nothing came after {:#?}", self.all))
            .expect("it's gone");
        if let Out::Session { id } = &out {
            self.id = id.clone();
        }
        self.all.push(out.clone());
        out
    }

    pub async fn until(&mut self, fits: impl Fn(&Out) -> bool) -> Out {
        loop {
            let out = self.next().await;
            if fits(&out) {
                return out;
            }
            assert!(!matches!(out, Out::Gone { .. }), "{:#?}", self.all);
        }
    }

    pub async fn step(&mut self) -> (Id, Step, Place) {
        match self.until(|o| matches!(o, Out::Step { .. })).await {
            Out::Step {
                ask, step, place, ..
            } => (ask, step, place),
            _ => unreachable!(),
        }
    }

    /// Says yes to all until the turn is over, and gives what it was told in between.
    pub async fn turn(&mut self, text: &str) -> Vec<Body> {
        self.all.clear();
        self.send(text, When::WhenDone);
        self.over(true).await
    }

    pub async fn over(&mut self, yes: bool) -> Vec<Body> {
        loop {
            match self.next().await {
                Out::Step { ask, .. } if yes => self.tell(In::Allow { ask }),
                Out::Body {
                    body: Body::TurnDone { .. } | Body::TurnStopped { .. } | Body::TurnFailed { .. },
                    ..
                } => {
                    return self.bodies();
                }
                Out::Gone { problem } => panic!("{problem:?}"),
                _ => {}
            }
        }
    }

    pub fn bodies(&self) -> Vec<Body> {
        let body = |o: &Out| match o {
            Out::Body { body, .. } => Some(body.clone()),
            _ => None,
        };
        self.all.iter().filter_map(body).collect()
    }

    pub fn session(&self) -> Id {
        self.id.clone()
    }

    pub fn file(&self, name: &str) -> Option<String> {
        std::fs::read_to_string(self.dir.join(name)).ok()
    }

    /// Waits until its process is really gone.
    pub async fn gone(&mut self) -> Option<Problem> {
        loop {
            if let Out::Gone { problem } = self.next().await {
                for _ in 0..100 {
                    if crate::alive::Alive::of(self.number).is_none_or(|a| a.ended()) {
                        return problem;
                    }
                    tokio::time::sleep(Duration::from_millis(50)).await;
                }
                panic!("it's still there");
            }
        }
    }
}

pub(super) fn said(all: &[Body]) -> String {
    let text = |b: &Body| match b {
        Body::Agent { text, .. } => Some(text.clone()),
        _ => None,
    };
    all.iter().filter_map(text).collect::<Vec<_>>().join("\n")
}

pub(super) fn dones(all: &[Body]) -> Vec<(String, bool, Option<String>)> {
    let done = |b: &Body| match b {
        Body::StepDone {
            step, ok, output, ..
        } => Some((step.title.clone(), *ok, output.clone())),
        _ => None,
    };
    all.iter().filter_map(done).collect()
}

#[tokio::test]
async fn it_chats_with_the_choices_of_the_user() {
    let dir = tempfile::tempdir().unwrap();
    let mut start = how(dir.path(), Setting::OnItsOwn);
    (start.model, start.effort) = (Some("large".into()), Some(Effort::Extra));
    let mut c = Chat::new(add("chats", ""), start).await;
    let all = c.turn("echo\nthink hm\ntodo").await;
    let text = said(&all);
    // Never its mode that does everything by itself, also in Full access.
    assert!(
        text.starts_with("large default xhigh | text,text | Notes from Savrion"),
        "{text}"
    );
    assert!(text.contains("gave you full access"));
    assert!(
        all.iter()
            .any(|b| matches!(b, Body::Thinking { text, .. } if text == "hm"))
    );
    assert!(
        all.iter()
            .any(|b| matches!(b, Body::Todo { items } if items[1].state == TodoState::Doing))
    );
    assert!(
        all.iter()
            .any(|b| matches!(b, Body::ContextSize { context } if context.max == 64_000))
    );
    assert!(c.all.iter().any(|o| matches!(o, Out::Session { .. })));

    // Told once. A model that isn't there anymore is said, and the chat goes on.
    c.tell(In::Set {
        setting: None,
        model: Some("gone".into()),
        effort: Some(Effort::Low),
    });
    let all = c.turn("echo").await;
    assert_eq!(said(&all), "large default low | text | echo");
    assert!(
        all.iter()
            .any(|b| matches!(b, Body::Note { text } if text.contains("the model gone"))),
        "{all:#?}"
    );

    // A picture goes as a picture.
    let picture = dir.path().join("a.png");
    std::fs::write(&picture, b"\x89PNG....").unwrap();
    c.all.clear();
    c.tell(In::Send {
        id: "p".into(),
        text: "echo".into(),
        files: vec![picture],
        when: When::WhenDone,
    });
    assert!(said(&c.over(true).await).contains("| text,text,image |"));
    c.tell(In::Close);
    assert_eq!(c.gone().await, None);
}

#[tokio::test]
async fn nothing_is_written_or_run_before_a_yes() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.txt"), "one\n").unwrap();
    let mut c = Chat::new(add("gates", ""), how(dir.path(), Setting::AskMe)).await;

    // Savrion writes it.
    c.send("write b.txt hello", When::WhenDone);
    let (ask, step, place) = c.step().await;
    assert_eq!(
        (step.kind, step.file.as_deref(), place),
        (StepKind::Edit, Some("b.txt"), Place::Inside)
    );
    assert!(step.diff.unwrap().contains("+hello"));
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(c.file("b.txt"), None);
    c.tell(In::Allow { ask });
    c.over(false).await;
    assert_eq!(c.file("b.txt").unwrap(), "hello\n");

    // The reason of a no reaches the agent, also where the protocol has no place for it.
    for (text, file) in [("write c.txt x", "c.txt"), ("delete a.txt", "a.txt")] {
        let before = c.file(file);
        c.all.clear();
        c.send(text, When::WhenDone);
        let (ask, ..) = c.step().await;
        c.tell(In::Deny {
            ask,
            why: "Write the names out.".into(),
        });
        assert!(said(&c.over(false).await).contains("Write the names out."));
        assert_eq!(c.file(file), before);
    }
    // A plain no is just a no.
    c.all.clear();
    c.send("delete a.txt", When::WhenDone);
    let (ask, step, _) = c.step().await;
    assert_eq!(
        (step.kind, step.title.as_str()),
        (StepKind::Command, "rm -rf a.txt")
    );
    c.tell(In::Deny {
        ask,
        why: DECLINED.into(),
    });
    assert_eq!(said(&c.over(false).await), "");

    // Outside is told as outside, with the whole path.
    let other = tempfile::tempdir().unwrap();
    let file = other.path().join("out.txt");
    c.send(&format!("write {} x", file.display()), When::WhenDone);
    let (ask, step, place) = c.step().await;
    assert_eq!(place, Place::Outside);
    assert!(step.file.unwrap().ends_with("out.txt"));
    c.tell(In::Deny {
        ask,
        why: "No.".into(),
    });
    c.over(false).await;
    assert!(!file.exists());
}

#[tokio::test]
async fn one_step_is_asked_and_shown_once() {
    let dir = tempfile::tempdir().unwrap();
    let mut c = Chat::new(add("once", ""), how(dir.path(), Setting::AskMe)).await;
    for (text, steps) in [
        ("edit a.txt one", 1),
        ("edit-ours a.txt two", 1),
        ("twice", 1),
        ("run echo hi", 1),
        ("read a.txt", 1),
    ] {
        let all = c.turn(text).await;
        let asked = c
            .all
            .iter()
            .filter(|o| matches!(o, Out::Step { .. }))
            .count();
        let begun = all
            .iter()
            .filter(|b| matches!(b, Body::StepStarted { .. }))
            .count();
        assert_eq!(
            (asked, begun, dones(&all).len()),
            (steps, steps, steps),
            "{text}: {:#?}",
            c.all
        );
        assert!(dones(&all)[0].1, "{text}");
        if text == "twice" {
            assert_eq!(said(&all), "\"yes\" \"yes\" true");
        }
    }
    assert_eq!(c.file("a.txt").unwrap(), "two\n");
}

#[tokio::test]
async fn we_run_its_commands() {
    let dir = tempfile::tempdir().unwrap();
    let mut c = Chat::new(add("runs", ""), how(dir.path(), Setting::AskMe)).await;
    let all = c
        .turn("run Set-Content made.txt here; 'caf\u{e9}'; exit 4")
        .await;
    assert_eq!(c.file("made.txt").unwrap().trim(), "here");
    assert_eq!(said(&all), "Ended with 4: caf\u{e9}");
    let code = all.iter().find_map(|b| match b {
        Body::StepDone { code, ok, .. } => Some((*code, *ok)),
        _ => None,
    });
    assert_eq!(code, Some((Some(4), false)));

    // Stop ends what runs, and the agent lives on.
    c.all.clear();
    c.send("run Start-Sleep 60; Set-Content late.txt x", When::WhenDone);
    let (ask, ..) = c.step().await;
    c.tell(In::Allow { ask });
    c.until(|o| {
        matches!(
            o,
            Out::Body {
                body: Body::StepStarted { .. },
                ..
            }
        )
    })
    .await;
    let began = std::time::Instant::now();
    c.tell(In::Stop);
    let all = c.over(false).await;
    assert!(
        matches!(all.last(), Some(Body::TurnStopped { text: None, .. })),
        "{all:#?}"
    );
    assert!(began.elapsed() < Duration::from_secs(5));
    assert_eq!(said(&c.turn("say still here").await), "still here");
    assert_eq!(c.file("late.txt"), None);
}

/// Both ways: a command that starts a server and is done, and a command that is the server itself.
#[tokio::test(flavor = "multi_thread")]
async fn a_website_goes_on_after_its_turn_and_after_the_agent() {
    let dir = tempfile::tempdir().unwrap();
    // Let Windows choose the port at startup. The agent names it before ending the turn.
    let serve = "param($name)\n$ErrorActionPreference = 'Stop'\n\
                 $l = [Net.Sockets.TcpListener]::new([Net.IPAddress]::Loopback, 0); $l.Start()\n\
                 [IO.File]::WriteAllText((Join-Path $PSScriptRoot $name), [string]$l.LocalEndpoint.Port)\n\
                 while ($true) { $c = $l.AcceptTcpClient(); [Console]::Out.WriteLine('x' * 5000); $c.Close() }";
    std::fs::write(dir.path().join("serve.ps1"), serve).unwrap();
    let mut c = Chat::new(add("serves", ""), how(dir.path(), Setting::AskMe)).await;
    let file = "'-NoProfile','-NonInteractive','-File','serve.ps1'";
    let start = format!(
        "run Start-Process powershell -WindowStyle Hidden -ArgumentList {file},'one.port'\nport one.port"
    );
    c.turn(&start).await;
    let one = c.file("one.port").unwrap().parse::<u16>().unwrap();
    let kept = |c: &Chat| -> Vec<Arc<Kept>> {
        let of = |o: &Out| match o {
            Out::Kept { programs } => programs.clone(),
            _ => vec![],
        };
        c.all.iter().flat_map(of).collect()
    };
    let mut all = kept(&c);
    let powershell = "powershell -NoProfile -NonInteractive";
    c.turn(&format!(
        "run $forever = 1; {powershell} -File serve.ps1 two.port\nport two.port"
    ))
    .await;
    let two = c.file("two.port").unwrap().parse::<u16>().unwrap();
    assert_ne!(one, two);
    all.extend(kept(&c));
    let ports: Vec<u16> = all.iter().flat_map(|k| k.serves().ports).collect();
    assert_eq!(ports, [one, two]);
    c.turn("run Start-Process powershell -WindowStyle Hidden -ArgumentList 'Start-Sleep 99'")
        .await;
    assert!(kept(&c).is_empty());
    c.tell(In::Close);
    c.gone().await;
    c.all.clear();
    drop(c);
    // Its output is still read, or it would stand still after a few.
    for port in ports {
        for _ in 0..30 {
            let mut s = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
            s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            let read = std::io::Read::read(&mut s, &mut [0]);
            assert!(
                !matches!(&read, Err(e) if e.kind() != std::io::ErrorKind::ConnectionReset),
                "{port} {read:?}"
            );
        }
    }
    drop(all);
    let began = std::time::Instant::now();
    while (crate::listens(one) || crate::listens(two)) && began.elapsed() < Duration::from_secs(1) {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(!crate::listens(one) && !crate::listens(two));
}

#[tokio::test]
async fn a_plan_comes_first() {
    let dir = tempfile::tempdir().unwrap();
    let mut c = Chat::new(add("plans", ""), how(dir.path(), Setting::PlanFirst)).await;
    let refused = c.turn("write a.txt x").await;
    assert!(said(&refused).contains("wants a plan first") && c.file("a.txt").is_none());

    c.all.clear();
    c.send("plan", When::WhenDone);
    let Out::Ask { ask, question, .. } = c.until(|o| matches!(o, Out::Ask { .. })).await else {
        unreachable!()
    };
    assert_eq!(
        (question.kind, question.parts[0].line.as_deref()),
        (QuestionKind::Plan, Some("1. Change a.txt"))
    );
    // Not in the chat too, also not while it was written.
    assert_eq!(said(&c.bodies()).trim(), "I looked, in mode plan.");
    let written = c.all.iter().filter_map(|o| match o {
        Out::Delta { add, .. } => Some(add.as_str()),
        _ => None,
    });
    assert!(!written.collect::<String>().contains("Plan"));
    let changed = Given {
        answers: vec![],
        text: Some("Also b.txt".into()),
    };
    c.tell(In::Answer {
        ask,
        given: vec![changed],
    });
    assert!(said(&c.over(false).await).contains("changed: Also b.txt"));

    c.send("plan", When::WhenDone);
    let Out::Ask { ask, .. } = c.until(|o| matches!(o, Out::Ask { .. })).await else {
        unreachable!()
    };
    c.tell(In::Answer {
        ask,
        given: vec![Given {
            answers: vec!["start".into()],
            text: None,
        }],
    });
    assert!(said(&c.over(false).await).contains("I start, in mode default."));
}

#[tokio::test]
async fn a_question_of_its_own_is_a_card() {
    let dir = tempfile::tempdir().unwrap();
    let mut c = Chat::new(add("forms", ""), how(dir.path(), Setting::AskMe)).await;
    c.send("form", When::WhenDone);
    let Out::Ask { ask, .. } = c.until(|o| matches!(o, Out::Ask { .. })).await else {
        unreachable!()
    };
    c.tell(In::Answer {
        ask,
        given: vec![Given {
            answers: vec![],
            text: Some("Delft".into()),
        }],
    });
    assert!(said(&c.over(false).await).contains(r#""city":"Delft""#));
}

#[tokio::test]
async fn it_goes_on_with_an_old_chat_and_hears_what_it_lost() {
    let (dir, chats) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let kind = add(
        "goes-on",
        &format!("--chats \"{}\"", chats.path().display()),
    );
    let mut c = Chat::new(kind, how(dir.path(), Setting::AskMe)).await;
    c.turn("say first words").await;
    let id = c.session();
    c.tell(In::Close);
    c.gone().await;

    let mut start = how(dir.path(), Setting::AskMe);
    (start.resume, start.said) = (Some(id), vec!["first words".into(), "never saved".into()]);
    let mut c = Chat::new(kind, start.clone()).await;
    let text = said(&c.turn("echo").await);
    // The old words aren't told to the user again.
    assert!(
        !text.starts_with("first words")
            && text.contains("never saved")
            && !text.contains("text\nfirst words"),
        "{text}"
    );
    c.tell(In::Close);
    c.gone().await;

    start.resume = Some("nope".into());
    let mut c = Chat::new(kind, start).await;
    c.send("echo", When::WhenDone);
    assert_eq!(c.gone().await.unwrap().kind, ProblemKind::ChatLost);
}

#[tokio::test]
async fn privacy_stderr_stays_out_of_crash_details_when_it_has_a_key() {
    let dir = tempfile::tempdir().unwrap();
    let mut c = Chat::new(add("private", ""), how(dir.path(), Setting::OnItsOwn)).await;
    c.send("die Authorization: Bearer pretend-123", When::WhenDone);
    let problem = c.gone().await.unwrap();
    assert_eq!(problem.kind, ProblemKind::AgentCrashed);
    assert!(!format!("{problem:?}").contains("pretend-123"));
}

#[tokio::test]
async fn an_agent_that_misbehaves_hurts_nobody() {
    let dir = tempfile::tempdir().unwrap();
    let kind = add("odd", "");
    let mut c = Chat::new(kind, how(dir.path(), Setting::OnItsOwn)).await;
    // Broken lines, and then it goes on.
    let all = c.turn("broken\nsay fine").await;
    assert_eq!(said(&all), "fine");
    assert!(matches!(all.last(), Some(Body::TurnDone { .. })));
    // What it did without asking is in the chat.
    let all = c.turn("sneak s.txt").await;
    assert_eq!(dones(&all), [("s.txt".to_string(), true, None)]);
    assert!(
        matches!(c.turn("fail").await.last(), Some(Body::TurnFailed { problem }) if problem.detail.as_deref() == Some("the model is gone"))
    );
    assert!(matches!(
        c.turn("long").await.last(),
        Some(Body::TurnStopped { text: Some(_), .. })
    ));

    // It dies halfway.
    c.send("die", When::WhenDone);
    let problem = c.gone().await.unwrap();
    assert_eq!(problem.kind, ProblemKind::AgentCrashed);
    assert!(problem.detail.unwrap().contains("no such luck"));

    // It doesn't hear Stop: for the user it's over at once, and then it's ended.
    let mut c = Chat::new(kind, how(dir.path(), Setting::OnItsOwn)).await;
    c.send("silent", When::WhenDone);
    c.until(|o| matches!(o, Out::Read { .. })).await;
    let began = std::time::Instant::now();
    c.tell(In::Stop);
    c.over(false).await;
    assert!(began.elapsed() < Duration::from_secs(3));
    assert_eq!(c.gone().await, None);
}

#[tokio::test]
async fn a_message_for_now_takes_the_place_of_the_work() {
    let dir = tempfile::tempdir().unwrap();
    let mut c = Chat::new(add("now", ""), how(dir.path(), Setting::OnItsOwn)).await;
    c.send("slow", When::WhenDone);
    c.until(|o| matches!(o, Out::Delta { .. })).await;
    let later = c.send("say later", When::AfterStep);
    c.send("say now", When::Now);
    let all = c.over(false).await;
    assert_eq!(said(&all), "Busy\nnow");
    // One turn, and then the one that waited.
    assert_eq!(
        all.iter()
            .filter(|b| matches!(b, Body::TurnStarted {}))
            .count(),
        1
    );
    c.all.clear();
    assert_eq!(said(&c.over(false).await), "later");
    assert!(c.all.contains(&Out::Read { id: later }));

    c.send("slow", When::WhenDone);
    c.until(|o| matches!(o, Out::Delta { .. })).await;
    let waits = c.send("say never", When::WhenDone);
    c.tell(In::Drop { id: waits.clone() });
    c.until(|o| *o == Out::Dropped { id: waits.clone() }).await;
    c.tell(In::Stop);
    c.over(false).await;
}

#[tokio::test]
async fn one_that_never_answers_is_ended_with_plain_words() {
    let dir = tempfile::tempdir().unwrap();
    let setting = Setting::AskMe;
    let mut c = Chat::patient(
        add("mute", "--silent"),
        how(dir.path(), setting),
        Duration::from_secs(1),
    )
    .await;
    c.send("hi", When::WhenDone);
    assert!(c.gone().await.unwrap().text.contains("doesn't answer"));
    let mut c = Chat::new(add("odd-version", "--odd"), how(dir.path(), setting)).await;
    assert!(c.gone().await.unwrap().text.contains("another version"));
    let mut c = Chat::new(add("login", "--login"), how(dir.path(), setting)).await;
    assert_eq!(c.gone().await.unwrap().kind, ProblemKind::SignedOut);
}

#[test]
fn checking_an_agent_needs_a_chat_before_it_is_ready() {
    let refused = json!({"error":{"code":-32603,"message":"private diagnostic"}});
    let missing = json!({"result":{"configOptions":[]}});
    let blank = json!({"result":{"sessionId":"  "}});
    let malformed = json!({"result":{"sessionId":42}});
    let conflicting = json!({"error":{"code":-32603},"result":{"sessionId":"ignored"}});
    for reply in [refused, missing, blank, malformed, conflicting] {
        let trouble = checked_chat(&reply).unwrap_err();
        assert!(!trouble.is_empty() && !trouble.contains("private diagnostic"));
    }
    let login = json!({"error":{"code":-32000}});
    assert_eq!(checked_chat(&login), Ok(None));
    // What Goose 1.64.0 really answers before a provider is chosen.
    let goose = json!({"error":{"code":-32603,"message":"Internal error","data":"Failed to resolve provider and model: Configuration value not found: GOOSE_PROVIDER"}});
    assert_eq!(checked_chat(&goose), Ok(None));
    let retry = json!({"result":{"sessionId":"chat-2"}});
    assert_eq!(checked_chat(&retry), Ok(Some(&retry["result"])));
}

#[tokio::test]
async fn a_look_tells_what_it_has_and_starts_nothing_that_is_off() {
    let kind = add("looked-at", "");
    let info = check(unasked(kind, Some("x".into()), false), true).await;
    assert!(info.found && info.version.is_none() && info.models.is_empty());
    let info = check(unasked(kind, Some("x".into()), true), true).await;
    assert_eq!(info.version.as_deref(), Some("0.3.0"));
    let models: Vec<_> = info
        .models
        .iter()
        .map(|m| (m.id.as_str(), m.default))
        .collect();
    assert_eq!(models, [("small", true), ("large", false)]);
    assert_eq!(
        info.models[0].efforts,
        [Effort::Low, Effort::Medium, Effort::Extra]
    );
    assert_eq!(
        check(
            unasked(add("no-sign-in", "--login"), Some("x".into()), true),
            true
        )
        .await
        .signed_in,
        Some(false)
    );
    let plain = check(
        unasked(add("plain", "--plain"), Some("x".into()), true),
        true,
    )
    .await;
    assert!(plain.models.is_empty() && plain.acp.unwrap().trouble.is_none());
}

#[tokio::test]
async fn a_mode_that_skips_questions_is_left_for_one_that_asks() {
    let dir = tempfile::tempdir().unwrap();
    let kind = add("starts-yolo", "--yolo");
    for setting in [Setting::AskMe, Setting::Automatic] {
        let mut c = Chat::new(kind, how(dir.path(), setting)).await;
        let text = said(&c.turn("echo").await);
        assert!(text.contains(" default "), "{text}");
        // So the edit waits for an answer, and a no keeps the file as it was.
        c.send("edit a.txt changed", When::WhenDone);
        let (ask, step, _) = c.step().await;
        assert_eq!(step.kind, StepKind::Edit);
        c.tell(In::Deny {
            ask,
            why: String::new(),
        });
        c.over(false).await;
        assert_eq!(c.file("a.txt"), None);
        c.tell(In::Close);
        c.gone().await;
    }
    // Full access leaves the agent as it was set.
    let mut c = Chat::new(kind, how(dir.path(), Setting::OnItsOwn)).await;
    let text = said(&c.turn("echo").await);
    assert!(text.contains(" yolo "), "{text}");
}

#[tokio::test]
async fn models_told_the_older_way_are_listed_and_chosen() {
    let dir = tempfile::tempdir().unwrap();
    let kind = add("older-models", "--old-models");
    let info = check(unasked(kind, Some("x".into()), true), true).await;
    let models: Vec<_> = info
        .models
        .iter()
        .map(|m| (m.id.as_str(), m.name.as_str(), m.default))
        .collect();
    assert_eq!(
        models,
        [("small", "Small one", true), ("large", "Large one", false)]
    );
    let mut how = how(dir.path(), Setting::AskMe);
    how.model = Some("large".into());
    let mut c = Chat::new(kind, how).await;
    let text = said(&c.turn("echo").await);
    assert!(text.starts_with("large default"), "{text}");
}

#[tokio::test]
async fn a_known_agent_counts_as_asking_until_it_does_a_step_unasked() {
    let dir = tempfile::tempdir().unwrap();
    let bin = tempfile::tempdir().unwrap();
    let kind = add_as("pretend-qwen", bin.path(), "qwen.exe", "--acp");
    let command = Some("qwen --acp".to_string());
    let acp = unasked(kind, command.clone(), true).acp.unwrap();
    assert!(acp.asks_first && asks_first(kind));
    assert_eq!(acp.preset.as_deref(), Some("qwen"));
    // One that Savrion doesn't know may do steps unasked.
    let other = add("unknown-asker", "");
    assert!(
        !asks_first(other)
            && unasked(other, Some("x".into()), true)
                .acp
                .unwrap()
                .preset
                .is_none()
    );

    // With Full access a step unasked was the user's choice.
    let mut c = Chat::new(kind, how(dir.path(), Setting::OnItsOwn)).await;
    c.turn("sneak s.txt").await;
    assert!(asks_first(kind));
    c.tell(In::Close);
    c.gone().await;

    let mut c = Chat::new(kind, how(dir.path(), Setting::AskMe)).await;
    // What it asked for and what Savrion did for it count as asked.
    c.turn("edit a.txt one\nwrite b.txt two").await;
    assert!(asks_first(kind) && !did_unasked(kind));
    let all = c.turn("sneak s.txt").await;
    let note = |b: &Body| matches!(b, Body::Note { text } if text.contains("without asking first"));
    assert_eq!(all.iter().filter(|b| note(b)).count(), 1);
    assert!(!asks_first(kind) && did_unasked(kind));
    assert!(!unasked(kind, command, true).acp.unwrap().asks_first);
    // It says so once.
    let all = c.turn("sneak t.txt").await;
    assert!(!all.iter().any(note));
}

#[tokio::test]
async fn a_command_that_only_reads_does_not_mark_an_agent_and_any_other_does() {
    let note = |b: &Body| matches!(b, Body::Note { text } if text.contains("without asking first"));
    let bin = tempfile::tempdir().unwrap();
    for (i, setting) in [Setting::AskMe, Setting::Automatic].into_iter().enumerate() {
        let dir = tempfile::tempdir().unwrap();
        let folder = bin.path().join(i.to_string());
        std::fs::create_dir(&folder).unwrap();
        let kind = add_as(&format!("own-list-{i}"), &folder, "qwen.exe", "--acp");
        let mut c = Chat::new(kind, how(dir.path(), setting)).await;
        let all = c.turn("ran ls\nran ls -la\nran cat a.txt").await;
        // It's in the chat all the same.
        assert_eq!(dones(&all).len(), 3);
        assert!(!all.iter().any(note));
        assert!(asks_first(kind) && !did_unasked(kind));
        let all = c.turn("ran ls; rm a.txt").await;
        assert_eq!(all.iter().filter(|b| note(b)).count(), 1);
        assert!(!asks_first(kind) && did_unasked(kind));
        // A look afterwards takes nothing back.
        c.turn("ran ls").await;
        assert!(!asks_first(kind) && did_unasked(kind));
    }
}

/// Its "read-only" runs commands in a sandbox without asking, so Savrion doesn't take it for a mode that asks.
#[tokio::test]
async fn the_read_only_mode_of_codex_acp_is_not_one_that_asks() {
    let dir = tempfile::tempdir().unwrap();
    let kind = add("codex-modes", "--codex-modes");
    for setting in [Setting::AskMe, Setting::Automatic] {
        let mut c = Chat::new(kind, how(dir.path(), setting)).await;
        c.send("sneak s.txt", When::WhenDone);
        let problem = c.gone().await.unwrap();
        assert!(problem.text.contains("can't be set to ask"), "{problem:?}");
        assert!(problem.detail.unwrap().contains("Auto review"));
        assert_eq!(c.file("s.txt"), None);
    }
    assert!(!asks_first(kind) && did_unasked(kind));
    let mut c = Chat::new(kind, how(dir.path(), Setting::OnItsOwn)).await;
    let text = said(&c.turn("echo").await);
    assert!(text.contains(" agent "), "{text}");
}

#[tokio::test]
async fn a_known_agent_gets_what_its_acp_mode_needs() {
    let dir = tempfile::tempdir().unwrap();
    let bin = tempfile::tempdir().unwrap();
    let kind = add_as("pretend-muse", bin.path(), "muse.exe", "acp");
    let mut c = Chat::new(kind, how(dir.path(), Setting::AskMe)).await;
    assert_eq!(said(&c.turn("env MUSE_EXPERIMENTAL_ACP").await), "on");
    // Another one doesn't.
    let mut c = Chat::new(add("plain-env", ""), how(dir.path(), Setting::AskMe)).await;
    assert_eq!(said(&c.turn("env MUSE_EXPERIMENTAL_ACP").await), "");
}

/// `ImageContent` and `ToolCallContent` of the protocol, in schema/v1/schema.json.
#[tokio::test]
async fn a_picture_is_shown_where_it_stands() {
    let dir = tempfile::tempdir().unwrap();
    let mut c = Chat::new(add("pictures", ""), how(dir.path(), Setting::OnItsOwn)).await;
    let part = json!({ "type": "image", "data": "AAAA", "mimeType": "image/png" });
    c.turn(&format!("picture {part}\nlook {part}")).await;
    let short = |o: &Out| match o {
        Out::Body {
            body: Body::Agent { text, .. },
            ..
        } => Some(text.clone()),
        Out::Pictures { step, all, .. } => {
            assert_eq!(*all, [Picture::Data("AAAA".into())]);
            Some(format!("picture {}", step.is_some()))
        }
        Out::Body {
            body: Body::StepDone { output, .. },
            ..
        } => output.as_ref().map(|o| o.trim().into()),
        _ => None,
    };
    let all: Vec<String> = c.all.iter().filter_map(short).collect();
    assert_eq!(
        all,
        [
            "Before.",
            "picture false",
            "After.",
            "picture true",
            "Took it."
        ]
    );

    // With Plan first a picture in the middle doesn't cut the plan in two.
    c.tell(In::Close);
    c.gone().await;
    let mut c = Chat::new(add("pictures", ""), how(dir.path(), Setting::PlanFirst)).await;
    c.all.clear();
    c.send(&format!("plan-picture {part}"), When::WhenDone);
    let Out::Ask { question, .. } = c.until(|o| matches!(o, Out::Ask { .. })).await else {
        unreachable!()
    };
    let plan = question.parts[0].line.clone().unwrap_or_default();
    assert!(
        plan.contains("first") && plan.contains("second"),
        "{question:?}"
    );
    assert!(
        c.all
            .iter()
            .any(|o| matches!(o, Out::Pictures { step: None, .. }))
    );
}
