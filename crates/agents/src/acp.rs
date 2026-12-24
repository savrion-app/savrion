//! Agents that speak the Agent Client Protocol (ACP): OpenCode, and any other that the user adds.
//!
//! Version 1 of the protocol, as in `agent-client-protocol-schema` 1.25.0 for Rust and `@agentclientprotocol/sdk` 2.15.0
//! for TypeScript (December 2026), https://agentclientprotocol.com. One message of JSON-RPC 2.0 on each line.
//!
//! Claude Code and Codex have their own connection, which can do more.

mod aider;
mod aider_settings;
pub mod bridge;
mod harmless;
pub mod known;
mod opencode;
mod own;
mod steps;
mod talk;
mod term;
mod tools;

#[cfg(all(test, windows))]
#[path = "acp/aider_tests.rs"]
mod aider_tests;
#[cfg(all(test, windows))]
mod opencode_tests;
#[cfg(all(test, windows))]
#[path = "acp/page_tests.rs"]
mod page_tests;
#[cfg(all(test, windows))]
#[path = "acp/tests.rs"]
mod tests;

use crate::job::{Job, command};
use crate::*;
pub use own::{
    Own, Program, asks_first, did_unasked, from_line, name, on_unasked, saw_unasked, use_own,
};
use serde_json::{Value, json};
use std::io::Error;
use std::process::Stdio;
use steps::text;
use talk::{Begin, Talk};
use term::Heard;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, Command};
use tokio::sync::mpsc::unbounded_channel;
use tokio::time::timeout;

const VERSION: u64 = 1;

/// How long an agent may say nothing while it starts. Long, because `npx` can have to get it first.
const PATIENCE: Duration = Duration::from_secs(120);

fn hello() -> Value {
    json!({
        "protocolVersion": VERSION,
        // What an agent asks of us, we can keep safe. So we offer all of it.
        "clientCapabilities": {
            "fs": { "readTextFile": true, "writeTextFile": true },
            "terminal": true,
            "elicitation": { "form": {}, "url": {} },
            "session": { "compaction": {} },
        },
        "clientInfo": { "name": "savrion", "title": "Savrion", "version": env!("CARGO_PKG_VERSION") },
    })
}

/// Our id for the models of an agent that tells them the older way, apart from its other choices.
const MODEL: &str = "\0model";

/// The models as older agents tell them (`models` with `session/set_model`), as one choice like the others.
fn older_models(models: &Value) -> Option<Value> {
    let all = models["availableModels"].as_array()?;
    let one = |m: &Value| Some(json!({ "value": m["modelId"].as_str()?, "name": m["name"] }));
    let options: Vec<Value> = all.iter().filter_map(one).collect();
    (!options.is_empty()).then(|| {
        json!({ "id": MODEL, "category": "model", "currentValue": models["currentModelId"], "options": options })
    })
}

/// One of the choices that an agent offers, by its kind.
fn option<'a>(all: &'a [Value], category: &str) -> Option<&'a Value> {
    all.iter()
        .find(|o| o["category"] == category && o["options"].is_array())
}

/// What can be chosen there, each with its name. They can be in groups.
fn values(option: &Value) -> Vec<(String, String)> {
    let list = |v: &Value| v["options"].as_array().cloned().unwrap_or_default();
    let all = list(option).into_iter().flat_map(|o| {
        if o["options"].is_array() {
            list(&o)
        } else {
            vec![o]
        }
    });
    let one = |o: Value| Some((o["value"].as_str()?.to_string(), one_line(text(&o["name"]))));
    all.filter_map(one).collect()
}

fn effort(name: &str) -> Option<Effort> {
    let name: String = name
        .to_lowercase()
        .chars()
        .filter(|c| c.is_ascii_alphabetic())
        .collect();
    Some(match name.as_str() {
        "low" | "minimal" => Effort::Low,
        "medium" => Effort::Medium,
        "high" => Effort::High,
        "xhigh" | "extra" | "extrahigh" => Effort::Extra,
        "max" | "maximum" => Effort::Max,
        _ => return None,
    })
}

pub async fn start(kind: AgentKind, how: Start) -> Result<Session, Problem> {
    launch(kind, how, PATIENCE)
        .await
        .map(|(session, _)| session)
}

/// What the agent writes to us.
type AgentOut = BufReader<Box<dyn AsyncRead + Unpin + Send>>;

/// An agent that runs, and the pipes to it.
struct Ran {
    child: Proc,
    job: Job,
    out: AgentOut,
    to: UnboundedSender<Value>,
    errors: tokio::task::JoinHandle<String>,
}

/// Its own process, or a part of Savrion that speaks ACP for a program that doesn't.
enum Proc {
    Child(Box<Child>),
    Inside(Option<tokio::task::JoinHandle<()>>),
}

impl Proc {
    fn id(&self) -> Option<u32> {
        match self {
            Proc::Child(c) => c.id(),
            Proc::Inside(_) => None,
        }
    }

    /// Until it ended, with its exit code when it has one.
    async fn wait(&mut self) -> Option<String> {
        match self {
            Proc::Child(c) => c.wait().await.ok().map(|c| c.to_string()),
            Proc::Inside(task) => {
                if let Some(t) = task.as_mut() {
                    let _ = t.await;
                    *task = None;
                }
                None
            }
        }
    }

    fn start_kill(&mut self) {
        match self {
            Proc::Child(c) => drop(c.start_kill()),
            Proc::Inside(task) => task.iter().for_each(|t| t.abort()),
        }
    }
}

/// Starts what speaks ACP for this agent: its program, or for Aider Savrion's own part that runs it.
fn begin(kind: AgentKind, c: Command) -> Result<Ran, Error> {
    match own::known_of(kind).map(|k| k.speaks) {
        Some(known::Speaks::Aider) => aider::spawn(c),
        _ => spawn(c),
    }
}

// A diagnostic can contain an entire request, including credentials absent from the project's .env.
// Omit the whole diagnostic when it looks sensitive. Values can span lines and contain punctuation.
const HIDDEN: &str = "Details hidden because they may contain a key.";

fn sensitive(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    let markers = [
        "authorization",
        "bearer",
        "basic ",
        "cookie",
        "password",
        "passwd",
        "secret",
        "credential",
        "api_key",
        "api-key",
        "api key",
        "apikey",
        "private key",
        "--key",
        "github_pat_",
        "ghp_",
        "gho_",
        "ghu_",
        "ghs_",
        "ghr_",
        "glpat-",
        "sk-",
        "sk_live_",
        "rk_live_",
        "whsec_",
        "xoxb-",
        "xoxp-",
        "aiza",
        "npm_",
        "hf_",
        "dop_v1_",
        "akia",
        "eyj",
    ];
    let assignment = lower.contains(['=', ':'])
        && ["key", "token", "auth", "pwd", "pass"]
            .iter()
            .any(|m| lower.contains(m));
    let mut opaque = text.split(|c: char| !c.is_ascii_alphanumeric() && !"_-/+=".contains(c));
    assignment
        || lower.split_whitespace().any(|word| word.ends_with("token"))
        || (lower.contains("://") && lower.contains('@'))
        || markers.iter().any(|m| lower.contains(m))
        || opaque.any(|s| {
            s.len() >= 24
                && s.bytes().any(|b| b.is_ascii_digit())
                && s.bytes().any(|b| b.is_ascii_alphabetic())
        })
}

fn spawn(mut c: Command) -> Result<Ran, Error> {
    c.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = c.spawn()?;
    crate::leftovers::agent(&child);
    let job = Job::new(&child)?;
    let pipes = (child.stdin.take(), child.stdout.take(), child.stderr.take());
    let (Some(mut stdin), Some(stdout), Some(mut stderr)) = pipes else {
        return Err(Error::other("no pipes"));
    };
    // Writing apart from reading: otherwise both sides can wait for each other with full pipes.
    let (to, mut lines) = unbounded_channel::<Value>();
    tokio::spawn(async move {
        while let Some(line) = lines.recv().await {
            let line = format!("{line}\n");
            if stdin.write_all(line.as_bytes()).await.is_err() || stdin.flush().await.is_err() {
                return;
            }
        }
    });
    // Keep draining even when the diagnostic is too long. A tail could start halfway through a key.
    let errors = tokio::spawn(async move {
        let (mut all, mut part) = (vec![], [0; 4096]);
        while let Ok(n @ 1..) = stderr.read(&mut part).await {
            if all.len() <= part.len() {
                all.extend_from_slice(&part[..n]);
            }
        }
        let text = String::from_utf8_lossy(&all);
        if all.len() > part.len() || sensitive(&text) {
            return HIDDEN.into();
        }
        text.trim().to_string()
    });
    Ok(Ran {
        child: Proc::Child(Box::new(child)),
        job,
        out: BufReader::new(Box::new(stdout)),
        to,
        errors,
    })
}

fn command_of(kind: AgentKind, program: &Program) -> Command {
    let mut c = command(&program.exe);
    c.args(&program.args);
    if kind == AgentKind::OpenCode {
        c.envs(opencode::env(None));
    }
    if let Some(known) = own::known_of(kind) {
        c.envs(known.env().iter().copied());
    }
    c
}

/// Also gives the number of the process. Tests need it, to crash it.
async fn launch(
    kind: AgentKind,
    mut how: Start,
    patience: Duration,
) -> Result<(Session, u32), Problem> {
    let program = tokio::task::spawn_blocking(move || own::program(kind));
    let program = program.await.unwrap_or_else(|e| {
        Err(problem(
            ProblemKind::Other,
            "Something in Savrion broke.",
            Some(e.to_string()),
        ))
    })?;
    let words = crate::or_too_long(&format!("{} can't be started.", name(kind)), &how.cwd);
    let cannot = |e: Error| problem(ProblemKind::Other, &words, Some(e.to_string()));
    how.cwd = std::path::absolute(&how.cwd).map_err(cannot)?;
    let guard = crate::job::git_guard(&how.cwd, how.real).await;
    let mut c = command_of(kind, &program);
    // Those of Savrion and of the task first, so that they win nowhere over what keeps the files safe.
    c.envs(how.env.iter().map(|(k, v)| (k, v)));
    let through = how.plugs.through.take().zip(how.model.clone());
    if kind == AgentKind::OpenCode {
        c.envs(opencode::env(through.as_ref()));
    }
    if let Some((way, model)) = &through {
        // Not in `how.env`: the terminals of the agent get that too.
        c.envs(way.env(kind, model));
        how.model = crate::Through::model(kind, model);
    }
    c.envs(guard.iter().map(|(k, v)| (k, v)))
        .current_dir(&how.cwd);
    let ran = begin(kind, c).map_err(cannot)?;
    let number = ran.child.id().unwrap_or(0);
    let (tx, rx) = unbounded_channel();
    let (out, out_rx) = unbounded_channel();
    let (heard, hears) = unbounded_channel();
    // The terminals get what the task gives its agent too.
    let guard = how.env.iter().cloned().chain(guard).collect();
    let job = Some((Arc::new(ran.job.runs_for(&how.cwd)), number));
    let begin = Begin {
        kind,
        how,
        guard,
        job,
        patience,
    };
    let talk = Talk::new(out, ran.to, heard, begin);
    tokio::spawn(run(
        talk,
        rx,
        hears,
        ran.out,
        ran.child,
        ran.errors,
        name(kind),
    ));
    Ok((Session { tx, rx: out_rx }, number))
}

/// The next line. A letter that isn't UTF-8 doesn't end the conversation. None: there is nothing more.
async fn line(from: &mut AgentOut, part: &mut Vec<u8>) -> Option<String> {
    // `part` keeps what came when this is given up halfway.
    match from.read_until(b'\n', part).await {
        Ok(0) if part.is_empty() => None,
        Ok(_) => Some(String::from_utf8_lossy(&std::mem::take(part)).into_owned()),
        Err(_) => None,
    }
}

async fn run(
    mut talk: Talk,
    mut rx: UnboundedReceiver<In>,
    mut hears: UnboundedReceiver<Heard>,
    mut from: AgentOut,
    mut child: Proc,
    errors: tokio::task::JoinHandle<String>,
    name: String,
) {
    let mut closing = false;
    let mut part = vec![];
    // When the agent is gone, what it wrote is still read, but not for longer than this.
    let mut ended: Option<tokio::time::Instant> = None;
    while talk.over.is_none() && !(closing && !talk.is_busy()) {
        tokio::select! {
            biased;
            got = rx.recv(), if !closing => match got {
                None | Some(In::Close) => {
                    closing = true;
                    talk.command(In::Stop);
                }
                Some(command) => talk.command(command),
            },
            Some(heard) = hears.recv() => talk.heard(heard),
            said = line(&mut from, &mut part) => match said {
                Some(said) => talk.line(&said),
                None => break,
            },
            // Its programs got a copy of its output and keep it open, so the end of the output can come much later.
            _ = child.wait(), if ended.is_none() => {
                talk.end_programs();
                ended = Some(tokio::time::Instant::now() + Duration::from_secs(2));
            }
            _ = tokio::time::sleep_until(ended.unwrap_or_else(tokio::time::Instant::now)), if ended.is_some() => break,
            _ = tokio::time::sleep(Duration::from_millis(50)), if talk.waits() => {}
        }
        talk.tick();
    }
    let over = talk.over.take();
    if over.is_none() && closing {
        // Without a pipe an agent finishes writing and leaves. If not, it's ended below.
        talk.hang_up();
        let rest = async { while line(&mut from, &mut part).await.is_some() {} };
        let _ = timeout(Duration::from_secs(2), rest).await;
    }
    let code = match over.is_none() {
        true => timeout(Duration::from_secs(1), child.wait())
            .await
            .ok()
            .flatten(),
        false => None,
    };
    talk.end_programs();
    child.start_kill();
    let said = timeout(Duration::from_secs(1), errors)
        .await
        .ok()
        .and_then(Result::ok)
        .unwrap_or_default();
    talk.gone(match over {
        // What it complained about says more than we can.
        Some(Some(mut p)) if !said.is_empty() => {
            p.detail = Some(
                format!("{}\n{said}", p.detail.unwrap_or_default())
                    .trim()
                    .into(),
            );
            Some(p)
        }
        Some(problem) => problem,
        None if closing => None,
        None => {
            let code = code.unwrap_or_else(|| "no exit code".into());
            let detail = format!("{code}\n{said}").trim().to_string();
            Some(problem(
                ProblemKind::AgentCrashed,
                &format!("{name} stopped unexpectedly."),
                Some(detail),
            ))
        }
    });
}

/// What is known of an agent before it's asked anything.
pub fn unasked(kind: AgentKind, command: Option<String>, on: bool) -> AgentInfo {
    let preset = command.as_deref().and_then(known::of).map(|k| k.id.into());
    AgentInfo {
        kind,
        version: None,
        found: false,
        signed_in: None,
        models: vec![],
        subagent_models: vec![],
        limits: vec![],
        resets: None,
        estimates: vec![],
        key: None,
        old: None,
        acp: Some(AcpInfo {
            name: name(kind),
            command,
            on,
            trouble: None,
            asks_first: asks_first(kind),
            preset,
        }),
        accounts: vec![],
        usual: None,
        counts: vec![],
    }
}

/// Looks at an agent. One that is off is only looked for on the disk, and nothing of it starts. `models`: also ask which
/// models it has, when that needs a chat. An agent can keep that empty chat in its own list.
pub async fn check(mut info: AgentInfo, models: bool) -> AgentInfo {
    let (kind, on) = (info.kind, info.acp.as_ref().is_some_and(|a| a.on));
    let found = tokio::task::spawn_blocking(move || own::program(kind)).await;
    let program = match found {
        Ok(Ok(program)) => program,
        Ok(Err(p)) => {
            if let Some(acp) = info.acp.as_mut().filter(|a| a.command.is_some()) {
                acp.trouble = Some(p.text);
            }
            return info;
        }
        Err(_) => return info,
    };
    info.found = true;
    if !on {
        return info;
    }
    if kind == AgentKind::OpenCode {
        opencode::check(&mut info, &program).await;
        return info;
    }
    let trouble = look(&mut info, kind, &program, models).await.err();
    if trouble.is_some() {
        // The engine uses a version to decide it can skip opening a chat on the next check.
        info.version = None;
    }
    if let Some(acp) = &mut info.acp {
        acp.trouble = trouble;
    }
    info
}

/// Starts it, says hello, and ends it.
async fn look(
    info: &mut AgentInfo,
    kind: AgentKind,
    program: &Program,
    models: bool,
) -> Result<(), String> {
    let folder = std::env::temp_dir().join(format!("savrion-{}", new_id()));
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let mut c = command_of(kind, program);
    c.current_dir(&folder);
    let done = match begin(kind, c) {
        Ok(mut ran) => {
            let done = greet(info, &mut ran, &folder, models).await;
            ran.job.end();
            ran.child.start_kill();
            let _ = timeout(Duration::from_secs(2), ran.child.wait()).await;
            done
        }
        Err(e) => Err(format!("It couldn't start: {e}")),
    };
    let _ = std::fs::remove_dir_all(&folder);
    done
}

/// What an agent answers, word for word, to hello and to a new chat. Started exactly as a check starts it. Only for
/// `examples/acp-probe.rs`, which tries real agents; Savrion itself uses `check`.
#[doc(hidden)]
pub async fn probe(kind: AgentKind) -> Result<(Value, Option<Value>), String> {
    let program = tokio::task::spawn_blocking(move || own::program(kind))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|p| p.text)?;
    let folder = std::env::temp_dir().join(format!("savrion-{}", new_id()));
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let mut c = command_of(kind, &program);
    c.current_dir(&folder);
    let done = match begin(kind, c) {
        Ok(mut ran) => {
            let hello = ask(&mut ran, 1, "initialize", hello()).await;
            let new = match &hello {
                Ok(h) if h.get("result").is_some() => {
                    let params = json!({ "cwd": folder, "mcpServers": [] });
                    Some(ask(&mut ran, 2, "session/new", params).await)
                }
                _ => None,
            };
            ran.job.end();
            ran.child.start_kill();
            let _ = timeout(Duration::from_secs(2), ran.child.wait()).await;
            let said = timeout(Duration::from_secs(1), ran.errors)
                .await
                .ok()
                .and_then(Result::ok)
                .unwrap_or_default();
            let with = |e: String| match said.is_empty() {
                true => e,
                false => format!("{e} It said: {}", one_line(&said)),
            };
            hello
                .map_err(with)
                .map(|h| (h, new.map(|n| n.unwrap_or_else(|e| json!({ "probe": e })))))
        }
        Err(e) => Err(format!("It couldn't start: {e}")),
    };
    let _ = std::fs::remove_dir_all(&folder);
    done
}

/// The agent wants a sign-in, or to be set up, before it opens a chat: ACP's own number for that, or words that say so.
/// Goose 1.64 answers -32603 with "Configuration value not found: GOOSE_PROVIDER" until a provider is chosen.
fn wants_sign_in(error: &Value) -> bool {
    if error["code"] == -32000 {
        return true;
    }
    let said = format!("{} {}", text(&error["message"]), error["data"]).to_lowercase();
    [
        "authentication required",
        "not authenticated",
        "sign in",
        "log in",
        "resolve provider",
    ]
    .iter()
    .any(|w| said.contains(w))
}

fn checked_chat(new: &Value) -> Result<Option<&Value>, String> {
    if new.get("error").is_some_and(wants_sign_in) {
        return Ok(None);
    }
    let chat = &new["result"];
    let id = chat["sessionId"].as_str().unwrap_or_default();
    if new.get("error").is_some() || id.trim().is_empty() {
        return Err("The agent started but couldn't open a chat.".into());
    }
    Ok(Some(chat))
}

async fn greet(
    info: &mut AgentInfo,
    ran: &mut Ran,
    folder: &std::path::Path,
    models: bool,
) -> Result<(), String> {
    let hello = ask(ran, 1, "initialize", hello()).await?;
    if let Some(why) = hello["error"]["message"].as_str() {
        return Err(format!("It couldn't start: {}", one_line(why)));
    }
    let r = &hello["result"];
    if r["protocolVersion"].as_u64() != Some(VERSION) {
        return Err("It doesn't speak version 1 of the Agent Client Protocol.".into());
    }
    info.version = Some(one_line(text(&r["agentInfo"]["version"])));
    if !models {
        return Ok(());
    }
    let new = ask(
        ran,
        2,
        "session/new",
        json!({ "cwd": folder, "mcpServers": [] }),
    )
    .await?;
    let Some(chat) = checked_chat(&new)? else {
        info.signed_in = Some(false);
        return Ok(());
    };
    let mut options = chat["configOptions"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    if option(&options, "model").is_none() {
        options.extend(older_models(&chat["models"]));
    }
    let efforts = option(&options, "thought_level")
        .map(values)
        .unwrap_or_default();
    let mut efforts: Vec<Effort> = efforts
        .iter()
        .filter_map(|(v, n)| effort(v).or(effort(n)))
        .collect();
    efforts.sort_by_key(|e| *e as u8);
    efforts.dedup();
    if let Some(all) = option(&options, "model") {
        let now = &all["currentValue"];
        let one = |(id, name): (String, String)| Model {
            default: *now == id.as_str(),
            name: if name.is_empty() { id.clone() } else { name },
            id,
            efforts: efforts.clone(),
        };
        info.models = values(all).into_iter().map(one).collect();
    }
    // Nobody needs that chat.
    let can = &r["agentCapabilities"]["sessionCapabilities"];
    for method in ["delete", "close"] {
        if can[method].is_object() {
            let params = json!({ "sessionId": chat["sessionId"] });
            let _ = timeout(
                Duration::from_secs(3),
                ask(ran, 3, &format!("session/{method}"), params),
            )
            .await;
            break;
        }
    }
    Ok(())
}

/// Asks one thing and waits for the answer. Says no to whatever the agent asks meanwhile.
async fn ask(ran: &mut Ran, id: u64, method: &str, params: Value) -> Result<Value, String> {
    let gone = || "It stopped right after it started.".to_string();
    let put = |v: Value| ran.to.send(v).map_err(|_| gone());
    put(json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }))?;
    let mut part = vec![];
    let answer = async {
        while let Some(said) = line(&mut ran.out, &mut part).await {
            let Ok(v) = serde_json::from_str::<Value>(&said) else {
                continue;
            };
            match (v["method"].is_string(), v.get("id")) {
                (false, Some(i)) if *i == id => return Ok(v),
                (true, Some(i)) => {
                    let error =
                        json!({ "code": -32601, "message": "Savrion only says hello now." });
                    put(json!({ "jsonrpc": "2.0", "id": i, "error": error }))?;
                }
                _ => {}
            }
        }
        Err(gone())
    };
    timeout(PATIENCE / 2, answer)
        .await
        .unwrap_or_else(|_| Err("It started, but it didn't answer.".into()))
}

async fn output(mut c: Command) -> Option<String> {
    let out = timeout(Duration::from_secs(30), c.stdin(Stdio::null()).output())
        .await
        .ok()?
        .ok()?;
    Some(String::from_utf8_lossy(&out.stdout).into_owned())
}
