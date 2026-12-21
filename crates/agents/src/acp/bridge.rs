//! A tool server for an agent that only starts programs: it reads lines, passes each one on to our own address on this
//! computer, and writes what comes back. The engine is that program (`savrion-engine --tools`), and it does nothing else then.

use serde_json::Value;
use std::io::{BufRead, Read, Write};
use std::net::TcpStream;

pub const ARGUMENT: &str = "--tools";
pub(crate) const PORT: &str = "SAVRION_TOOLS_PORT";
pub(crate) const WORD: &str = "SAVRION_TOOLS_WORD";

/// Until the agent closes its side. Several calls can wait at the same time.
pub fn pass_on() {
    let get = |name| std::env::var(name).unwrap_or_default();
    let (Ok(port), word) = (get(PORT).parse::<u16>(), get(WORD)) else {
        return;
    };
    let mut waits = vec![];
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        let id = serde_json::from_str::<Value>(&line).map(|v| v["id"].clone());
        let (Ok(id), word) = (id, word.clone()) else {
            continue;
        };
        waits.push(std::thread::spawn(move || {
            let said = ask(port, &word, &line).unwrap_or_default();
            let said = match said.trim() {
                "" if id.is_null() => return,
                "" => serde_json::json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32000, "message": "Savrion didn't answer." } }).to_string(),
                said => said.to_string(),
            };
            let mut out = std::io::stdout().lock();
            let _ = writeln!(out, "{said}").and_then(|()| out.flush());
        }));
        waits.retain(|w| !w.is_finished());
    }
    for w in waits {
        let _ = w.join();
    }
}

fn ask(port: u16, word: &str, line: &str) -> std::io::Result<String> {
    let mut to = TcpStream::connect(("127.0.0.1", port))?;
    let head = format!(
        "POST / HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: {word}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n",
        line.len()
    );
    to.write_all(head.as_bytes())?;
    to.write_all(line.as_bytes())?;
    let mut all = String::new();
    to.read_to_string(&mut all)?;
    Ok(all
        .split_once("\r\n\r\n")
        .map(|(_, body)| body.to_string())
        .unwrap_or_default())
}
