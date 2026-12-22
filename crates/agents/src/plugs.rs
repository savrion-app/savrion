//! What an agent starts without, and the tool servers (MCP) that it gets besides its own. All of it goes along as options
//! when the agent starts: no file of Claude Code or Codex changes. What was checked with the real ones is in PARTS.md.

use crate::*;
use serde_json::{Map, Value, json};

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Plugs {
    /// Names as the agent knows them. Claude: the folder of a skill. Codex: the name in its text.
    pub skills: Vec<String>,
    /// Codex doesn't start at all when one of these isn't in its settings, so only name what was just read there.
    pub servers: Vec<String>,
    /// Claude: as `name@market`. Codex only reads that in the user's own file, so there `skills_at` and `raw` switch off
    /// what is in a plugin.
    pub plugins: Vec<String>,
    pub added: Vec<Server>,
    /// Codex: skills that are off by their file: of the project without a yes, or of a plugin that is off.
    pub skills_at: Vec<PathBuf>,
    /// Codex: start with its plugins. Otherwise it has none.
    pub with_plugins: bool,
    /// Tool servers in the words of the agent's own settings: from the project, after a yes to exactly this, or from the
    /// usual account for another one, without a secret in it. `off` is one that is there and never starts.
    pub raw: Vec<(String, Value)>,
    /// Claude: a folder in the shape of a plugin with the skills of the project, after a yes to exactly those files.
    pub folder: Option<PathBuf>,
    /// Claude: plugins that the usual account has on, for another account that gets the same. `CLAUDE_CODE_PLUGIN_CACHE_DIR`
    /// in `Start::env` says where they are.
    pub on: Vec<String>,
    /// It can use the page in the browser tab of its task. The pictures of that go in a folder of their own in here.
    pub page: Option<PathBuf>,
    /// What it can have made with a connection of the user.
    pub makes: Makes,
    /// `Start::model` is one of OpenRouter, and this is the way there: see `through.rs`.
    pub through: Option<Through>,
}

/// A tool server that the user added in Savrion. Secrets are only ever named: their values stay in the environment.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Server {
    pub name: String,
    pub runs: Runs,
    /// Environment variables it may read.
    #[serde(default)]
    pub names: Vec<String>,
    /// A header, and the environment variable its value is in.
    #[serde(default)]
    pub headers: Vec<(String, String)>,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Runs {
    Program { command: String, args: Vec<String> },
    Address { url: String },
}

const BEARER: &str = "authorization";

impl Server {
    /// The older kind of address, which keeps one connection open. Only Claude can use it.
    fn is_sse(&self) -> bool {
        matches!(&self.runs, Runs::Address { url } if url.trim_end_matches('/').ends_with("/sse"))
    }

    fn header(&self, (name, var): &(String, String)) -> String {
        match name.eq_ignore_ascii_case(BEARER) {
            true => format!("Bearer ${{{var}}}"),
            false => format!("${{{var}}}"),
        }
    }

    /// As Claude's settings have it. Claude puts the values in at the place of `${NAME}`. One that isn't there is left out:
    /// otherwise the server would get those signs as its key.
    fn for_claude(&self, there: impl Fn(&str) -> bool) -> Value {
        match &self.runs {
            Runs::Program { command, args } => {
                let names = self.names.iter().filter(|n| there(n));
                let env: Map<String, Value> = names
                    .map(|n| (n.clone(), format!("${{{n}}}").into()))
                    .collect();
                json!({ "type": "stdio", "command": command, "args": args, "env": env })
            }
            Runs::Address { url } => {
                let all = self.headers.iter().filter(|h| there(&h.1));
                let headers: Map<String, Value> =
                    all.map(|h| (h.0.clone(), self.header(h).into())).collect();
                let kind = if self.is_sse() { "sse" } else { "http" };
                json!({ "type": kind, "url": url, "headers": headers })
            }
        }
    }

    /// As Codex's settings have it, on one line. None: Codex can't use it.
    fn for_codex(&self) -> Option<String> {
        if self.is_sse() {
            return None;
        }
        let all = |l: &[String]| l.iter().map(|a| quoted(a)).collect::<Vec<_>>().join(",");
        Some(match &self.runs {
            Runs::Program { command, args } => {
                let (command, names) = (quoted(command), all(&self.names));
                format!(
                    "{{command={command},args=[{}],env_vars=[{names}]}}",
                    all(args)
                )
            }
            Runs::Address { url } => {
                let mut out = format!("{{url={}", quoted(url));
                let (bearer, others): (Vec<_>, Vec<_>) = self
                    .headers
                    .iter()
                    .partition(|h| h.0.eq_ignore_ascii_case(BEARER));
                if let Some((_, var)) = bearer.first() {
                    out += &format!(",bearer_token_env_var={}", quoted(var));
                }
                if !others.is_empty() {
                    let one = |h: &&(String, String)| format!("{}={}", quoted(&h.0), quoted(&h.1));
                    let all: Vec<String> = others.iter().map(one).collect();
                    out += &format!(",env_http_headers={{{}}}", all.join(","));
                }
                out + "}"
            }
        })
    }

    /// Why this agent can't have it.
    pub fn unfit(&self, agent: AgentKind) -> Option<&'static str> {
        (agent == AgentKind::Codex && self.is_sse())
            .then_some("Codex can’t use this older kind of address.")
    }

    /// The agent's own command that adds it to the user's settings there. `Err`: why Savrion can't run it, with the
    /// command for the user to finish when there is one.
    pub fn own_command(&self, agent: AgentKind) -> Result<Vec<String>, (Option<String>, String)> {
        let words = |l: &[&str]| l.iter().map(|w| w.to_string()).collect::<Vec<_>>();
        let mut all = words(&["mcp", "add"]);
        match (agent, &self.runs) {
            (AgentKind::Claude, Runs::Program { command, args }) => {
                all.extend(words(&["--scope", "user", &self.name]));
                for name in &self.names {
                    all.extend(words(&["-e", &format!("{name}=${{{name}}}")]));
                }
                all.extend(words(&["--", command]));
                all.extend(args.iter().cloned());
            }
            (AgentKind::Claude, Runs::Address { url }) => {
                let kind = if self.is_sse() { "sse" } else { "http" };
                all.extend(words(&[
                    "--scope",
                    "user",
                    "--transport",
                    kind,
                    &self.name,
                    url,
                ]));
                for h in &self.headers {
                    all.extend(words(&[
                        "--header",
                        &format!("{}: {}", h.0, self.header(h)),
                    ]));
                }
            }
            (AgentKind::Codex, _) if self.is_sse() => {
                return Err((None, "Codex can’t use this older kind of address.".into()));
            }
            (AgentKind::Codex, Runs::Program { command, args }) => {
                all.push(self.name.clone());
                for name in &self.names {
                    all.extend(words(&["--env", &format!("{name}=…")]));
                }
                all.extend(words(&["--", command]));
                all.extend(args.iter().cloned());
                if !self.names.is_empty() {
                    let why = "Codex writes the value itself in its settings, so fill that in and run it yourself.";
                    return Err((Some(line(agent, &all)), why.into()));
                }
            }
            (AgentKind::Codex, Runs::Address { url }) => {
                all.extend(words(&[&self.name, "--url", url]));
                for (name, var) in &self.headers {
                    if !name.eq_ignore_ascii_case(BEARER) {
                        let why =
                            format!("Codex’s own command has no place for the header {name}.");
                        return Err((None, why));
                    }
                    all.extend(words(&["--bearer-token-env-var", var]));
                }
            }
            _ => return Err((None, "This agent has no command for it.".into())),
        }
        Ok(all)
    }
}

/// A text as TOML and JSON both write it.
fn quoted(text: &str) -> String {
    Value::from(text).to_string()
}

/// For `Plugs::raw` with Codex: takes the place of a server with this name that a plugin brings.
pub fn off() -> Value {
    json!({ "command": "off", "enabled": false })
}

/// A value of JSON as TOML has it, on one line. TOML has no null, so that is left out.
fn toml(v: &Value) -> String {
    match v {
        Value::Object(all) => {
            let one = all
                .iter()
                .filter(|(_, v)| !v.is_null())
                .map(|(k, v)| format!("{}={}", quoted(k), toml(v)));
            format!("{{{}}}", one.collect::<Vec<_>>().join(","))
        }
        Value::Array(all) => format!(
            "[{}]",
            all.iter()
                .filter(|v| !v.is_null())
                .map(toml)
                .collect::<Vec<_>>()
                .join(",")
        ),
        v => v.to_string(),
    }
}

/// A command as someone would type it.
pub fn line(agent: AgentKind, args: &[String]) -> String {
    let name = if agent == AgentKind::Codex {
        "codex"
    } else {
        "claude"
    };
    let one = |w: &String| match w.is_empty() || w.contains([' ', '"', '$', '&', '|']) {
        true => format!("\"{w}\""),
        false => w.clone(),
    };
    let words = args.iter().map(one);
    std::iter::once(name.to_string())
        .chain(words)
        .collect::<Vec<_>>()
        .join(" ")
}

/// What the user types in a terminal to sign in to a server.
fn sign_in(agent: AgentKind, name: &str) -> PlugState {
    let words = ["mcp", "login", name].map(String::from);
    PlugState::SignIn {
        how: line(agent, &words),
    }
}

impl Plugs {
    /// Puts it in what Claude gets with `--settings`. Those only count for this one Claude.
    pub(crate) fn claude_settings(&self, settings: &mut Value) {
        let each = |names: &[String], v: Value| -> Map<String, Value> {
            names.iter().map(|n| (n.clone(), v.clone())).collect()
        };
        if !self.skills.is_empty() {
            settings["skillOverrides"] = each(&self.skills, "off".into()).into();
        }
        if !self.plugins.is_empty() || !self.on.is_empty() {
            let mut all = each(&self.on, true.into());
            all.extend(each(&self.plugins, false.into()));
            settings["enabledPlugins"] = all.into();
        }
        if !self.servers.is_empty() {
            let one = |n: &String| json!({ "serverName": n });
            settings["deniedMcpServers"] = self.servers.iter().map(one).collect();
        }
    }

    /// For `--mcp-config`.
    pub(crate) fn claude_servers(&self, env: &[(String, String)]) -> Option<String> {
        let there = |name: &str| {
            env.iter().any(|(n, _)| n == name)
                || std::env::var_os(name).is_some_and(|v| !v.is_empty())
        };
        let all = self
            .added
            .iter()
            .map(|s| (s.name.clone(), s.for_claude(there)));
        let all: Map<String, Value> = self.raw.iter().cloned().chain(all).collect();
        (!all.is_empty()).then(|| json!({ "mcpServers": all }).to_string())
    }

    /// Each for a `-c` of Codex. One table for all servers, because a name can have a dot in it.
    pub(crate) fn codex_settings(&self) -> Vec<String> {
        let off = self
            .servers
            .iter()
            .map(|n| format!("{}={{enabled=false}}", quoted(n)));
        let added = self
            .added
            .iter()
            .filter_map(|s| Some(format!("{}={}", quoted(&s.name), s.for_codex()?)));
        let raw = self
            .raw
            .iter()
            .map(|(n, v)| format!("{}={}", quoted(n), toml(v)));
        let servers: Vec<String> = off.chain(raw).chain(added).collect();
        let off = self
            .skills
            .iter()
            .map(|n| format!("{{name={},enabled=false}}", quoted(n)));
        let at = self
            .skills_at
            .iter()
            .map(|p| format!("{{path={},enabled=false}}", quoted(&p.to_string_lossy())));
        let skills: Vec<String> = off.chain(at).collect();
        let mut all = vec![];
        if !servers.is_empty() {
            all.push(format!("mcp_servers={{{}}}", servers.join(",")));
        }
        if !skills.is_empty() {
            all.push(format!("skills.config=[{}]", skills.join(",")));
        }
        all
    }
}

/// Every server that Claude tells about, with what is known of it. One that still starts isn't in it.
pub(crate) fn claude_says(all: &Value) -> Vec<(String, PlugState)> {
    let one = |s: &Value| {
        let name = s["name"].as_str()?;
        let state = match s["status"].as_str()? {
            "connected" => PlugState::Works,
            "needs-auth" => sign_in(AgentKind::Claude, name),
            "failed" => failed(
                AgentKind::Claude,
                name,
                s["error"].as_str().unwrap_or_default(),
            ),
            _ => return None,
        };
        Some((name.to_string(), state))
    };
    all.as_array()
        .into_iter()
        .flatten()
        .filter_map(one)
        .collect()
}

/// One message of Codex about one server.
pub(crate) fn codex_says(p: &Value) -> Option<(String, PlugState)> {
    let name = p["name"].as_str()?;
    let why = p["error"].as_str().unwrap_or_default();
    let state = match p["status"].as_str()? {
        "ready" => PlugState::Works,
        "failed" if p["failureReason"] == "reauthenticationRequired" => {
            sign_in(AgentKind::Codex, name)
        }
        "failed" => failed(AgentKind::Codex, name, why),
        _ => return None,
    };
    Some((name.to_string(), state))
}

/// Plain words for what is known, otherwise the program's own words on one line.
fn failed(agent: AgentKind, name: &str, said: &str) -> PlugState {
    let low = said.to_lowercase();
    let has = |all: &[&str]| all.iter().any(|w| low.contains(w));
    let why = if has(&[
        "not logged in",
        "unauthorized",
        "auth required",
        "requires authentication",
    ]) {
        return sign_in(agent, name);
    } else if has(&[
        "enoent",
        "program not found",
        "cannot find the file",
        "no such file",
    ]) {
        "Its program isn’t on this computer.".into()
    } else if has(&["timed out", "timeout"]) {
        "It didn’t answer in time.".into()
    } else if has(&[
        "econnrefused",
        "error sending request",
        "fetch failed",
        "unable to connect",
    ]) {
        "Its address doesn’t answer.".into()
    } else if has(&["connection closed", "transport channel closed"]) {
        "It stopped as soon as it started.".into()
    } else if said.trim().is_empty() {
        "It doesn’t work, and didn’t say why.".into()
    } else {
        one_line(said)
    };
    PlugState::Failed { why }
}

/// Starts only the servers with these names, through their agent, and ends them again. No message is sent.
pub async fn try_servers(
    agent: AgentKind,
    plugs: Plugs,
    names: &[String],
    env: &[(String, String)],
) -> Result<Vec<(String, PlugState)>, Problem> {
    match agent {
        AgentKind::Claude => crate::claude::try_servers(plugs, names, env).await,
        AgentKind::Codex => crate::codex::try_servers(plugs, names, env).await,
        _ => Err(problem(
            ProblemKind::Other,
            "Savrion can’t look at the tools of this agent.",
            None,
        )),
    }
}

/// Runs one command of the agent itself, such as `claude mcp add`, after the user saw it and said yes.
pub async fn run_own(
    agent: AgentKind,
    args: &[String],
    env: &[(String, String)],
) -> Result<(), Problem> {
    own_says(agent, args, env, Duration::from_secs(60))
        .await
        .map(drop)
}

/// The same, with what it says. A plugin is got from the internet, so that can take longer.
pub async fn own_says(
    agent: AgentKind,
    args: &[String],
    env: &[(String, String)],
    most: Duration,
) -> Result<String, Problem> {
    let name = crate::name(agent);
    let missing = || {
        problem(
            ProblemKind::AgentMissing,
            &format!("{name} isn’t installed on this computer."),
            None,
        )
    };
    crate::ready().await;
    let exe = crate::installed::find(agent).ok_or_else(missing)?;
    // Adding a server can open the browser for its sign-in.
    let mut c = crate::job::command_apart(exe);
    crate::accounts::give(&mut c, env);
    c.args(args);
    c.current_dir(std::env::temp_dir())
        .stdin(std::process::Stdio::null());
    let cannot = |detail: String| {
        problem(
            ProblemKind::Other,
            &format!("{name} didn’t do this."),
            Some(detail),
        )
    };
    let out = tokio::time::timeout(most, c.output()).await;
    let out = out
        .map_err(|_| cannot(format!("no answer in {} seconds", most.as_secs())))?
        .map_err(|e| cannot(e.to_string()))?;
    match out.status.success() {
        true => Ok(String::from_utf8_lossy(&out.stdout).into_owned()),
        false => Err(cannot(
            one_line(&String::from_utf8_lossy(&out.stderr))
                .chars()
                .take(600)
                .collect(),
        )),
    }
}

#[cfg(test)]
#[path = "plugs_tests.rs"]
mod tests;
