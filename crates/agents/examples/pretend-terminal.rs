//! A pretend Claude Code or Codex in its own terminal, for tests: no model, no internet, nobody's settings. It takes the words
//! that Savrion gives the real one, adds what you type to the file of the chat as the real one does, and answers by itself.
//! With `resume` in front it's Codex.
//!
//! `edit NAME TEXT` also writes a file. `ask` waits for a yes, as the real one does before a step. `slow` begins an answer
//! that never ends. `busy` keeps writing dots. `back` goes on from before the last message. `break N` ends with that code.
//! `helper` leaves a program running that can write in the chat. `/clear` starts another chat, `/resume ID` opens one,
//! `/branch` goes on in a copy, and `/exit` leaves. Anything else is said back.
//!
//! As Codex does, it locks the chat that it opened, and it doesn't open one that another program has.

use serde_json::{Value, json};
use std::fs::File;
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

fn say(text: &str) {
    let mut out = std::io::stdout().lock();
    let _ = out.write_all(text.as_bytes());
    let _ = out.flush();
}

fn fail(why: &str) -> ! {
    say(&format!("{why}\r\n"));
    std::process::exit(2)
}

fn now() -> u64 {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    now.as_millis() as u64
}

struct Chat {
    codex: bool,
    /// The folder with this chat, and what the file is called before the number of the chat.
    folder: PathBuf,
    session: String,
    file: PathBuf,
    /// The last line, and the one before the last message.
    last: Option<String>,
    before: Option<String>,
    n: u32,
}

impl Chat {
    fn write(&mut self, line: Value) {
        let mut to = File::options();
        // A new chat has no file before its first message.
        let mut to = to.create(true).append(true).open(&self.file).unwrap();
        to.write_all(format!("{line}\n").as_bytes()).unwrap();
    }
    fn add(&mut self, mut line: Value) {
        self.n += 1;
        let id = format!("t{}-{}", now(), self.n);
        line["uuid"] = json!(id);
        line["parentUuid"] = json!(self.last);
        line["timestamp"] = json!(time(now()));
        line["cwd"] = json!(std::env::current_dir().unwrap());
        line["entrypoint"] = json!("cli");
        line["isSidechain"] = json!(false);
        self.write(line);
        self.last = Some(id);
    }
    fn event(&mut self, kind: &str, payload: Value) {
        self.write(json!({ "timestamp": time(now()), "type": kind, "payload": payload }));
    }
    fn user(&mut self, text: &str) {
        self.before = self.last.clone();
        if !self.codex {
            let message = json!({ "role": "user", "content": text });
            return self.add(json!({ "type": "user", "message": message }));
        }
        if !self.file.exists() {
            let cwd = std::env::current_dir().unwrap();
            let meta = json!({ "id": self.session, "cwd": cwd, "originator": "codex-tui", "source": "cli" });
            self.event("session_meta", meta);
        }
        self.event(
            "event_msg",
            json!({ "type": "user_message", "message": text }),
        );
    }
    fn agent(&mut self, text: &str) {
        if self.codex {
            let content = json!([{ "type": "output_text", "text": text }]);
            let message = json!({ "type": "message", "role": "assistant", "content": content });
            self.event("response_item", message);
            self.event(
                "event_msg",
                json!({ "type": "task_complete", "duration_ms": 1200 }),
            );
        } else {
            let content = json!([{ "type": "text", "text": text }]);
            let message = json!({ "role": "assistant", "content": content });
            self.add(json!({ "type": "assistant", "message": message }));
            self.add(json!({ "type": "system", "subtype": "turn_duration", "durationMs": 1200 }));
        }
        say(&format!("\r\n\x1b[1m*\x1b[0m {text}\r\n\r\n> "));
    }
    /// Another chat is open from now on.
    fn goes_to(&mut self, session: String) {
        let front = if self.codex {
            "rollout-2026-12-22T10-00-00-"
        } else {
            ""
        };
        self.file = self.folder.join(format!("{front}{session}.jsonl"));
        (self.session, self.last) = (session, last_of(&self.file));
        say(&format!("\r\nChat {}\r\n> ", self.session));
    }
}

fn last_of(file: &Path) -> Option<String> {
    let all = std::fs::read_to_string(file).ok()?;
    all.lines().rev().find_map(|l| {
        let v: Value = serde_json::from_str(l).ok()?;
        v["uuid"].as_str().map(String::from)
    })
}

/// RFC 3339. https://howardhinnant.github.io/date_algorithms.html#civil_from_days
fn time(ms: u64) -> String {
    let (s, z) = (ms / 1000, ms / 86_400_000 + 719_468);
    let doe = z % 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + z / 146_097 * 400 + (m <= 2) as u64;
    let (h, min, sec) = (s / 3600 % 24, s / 60 % 60, s % 60);
    format!(
        "{y:04}-{m:02}-{d:02}T{h:02}:{min:02}:{sec:02}.{:03}Z",
        ms % 1000
    )
}

/// As Claude Code does at the start and when another chat opens. Not with SAVRION_PRETEND_MUTE, as when the user has hooks off.
fn hooks(settings: &Value, chat: &Chat, source: &str) {
    if std::env::var_os("SAVRION_PRETEND_MUTE").is_some() {
        return;
    }
    let all = settings["hooks"]["SessionStart"].as_array();
    for hook in all
        .into_iter()
        .flatten()
        .flat_map(|h| h["hooks"].as_array())
        .flatten()
    {
        let args = hook["args"].as_array().unwrap().iter();
        let mut c = agents::command(hook["command"].as_str().unwrap()).into_std();
        c.args(args.map(|a| a.as_str().unwrap()));
        let mut c = c
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let said = json!({
            "session_id": chat.session, "transcript_path": chat.file, "hook_event_name": "SessionStart", "source": source,
        });
        c.stdin
            .take()
            .unwrap()
            .write_all(said.to_string().as_bytes())
            .unwrap();
        let out = c.wait_with_output().unwrap();
        if !out.status.success() || !out.stdout.is_empty() {
            fail("The model would read what this hook said.");
        }
    }
}

/// Nobody else may write in this chat. After that others of ours can hold it with us.
fn lock(file: &Path) -> File {
    let lock = File::create(file).unwrap();
    if lock.try_lock().is_err() {
        fail("This chat already has an active writer.");
    }
    lock.unlock().unwrap();
    lock.lock_shared().unwrap();
    lock
}

#[allow(
    clippy::zombie_processes,
    reason = "what `helper` leaves running is the test"
)]
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let after = |name: &str| {
        let at = args.iter().position(|a| a == name);
        at.and_then(|i| args.get(i + 1)).cloned()
    };
    if let Some(file) = after("--hold") {
        let held = File::open(file).unwrap();
        held.lock_shared().unwrap();
        std::thread::sleep(Duration::from_secs(120));
        return;
    }
    let codex = args.first().is_some_and(|a| a == "resume");
    let (file, home, mode, mut settings) = if codex {
        if !args.iter().any(|a| a == "--no-daemon") {
            fail("It could go on in the background.");
        }
        let home = PathBuf::from(std::env::var_os("CODEX_HOME").unwrap_or_default());
        let folder = home.join("sessions/2026/12/22");
        let its = |f: &PathBuf| {
            f.to_string_lossy()
                .ends_with(&format!("-{}.jsonl", args[1]))
        };
        let all = std::fs::read_dir(&folder).into_iter().flatten().flatten();
        let Some(file) = all.map(|f| f.path()).find(its) else {
            fail("No saved session found")
        };
        (
            file,
            home,
            after("--sandbox").unwrap_or_default(),
            Value::Null,
        )
    } else {
        if std::env::var("CLAUDE_CODE_DISABLE_AGENT_VIEW").as_deref() != Ok("1") {
            fail("It could go on in the background.");
        }
        let inside = |n: &str| std::env::var_os(n).is_some();
        if inside("CLAUDE_CODE_ENTRYPOINT") || inside("CLAUDECODE") {
            fail("It isn't in a terminal of its own.");
        }
        let Some(mode) = args
            .iter()
            .find_map(|a| a.strip_prefix("--permission-mode="))
        else {
            fail("It would ask by another rule than the chat.")
        };
        // The chat is given by its file, because it began in another folder.
        let file = PathBuf::from(after("--resume").unwrap_or_default());
        let home = file.ancestors().nth(3).unwrap_or(Path::new("")).into();
        let settings = after("--settings").and_then(|s| serde_json::from_str(&s).ok());
        (file, home, mode.into(), settings.unwrap_or_default())
    };
    if !file.is_file() {
        fail("No conversation found");
    }
    if !codex
        && !settings["permissions"]["deny"]
            .to_string()
            .contains("/chats/**)")
    {
        fail("It could change the settings of Savrion.");
    }
    let name = file.file_stem().unwrap().to_string_lossy().into_owned();
    let session = if codex { args[1].clone() } else { name };
    let writer = home.join(format!("writer-{session}"));
    let _writer = lock(&writer);
    let (folder, last) = (file.parent().unwrap().into(), last_of(&file));
    let mut chat = Chat {
        codex,
        folder,
        session,
        file,
        last,
        before: None,
        n: 0,
    };
    hooks(&settings, &chat, "resume");
    let new = |n: u32| {
        format!(
            "d1f343cc-8b2b-4dde-a07e-{:012}",
            now() % 1_000_000_000 * 10 + u64::from(n)
        )
    };
    let here = std::env::current_dir().unwrap();
    let who = if codex { "Codex" } else { "Claude Code" };
    say(&format!(
        "\x1b[1mPretend {who}\x1b[0m, {mode}\r\n{}\r\n\r\n> ",
        here.display()
    ));
    if codex {
        settings = Value::Null;
    }
    for (n, line) in (0..).zip(std::io::stdin().lock().lines()) {
        let Ok(line) = line else { break };
        let line = line.trim();
        let (word, rest) = line.split_once(' ').unwrap_or((line, ""));
        match word {
            "" => say("> "),
            "/exit" => {
                say("Bye\r\n");
                return;
            }
            "/clear" => {
                chat.goes_to(new(n));
                hooks(&settings, &chat, "clear");
            }
            "/resume" => {
                chat.goes_to(rest.into());
                hooks(&settings, &chat, "resume");
            }
            "/branch" => {
                let from = chat.file.clone();
                chat.goes_to(new(n));
                std::fs::copy(from, &chat.file).unwrap();
                chat.last = last_of(&chat.file);
                hooks(&settings, &chat, "fork");
            }
            "break" => {
                say("It broke.\r\n");
                std::process::exit(rest.parse().unwrap_or(1));
            }
            "helper" => {
                let mut c = agents::command(std::env::current_exe().unwrap()).into_std();
                c.arg("--hold").arg(&writer);
                // It stays with this terminal, as what a real agent starts: it ends when that closes.
                #[cfg(unix)]
                // SAFETY: only asks for the number of our own group.
                std::os::unix::process::CommandExt::process_group(&mut c, unsafe {
                    libc::getpgrp()
                });
                c.stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .spawn()
                    .unwrap();
                chat.user(line);
                chat.agent("It goes on.");
            }
            "edit" => {
                let (name, text) = rest.split_once(' ').unwrap_or((rest, "new"));
                chat.user(line);
                std::fs::write(here.join(name), text).unwrap();
                chat.agent(&format!("Changed {name}."));
            }
            "ask" => {
                chat.user(line);
                say("Run npm test? 1. Yes 2. No ");
            }
            "slow" => {
                chat.user(line);
                say("Thinking");
            }
            "busy" => {
                chat.user(line);
                loop {
                    say(".");
                    std::thread::sleep(Duration::from_millis(100));
                }
            }
            "back" => {
                chat.last = chat.before.take();
                chat.user(line);
                chat.agent("Another way.");
            }
            _ => {
                chat.user(line);
                chat.agent(&format!("You said: {line}"));
            }
        }
    }
}
