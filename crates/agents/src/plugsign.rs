//! Signing in to an online tool server, by the agent that uses it. Claude Code and Codex each have their own sign-in for
//! that (OAuth with PKCE, back to this computer only), and each keeps what comes of it in its own place. We ask for it over
//! the pipe, get the address of the page, and hear whether it worked. A code or a token never comes by here, and nothing
//! that a program or a service said about it is passed on: only our own words.
//!
//! The talk is apart from starting the programs, so that a test plays the agent.

use crate::*;
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader, Lines};
use tokio::sync::Notify;

/// How long the page may stay open. Claude and Codex themselves also stop after some minutes.
const PATIENCE: Duration = Duration::from_secs(5 * 60);
/// Between two looks at whether Claude is done: it doesn't tell by itself.
const LOOK: Duration = Duration::from_millis(1000);
/// So many looks after the page is done, before no means no.
const LAST_LOOKS: u32 = 6;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SignEnd {
    In,
    /// The service said no, or the user did on its page.
    Refused,
}

/// `heard` gets the page to open, at most once. `stop`: the user doesn't want it anymore.
pub async fn plug_sign_in(
    agent: AgentKind,
    plugs: Plugs,
    name: &str,
    env: &[(String, String)],
    stop: &Notify,
    mut heard: impl FnMut(String) + Send,
) -> Result<SignEnd, Problem> {
    let work = async {
        match agent {
            AgentKind::Claude => claude::sign_in_to(plugs, name, env, &mut heard).await,
            AgentKind::Codex => codex::sign_in_to(plugs, name, env, &mut heard).await,
            _ => Err(no("Savrion can’t sign this agent in to a service.")),
        }
    };
    tokio::select! {
        end = work => end,
        _ = stop.notified() => Err(no("You stopped the sign-in.")),
        _ = tokio::time::sleep(PATIENCE) => Err(no(LATE)),
    }
}

/// Lets the agent forget its sign-in for this server.
pub async fn plug_sign_out(
    agent: AgentKind,
    plugs: Plugs,
    name: &str,
    env: &[(String, String)],
) -> Result<(), Problem> {
    match agent {
        AgentKind::Claude => {
            let work = claude::sign_out_of(plugs, name, env);
            let end = tokio::time::timeout(Duration::from_secs(45), work).await;
            end.unwrap_or_else(|_| Err(no(STAYS)))
        }
        AgentKind::Codex => {
            let mut args = ["mcp", "logout", name].map(String::from).to_vec();
            for setting in plugs.codex_settings() {
                args.extend(["-c".into(), setting]);
            }
            let end = crate::plugs::run_own(agent, &args, env).await;
            end.map_err(|p| Problem {
                kind: p.kind,
                ..no(STAYS)
            })
        }
        _ => Ok(()),
    }
}

const LATE: &str = "Nothing came back from the browser in five minutes. Try it again.";
const STAYS: &str = "The sign-in couldn’t be taken out. Try it again.";
const AGAIN: &str = "The sign-in didn’t work. Try it once more.";

fn no(text: &str) -> Problem {
    problem(ProblemKind::Other, text, None)
}

/// Its own words stay out: there can be an address with a code in it.
fn why(said: &str) -> Problem {
    let low = said.to_lowercase();
    let has = |all: &[&str]| all.iter().any(|w| low.contains(w));
    no(
        if has(&["registration", "client id", "client_id", "client metadata"]) {
            "This service only lets in programs that it knows, and this agent isn’t one of them."
        } else if has(&["timed out", "timeout"]) {
            LATE
        } else if has(&[
            "econnrefused",
            "enotfound",
            "fetch failed",
            "error sending request",
            "unable to connect",
        ]) {
            "Its address doesn’t answer. Look at your internet connection and try it again."
        } else {
            AGAIN
        },
    )
}

/// Only what a browser opens as a page. The address comes from the service, so it could be anything.
fn page(url: &str) -> Result<String, Problem> {
    let odd = |c: char| c.is_whitespace() || c.is_control() || matches!(c, '"' | '<' | '>' | '\\');
    let host = |rest: &str| {
        let all = rest.split(['/', '?', '#']).next().unwrap_or_default();
        (!all.is_empty() && !all.contains('@')).then(|| all.to_lowercase())
    };
    let here = |h: String| {
        let name = h.rsplit_once(':').map_or(h.as_str(), |(n, _)| n);
        ["127.0.0.1", "localhost", "[::1]"].contains(&name)
    };
    let fine = match url.split_once("://") {
        Some(("https", rest)) => host(rest).is_some(),
        Some(("http", rest)) => host(rest).is_some_and(here),
        _ => false,
    };
    match fine && url.len() <= 8192 && !url.contains(odd) {
        true => Ok(url.into()),
        false => Err(no(
            "The service gave an address that isn’t safe to open, so Savrion didn’t.",
        )),
    }
}

type Heard<'a> = &'a mut (dyn FnMut(String) + Send);

// ---------- Claude

/// Questions and answers over the pipe of Claude (`control_request`).
pub(crate) struct Claude<W, R> {
    to: W,
    from: Lines<BufReader<R>>,
    asked: u32,
}

impl<W: AsyncWrite + Unpin, R: AsyncRead + Unpin> Claude<W, R> {
    pub(crate) fn new(to: W, from: R) -> Self {
        Claude {
            to,
            from: BufReader::new(from).lines(),
            asked: 0,
        }
    }

    /// `Err`: what it said when it couldn't.
    async fn ask(&mut self, request: Value) -> Result<Result<Value, String>, Problem> {
        self.asked += 1;
        let id = format!("sign-{}", self.asked);
        let line = json!({ "type": "control_request", "request_id": id, "request": request });
        let gone = || no("Claude Code stopped before the sign-in was done. Try it again.");
        self.to
            .write_all(format!("{line}\n").as_bytes())
            .await
            .map_err(|_| gone())?;
        self.to.flush().await.map_err(|_| gone())?;
        loop {
            let line = self
                .from
                .next_line()
                .await
                .ok()
                .flatten()
                .ok_or_else(gone)?;
            let mut v: Value = serde_json::from_str(&line).unwrap_or_default();
            if v["response"]["request_id"] != id.as_str() {
                continue;
            }
            return Ok(match v["response"]["subtype"] == "error" {
                true => Err(v["response"]["error"].as_str().unwrap_or_default().into()),
                false => Ok(v["response"]["response"].take()),
            });
        }
    }

    /// How the server is now. None: Claude still tries, or doesn't know it yet.
    async fn state(&mut self, name: &str) -> Result<Option<PlugState>, Problem> {
        let said = self.ask(json!({ "subtype": "mcp_status" })).await?;
        let all = crate::plugs::claude_says(&said.unwrap_or_default()["mcpServers"]);
        Ok(all.into_iter().find(|(n, _)| n == name).map(|(_, s)| s))
    }

    async fn known(&mut self, name: &str, look: Duration) -> Result<PlugState, Problem> {
        // Its answer is only the list of commands and such.
        let _ = self.ask(json!({ "subtype": "initialize" })).await?;
        loop {
            if let Some(state) = self.state(name).await? {
                return Ok(state);
            }
            tokio::time::sleep(look).await;
        }
    }

    pub(crate) async fn sign_in(
        &mut self,
        name: &str,
        look: Duration,
        heard: Heard<'_>,
    ) -> Result<SignEnd, Problem> {
        match self.known(name, look).await? {
            PlugState::Works => return Ok(SignEnd::In),
            PlugState::Failed { why } => return Err(no(&why)),
            PlugState::SignIn { .. } => {}
        }
        let ask = json!({ "subtype": "mcp_authenticate", "serverName": name });
        let said = self.ask(ask).await?.map_err(|e| why(&e))?;
        let mut waits = said["requiresUserAction"] != false;
        if waits {
            heard(page(said["authUrl"].as_str().unwrap_or_default())?);
        }
        let mut last = 0;
        loop {
            tokio::time::sleep(look).await;
            if self.state(name).await? == Some(PlugState::Works) {
                return Ok(SignEnd::In);
            }
            if waits {
                // Claude doesn't say when a page ended with no. It does say that it waits for no page anymore, when it gets
                // the address of one. This one has no code in it, so it never ends a sign-in that goes on.
                let ask = json!({ "subtype": "mcp_oauth_callback_url", "serverName": name, "callbackUrl": "http://localhost/" });
                let said = self.ask(ask).await?;
                waits = !said.is_err_and(|e| e.to_lowercase().contains("no active"));
            } else {
                last += 1;
                if last >= LAST_LOOKS {
                    return Ok(SignEnd::Refused);
                }
            }
        }
    }

    pub(crate) async fn sign_out(&mut self, name: &str, look: Duration) -> Result<(), Problem> {
        self.known(name, look).await?;
        let ask = json!({ "subtype": "mcp_clear_auth", "serverName": name });
        self.ask(ask).await?.map(drop).map_err(|_| no(STAYS))
    }
}

pub(crate) const LOOK_CLAUDE: Duration = LOOK;

// ---------- Codex

/// Over the pipe of `codex app-server`. `hello`: what we say of ourselves first.
pub(crate) async fn codex_signs(
    mut to: impl AsyncWrite + Unpin,
    from: impl AsyncRead + Unpin,
    hello: Value,
    name: &str,
    heard: Heard<'_>,
) -> Result<SignEnd, Problem> {
    let gone = || no("Codex stopped before the sign-in was done. Try it again.");
    let login = json!({ "name": name, "timeoutSecs": PATIENCE.as_secs() });
    for line in [
        json!({ "id": 0, "method": "initialize", "params": hello }),
        json!({ "method": "initialized" }),
        json!({ "id": 1, "method": "mcpServer/oauth/login", "params": login }),
    ] {
        to.write_all(format!("{line}\n").as_bytes())
            .await
            .map_err(|_| gone())?;
    }
    to.flush().await.map_err(|_| gone())?;
    let mut lines = BufReader::new(from).lines();
    loop {
        let line = lines.next_line().await.ok().flatten().ok_or_else(gone)?;
        let v: Value = serde_json::from_str(&line).unwrap_or_default();
        if v["id"].is_u64() && !v["error"].is_null() {
            return Err(why(v["error"]["message"].as_str().unwrap_or_default()));
        }
        if v["id"] == 1 {
            let url = v["result"]["authorizationUrl"].as_str();
            heard(page(url.unwrap_or_default())?);
        }
        let done = &v["params"];
        if v["method"] == "mcpServer/oauthLogin/completed" && done["name"] == name {
            if done["success"] == true {
                return Ok(SignEnd::In);
            }
            let said = done["error"].as_str().unwrap_or_default();
            return match said.to_lowercase().contains("access_denied") {
                true => Ok(SignEnd::Refused),
                false => Err(why(said)),
            };
        }
    }
}

#[cfg(test)]
#[path = "plugsign_tests.rs"]
mod tests;
