//! Starts the `claude` that the user installed, unchanged, and looks at what is installed.

use crate::chat::{Chat, crashed, effort_name, limit_name, mode_name, skills_in};
use crate::job::{Job, command};
use crate::*;
use serde_json::{Value, json};
use std::ffi::OsString;
use std::io::Error;
use std::path::Path;
use std::process::Stdio;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader, Lines};
use tokio::process::{Child, ChildStdout, Command};
use tokio::sync::mpsc::unbounded_channel;
use tokio::time::timeout;

#[path = "claude_servers.rs"]
mod servers;
pub(crate) use servers::{sign_in_to, sign_out_of, try_servers};
#[path = "claude_there.rs"]
pub(crate) mod there;

/// How Claude talks to us.
const TALK: [&str; 9] = [
    "-p",
    "--input-format=stream-json",
    "--output-format=stream-json",
    "--verbose",
    "--include-partial-messages",
    "--replay-user-messages",
    "--permission-prompt-tool=stdio",
    // Also brings the notes that Claude 5 writes between its steps. "updates" would bring only those, but Claude Code 2.1
    // refuses that word. So the window picks them out (`noteOf` in rows.ts).
    "--thinking-display=summarized",
    // Not "project": a project's own settings can start programs without asking, and the agent can edit that file.
    "--setting-sources=user",
];

/// Every tool that does something, so that Claude also asks if our hook ever fails. And no hooks from
/// settings: one that approves permissions would answer before the user does. Our own hook stays on.
fn settings(plugs: &Plugs) -> String {
    let ask = [
        "Bash",
        "PowerShell",
        "Read",
        "Glob",
        "Grep",
        "Edit",
        "Write",
        "NotebookEdit",
        "WebFetch",
        "WebSearch",
    ];
    let env: serde_json::Map<String, Value> =
        fixed().into_iter().map(|(k, v)| (k, json!(v))).collect();
    // `idleCompaction`: by itself Claude sums up a long chat when nobody uses it for a while. That forgets things and costs
    // tokens, so it only happens when the user asks for it or when the chat is full. Older versions don't know the name.
    let mut all = json!({ "disableAllHooks": true, "permissions": { "ask": ask }, "env": env, "idleCompaction": false });
    plugs.claude_settings(&mut all);
    all.to_string()
}

/// Also in the settings, because those win over the environment.
const ENV: [(&str, &str); 3] = [
    // Claude would read every `@path` in a message by itself and give the file to the model, without a question,
    // also outside the project. Files the user picked are sent by us. This also ends the notes about plan mode and
    // skills, which we send ourselves, and some that don't matter here.
    ("CLAUDE_CODE_DISABLE_ATTACHMENTS", "1"),
    // Without those notes the model wouldn't know the names of tools that wait to be searched for.
    ("ENABLE_TOOL_SEARCH", "false"),
    // Each command starts at the top of the project, so that the user can judge it without knowing the one before.
    ("CLAUDE_BASH_MAINTAIN_PROJECT_WORKING_DIR", "1"),
];

fn fixed() -> Vec<(String, String)> {
    #[cfg(test)]
    if let Some(trial) = trial::NOW.lock().unwrap().clone() {
        return trial.env;
    }
    ENV.iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

/// Only in tests: other settings than ours, to compare what the model gets with each.
#[cfg(test)]
pub(crate) mod trial {
    use std::sync::Mutex;

    #[derive(Clone)]
    pub struct Trial {
        /// In the place of `ENV`.
        pub env: Vec<(String, String)>,
        /// Our note after a message with an at sign.
        pub at: bool,
        /// Our notes about skills and Plan first.
        pub notes: bool,
        /// What isn't in its environment at all.
        pub gone: Vec<&'static str>,
    }

    pub static NOW: Mutex<Option<Trial>> = Mutex::new(None);
    /// What Claude Code wrote to us, as it came.
    pub static LINES: Mutex<Vec<String>> = Mutex::new(vec![]);
}

/// How long the first turn waits for tool servers that are still starting. With `--mcp-config` Claude Code waits for every
/// server of the user, up to 30 seconds. This is what it does itself without that: 2 seconds, so quick servers still have
/// their tools in the first turn, and slow ones go on starting and have them later. From 2.1.274; older ones don't know it.
/// Not in the settings: there it would win over the user's own.
const SERVERS_WAIT: (&str, &str) = ("CLAUDE_CODE_MCP_STARTUP_WAIT_MS", "2000");

/// None: the user chose it, and Claude gets that one from our own environment. What another Claude Code around us has is
/// left out by `with_env`, so then it's ours again.
fn servers_wait(there: impl Fn(&str) -> bool) -> Option<(&'static str, &'static str)> {
    (there("CLAUDECODE") || !there(SERVERS_WAIT.0)).then_some(SERVERS_WAIT)
}

pub async fn start(how: Start) -> Result<Session, Problem> {
    launch(how).await.map(|(session, _)| session)
}

/// Which chat it goes on with, if any, and whether it keeps this one.
fn which_chat(how: &Start) -> Vec<OsString> {
    let mut args: Vec<OsString> = vec![];
    if let Some(session) = &how.resume {
        let moved = chat_elsewhere(&config_folder(&how.env), session, &how.cwd);
        args.push("--resume".into());
        args.push(moved.map_or_else(|| session.into(), PathBuf::into_os_string));
        if how.fork {
            args.push("--fork-session".into());
            if let Some(at) = &how.at {
                args.extend(["--resume-session-at".into(), at.into()]);
            }
        }
    }
    if how.aside {
        args.push("--no-session-persistence".into());
    }
    args
}

/// This chat in Claude Code's own terminal: https://code.claude.com/docs/en/cli-reference. Its rules are those of the chat, as
/// far as Claude Code can hold them itself. `config`: the folder where it keeps its chats.
pub(crate) fn own_terminal(exe: &Path, how: &Start, config: &Path, session: &str) -> Command {
    let mut c = with_env(crate::job::command_apart(exe), &how.env);
    // Here it is a terminal, so it gives itself its own name.
    c.env_remove("CLAUDE_CODE_ENTRYPOINT");
    // Otherwise one key moves the chat to the background, and there it goes on after this terminal closed.
    c.env("CLAUDE_CODE_DISABLE_AGENT_VIEW", "1");
    let moved = chat_elsewhere(config, session, &how.cwd);
    c.arg("--resume")
        .arg(moved.map_or_else(|| session.into(), PathBuf::into_os_string));
    let mode = match how.setting {
        Setting::PlanFirst => "plan",
        Setting::AskMe => "default",
        Setting::Automatic => "acceptEdits",
        Setting::OnItsOwn => "bypassPermissions",
    };
    c.arg(format!("--permission-mode={mode}"))
        // As in the chat: an agent could have changed the settings in the project, and those start programs.
        .arg("--setting-sources=user");
    if !is_far(&how.cwd) {
        c.env("CLAUDE_CODE_ADDITIONAL_DIRECTORIES_CLAUDE_MD", "1")
            .arg("--add-dir")
            .arg(&how.cwd);
    }
    if let Some(model) = &how.model {
        c.arg(format!("--model={model}"));
    }
    if let Some(effort) = how.effort {
        c.arg(format!("--effort={}", effort_name(effort)));
    }
    c
}

/// Also gives the number of the process. Tests need it, to crash it.
pub async fn launch(mut how: Start) -> Result<(Session, u32), Problem> {
    let at = &how.cwd.clone();
    let cannot = |e: Error| {
        let text = crate::or_too_long("Claude Code can't be started.", at);
        problem(ProblemKind::Other, &text, Some(e.to_string()))
    };
    crate::ready().await;
    let exe = crate::installed::find(AgentKind::Claude).ok_or_else(|| {
        problem(
            ProblemKind::AgentMissing,
            "Claude Code isn't installed on this computer, or it's too old.",
            None,
        )
    })?;
    how.cwd = std::path::absolute(&how.cwd).map_err(cannot)?;
    if let Some(link) = crate::step::leaves(&how.cwd) {
        let text = "This project has a link to a place outside its folder, where Claude Code reads its \
            instructions. Claude Code would read it without asking. Remove the link, or make it a normal file.";
        return Err(problem(ProblemKind::Other, text, Some(link)));
    }
    if crate::key::must_look() && !crate::accounts::is_other(&how.env) {
        look_for_plan(&exe, &how.env).await;
    }
    let mut c = with_env(command(exe), &how.env);
    c.args(TALK).arg("--settings").arg(settings(&how.plugs));
    if let Some(added) = how.plugs.claude_servers(&how.env) {
        c.arg(format!("--mcp-config={added}"));
    }
    if let Some(folder) = &how.plugs.folder {
        c.arg("--plugin-dir").arg(folder);
    }
    c.arg(format!("--permission-mode={}", mode_name(how.setting)));
    // Reads the CLAUDE.md of the project, without its settings. `step::leaves` checks what it reads.
    // Newer ones refuse a folder on another computer there. Then the text itself goes along.
    let far = is_far(&how.cwd);
    if !far {
        c.env("CLAUDE_CODE_ADDITIONAL_DIRECTORIES_CLAUDE_MD", "1")
            .arg("--add-dir")
            .arg(&how.cwd);
    }
    let alone = if how.setting == Setting::OnItsOwn {
        crate::ALONE
    } else {
        ""
    };
    c.arg("--append-system-prompt")
        .arg(format!("{alone}{}", crate::DRAWS));
    c.envs(fixed());
    #[cfg(test)]
    if let Some(trial) = trial::NOW.lock().unwrap().as_ref() {
        trial.gone.iter().for_each(|name| {
            c.env_remove(name);
        });
    }
    c.envs(servers_wait(|name| std::env::var_os(name).is_some()));
    c.envs(crate::job::git_guard(&how.cwd, how.real).await);
    if let Some(model) = &how.model {
        c.arg(format!("--model={model}"));
    }
    if let Some(effort) = how.effort {
        c.arg(format!("--effort={}", effort_name(effort)));
    }
    c.args(which_chat(&how));
    c.current_dir(&how.cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = c.spawn().map_err(cannot)?;
    crate::leftovers::agent(&child);
    // It runs no step before it reads our first line, so everything a step starts ends up in the job.
    let job = Arc::new(Job::new(&child).map_err(cannot)?.runs_for(&how.cwd));
    let pipes = (child.stdin.take(), child.stdout.take(), child.stderr.take());
    let (Some(mut stdin), Some(stdout), Some(mut stderr)) = pipes else {
        return Err(cannot(Error::other("no pipes")));
    };

    // Writing apart from reading: otherwise both sides can wait for each other with full pipes.
    let (to, mut lines) = unbounded_channel::<Value>();
    tokio::spawn(async move {
        while let Some(line) = lines.recv().await {
            if stdin
                .write_all(format!("{line}\n").as_bytes())
                .await
                .is_err()
                || stdin.flush().await.is_err()
            {
                return;
            }
        }
    });
    // The last part of what it complains about.
    let errors = tokio::spawn(async move {
        let (mut all, mut part) = (vec![], [0; 4096]);
        while let Ok(n @ 1..) = stderr.read(&mut part).await {
            all.extend_from_slice(&part[..n]);
            all.drain(..all.len().saturating_sub(4096));
        }
        String::from_utf8_lossy(&all).trim().to_string()
    });

    let (tx, rx) = unbounded_channel();
    let (out, out_rx) = unbounded_channel();
    let number = child.id().unwrap_or(0);
    let config = config_folder(&how.env);
    let mut chat = Chat::new(out, to, &how, config.join("plans"), Some((job, number)));
    if far {
        let cwd = how.cwd.clone();
        let read = tokio::task::spawn_blocking(move || own_rules(&cwd));
        chat.has_rules(read.await.ok().flatten(), how.resume.is_none());
    }
    if let Some(session) = how.resume.clone() {
        let (said, at) = (std::mem::take(&mut how.said), how.at.clone());
        let check = move || {
            let file = chat_file(&config, &session)?;
            let saved = std::fs::read(&file).ok()?;
            let known = saved_texts(&saved);
            let lacks = crate::unsaved_note(&said, |s| known.contains(s.trim()));
            let tasks = saved_tasks(&file, &saved, at.as_deref());
            Some((lacks, skills_in(&saved), last_place(&saved), tasks))
        };
        let found = tokio::task::spawn_blocking(check).await.ok().flatten();
        (chat.unsaved, chat.skills_told, chat.place, chat.todos) = found.unwrap_or_default();
        if how.at.is_some() {
            chat.place = how.at.clone();
        }
    }
    tokio::spawn(run(chat, rx, BufReader::new(stdout).lines(), child, errors));
    Ok((Session { tx, rx: out_rx }, number))
}

async fn run(
    mut chat: Chat,
    mut rx: UnboundedReceiver<In>,
    mut lines: Lines<BufReader<ChildStdout>>,
    mut child: Child,
    errors: tokio::task::JoinHandle<String>,
) {
    let mut closing = false;
    // When Claude is gone, what it wrote is still read, but not for longer than this.
    let mut ended: Option<tokio::time::Instant> = None;
    while chat.over.is_none() && !(closing && !chat.is_busy()) {
        tokio::select! {
            biased;
            got = rx.recv(), if !closing => match got {
                None | Some(In::Close) => {
                    closing = true;
                    chat.command(In::Stop);
                }
                Some(command) => chat.command(command),
            },
            _ = tokio::time::sleep(Duration::from_millis(50)), if chat.is_stopping() => {}
            line = lines.next_line() => match line {
                Ok(Some(line)) => {
                    #[cfg(test)]
                    trial::LINES.lock().unwrap().push(line.clone());
                    chat.line(&line)
                }
                // It ended by itself.
                Ok(None) => break,
                // Not text. Then we can't follow what it does.
                Err(e) => chat.over = Some(Some(crashed(e.to_string()))),
            },
            // Its programs got a copy of its output and keep it open, so the end of the output can come much later.
            // Without them the rest of what Claude wrote is read to the end, and then the output closes.
            _ = child.wait(), if ended.is_none() => {
                chat.end_programs();
                ended = Some(tokio::time::Instant::now() + Duration::from_secs(2));
            }
            _ = tokio::time::sleep_until(ended.unwrap_or_else(tokio::time::Instant::now)), if ended.is_some() => break,
        }
        chat.tick();
    }
    let over = chat.over.take();
    if over.is_none() && closing {
        let rest = async { while let Ok(Some(_)) = lines.next_line().await {} };
        if chat.holds_programs() {
            // Claude ends what it started when it leaves by itself. So it gets a moment to write, and is ended below.
            let _ = timeout(Duration::from_millis(500), rest).await;
        } else {
            // Without a pipe Claude finishes writing and leaves. If not, it's ended below.
            chat.hang_up();
            let _ = timeout(Duration::from_secs(2), rest).await;
        }
    }
    let code = if over.is_none() && !(closing && chat.holds_programs()) {
        timeout(Duration::from_secs(1), child.wait()).await.ok()
    } else {
        None
    };
    chat.end_programs();
    let _ = child.start_kill();
    let said = timeout(Duration::from_secs(1), errors)
        .await
        .ok()
        .and_then(Result::ok)
        .unwrap_or_default();
    chat.gone(match over {
        Some(problem) => problem,
        None if closing => None,
        None if said.contains("No conversation found")
            || said.contains("No message found with message.uuid") =>
        {
            Some(problem(
                ProblemKind::ChatLost,
                "Claude Code doesn't have this chat anymore.",
                Some(said),
            ))
        }
        None => {
            let code = code
                .and_then(Result::ok)
                .map_or_else(|| "no exit code".into(), |c| c.to_string());
            Some(crashed(format!("{code}\n{said}").trim().into()))
        }
    });
}

/// Claude's own file of a chat.
fn chat_file(config: &Path, session: &str) -> Option<PathBuf> {
    let plain = |c: char| c.is_ascii_alphanumeric() || c == '-';
    if session.is_empty() || !session.chars().all(plain) {
        return None;
    }
    let name = format!("{session}.jsonl");
    let folders = std::fs::read_dir(config.join("projects")).ok()?;
    let files = folders.flatten().map(|f| f.path().join(&name));
    // Someone can have made a copy of it. The chat goes on in the newest.
    let time = |f: &PathBuf| std::fs::metadata(f).and_then(|m| m.modified()).ok();
    files.filter(|f| f.is_file()).max_by_key(time)
}

/// What the user said, as Claude saved it.
pub(crate) fn told(env: &[(String, String)], session: &str) -> Option<Vec<String>> {
    old::told_claude(&chat_file(&config_folder(env), session)?)
}

/// Claude keeps a chat with the folder where it began, and only finds it there by its number. A chat that goes on in another
/// folder is found by its file, and stays in that one file. None: its number is enough.
fn chat_elsewhere(config: &Path, session: &str, cwd: &Path) -> Option<PathBuf> {
    let file = chat_file(config, session)?;
    let plain = |c: char| if c.is_ascii_alphanumeric() { c } else { '-' };
    let here: String = cwd.to_string_lossy().chars().map(plain).collect();
    let its = file.parent()?.file_name()?.to_string_lossy().into_owned();
    (!its.eq_ignore_ascii_case(&here)).then_some(file)
}

/// Every text that Claude saved in its own file of this chat.
fn saved_texts(all: &[u8]) -> std::collections::HashSet<String> {
    let mut texts = std::collections::HashSet::new();
    for line in all.split(|b| *b == b'\n') {
        let Ok(v) = serde_json::from_slice::<Value>(line) else {
            continue;
        };
        if v["type"] == "assistant" {
            let blocks = v["message"]["content"].as_array().into_iter().flatten();
            texts.extend(
                blocks
                    .filter_map(|b| b["text"].as_str())
                    .map(|t| t.trim().into()),
            );
        }
    }
    texts
}

/// The list of what it does, as it was in this chat. Most chats have none, and then the file isn't read again.
fn saved_tasks(file: &Path, saved: &[u8], at: Option<&str>) -> old::Tasks {
    let word = b"\"TaskCreate\"";
    let any = saved.windows(word.len()).any(|w| w == word);
    let read = any.then(|| old::tasks(file, at).ok()).flatten();
    read.unwrap_or_default()
}

/// Claude's number of the newest message in its own file of this chat.
fn last_place(all: &[u8]) -> Option<String> {
    let lines = all.rsplit(|b| *b == b'\n').filter(|l| !l.is_empty());
    let lines = lines.filter_map(|l| serde_json::from_slice::<Value>(l).ok());
    let mut own = lines.filter(|v| {
        matches!(v["type"].as_str(), Some("assistant" | "user")) && v["isSidechain"] != true
    });
    own.find_map(|v| v["uuid"].as_str().map(String::from))
}

/// On another computer, such as `\\\\server\\share`.
fn is_far(folder: &Path) -> bool {
    use std::path::{Component, Prefix};
    let first = folder.components().next();
    matches!(first, Some(Component::Prefix(p)) if matches!(p.kind(), Prefix::UNC(..) | Prefix::VerbatimUNC(..)))
}

/// The CLAUDE.md of the project, in both of its places. `step::leaves` looked where they lead.
fn own_rules(cwd: &Path) -> Option<String> {
    let read = |f: &str| {
        let file = cwd.join(f);
        let small = std::fs::metadata(&file).is_ok_and(|m| m.len() <= 256 * 1024);
        small.then(|| std::fs::read_to_string(file).ok()).flatten()
    };
    let all = ["CLAUDE.md", ".claude/CLAUDE.md"]
        .into_iter()
        .filter_map(read);
    let all = all.collect::<Vec<_>>().join("\n\n");
    (!all.trim().is_empty())
        .then(|| format!("The instructions of this project, from its CLAUDE.md:\n\n{all}"))
}

/// How Claude Code knows who started it: our own name, and never that of another program. Without a name everything
/// outside a terminal counts as "sdk-cli", and then the limits of a plan go faster for the same work, as users measured
/// (Claude Code, issue 97074). An inherited name belongs to the program that started us, so this takes its place.
/// Nothing in the documentation promises this, so it may do nothing from any version on. This is the only place.
const NAME: &str = "savrion";

fn with_env(mut c: Command, env: &[(String, String)]) -> Command {
    // Started from inside Claude Code, for example while building Savrion: then these belong to that session.
    if std::env::var_os("CLAUDECODE").is_some() {
        for (name, _) in std::env::vars_os() {
            let text = name.to_string_lossy().to_uppercase();
            if text.starts_with("CLAUDE") || text.starts_with("ANTHROPIC") {
                c.env_remove(name);
            }
        }
    }
    // Several agents at once would update the same file under each other.
    c.env("DISABLE_AUTOUPDATER", "1");
    c.env("CLAUDE_CODE_ENTRYPOINT", NAME);
    // Then it also writes down why it doesn't start, for reasons it knows. From 2.1.274.
    c.env("CLAUDE_CODE_STARTUP_FAILURE_RESULTS", "1");
    if let Some(key) = crate::key::left_out() {
        c.env_remove(key);
    }
    crate::accounts::give(&mut c, env);
    c
}

pub(crate) fn config_folder(env: &[(String, String)]) -> PathBuf {
    let own = env
        .iter()
        .find(|(k, _)| k == "CLAUDE_CONFIG_DIR")
        .map(|(_, v)| PathBuf::from(v));
    let set = || {
        std::env::var_os("CLAUDE_CONFIG_DIR").filter(|_| std::env::var_os("CLAUDECODE").is_none())
    };
    own.or_else(|| set().map(PathBuf::from))
        .unwrap_or_else(|| home().join(".claude"))
}

pub(crate) fn home() -> PathBuf {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
        .map(PathBuf::from)
        .unwrap_or_default()
}

pub async fn check(env: &[(String, String)]) -> AgentInfo {
    let mut info = AgentInfo {
        kind: AgentKind::Claude,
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
        acp: None,
        accounts: vec![],
        usual: None,
        counts: vec![CapUnit::Tokens],
    };
    let Some(exe) = crate::installed::find(AgentKind::Claude) else {
        let update = "npm i -g @anthropic-ai/claude-code@latest";
        info.old = crate::installed::only_script().then(|| update.into());
        return info;
    };
    info.found = true;
    info.version = version(&exe, env).await;
    let found = info.version.as_deref();
    info.old = found.and_then(|v| crate::old(AgentKind::Claude, v));
    let other = crate::accounts::is_other(env);
    info.key = crate::key::info().filter(|_| !other);
    if info.key.is_some() {
        look_for_plan(&exe, env).await;
        info.key = crate::key::info();
    }
    let mut status = with_env(command(&exe), env);
    status.args(["auth", "status", "--json"]);
    let (status, hello) = tokio::join!(output(status), hello(&exe, env));
    // It says more, such as an address. We only look at this.
    let status = status.and_then(|s| serde_json::from_str::<Value>(&s).ok());
    info.signed_in = status.as_ref().and_then(|s| s["loggedIn"].as_bool());
    // With a plan the amount it counts is what it would have cost, and nobody pays that.
    if info.signed_in == Some(true) && !status.as_ref().is_some_and(crate::key::is_plan) {
        info.counts.push(CapUnit::Money);
    }
    let [hello, usage] = hello.unwrap_or_default();
    info.models = hello["models"]
        .as_array()
        .into_iter()
        .flatten()
        .map(model)
        .collect();
    info.limits = limits(&usage["rate_limits"]);
    info
}

/// Whether there is a sign-in with a plan beside the key.
async fn look_for_plan(exe: &Path, env: &[(String, String)]) {
    let mut c = with_env(command(exe), env);
    c.env_remove(crate::key::name());
    c.args(["auth", "status", "--json"]);
    let status = output(c).await;
    let status = status.and_then(|s| serde_json::from_str::<Value>(&s).ok());
    if let Some(status) = status {
        crate::key::found_plan(crate::key::is_plan(&status));
    }
}

async fn version(exe: &Path, env: &[(String, String)]) -> Option<String> {
    let mut c = with_env(command(exe), env);
    c.arg("--version");
    let said = output(c).await?;
    said.split_whitespace()
        .find(|w| w.starts_with(|c: char| c.is_ascii_digit()))
        .map(Into::into)
}

async fn output(mut c: Command) -> Option<String> {
    let out = timeout(Duration::from_secs(20), c.stdin(Stdio::null()).output())
        .await
        .ok()?
        .ok()?;
    Some(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Starts Claude, asks which models there are and how much of the plan is used, and ends it. No message is sent.
async fn hello(exe: &Path, env: &[(String, String)]) -> Option<[Value; 2]> {
    let mut c = with_env(command(exe), env);
    c.args(TALK)
        .arg("--settings")
        .arg(settings(&Plugs::default()))
        .args(["--strict-mcp-config", "--no-session-persistence"]);
    c.current_dir(std::env::temp_dir())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let mut child = c.spawn().ok()?;
    let _job = Job::new(&child).ok()?;
    let mut stdin = child.stdin.take()?;
    for ask in ["initialize", "get_usage"] {
        let line =
            json!({ "type": "control_request", "request_id": ask, "request": { "subtype": ask } });
        stdin.write_all(format!("{line}\n").as_bytes()).await.ok()?;
    }
    stdin.flush().await.ok()?;
    let mut lines = BufReader::new(child.stdout.take()?).lines();
    let mut found = [Value::Null, Value::Null];
    let read = async {
        while let Ok(Some(line)) = lines.next_line().await {
            let v: Value = serde_json::from_str(&line).unwrap_or_default();
            if hello_reply(&mut found, &v) {
                return;
            }
        }
    };
    let _ = timeout(Duration::from_secs(20), read).await;
    Some(found)
}

fn hello_reply(found: &mut [Value; 2], v: &Value) -> bool {
    // Both requests are in flight. A failed reply also counts as received.
    let response = &v["response"];
    let slot = match response["request_id"].as_str() {
        Some("initialize") => 0,
        Some("get_usage") => 1,
        _ => return false,
    };
    let answer = &response["response"];
    found[slot] = if response["subtype"] != "error" && answer.is_object() {
        answer.clone()
    } else {
        json!({})
    };
    found.iter().all(|v| !v.is_null())
}

fn model(m: &Value) -> Model {
    let text = |key: &str| m[key].as_str().unwrap_or_default().to_string();
    let all = [
        Effort::Low,
        Effort::Medium,
        Effort::High,
        Effort::Extra,
        Effort::Max,
    ];
    let levels = m["supportedEffortLevels"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let efforts = all
        .into_iter()
        .filter(|e| levels.iter().any(|l| l == effort_name(*e)))
        .collect();
    let id = text("value");
    Model {
        default: id == "default",
        id,
        name: named(
            &text("displayName"),
            m["resolvedModel"].as_str(),
            &text("description"),
        ),
        efforts,
    }
}

/// `Opus` alone doesn't say which one it is now. Claude Code tells that next to it, as `claude-opus-5-6`,
/// and before 2.1.197 only as the first words of its description. Without either the name stays as it is.
fn named(shown: &str, resolved: Option<&str>, about: &str) -> String {
    let version = |s: &str| s.len() <= 2 && !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let by_id = resolved.and_then(|id| {
        let id = id.split(['[', '@']).next()?;
        let parts: Vec<&str> = id[id.find("claude-")? + 7..].split('-').collect();
        let family = parts
            .iter()
            .find(|p| p.len() > 2 && p.bytes().all(|b| b.is_ascii_lowercase()))?;
        let number: Vec<&str> = parts.iter().copied().filter(|p| version(p)).collect();
        (!number.is_empty()).then(|| {
            let (first, rest) = family.split_at(1);
            (format!("{}{rest}", first.to_uppercase()), number.join("."))
        })
    });
    let words: Vec<&str> = about.split_whitespace().collect();
    let by_words = || {
        words.windows(2).find_map(|w| {
            let number = w[1].trim_matches(|c: char| !c.is_ascii_digit());
            (["Opus", "Sonnet", "Haiku", "Fable"].contains(&w[0].trim_start_matches('('))
                && !number.is_empty()
                && number.split('.').all(version))
            .then(|| (w[0].trim_start_matches('(').to_string(), number.to_string()))
        })
    };
    let Some((family, number)) = by_id.or_else(by_words) else {
        return shown.into();
    };
    if shown.bytes().any(|b| b.is_ascii_digit()) && shown.contains(&number) {
        shown.into()
    } else if shown.starts_with("Default") {
        format!("Default · {family} {number}")
    } else if let Some(rest) = shown.strip_prefix(family.as_str()) {
        format!("{family} {number}{rest}")
    } else {
        shown.into()
    }
}

pub(super) fn limits(all: &Value) -> Vec<Limit> {
    // SDKUsageReport lists plan meters in server order. The separate extra_usage
    // block measures spending on credits, not the percentage of a plan used.
    if let Some(rows) = all.get("limits") {
        let meter = |row: &Value| {
            let kind = row["kind"].as_str()?.trim();
            let percent = row["percent"].as_f64()?;
            if kind.is_empty() || !(0.0..=100.0).contains(&percent) {
                return None;
            }
            let name = match kind {
                "weekly_scoped" => {
                    let label = ["model", "surface"].into_iter().find_map(|scope| {
                        row["scope"][scope]["display_name"]
                            .as_str()
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                    })?;
                    format!("Week, {label}")
                }
                _ => limit_name(kind),
            };
            Some(Limit {
                name,
                used: percent as f32,
                resets: row["resets_at"].as_str().map(Into::into),
            })
        };
        return rows
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(meter)
            .collect();
    }
    let limit = |name: String, v: &Value| {
        let percent = v["utilization"].as_f64()?;
        if !(0.0..=100.0).contains(&percent) {
            return None;
        }
        let resets = v["resets_at"].as_str().map(Into::into);
        Some(Limit {
            name,
            used: percent as f32,
            resets,
        })
    };
    let plain = all
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(key, v)| limit(limit_name(key), v));
    let scoped = all["model_scoped"].as_array().into_iter().flatten();
    let scoped = scoped.filter_map(|v| limit(format!("Week, {}", v["display_name"].as_str()?), v));
    plain.chain(scoped).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A question on the side goes on in a copy that Claude doesn't keep, from the place that was asked for.
    #[test]
    fn a_copy_for_a_question_on_the_side_isnt_kept() {
        let dir = tempfile::tempdir().unwrap();
        let mut how = Start {
            cwd: dir.path().into(),
            real: false,
            setting: Setting::AskMe,
            model: None,
            effort: None,
            resume: Some("chat".into()),
            fork: true,
            aside: true,
            at: Some("place".into()),
            plugs: Default::default(),
            money: false,
            said: vec![],
            env: vec![("CLAUDE_CONFIG_DIR".into(), dir.path().display().to_string())],
        };
        let all = "--resume chat --fork-session --resume-session-at place";
        let words = |how: &Start| {
            let args = which_chat(how).into_iter();
            args.map(|a| a.into_string().unwrap())
                .collect::<Vec<_>>()
                .join(" ")
        };
        assert_eq!(words(&how), format!("{all} --no-session-persistence"));
        how.aside = false;
        assert_eq!(words(&how), all, "a normal chat is kept");
        (how.resume, how.aside) = (None, true);
        assert_eq!(words(&how), "--no-session-persistence");
    }

    #[test]
    fn the_first_turn_waits_two_seconds_for_tool_servers_unless_the_user_chose() {
        let ours = Some(("CLAUDE_CODE_MCP_STARTUP_WAIT_MS", "2000"));
        assert_eq!(servers_wait(|_| false), ours);
        assert_eq!(servers_wait(|name| name == SERVERS_WAIT.0), None);
        // That one belongs to the Claude Code that started us.
        assert_eq!(servers_wait(|_| true), ours);
        // The user's own settings win over the environment, but not over what we pass as settings.
        assert!(!settings(&Plugs::default()).contains(SERVERS_WAIT.0));
    }

    /// Needs an installed Claude, but no sign in and no internet.
    #[tokio::test]
    #[ignore = "starts the installed Claude Code"]
    async fn checking_finds_version_models_and_signed_out() {
        let dir = tempfile::tempdir().unwrap();
        let mut env: Vec<(String, String)> = vec![
            ("CLAUDE_CONFIG_DIR".into(), dir.path().display().to_string()),
            ("ANTHROPIC_BASE_URL".into(), "http://127.0.0.1:9".into()),
            (
                "CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC".into(),
                "1".into(),
            ),
        ];
        let info = check(&env).await;
        println!("{info:#?}");
        assert_eq!((info.signed_in, info.limits.len()), (Some(false), 0));
        assert!(info.version.is_some_and(|v| v.starts_with("2.")));
        assert!(
            info.models
                .iter()
                .any(|m| m.default && m.efforts.contains(&Effort::Extra))
        );
        env.push(("ANTHROPIC_API_KEY".into(), "dummy-not-a-key".into()));
        assert_eq!(check(&env).await.signed_in, Some(true));
    }

    #[test]
    fn a_model_is_shown_with_its_version() {
        let new = |shown, id| named(shown, Some(id), "");
        assert_eq!(new("Opus", "claude-opus-5-6"), "Opus 5.6");
        assert_eq!(new("Haiku", "claude-haiku-5-5-20261015"), "Haiku 5.5");
        assert_eq!(
            new("Sonnet (1M context)", "claude-sonnet-5-6[1m]"),
            "Sonnet 5.6 (1M context)"
        );
        assert_eq!(
            new("Default (recommended)", "claude-opus-5-6"),
            "Default · Opus 5.6"
        );
        assert_eq!(new("Opus 5.6", "claude-opus-5-6"), "Opus 5.6");
        assert_eq!(
            new("Mine", "us.anthropic.claude-3-5-haiku-20241022-v1:0"),
            "Mine"
        );
        assert_eq!(new("Opus", "my-own-model"), "Opus");
        // Before 2.1.197 only its description says it.
        let old = |shown, about| named(shown, None, about);
        assert_eq!(
            old("Sonnet", "Sonnet 5.6 · Best for everyday tasks"),
            "Sonnet 5.6"
        );
        assert_eq!(
            old(
                "Default (recommended)",
                "Use the default model (currently Opus 5.6) · $5/$25"
            ),
            "Default · Opus 5.6"
        );
        assert_eq!(old("Opus", "Most capable"), "Opus");
    }

    #[test]
    fn a_chat_from_another_folder_is_found_by_its_file() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("projects/C--my-project");
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("ab-12.jsonl");
        std::fs::write(&file, "").unwrap();
        let found = |cwd: &str| chat_elsewhere(dir.path(), "ab-12", Path::new(cwd));
        assert_eq!(found(r"C:\my project"), None);
        assert_eq!(found(r"C:\other"), Some(file));
        assert_eq!(
            chat_elsewhere(dir.path(), "gone", Path::new("C:/other")),
            None
        );
    }

    /// Claude saves what it said up to 0.1 s later. After a forced end in between, its file lacks it.
    #[test]
    fn what_claude_lacks_after_a_kill_is_found() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("projects/C--project");
        std::fs::create_dir_all(&folder).unwrap();
        let line = |t: &str| {
            json!({ "type": "assistant", "message": { "content": [{ "type": "text", "text": t }] } })
                .to_string()
        };
        let file = format!("{}\n{{cut off\n{}\n", line("kept \"one\"\nx"), line("two"));
        std::fs::write(folder.join("ab-12.jsonl"), file).unwrap();
        let saved = saved_texts(&std::fs::read(chat_file(dir.path(), "ab-12").unwrap()).unwrap());
        let said = ["kept \"one\"\nx".to_string(), "LOST".to_string()];
        let note = crate::unsaved_note(&said, |s| saved.contains(s)).unwrap();
        assert!(note.contains("LOST") && !note.contains("kept"), "{note}");
        assert_eq!(crate::unsaved_note(&said[..1], |s| saved.contains(s)), None);
        assert_eq!(chat_file(dir.path(), "../ab-12"), None);
        assert_eq!(chat_file(dir.path(), "other"), None);
    }

    /// Whatever started Savrion, Claude hears our own name.
    #[test]
    fn claude_hears_our_own_name() {
        let mut before = command("x");
        before.env("CLAUDE_CODE_ENTRYPOINT", "cli");
        let c = with_env(before, &[]);
        let set = |name: &str| {
            let mut all = c.as_std().get_envs();
            let found = all.find(|(k, _)| k.to_string_lossy() == name);
            found.and_then(|(_, v)| Some(v?.to_string_lossy().into_owned()))
        };
        assert_eq!(set("CLAUDE_CODE_ENTRYPOINT").as_deref(), Some("savrion"));
        assert_eq!(
            set("CLAUDE_CODE_STARTUP_FAILURE_RESULTS").as_deref(),
            Some("1")
        );
    }

    #[test]
    fn nothing_is_summed_up_while_nobody_is_there() {
        let all: Value = serde_json::from_str(&settings(&Plugs::default())).unwrap();
        assert_eq!(all["idleCompaction"], false);
    }

    #[test]
    fn the_rules_of_a_project_on_another_computer_are_read_by_us() {
        for (folder, far) in [
            (r"\\server\share\project", true),
            (r"\\?\UNC\server\share\project", true),
            (r"C:\project", false),
            (r"\\?\C:\project", false),
        ] {
            assert_eq!(is_far(Path::new(folder)), far && cfg!(windows), "{folder}");
        }
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(own_rules(dir.path()), None);
        std::fs::write(dir.path().join("CLAUDE.md"), "Say please.").unwrap();
        assert!(own_rules(dir.path()).unwrap().contains("Say please."));
    }

    /// From a file of Claude, as we sent it: told, then told again after a summary.
    #[test]
    fn what_claude_knows_of_the_skills_is_in_its_file() {
        let list = "The following skills are available for use with the Skill tool:\n\n- a: x";
        let told = json!({ "type": "user", "message": { "role": "user", "content": [
            { "type": "text", "text": "hi" },
            { "type": "text", "text": format!("<system-reminder>\n{list}\n</system-reminder>") },
        ] } });
        let summary = json!({ "type": "system", "subtype": "compact_boundary" });
        let said = json!({ "type": "assistant", "message": { "content": [{ "type": "text", "text": list }] } });
        let of = |lines: &[&Value]| {
            let all: Vec<String> = lines.iter().map(|l| l.to_string()).collect();
            skills_in(all.join("\n").as_bytes())
        };
        assert_eq!(of(&[&said]), None);
        assert_eq!(of(&[&told, &said]).as_deref(), Some(list));
        assert_eq!(of(&[&told, &summary, &said]), None);
        assert_eq!(of(&[&summary, &told]).as_deref(), Some(list));
    }

    #[test]
    fn claude_usage_replies_can_arrive_before_initialize() {
        let mut replies = [Value::Null, Value::Null];
        let reply = |id, reply: Value| json!({"response":{"request_id":id, "response":reply}});
        let usage = json!({"rate_limits":{"limits":[{"kind":"session","percent":12}]}});
        let init = json!({"models":[{"value":"sonnet"}]});
        assert!(!hello_reply(
            &mut replies,
            &reply("get_usage", usage.clone())
        ));
        assert!(hello_reply(
            &mut replies,
            &reply("initialize", init.clone())
        ));
        assert_eq!(replies, [init, usage]);
    }

    #[test]
    fn malformed_limits_in_legacy_usage_do_not_become_plan_meters() {
        let rows = limits(&json!({
            "five_hour": {"utilization": 0},
            "seven_day": {"utilization": -0.5},
            "seven_day_opus": {"utilization": 101},
            "model_scoped": [{"display_name": "Sonnet", "utilization": 1e100}]
        }));
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].name, "5 hours");
        assert_eq!(rows[0].used, 0.0);
    }

    #[test]
    fn claude_usage_rows_keep_the_server_order_and_percentages() {
        let usage = json!({
            "limits": [
                {"kind":"session","group":"session","percent":0.5,"resets_at":"2026-12-18T01:00:00Z","is_active":true,"severity":"normal"},
                {"kind":"weekly_all","group":"weekly","percent":42,"resets_at":null},
                {"kind":"weekly_scoped","group":"weekly","percent":7.5,"scope":{"model":{"display_name":"Sonnet"}}},
                {"kind":"weekly_scoped","group":"weekly","percent":0,"scope":{"surface":{"display_name":"Claude Code"}}},
                {"kind":"weekly_all","percent":null},
                {"kind":"session","percent":-5},
                {"kind":"session","percent":101}
            ],
            "extra_usage":{"is_enabled":true,"utilization":83},
            "five_hour":{"utilization":12}
        });
        let found = limits(&usage);
        let names: Vec<_> = found.iter().map(|l| (l.name.as_str(), l.used)).collect();
        assert_eq!(
            names,
            [
                ("5 hours", 0.5),
                ("Week", 42.0),
                ("Week, Sonnet", 7.5),
                ("Week, Claude Code", 0.0)
            ]
        );
        assert_eq!(found[0].resets.as_deref(), Some("2026-12-18T01:00:00Z"));
        assert!(found[1].resets.is_none());
    }

    #[test]
    fn claude_usage_no_rows_does_not_substitute_credit_spending() {
        for rows in [Value::Null, json!([])] {
            assert!(limits(&json!({"limits": rows, "extra_usage":{"utilization":72}})).is_empty());
        }
    }

    #[test]
    fn limits_are_read_from_usage() {
        let usage = json!({
            "five_hour": { "utilization": 42.5, "resets_at": "2026-12-15T01:00:00Z" },
            "seven_day": { "utilization": null, "resets_at": null },
            "seven_day_opus": null,
            "model_scoped": [{ "display_name": "Fable", "utilization": 7, "resets_at": null }],
        });
        let found = limits(&usage);
        let names: Vec<_> = found.iter().map(|l| (l.name.as_str(), l.used)).collect();
        assert_eq!(names, [("5 hours", 42.5), ("Week, Fable", 7.0)]);
    }
}
