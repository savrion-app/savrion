//! Tries real agents the way Savrion does, without signing in: `cargo run -p agents --example acp-probe -- <agent>...`
//!
//! An agent is the id of one that Savrion knows (`gemini`, `copilot`, ...), `opencode`, `claude` or `codex` (their own
//! connection), or `name=command` for any other ACP command. For each it finds the program as the app does, starts it
//! with the exact command, says hello, lists modes and models when they come without signing in, asks for a new chat
//! and keeps the exact answer when that needs a sign-in, and ends it. One line of JSON for each agent. Exits with 1
//! when one of them failed. No message is ever sent to a model.

use agents::{Own, check_acp, check_one, known, probe_acp, unasked, use_own};
use protocol::{AcpId, AgentInfo, AgentKind};
use serde_json::{Value, json};
use std::time::{Duration, Instant};

/// What one agent may take, all of it.
const ALL_OF_IT: Duration = Duration::from_secs(240);

#[tokio::main]
async fn main() {
    let names: Vec<String> = std::env::args().skip(1).collect();
    if names.is_empty() {
        let ids: Vec<&str> = known::ALL.iter().map(|k| k.id).collect();
        eprintln!(
            "Name one or more of: {}, opencode, claude, codex, or name=command.",
            ids.join(", ")
        );
        std::process::exit(2);
    }
    let mut failed = false;
    for name in names {
        let began = Instant::now();
        let mut line = match tokio::time::timeout(ALL_OF_IT, one(&name)).await {
            Ok(line) => line,
            Err(_) => {
                json!({ "agent": name, "ok": false, "notes": "The whole probe took too long." })
            }
        };
        line["os"] = json!(std::env::consts::OS);
        line["ms"] = json!(began.elapsed().as_millis() as u64);
        failed |= line["ok"] != true;
        println!("{line}");
    }
    std::process::exit(i32::from(failed));
}

async fn one(name: &str) -> Value {
    match name {
        "claude" => return native(name, AgentKind::Claude).await,
        "codex" => return native(name, AgentKind::Codex).await,
        _ => {}
    }
    let (kind, command) = if name == "opencode" {
        (AgentKind::OpenCode, None)
    } else if let Some((id, command)) = name.split_once('=') {
        (own(id, command), Some(command.to_string()))
    } else if let Some(k) = known::ALL.iter().find(|k| k.id == name) {
        (own(k.id, &k.command()), Some(k.command()))
    } else {
        return json!({ "agent": name, "ok": false, "notes": "Savrion doesn't know this agent." });
    };
    let label = name.split_once('=').map_or(name, |(id, _)| id);
    let mut line = json!({ "agent": label, "command": command });

    // (a) As the list of known agents finds it, which only looks where programs are.
    if let Some(k) = known::look(true).into_iter().find(|k| k.id == label) {
        line["listed"] = json!(k.found);
    }
    // As the app starts it: the program behind the first word, without a shell.
    line["program"] = match command.as_deref().map(agents::from_line) {
        Some(Ok(p)) => json!({ "exe": p.exe, "args": p.args }),
        Some(Err(p)) => json!({ "missing": p.text }),
        None => Value::Null,
    };

    // (b) to (f), with Savrion's own check, as the window does it the first time.
    let info = check_acp(unasked(kind, command.clone(), true), true).await;
    line["detected"] = json!(info.found);
    line["savrion"] = summary(&info);

    // The same start again, to keep each answer word for word.
    match probe_acp(kind).await {
        Err(why) => line["handshake"] = json!({ "error": why }),
        Ok((hello, new)) => {
            line["handshake"] = handshake(&hello);
            if let Some(new) = new {
                line["session"] = session(&new);
            }
        }
    }
    // Savrion itself judges whether the answer to a new chat means "sign in first".
    if info.signed_in == Some(false) {
        line["session"]["signIn"] = json!(true);
    }
    let handshake = line["handshake"]["protocolVersion"] == 1;
    let session = line["session"]["ok"] == true || line["session"]["signIn"] == true;
    let trouble = info.acp.as_ref().and_then(|a| a.trouble.clone());
    line["ok"] = json!(info.found && handshake && session && trouble.is_none());
    line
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

/// Claude Code and Codex: their own check, which starts no chat.
async fn native(name: &str, kind: AgentKind) -> Value {
    let info = check_one(kind, &[]).await;
    let ok = info.found && info.version.is_some();
    json!({ "agent": name, "detected": info.found, "savrion": summary(&info), "ok": ok })
}

fn summary(info: &AgentInfo) -> Value {
    json!({
        "found": info.found,
        "version": info.version,
        "signedIn": info.signed_in,
        "models": info.models.iter().map(|m| &m.id).collect::<Vec<_>>(),
        "old": info.old,
        "trouble": info.acp.as_ref().and_then(|a| a.trouble.clone()),
    })
}

fn handshake(hello: &Value) -> Value {
    if let Some(e) = hello.get("error") {
        return json!({ "error": e });
    }
    let r = &hello["result"];
    let caps = &r["agentCapabilities"];
    let keys = |v: &Value| {
        v.as_object()
            .map(|o| o.keys().cloned().collect::<Vec<_>>())
            .unwrap_or_default()
    };
    json!({
        "protocolVersion": r["protocolVersion"],
        "agent": r["agentInfo"],
        "authMethods": r["authMethods"].as_array().map(|all| all.iter().map(|m| json!({ "id": m["id"], "name": m["name"] })).collect::<Vec<_>>()),
        "capabilities": keys(caps),
        "sessionCapabilities": keys(&caps["sessionCapabilities"]),
    })
}

fn session(new: &Value) -> Value {
    if let Some(why) = new.get("probe") {
        return json!({ "ok": false, "error": why });
    }
    if let Some(e) = new.get("error") {
        // ACP's own number for "sign in first", and what agents say instead.
        let text = e.to_string().to_lowercase();
        let sign_in = e["code"] == -32000
            || [
                "auth",
                "login",
                "log in",
                "sign in",
                "api key",
                "api_key",
                "credential",
            ]
            .iter()
            .any(|w| text.contains(w));
        return json!({ "ok": false, "signIn": sign_in, "error": e });
    }
    let r = &new["result"];
    let ids = |list: &Value, key: &str| {
        list.as_array()
            .map(|all| {
                all.iter()
                    .filter_map(|m| m[key].as_str())
                    .map(String::from)
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default()
    };
    let options = r["configOptions"].as_array().cloned().unwrap_or_default();
    let values = |category: &str| {
        let o = options.iter().find(|o| o["category"] == category);
        o.map(|o| {
            let flat = o["options"]
                .as_array()
                .cloned()
                .unwrap_or_default()
                .into_iter()
                .flat_map(|v| v["options"].as_array().cloned().unwrap_or_else(|| vec![v]));
            flat.filter_map(|v| v["value"].as_str().map(String::from))
                .collect::<Vec<_>>()
        })
    };
    json!({
        "ok": r["sessionId"].is_string(),
        "modes": values("mode").unwrap_or_else(|| ids(&r["modes"]["availableModes"], "id")),
        "models": values("model").unwrap_or_else(|| ids(&r["models"]["availableModels"], "modelId")),
        "options": options.iter().map(|o| o["category"].clone()).collect::<Vec<_>>(),
    })
}
