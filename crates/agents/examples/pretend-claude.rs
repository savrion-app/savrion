//! A pretend `claude` that is a program of its own, only to measure how agents go to sleep and wake up. No model, no internet,
//! no sign-in. It's much lighter than the real one, so what it weighs says nothing about that.
//!
//! `PRETEND_CLAUDE`: a folder. Every start, message and end is a line in `log.txt` there, and a chat is a file with one line
//! for each message, so that a chat that goes on knows its number. `PRETEND_CLAUDE_START`: so many milliseconds before it
//! hears anything, as a program that loads.

use serde_json::{Value, json};
use std::fs::File;
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

fn now() -> u128 {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    now.unwrap_or_default().as_millis()
}

fn add(file: &Path, line: &str) {
    let mut file = File::options()
        .create(true)
        .append(true)
        .open(file)
        .unwrap();
    file.write_all(format!("{line}\n").as_bytes()).unwrap();
}

fn put(v: Value) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{v}");
    let _ = out.flush();
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--version") {
        return println!("2.1.290 (Claude Code)");
    }
    if args.first().is_some_and(|a| a == "auth") {
        return println!("{}", json!({ "loggedIn": true }));
    }
    let home = PathBuf::from(std::env::var_os("PRETEND_CLAUDE").expect("a folder"));
    let log = |what: String| {
        let line = format!("{} {} {what}", now(), std::process::id());
        add(&home.join("log.txt"), &line);
    };
    let at = args.iter().position(|a| a == "--resume");
    let old = at.and_then(|i| args.get(i + 1)).cloned();
    log(format!("start {}", old.as_deref().unwrap_or("new")));
    let slow = std::env::var("PRETEND_CLAUDE_START").ok();
    let slow = slow.and_then(|ms| ms.parse().ok()).unwrap_or(0);
    std::thread::sleep(Duration::from_millis(slow));

    let session = old.unwrap_or_else(|| format!("chat-{}-{}", now(), std::process::id()));
    let chat = home.join(format!("{session}.txt"));
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        let v: Value = serde_json::from_str(&line).unwrap_or_default();
        if v["type"] == "control_request" {
            let response = json!({ "skills": [], "commands": [], "models": [] });
            let id = &v["request_id"];
            let said = json!({ "subtype": "success", "request_id": id, "response": response });
            put(json!({ "type": "control_response", "response": said }));
        }
        if v["type"] != "user" {
            continue;
        }
        add(&chat, "a message");
        let n = std::fs::read_to_string(&chat).unwrap().lines().count();
        log(format!("message {session} {n}"));
        let init = json!({ "type": "system", "subtype": "init", "session_id": session, "model": "pretend" });
        put(init);
        put(json!({ "type": "user", "isReplay": true, "uuid": v["uuid"] }));
        let text = format!("LEDGERMARK-{n} is the first word of this answer.");
        for event in [
            json!({ "type": "message_start", "message": { "usage": {} } }),
            json!({ "type": "content_block_start", "content_block": { "type": "text" } }),
            json!({ "type": "content_block_delta", "delta": { "text": text } }),
        ] {
            put(json!({ "type": "stream_event", "event": event, "parent_tool_use_id": null }));
        }
        let content = json!([{ "type": "text", "text": text }]);
        let id = format!("answer-{n}");
        put(
            json!({ "type": "assistant", "uuid": id, "parent_tool_use_id": null, "message": { "content": content } }),
        );
        put(
            json!({ "type": "result", "subtype": "success", "is_error": false, "terminal_reason": "completed" }),
        );
    }
    log("end".into());
}
