//! A pretend Claude Code in its own terminal, for tests: no model, no internet, nobody's settings. It takes the words that
//! Savrion gives the real one, adds what you type to the file of the chat as the real one does, and answers by itself.
//!
//! `edit NAME TEXT` also writes a file. `ask` waits for a yes, as the real one does before a step. `slow` begins an answer
//! that never ends. `busy` keeps writing dots. `back` goes on from before the last message. `break N` ends with that code.
//! `/exit` leaves. Anything else is said back.

use serde_json::{Value, json};
use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

fn say(text: &str) {
    let mut out = std::io::stdout().lock();
    let _ = out.write_all(text.as_bytes());
    let _ = out.flush();
}

struct Chat {
    file: PathBuf,
    /// The last line, and the one before the last message.
    last: Option<String>,
    before: Option<String>,
    n: u32,
}

impl Chat {
    fn add(&mut self, mut line: Value) {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_millis() as u64;
        self.n += 1;
        let id = format!("t{now}-{}", self.n);
        line["uuid"] = json!(id);
        line["parentUuid"] = json!(self.last);
        line["timestamp"] = json!(protocol_time(now));
        line["entrypoint"] = json!("cli");
        line["isSidechain"] = json!(false);
        let mut to = std::fs::OpenOptions::new()
            .append(true)
            .open(&self.file)
            .unwrap();
        to.write_all(format!("{line}\n").as_bytes()).unwrap();
        self.last = Some(id);
    }
    fn user(&mut self, text: &str) {
        self.before = self.last.clone();
        self.add(json!({ "type": "user", "message": { "role": "user", "content": text } }));
    }
    fn agent(&mut self, text: &str) {
        let content = json!([{ "type": "text", "text": text }]);
        self.add(
            json!({ "type": "assistant", "message": { "role": "assistant", "content": content } }),
        );
        self.add(json!({ "type": "system", "subtype": "turn_duration", "durationMs": 1200 }));
        say(&format!("\r\n\x1b[1m*\x1b[0m {text}\r\n\r\n> "));
    }
}

/// RFC 3339. https://howardhinnant.github.io/date_algorithms.html#civil_from_days
fn protocol_time(ms: u64) -> String {
    let (s, z) = (ms / 1000, ms / 86_400_000 + 719_468);
    let doe = z % 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (d, m) = (
        doy - (153 * mp + 2) / 5 + 1,
        if mp < 10 { mp + 3 } else { mp - 9 },
    );
    let y = yoe + z / 146_097 * 400 + (m <= 2) as u64;
    let (h, min, sec) = (s / 3600 % 24, s / 60 % 60, s % 60);
    format!(
        "{y:04}-{m:02}-{d:02}T{h:02}:{min:02}:{sec:02}.{:03}Z",
        ms % 1000
    )
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let after = |name: &str| {
        args.iter()
            .position(|a| a == name)
            .and_then(|i| args.get(i + 1))
            .cloned()
    };
    let fail = |why: &str| -> ! {
        say(&format!("{why}\r\n"));
        std::process::exit(2)
    };
    if std::env::var("CLAUDE_CODE_DISABLE_AGENT_VIEW").as_deref() != Ok("1") {
        fail("It could go on in the background.");
    }
    if std::env::var_os("CLAUDE_CODE_ENTRYPOINT").is_some()
        || std::env::var_os("CLAUDECODE").is_some()
    {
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
    let Ok(all) = std::fs::read_to_string(&file) else {
        fail("No conversation found")
    };
    let last = all.lines().rev().find_map(|l| {
        let v: Value = serde_json::from_str(l).ok()?;
        v["uuid"].as_str().map(String::from)
    });
    let mut chat = Chat {
        file,
        last,
        before: None,
        n: 0,
    };
    let here = std::env::current_dir().unwrap();
    say(&format!(
        "\x1b[1mPretend Claude Code\x1b[0m, {mode}\r\n{}\r\n\r\n> ",
        here.display()
    ));
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        let line = line.trim();
        let (word, rest) = line.split_once(' ').unwrap_or((line, ""));
        match word {
            "" => say("> "),
            "/exit" => {
                say("Bye\r\n");
                return;
            }
            "break" => {
                say("It broke.\r\n");
                std::process::exit(rest.parse().unwrap_or(1));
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
