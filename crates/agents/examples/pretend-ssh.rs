//! A made-up `ssh` for tests, with a made-up computer behind it. It connects to nothing and starts nothing. The name of the
//! computer says how it goes: `newkey`, `otherkey`, `wantskey`, `noname`, `off`, `windows`, `empty` (no agent there),
//! `nofolder`, `drops` (the connection breaks halfway a turn), `busy` (the first turn of Codex doesn't end) and `slowly` (it
//! takes a second to get there). On those two Codex says what it may do. Any other name works.
//!
//! It refuses to work when Savrion forgot one of the options that keep this safe, or put a name anywhere but after `--`.

use serde_json::{Value, json};
use std::io::{BufRead, Read, Write};

fn out(v: Value) {
    let mut o = std::io::stdout().lock();
    let _ = writeln!(o, "{v}");
    let _ = o.flush();
}

fn end(text: &str) -> ! {
    eprintln!("{text}");
    std::process::exit(255)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let line_up = args
        .iter()
        .position(|a| a == "--")
        .unwrap_or_else(|| end("no -- before the name"));
    for must in [
        "BatchMode=yes",
        "StrictHostKeyChecking=yes",
        "ForwardAgent=no",
        "ClearAllForwardings=yes",
    ] {
        if !args[..line_up].iter().any(|a| a == must) {
            end(&format!("without {must}"));
        }
    }
    let [host, command] = &args[line_up + 1..] else {
        end("not just a name and a command")
    };
    if command != "exec sh -c 'IFS= read -r line && eval \"$line\"'" {
        end("another command than the fixed one");
    }
    let host = host.rsplit('@').next().unwrap_or_default().to_string();
    match host.as_str() {
        "newkey" => end(
            "No ED25519 host key is known for newkey and you have requested strict checking.\nHost key verification failed.",
        ),
        "otherkey" => end(
            "@    WARNING: REMOTE HOST IDENTIFICATION HAS CHANGED!     @\nHost key verification failed.",
        ),
        "wantskey" => end("me@wantskey: Permission denied (publickey,password)."),
        "noname" => end("ssh: Could not resolve hostname noname: No such host is known."),
        "off" => end("ssh: connect to host off port 22: Connection timed out"),
        _ => {}
    }

    let stdin = std::io::stdin();
    let mut line = String::new();
    if stdin.lock().read_line(&mut line).is_err() || line.is_empty() {
        end("nothing came");
    }
    if host == "windows" {
        eprintln!("'exec' is not recognized as an internal or external command,");
        std::process::exit(1)
    }
    println!("Welcome to {host}! 3 updates can be installed.");
    if host == "nofolder" {
        return println!("SAVRION folder");
    }
    if line.contains("uname -s") {
        println!("SAVRION go /home/me\nsystem Linux");
        if host != "empty" {
            println!("claude 2.1.350 (Claude Code)\ncodex codex-cli 0.179.0");
        }
        return;
    }
    if line.contains("pwd -P") {
        print!("SAVRION go /home/me\n/home/me/work\0shop\0it's mine\0");
        return;
    }
    if host == "empty" {
        return println!("SAVRION none");
    }
    if host == "slowly" {
        std::thread::sleep(std::time::Duration::from_secs(1));
    }
    println!("SAVRION go /home/me");
    if line.contains("exec 'codex'") {
        codex(&line, &host)
    } else {
        claude(&line, &host)
    }
}

/// One turn: a command that asks first, and an answer.
fn claude(line: &str, host: &str) {
    let asks = |request: &str, tool: &str, input: Value| {
        out(
            json!({"type":"assistant","message":{"id":tool,"role":"assistant","model":"claude","content":[{"type":"tool_use","id":tool,"name":"Bash","input":input}]},"parent_tool_use_id":null,"session_id":"s"}),
        );
        out(
            json!({"type":"control_request","request_id":request,"request":{"subtype":"hook_callback","callback_id":"x","input":{"hook_event_name":"PreToolUse","tool_name":"Bash","tool_input":input,"tool_use_id":tool,"cwd":"/home/me/work"}}}),
        );
    };
    for said in std::io::stdin().lock().lines().map_while(Result::ok) {
        let Ok(v) = serde_json::from_str::<Value>(&said) else {
            continue;
        };
        match v["type"].as_str().unwrap_or_default() {
            "control_request" => out(
                json!({"type":"control_response","response":{"subtype":"success","request_id":v["request_id"],"response":{"commands":[],"skills":[]}}}),
            ),
            "user" => {
                out(
                    json!({"type":"system","subtype":"init","session_id":"s","model":"claude","tools":[],"cwd":"/home/me/work"}),
                );
                let mut again = v.clone();
                again["isReplay"] = true.into();
                out(again);
                if host == "drops" {
                    end("client_loop: send disconnect: Connection reset");
                }
                asks(
                    "ask1",
                    "tool1",
                    json!({"command":"touch new.txt","description":"Makes a file"}),
                );
            }
            "control_response" => {
                let text = v["response"]["response"].to_string();
                // As the real one: after "ask" at the first gate it asks once more, and that answer counts.
                if text.contains("\"ask\"") {
                    out(
                        json!({"type":"control_request","request_id":"ask2","request":{"subtype":"can_use_tool","tool_name":"Bash","tool_use_id":"tool1","input":{"command":"touch new.txt","description":"Makes a file"}}}),
                    );
                    continue;
                }
                let ok = text.contains("\"allow\"");
                out(
                    json!({"type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"tool1","content":if ok {"made"} else {"refused"},"is_error":!ok}]},"parent_tool_use_id":null,"session_id":"s"}),
                );
                let resumed = line.contains("'--resume'");
                out(
                    json!({"type":"assistant","message":{"id":"m2","role":"assistant","model":"claude","content":[{"type":"text","text":if resumed {"Went on there."} else {"Done there."}}]},"parent_tool_use_id":null,"session_id":"s"}),
                );
                out(
                    json!({"type":"result","subtype":"success","is_error":false,"session_id":"s","result":"Done there.","duration_ms":5,"num_turns":1,"usage":{"input_tokens":10,"output_tokens":5},"modelUsage":{}}),
                );
            }
            _ => {}
        }
    }
}

fn codex(line: &str, host: &str) {
    let mut prompt = String::new();
    let _ = std::io::stdin().read_to_string(&mut prompt);
    out(json!({"type":"thread.started","thread_id":"0199a213-81c0-7800-8aa1-bbab2a035a53"}));
    out(json!({"type":"turn.started"}));
    out(
        json!({"type":"item.started","item":{"id":"1","type":"command_execution","command":"npm test","status":"in_progress"}}),
    );
    if host == "busy" && !line.contains("'resume'") {
        std::thread::sleep(std::time::Duration::from_secs(60));
    }
    out(
        json!({"type":"item.completed","item":{"id":"1","type":"command_execution","command":"npm test","aggregated_output":"ok","exit_code":0,"status":"completed"}}),
    );
    let how = if line.contains("'resume'") {
        "Went on"
    } else {
        "Heard"
    };
    let may = [
        "--dangerously-bypass",
        "--sandbox=workspace-write",
        "--sandbox=read-only",
    ];
    let how = match may.into_iter().find(|m| line.contains(m)) {
        Some(may) if matches!(host, "busy" | "slowly") => may,
        _ => how,
    };
    out(
        json!({"type":"item.completed","item":{"id":"2","type":"agent_message","text":format!("{how}: {}", prompt.trim())}}),
    );
    out(
        json!({"type":"turn.completed","usage":{"input_tokens":10,"cached_input_tokens":0,"output_tokens":5}}),
    );
}
