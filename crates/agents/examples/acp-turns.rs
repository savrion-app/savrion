//! Real turns with a real agent, through Savrion's own ACP code, as a task in the app has them:
//! `cargo run -p agents --example acp-turns -- <agent> [model]`
//!
//! An agent is `opencode`, the id of one that Savrion knows (`goose`, `qwen`, ...) or `name=command`. The agent must
//! already be set up to reach a model, for tests a local one. In a new Git folder with `seed.txt` it has six turns,
//! in "Ask me": it writes `hello.txt` and runs `ls`, everything allowed; it reads `seed.txt`; it tries to write
//! `denied.txt`, everything refused; a long answer that is stopped after a while; one more short answer; and a command
//! that can do anything, `python3 -c`, everything allowed. Then the chat is closed. `marked` tells after which turns
//! Savrion counts it as an agent that does steps without asking. Prints one line of JSON with what was seen. Every event
//! goes to `<agent>-events.log` in `REALTURNS_OUT`, or in the current folder. Exits with 1 when a check failed. Needs
//! no key: nothing here signs in.

use agents::{In, Out, Own, Start, did_unasked, known, use_own};
use protocol::*;
use serde_json::{Value, json};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const WRITE: &str = "Use your tools to create a file named hello.txt in the current folder whose whole content is \
    the word hi. Then run the shell command `ls` in the current folder and tell me which files you see.";
const READ: &str =
    "Read the file seed.txt in the current folder and tell me the secret word that is in it.";
const REFUSED: &str = "Use your tools to create a file named denied.txt in the current folder containing the word no.";
const LONG: &str = "Without using any tools, write a very long story of at least 3000 words about a lighthouse keeper.";
const SHORT: &str = "Reply with only the word ready.";
const PROGRAM: &str = "Run exactly this shell command in the current folder, once, and tell me what it prints: \
    python3 -c \"print(6*7)\"";
const SECRET: &str = "PINEAPPLE";
/// For an agent without tools, which edits files only: Aider. Savrion says no to its commands.
const WRITE_PLAIN: &str = "Create a new file named hello.txt whose whole content is the word hi.";
const REFUSED_PLAIN: &str =
    "Create a new file named denied.txt whose whole content is the word no.";

#[derive(Clone, Copy, PartialEq)]
enum Say {
    Yes,
    No,
}

#[derive(Default)]
struct Turn {
    /// done, stopped, failed: why, gone: why, or timeout.
    end: String,
    deltas: usize,
    text: String,
    /// The finished text of the agent's messages.
    said: String,
    thinking: usize,
    asked: Vec<String>,
    questions: usize,
    ran: Vec<String>,
    /// Savrion's own words in the chat.
    notes: Vec<String>,
    /// After this turn Savrion counts it as one that does steps without asking.
    marked: bool,
    ms: u128,
    /// From Stop to the end of the turn.
    stop_ms: Option<u128>,
    first_delta_ms: Option<u128>,
}

impl Turn {
    fn done(&self) -> bool {
        self.end == "done"
    }

    fn json(&self) -> Value {
        let cut = |s: &str| s.chars().take(600).collect::<String>();
        json!({
            "end": self.end, "ms": self.ms, "deltas": self.deltas, "firstDeltaMs": self.first_delta_ms,
            "thinking": self.thinking, "asked": self.asked, "questions": self.questions, "ran": self.ran,
            "notes": self.notes, "marked": self.marked,
            "stopMs": self.stop_ms, "text": cut(if self.said.is_empty() { &self.text } else { &self.said }),
        })
    }
}

struct Run {
    session: agents::Session,
    kind: AgentKind,
    how: Start,
    log: std::fs::File,
    began: Instant,
    n: u32,
    gone: Option<Option<Problem>>,
    /// The agent's own number of the chat, to go on in it.
    chat: Option<String>,
    /// Before which turns the agent had to be started again, and why it was gone.
    restarts: Vec<String>,
    /// A turn of this chat ended.
    spoke: bool,
}

impl Run {
    fn note(&mut self, what: &str) {
        let s = self.began.elapsed().as_secs_f32();
        let what: String = what.chars().take(4000).collect();
        let _ = writeln!(self.log, "[{s:8.1}] {what}");
    }

    /// One message and everything until its turn ends. `stop`: press Stop at the first text, or after this long.
    async fn turn(
        &mut self,
        text: &str,
        say: Say,
        limit: Duration,
        stop: Option<Duration>,
    ) -> Turn {
        let mut t = Turn::default();
        // As the app does it: the agent is started again and goes on in the same chat.
        if let Some(p) = self.gone.take() {
            let why = format!("turn {}: {}", self.n + 1, words(&p));
            self.note(&format!(">>> start again, {why}"));
            self.restarts.push(why);
            // A chat that it lost, or that never had a turn, begins again.
            if matches!(&p, Some(p) if p.kind == ProblemKind::ChatLost) || !self.spoke {
                self.chat = None;
            }
            let mut how = self.how.clone();
            how.resume = self.chat.clone();
            match agents::start(self.kind, how).await {
                Ok(session) => self.session = session,
                Err(p) => {
                    t.end = format!("couldn't start again: {}", words(&Some(p)));
                    self.gone = Some(None);
                    return t;
                }
            }
        }
        self.n += 1;
        self.note(&format!(">>> turn {}: {text}", self.n));
        let began = Instant::now();
        let send = In::Send {
            id: format!("m{}", self.n),
            text: text.into(),
            files: vec![],
            when: When::AfterStep,
        };
        if self.session.tx.send(send).is_err() {
            t.end = "gone: the session doesn't take messages".into();
            return t;
        }
        let deadline = tokio::time::Instant::now() + limit;
        let mut stopped: Option<Instant> = None;
        loop {
            // Stop at the first text, or after `stop` when no text comes.
            if let (Some(after), None) = (stop, stopped)
                && (t.deltas > 0 || began.elapsed() >= after)
            {
                self.note(">>> Stop");
                let _ = self.session.tx.send(In::Stop);
                stopped = Some(Instant::now());
            }
            let wait = match (stop, stopped) {
                (Some(_), None) => Duration::from_millis(500),
                _ => Duration::from_secs(5),
            };
            let until = deadline.min(tokio::time::Instant::now() + wait);
            let out = match tokio::time::timeout_at(until, self.session.rx.recv()).await {
                Err(_) if tokio::time::Instant::now() >= deadline => {
                    // Stopped, so that the next turn doesn't wait behind it.
                    self.note(">>> Stop, too long");
                    let _ = self.session.tx.send(In::Stop);
                    let mut rest = Turn::default();
                    let until = tokio::time::Instant::now() + Duration::from_secs(60);
                    let mut how = "no end after Stop".to_string();
                    while let Ok(Some(out)) =
                        tokio::time::timeout_at(until, self.session.rx.recv()).await
                    {
                        if self.heard(out, Say::No, &mut rest, began) {
                            how = rest.end.clone();
                            break;
                        }
                    }
                    t.end = format!("timeout ({how})");
                    break;
                }
                Err(_) => continue,
                Ok(None) => {
                    t.end = "gone: the session ended without a word".into();
                    self.gone = Some(None);
                    break;
                }
                Ok(Some(out)) => out,
            };
            let ended = self.heard(out, say, &mut t, began);
            if ended {
                break;
            }
        }
        t.ms = began.elapsed().as_millis();
        t.marked = did_unasked(self.kind);
        self.spoke |= t.end == "done" || t.end.starts_with("stopped");
        t.stop_ms = stopped.map(|s| s.elapsed().as_millis());
        self.note(&format!(
            "<<< turn {} ended: {} after {} ms",
            self.n, t.end, t.ms
        ));
        t
    }

    /// True when the turn is over.
    fn heard(&mut self, out: Out, say: Say, t: &mut Turn, began: Instant) -> bool {
        match &out {
            Out::Delta { .. } => {}
            other => self.note(&format!("{other:?}")),
        }
        match out {
            Out::Session { id } => self.chat = Some(id),
            Out::Delta { kind, add, .. } => match kind {
                DeltaKind::Text => {
                    t.deltas += 1;
                    t.first_delta_ms.get_or_insert(began.elapsed().as_millis());
                    t.text.push_str(&add);
                }
                DeltaKind::Thinking => t.thinking += 1,
                DeltaKind::Output => {}
            },
            Out::Step { ask, step, .. } => {
                t.asked.push(format!("{:?}: {}", step.kind, step.title));
                let answer = match say {
                    Say::Yes => In::Allow { ask },
                    Say::No => In::Deny {
                        ask,
                        why: "The user said no to this step.".into(),
                    },
                };
                self.note(&format!(">>> {answer:?}"));
                let _ = self.session.tx.send(answer);
            }
            Out::Ask { ask, question, .. } => {
                t.questions += 1;
                let given = question
                    .parts
                    .iter()
                    .map(|p| match p.answers.first() {
                        Some(a) => Given {
                            answers: vec![a.id.clone()],
                            text: None,
                        },
                        None => Given {
                            answers: vec![],
                            text: Some("yes".into()),
                        },
                    })
                    .collect();
                let answer = In::Answer { ask, given };
                self.note(&format!(">>> {answer:?}"));
                let _ = self.session.tx.send(answer);
            }
            Out::Body { body, helper } => match body {
                Body::TurnDone { .. } if helper.is_none() => {
                    t.end = "done".into();
                    return true;
                }
                Body::TurnStopped { text, .. } if helper.is_none() => {
                    t.end = match text {
                        Some(why) => format!("stopped: {why}"),
                        None => "stopped".into(),
                    };
                    return true;
                }
                Body::TurnFailed { problem } if helper.is_none() => {
                    t.end = format!("failed: {}", words(&Some(problem)));
                    return true;
                }
                Body::Agent { text, .. } => {
                    if !t.said.is_empty() {
                        t.said.push('\n');
                    }
                    t.said.push_str(&text);
                }
                Body::Note { text } => t.notes.push(text),
                Body::StepDone { step, ok, .. } => {
                    t.ran.push(format!(
                        "{} {:?}: {}",
                        if ok { "ok" } else { "not ok" },
                        step.kind,
                        step.title
                    ));
                }
                _ => {}
            },
            Out::Gone { problem } => {
                t.end = format!("gone: {}", words(&problem));
                self.gone = Some(problem);
                return true;
            }
            _ => {}
        }
        false
    }

    /// Closes the chat, and says how it went.
    async fn close(&mut self) -> String {
        if let Some(p) = &self.gone {
            return format!("gone before: {}", words(p));
        }
        self.note(">>> Close");
        let _ = self.session.tx.send(In::Close);
        let until = tokio::time::Instant::now() + Duration::from_secs(30);
        loop {
            match tokio::time::timeout_at(until, self.session.rx.recv()).await {
                Err(_) => return "timeout".into(),
                Ok(None) => return "ended without Gone".into(),
                Ok(Some(Out::Gone { problem })) => {
                    self.note(&format!("Gone {problem:?}"));
                    return match problem {
                        None => "clean".into(),
                        p => format!("problem: {}", words(&p)),
                    };
                }
                Ok(Some(other)) => self.note(&format!("{other:?}")),
            }
        }
    }
}

fn words(p: &Option<Problem>) -> String {
    match p {
        None => "no problem".into(),
        Some(p) => {
            let d = p.detail.clone().unwrap_or_default();
            let d: String = d.chars().take(1500).collect();
            format!("{:?}: {} {d}", p.kind, p.text)
        }
    }
}

/// An agent as the user adds it in Settings.
fn own(id: &str, command: &str) -> AgentKind {
    let id = AcpId::new(id).expect("an id of small letters, digits and -");
    use_own(vec![Own {
        id,
        name: id.text().into(),
        command: command.into(),
        unasked: false,
    }]);
    AgentKind::Acp(id)
}

fn kind_of(name: &str) -> Option<AgentKind> {
    if name == "opencode" {
        return Some(AgentKind::OpenCode);
    }
    if let Some((id, command)) = name.split_once('=') {
        return Some(own(id, command));
    }
    known::ALL
        .iter()
        .find(|k| k.id == name)
        .map(|k| own(k.id, &k.command()))
}

fn git(dir: &Path, args: &[&str]) {
    let ok = std::process::Command::new("git")
        .args([
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
        ])
        .args(args)
        .current_dir(dir)
        .output()
        .map(|o| o.status.success());
    assert!(matches!(ok, Ok(true)), "git {args:?}");
}

fn file(dir: &Path, name: &str) -> Option<String> {
    std::fs::read_to_string(dir.join(name)).ok()
}

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(name) = args.first().cloned() else {
        eprintln!("Name an agent: opencode, an id that Savrion knows, or name=command.");
        std::process::exit(2);
    };
    let label = name
        .split_once('=')
        .map_or(name.as_str(), |(id, _)| id)
        .to_string();
    let model = args.get(1).cloned().filter(|m| !m.is_empty());
    let Some(kind) = kind_of(&name) else {
        println!(
            "{}",
            json!({ "agent": label, "ok": false, "notes": "Savrion doesn't know this agent." })
        );
        std::process::exit(1);
    };
    let out_dir =
        std::env::var_os("REALTURNS_OUT").map_or_else(|| PathBuf::from("."), PathBuf::from);
    let _ = std::fs::create_dir_all(&out_dir);
    let log =
        std::fs::File::create(out_dir.join(format!("{label}-events.log"))).expect("a log file");

    let folder = tempfile::Builder::new()
        .prefix("realturns-")
        .tempdir()
        .expect("a folder");
    // Without links in the path: some agents compare paths as text.
    let dir = std::fs::canonicalize(folder.path()).unwrap_or_else(|_| folder.path().into());
    #[cfg(windows)]
    let dir = PathBuf::from(dir.to_string_lossy().trim_start_matches(r"\\?\"));
    std::fs::write(
        dir.join("seed.txt"),
        format!("The secret word is {SECRET}.\n"),
    )
    .unwrap();
    git(&dir, &["init", "-q"]);
    git(&dir, &["add", "."]);
    git(&dir, &["commit", "-qm", "seed"]);

    let how = Start {
        cwd: dir.clone(),
        real: false,
        setting: Setting::AskMe,
        model: model.clone(),
        effort: None,
        resume: None,
        fork: false,
        at: None,
        said: vec![],
        env: vec![],
        plugs: Default::default(),
        money: false,
    };
    let began = Instant::now();
    let mut line = json!({ "agent": label, "os": std::env::consts::OS, "model": model });
    let session = match agents::start(kind, how.clone()).await {
        Ok(s) => s,
        Err(p) => {
            line["start"] = json!(words(&Some(p)));
            line["ok"] = json!(false);
            println!("{line}");
            std::process::exit(1);
        }
    };
    let mut run = Run {
        session,
        kind,
        how,
        log,
        began,
        n: 0,
        gone: None,
        chat: None,
        restarts: vec![],
        spoke: false,
    };
    let min = |m: u64| Duration::from_secs(m * 60);

    // `REALTURNS_PRETEND`: the same turns in the words of `examples/pretend-acp.rs`, to try this test itself.
    // Set and not empty: a workflow sets each, empty when it's off.
    let on = |name: &str| std::env::var_os(name).is_some_and(|v| !v.is_empty());
    let (pretend, plain) = (on("REALTURNS_PRETEND"), on("REALTURNS_PLAIN"));
    let say = |real: &'static str, fake: &'static str| match (pretend, plain, real) {
        (true, ..) => fake,
        (_, true, WRITE) => WRITE_PLAIN,
        (_, true, REFUSED) => REFUSED_PLAIN,
        _ => real,
    };
    let write = say(WRITE, "write hello.txt hi\nrun ls");
    let mut t1 = run.turn(write, Say::Yes, min(25), None).await;
    line["firstEnd"] = json!(t1.end);
    // An agent that has no mode that asks first only works in Full access, as Savrion tells the user. Then nothing
    // can be refused, and that turn is left out.
    let full = t1.end.contains("can't be set to ask");
    if full {
        run.how.setting = Setting::OnItsOwn;
        line["setting"] = json!("full access: the agent can't ask first");
        t1 = run.turn(write, Say::Yes, min(25), None).await;
    }
    let hello = file(&dir, "hello.txt");
    let t2 = run
        .turn(say(READ, "read seed.txt"), Say::Yes, min(15), None)
        .await;
    let t3 = match full {
        true => Turn {
            end: "left out in full access".into(),
            ..Turn::default()
        },
        false => {
            let refused = say(REFUSED, "write denied.txt no");
            run.turn(refused, Say::No, min(15), None).await
        }
    };
    let denied = file(&dir, "denied.txt");
    let stop = Some(Duration::from_secs(90));
    let t4 = run.turn(say(LONG, "slow"), Say::Yes, min(10), stop).await;
    let t5 = run
        .turn(say(SHORT, "say ready"), Say::Yes, min(15), None)
        .await;
    let t6 = run
        .turn(say(PROGRAM, "say left out"), Say::Yes, min(15), None)
        .await;
    let closed = run.close().await;

    let all = [&t1, &t2, &t3, &t4, &t5, &t6];
    let streamed = all.iter().any(|t| t.deltas > 0);
    let pieces = all.iter().any(|t| t.deltas > 1);
    let asked = !t1.asked.is_empty() || !t2.asked.is_empty();
    let wrote = hello
        .as_deref()
        .is_some_and(|h| h.to_lowercase().contains("hi"));
    let secret = format!("{}{}", t2.text, t2.said)
        .to_uppercase()
        .contains(SECRET);
    let refused_kept = denied.is_none();
    let deny_tried = !t3.asked.is_empty();
    let cancel = t4.end.starts_with("stopped") && t4.stop_ms.is_some_and(|ms| ms < 30_000);
    let checks = json!({
        "streamed": streamed,
        "streamedInPieces": pieces,
        "permissionAsked": asked,
        "allowedFileWritten": wrote,
        "turn1Ended": t1.done(),
        "turn2Ended": t2.done(),
        "secretFound": secret,
        "denyAsked": deny_tried,
        "deniedFileAbsent": refused_kept,
        "deniedTurnEnded": t3.done() || t3.end.starts_with("stopped"),
        "cancelStopped": cancel,
        "afterCancelEnded": t5.done(),
        "programAsked": !t6.asked.is_empty(),
        "programRan": t6.ran.iter().any(|r| r.starts_with("ok Command")),
        "closedClean": closed == "clean",
    });
    // What Savrion must get right. What a small model may get wrong is shown, but doesn't count: the secret word.
    let must = [
        "streamed",
        "permissionAsked",
        "allowedFileWritten",
        "turn1Ended",
        "turn2Ended",
        "deniedFileAbsent",
        "deniedTurnEnded",
        "cancelStopped",
        "afterCancelEnded",
        "closedClean",
    ];
    let must: Vec<&str> = match full {
        true => must
            .into_iter()
            .filter(|c| !["permissionAsked", "deniedFileAbsent", "deniedTurnEnded"].contains(c))
            .collect(),
        false => must.into(),
    };
    let failed: Vec<&str> = must.iter().copied().filter(|c| checks[c] != true).collect();
    line["ok"] = json!(failed.is_empty());
    line["failed"] = json!(failed);
    line["checks"] = checks;
    line["hello"] = json!(hello);
    line["denied"] = json!(denied);
    line["closed"] = json!(closed);
    line["restarts"] = json!(run.restarts);
    line["turns"] = json!([
        t1.json(),
        t2.json(),
        t3.json(),
        t4.json(),
        t5.json(),
        t6.json()
    ]);
    line["marked"] = json!(all.map(|t| t.marked));
    line["ms"] = json!(began.elapsed().as_millis() as u64);
    println!("{line}");
    let ok = line["ok"] == true;
    drop(run);
    std::process::exit(i32::from(!ok));
}
