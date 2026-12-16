//! Whether tool servers work, through Claude itself. No message is sent, so this costs nothing.

use super::*;

const ASK_AGAIN: Duration = Duration::from_millis(600);
const PATIENCE: Duration = Duration::from_secs(45);

pub(crate) async fn try_servers(
    plugs: Plugs,
    names: &[String],
    env: &[(String, String)],
) -> Result<Vec<(String, PlugState)>, Problem> {
    let cannot = |detail: &str| {
        problem(
            ProblemKind::Other,
            "Claude Code can’t be asked about its tools now.",
            Some(detail.into()),
        )
    };
    let exe = crate::installed::find(AgentKind::Claude).ok_or_else(|| cannot("not installed"))?;
    // Only these may start: the caller switches off all others in the files, and this list also keeps out what no file names.
    // Claude 2.1.206 never lets a server of a plugin through that list, so with one of those there is only the first.
    let mut settings: Value = serde_json::from_str(&settings(&plugs)).unwrap_or_default();
    if !names.iter().any(|n| n.starts_with("plugin:")) {
        settings["allowedMcpServers"] = names.iter().map(|n| json!({ "serverName": n })).collect();
    }
    let mut c = with_env(command(&exe), env);
    // None of the user's account at Claude.
    c.env("ENABLE_CLAUDEAI_MCP_SERVERS", "false");
    c.args(TALK)
        .arg("--settings")
        .arg(settings.to_string())
        .arg("--no-session-persistence");
    if let Some(added) = plugs.claude_servers(env) {
        c.arg(format!("--mcp-config={added}"));
    }
    c.current_dir(std::env::temp_dir())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let mut child = c.spawn().map_err(|e| cannot(&e.to_string()))?;
    // Dropping it ends Claude and the servers.
    let _job = Job::new(&child).map_err(|e| cannot(&e.to_string()))?;
    let (Some(mut stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
        return Err(cannot("no pipes"));
    };
    let mut lines = BufReader::new(stdout).lines();
    let ask = |kind: &str| {
        let line = json!({ "type": "control_request", "request_id": kind, "request": { "subtype": kind } });
        format!("{line}\n").into_bytes()
    };
    let mut known = vec![];
    let talk = async {
        stdin.write_all(&ask("initialize")).await.ok()?;
        loop {
            stdin.write_all(&ask("mcp_status")).await.ok()?;
            stdin.flush().await.ok()?;
            loop {
                let line = lines.next_line().await.ok()??;
                let v: Value = serde_json::from_str(&line).unwrap_or_default();
                if v["response"]["request_id"] == "mcp_status" {
                    known = crate::plugs::claude_says(&v["response"]["response"]["mcpServers"]);
                    break;
                }
            }
            known.retain(|(name, _)| names.contains(name));
            if names.iter().all(|n| known.iter().any(|(k, _)| k == n)) {
                return Some(());
            }
            tokio::time::sleep(ASK_AGAIN).await;
        }
    };
    let ended = timeout(PATIENCE, talk).await;
    if matches!(ended, Ok(None)) && known.is_empty() {
        return Err(cannot("it ended without an answer"));
    }
    Ok(known)
}
