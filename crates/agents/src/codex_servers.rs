//! Whether tool servers work, through Codex itself: it starts them with a conversation, and nothing is said in this one.

use super::*;
use tokio::process::ChildStdin;

const PATIENCE: Duration = Duration::from_secs(60);

fn cannot(detail: &str) -> Problem {
    problem(
        ProblemKind::Other,
        "Codex can’t be asked about its tools now.",
        Some(detail.into()),
    )
}

/// What runs, and the folder that it stands in.
struct Open {
    fresh: Fresh,
    child: Child,
    job: Job,
    stdin: ChildStdin,
    stdout: ChildStdout,
}

/// A Codex that only has these servers and gets no message.
fn open(plugs: &Plugs, env: &[(String, String)]) -> Result<Open, Problem> {
    let io = |e: Error| cannot(&e.to_string());
    let exe = crate::installed::find(AgentKind::Codex).ok_or_else(|| cannot("not installed"))?;
    // A folder of our own: Codex writes the folder of a conversation in the user's settings, unless we trust it here.
    let fresh = Fresh::new(
        &std::env::temp_dir().join("savrion-nowhere"),
        Setting::AskMe,
    )
    .map_err(io)?;
    let trusted = Value::from(&*fresh.0.to_string_lossy()).to_string();
    let mut c = command(exe);
    c.arg("app-server")
        .args([
            "-c",
            "approval_policy=\"on-request\"",
            "-c",
            "web_search=\"disabled\"",
            "-c",
            "notify=[]",
        ])
        .arg("-c")
        .arg(format!(
            "projects={{{trusted}={{trust_level=\"trusted\"}}}}"
        ));
    for feature in OFF
        .into_iter()
        .filter(|f| !(plugs.with_plugins && *f == "plugins"))
    {
        c.arg("-c").arg(format!("features.{feature}=false"));
    }
    for setting in plugs.codex_settings() {
        c.arg("-c").arg(setting);
    }
    crate::accounts::give(&mut c, env);
    c.current_dir(&fresh.0)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let mut child = c.spawn().map_err(io)?;
    let job = Job::new(&child).map_err(io)?;
    let (Some(stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
        return Err(cannot("no pipes"));
    };
    Ok(Open {
        fresh,
        child,
        job,
        stdin,
        stdout,
    })
}

/// Its folder goes away right after this.
async fn end(mut child: Child, job: Job) {
    let _ = child.start_kill();
    job.end();
    let _ = timeout(Duration::from_secs(1), child.wait()).await;
}

pub(crate) async fn sign_in_to(
    plugs: Plugs,
    name: &str,
    env: &[(String, String)],
    heard: &mut (dyn FnMut(String) + Send),
) -> Result<crate::SignEnd, Problem> {
    let Open {
        fresh: _fresh,
        child,
        job,
        stdin,
        stdout,
    } = open(&plugs, env)?;
    let said = crate::plugsign::codex_signs(stdin, stdout, hello(), name, heard).await;
    end(child, job).await;
    said
}

pub(crate) async fn try_servers(
    plugs: Plugs,
    names: &[String],
    env: &[(String, String)],
) -> Result<Vec<(String, PlugState)>, Problem> {
    let Open {
        fresh,
        child,
        job,
        mut stdin,
        stdout,
    } = open(&plugs, env)?;
    let mut lines = BufReader::new(stdout).lines();
    let mut known: Vec<(String, PlugState)> = vec![];
    let mut wrong = None;
    let talk = async {
        let begin = json!({ "cwd": fresh.0, "ephemeral": true, "approvalPolicy": "untrusted" });
        for line in [
            json!({ "id": 0, "method": "initialize", "params": hello() }),
            json!({ "method": "initialized" }),
            json!({ "id": 1, "method": "thread/start", "params": begin }),
        ] {
            stdin.write_all(format!("{line}\n").as_bytes()).await.ok()?;
        }
        stdin.flush().await.ok()?;
        loop {
            let line = lines.next_line().await.ok()??;
            let v: Value = serde_json::from_str(&line).unwrap_or_default();
            if v["id"].is_u64() && !v["error"].is_null() {
                wrong = Some(text(&v["error"]["message"]).to_string());
                return None;
            }
            if v["method"] != "mcpServer/startupStatus/updated" {
                continue;
            }
            if let Some(said) =
                crate::plugs::codex_says(&v["params"]).filter(|s| names.contains(&s.0))
            {
                known.retain(|(name, _)| *name != said.0);
                known.push(said);
            }
            if names.iter().all(|n| known.iter().any(|(k, _)| k == n)) {
                return Some(());
            }
        }
    };
    let ended = timeout(PATIENCE, talk).await;
    end(child, job).await;
    if matches!(ended, Ok(None)) && known.is_empty() {
        return Err(cannot(
            &wrong.unwrap_or_else(|| "it ended without an answer".into()),
        ));
    }
    Ok(known)
}
