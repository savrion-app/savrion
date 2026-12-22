//! The pretend OpenAI, OpenRouter and ElevenLabs of the tests as a program of their own, for the tests of the real window
//! (`ui/test/e2e/paid.mjs`). Its first line is the port and the made-up key. After that each request is a line. It ends with
//! its input.

// The tests use more of it.
#[allow(unused)]
#[path = "../src/pretend.rs"]
mod pretend;

use serde_json::json;
use std::io::{Read, Write};
use std::time::Duration;

fn main() {
    let services = pretend::Services::start();
    std::thread::spawn(|| {
        let _ = std::io::stdin().read_to_end(&mut vec![]);
        std::process::exit(0);
    });
    let say = |line: serde_json::Value| {
        let mut out = std::io::stdout().lock();
        if writeln!(out, "{line}").and_then(|()| out.flush()).is_err() {
            std::process::exit(0);
        }
    };
    say(json!({ "port": services.port, "key": pretend::KEY }));
    let mut told = 0;
    loop {
        let all = services.heard();
        for one in &all[told..] {
            let with_key = one.head.contains(pretend::KEY);
            say(json!({ "path": one.path, "with_key": with_key, "body": one.body }));
        }
        told = all.len();
        std::thread::sleep(Duration::from_millis(40));
    }
}
