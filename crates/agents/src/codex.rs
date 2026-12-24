//! Starts the `codex` that the user installed, unchanged, and talks to its `app-server`.
//!
//! A step passes two locks. Both stay closed without an answer:
//! 1. The hook: a tiny program that Codex runs before every tool. It asks us and waits. Codex goes on when a hook
//!    crashes, so it says no by itself when it gets no answer.
//! 2. Codex's own question that follows. It tells exactly which command in which folder, or which files. It must be
//!    what was allowed at the first lock, otherwise we ask again.
//!
//! By default Codex runs harmless commands without the second question. Our rules in a folder of our own prevent that,
//! and the first lock rewrites each command so that Codex can't call it harmless anymore.
//! If a step ever runs that didn't pass, the whole agent is ended.
//!
//! The newer models write scripts. After 10 seconds Codex tells the model that its script still runs, and then the model
//! gives up and tries another way. So while the user thinks, we tell Codex that somebody is being asked
//! (`thread/increment_elicitation`): then the model hears nothing until the answer, also after an hour.
//!
//! Codex doesn't really stop when it's told to: a command goes on, and so does a script of its newer models, which asks
//! for its next steps in the name of the next turn. So after Stop the whole process is ended, and a new one goes on with
//! the same conversation. Nobody outside this file notices.

use crate::alive::Alive;
use crate::chat::effort_name;
use crate::form::{self, Form, Said};
use crate::job::{Job, command};
use crate::page::{self, Page, Waits, Words};
use crate::step::{MAX_FILE, Place, find, unified};
use crate::*;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::io::{Error, Read, Result as Io, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::Instant;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader, Lines as Reader};
use tokio::process::{Child, ChildStdout};
use tokio::sync::mpsc::unbounded_channel;
use tokio::time::timeout;

/// When programs that still run after Stop are ended. Hooks get this long to hear our no.
const SWEEP: Duration = Duration::from_millis(250);
/// When Codex itself is ended, because it hasn't confirmed that it stopped.
const LATE: Duration = Duration::from_millis(800);

/// The hook. Codex runs it with Windows PowerShell there, and with a POSIX shell elsewhere. Only curl that got a whole
/// answer lets a step go on. `-q` and `--noproxy`: the user's own settings of curl must not send this elsewhere.
/// It says its own number: Codex ends it when it gives up the step, but curl stays.
const HOOK: &str = if cfg!(windows) {
    "& \"$env:SystemRoot\\System32\\curl.exe\" -q -sS -f --noproxy '*' -H 'Expect:' -H \"savrion-hook: $PID\" --data-binary '@-' $env:SAVRION_STEPS; \
     if ($LASTEXITCODE -eq 0) { exit 0 }; Write-Error 'Savrion could not ask the user, so the answer is no.'; exit 2"
} else {
    "curl -q -sS -f --noproxy '*' -H 'Expect:' -H \"savrion-hook: $$\" --data-binary @- \"$SAVRION_STEPS\" && exit 0; \
     echo 'Savrion could not ask the user, so the answer is no.' >&2; exit 2"
};

/// In front of every allowed command. It does nothing, but with it Codex never sees a command as harmless.
const MARK: &str = if cfg!(windows) { "$null=0; " } else { ":; " };

/// What Codex would run without a question, if the hook ever fails.
const HARMLESS: &str = r#"prefix_rule(decision="prompt", pattern=[[
"Get-Content", "get-content", "gc", "cat", "type", "Get-ChildItem", "get-childitem", "gci", "ls", "dir",
"Select-String", "select-string", "sls", "findstr", "Get-Item", "get-item", "gi", "Test-Path", "test-path",
"Resolve-Path", "resolve-path", "rvpa", "Get-Location", "get-location", "gl", "pwd", "Select-Object", "select-object",
"select", "Measure-Object", "measure-object", "measure", "Write-Output", "write-output", "Write-Host", "write-host",
"echo", "git", "git.exe", "rg", "rg.exe", "base64", "cd", "cut", "expr", "false", "find", "grep", "head", "id", "nl",
"numfmt", "paste", "rev", "sed", "seq", "stat", "tac", "tail", "tr", "true", "uname", "uniq", "wc", "which", "whoami",
]])
"#;

/// Goes in front of the project's own AGENTS.md. The plain reads are those that `plain_read` knows: PowerShell on Windows,
/// a POSIX shell elsewhere, where the PowerShell names would only fail.
const ADVICE: &str = if cfg!(windows) {
    "Commands start at the top of the project. Leave out `workdir`.\n\
To look at files, run one plain Get-Content, Get-ChildItem, Select-String or rg per command, without variables. \
The user then isn't asked each time.\n\
The user is asked before most other steps, and can be away for hours. Such a step just takes longer: nothing is broken. \
When a script still runs, call `wait` for it again, as often as needed. Never end it, do the same in another way or make \
it simpler because it takes long. If the user says no, you hear that.\n\
Without a tool to search the web, the user chose a setting in which every step asks, and Codex can't ask about a search. \
When you need one, say so, and that Automatic or Full access for this chat turns it on.\n\n"
} else {
    "Commands start at the top of the project. Leave out `workdir`.\n\
To look at files, run one plain cat, ls, grep or rg per command, without variables. \
The user then isn't asked each time.\n\
The user is asked before most other steps, and can be away for hours. Such a step just takes longer: nothing is broken. \
When a script still runs, call `wait` for it again, as often as needed. Never end it, do the same in another way or make \
it simpler because it takes long. If the user says no, you hear that.\n\
Without a tool to search the web, the user chose a setting in which every step asks, and Codex can't ask about a search. \
When you need one, say so, and that Automatic or Full access for this chat turns it on.\n\n"
};

/// The line in there that isn't true in Full access.
const ASKED: &str = "The user is asked before most other steps, and can be away for hours. ";

/// Switched off: what the hook can't hold because OpenAI's own computers do it (pictures; searching the web: `search`), what
/// starts or goes on by itself, commands that can be typed into later, other ways to get a permission, and tools of
/// the user's servers that could have the same name as one of Codex.
const OFF: [&str; 23] = [
    "unified_exec",
    "unified_exec_zsh_fork",
    "shell_zsh_fork",
    "non_prefixed_mcp_tool_names",
    "standalone_web_search",
    "deferred_executor",
    "enable_fanout",
    "guardian_approval",
    "exec_permission_approvals",
    "request_permissions_tool",
    "image_generation",
    "goals",
    "memories",
    "apps",
    "plugins",
    "remote_plugin",
    "tool_suggest",
    "browser_use",
    "browser_use_external",
    "in_app_browser",
    "computer_use",
    "skill_mcp_dependency_install",
    "shell_snapshot",
];

const PLAN_FIRST: &str = if cfg!(windows) {
    "The user chose Plan first: change nothing and run no commands. Reading is fine, with one plain Get-Content, \
     Get-ChildItem, Select-String or rg per command. Then show your plan."
} else {
    "The user chose Plan first: change nothing and run no commands. Reading is fine, with one plain cat, ls, grep or \
     rg per command. Then show your plan."
};
const STOPPED: &str = "The user pressed Stop.";
const GIVEN_UP: &str = "Codex gave this up before there was an answer, so it didn't happen.";
/// How often we look whether Codex still waits.
const LOOK: Duration = Duration::from_millis(500);

// ---------- starting

pub async fn start(mut how: Start) -> Result<Session, Problem> {
    how.cwd = std::path::absolute(&how.cwd).map_err(cannot)?;
    if let Some(link) = leads_out(&how.cwd) {
        let text = format!(
            "{link} in the project leads to a place outside of it. Codex would read what's there by itself, \
             so it isn't started. Remove that link."
        );
        return Err(problem(ProblemKind::Other, &text, Some(link)));
    }
    crate::ready().await;
    let fresh = Fresh::new(&how.cwd, how.setting).map_err(cannot)?;
    if how.plugs.through.is_some() {
        how.model = how
            .model
            .and_then(|m| crate::Through::model(AgentKind::Codex, &m));
    }
    how.env
        .extend(crate::job::git_guard(&how.cwd, how.real).await);
    let codex = Codex::launch(&how, &fresh)?;
    let (tx, rx) = unbounded_channel();
    let (out, out_rx) = unbounded_channel();
    tokio::spawn(run(Chat::new(out, how, fresh), codex, rx));
    Ok(Session { tx, rx: out_rx })
}

/// Where Codex keeps its chats, with this environment.
pub(crate) fn home(env: &[(String, String)]) -> PathBuf {
    let own = env.iter().find(|(k, _)| k == "CODEX_HOME");
    let set = || std::env::var_os("CODEX_HOME").filter(|v| !v.is_empty());
    own.map(|(_, v)| PathBuf::from(v))
        .or_else(|| set().map(PathBuf::from))
        .unwrap_or_else(|| {
            let user = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" });
            user.map(PathBuf::from).unwrap_or_default().join(".codex")
        })
}

/// Each for a `-c`. Codex leaves names with KEY out of the environment of its commands, unless they're set here.
/// Values can contain private arguments to a user-defined driver. Pass them only by inheritance.
pub(crate) fn git_settings(env: &[(String, String)]) -> Vec<String> {
    let its = |n: &str| {
        n.starts_with("GIT_CONFIG_KEY_") || n == "GIT_CONFIG_COUNT" || n == "GIT_PROXY_COMMAND"
    };
    let set = |(n, v): &(String, String)| {
        format!(
            "shell_environment_policy.set.{n}={}",
            Value::from(v.as_str())
        )
    };
    env.iter().filter(|(n, _)| its(n)).map(set).collect()
}

fn cannot(e: Error) -> Problem {
    let text = "Codex can't be started.";
    problem(ProblemKind::Other, text, Some(e.to_string()))
}

/// The process, and everything that belongs to it.
struct Codex {
    child: Child,
    job: Arc<Job>,
    /// Until the chat has it.
    to: Option<UnboundedSender<Value>>,
    lines: Reader<BufReader<ChildStdout>>,
    hooks: UnboundedReceiver<Knock>,
    _door: Door,
    /// The last part of what it complained about.
    errors: tokio::task::JoinHandle<String>,
}

impl Codex {
    fn launch(how: &Start, fresh: &Fresh) -> Result<Codex, Problem> {
        let exe = crate::installed::find(AgentKind::Codex).ok_or_else(|| {
            let text = "Codex isn't installed on this computer, or it's too old.";
            problem(ProblemKind::AgentMissing, text, None)
        })?;
        let (hooks_tx, hooks) = unbounded_channel();
        let door = Door::open(hooks_tx).map_err(cannot)?;

        let quoted = |s: &str| Value::from(s).to_string();
        let mut c = command(exe);
        c.arg("app-server");
        // `onFailure`: from 0.173 on a step doesn't happen when the hook itself fails. Older ones don't look at it.
        let hook = format!(
            "[{{matcher=\"\",hooks=[{{type=\"command\",command={},timeout=2000000,onFailure=\"block\"}}]}}]",
            quoted(HOOK)
        );
        let trusted = format!(
            "{{{}={{trust_level=\"trusted\"}}}}",
            quoted(&fresh.0.to_string_lossy())
        );
        for (key, value) in [
            ("hooks.PreToolUse", hook.as_str()),
            ("projects", &trusted),
            ("web_search", &quoted(search::level(how.setting))),
            ("notify", "[]"),
            // Newer ones don't start with "untrusted" in the user's own settings. What counts is said with each message.
            ("approval_policy", "\"on-request\""),
            ("suppress_unstable_features_warning", "true"),
            ("features.hooks", "true"),
            ("features.default_mode_request_user_input", "true"),
        ] {
            c.arg("-c").arg(format!("{key}={value}"));
        }
        for feature in OFF
            .into_iter()
            .filter(|f| !(how.plugs.with_plugins && *f == "plugins"))
        {
            c.arg("-c").arg(format!("features.{feature}=false"));
        }
        for setting in how.plugs.codex_settings() {
            c.arg("-c").arg(setting);
        }
        if let (Some(way), Some(model)) = (&how.plugs.through, &how.model) {
            c.args(way.codex().iter().flat_map(|s| ["-c", s]));
            c.envs(way.env(AgentKind::Codex, model));
        }
        for set in git_settings(&how.env) {
            c.arg("-c").arg(set);
        }
        crate::accounts::give(&mut c, &how.env);
        c.env("SAVRION_STEPS", &door.address)
            // Codex reads the settings of the folder it starts in, and the agent can write in the project.
            .current_dir(&fresh.0)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = c.spawn().map_err(|e| Problem {
            text: crate::or_too_long("Codex can't be started.", &how.cwd),
            ..cannot(e)
        })?;
        crate::leftovers::agent(&child);
        // It does nothing before it reads our first line, so everything it starts ends up in the job.
        let job = Arc::new(Job::new(&child).map_err(cannot)?.runs_for(&how.cwd));
        let pipes = (child.stdin.take(), child.stdout.take(), child.stderr.take());
        let (Some(mut stdin), Some(stdout), Some(mut stderr)) = pipes else {
            return Err(cannot(Error::other("no pipes")));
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
        let errors = tokio::spawn(async move {
            let (mut all, mut part) = (vec![], [0; 4096]);
            while let Ok(n @ 1..) = stderr.read(&mut part).await {
                all.extend_from_slice(&part[..n]);
                all.drain(..all.len().saturating_sub(4096));
            }
            String::from_utf8_lossy(&all).trim().to_string()
        });
        Ok(Codex {
            child,
            job,
            to: Some(to),
            lines: BufReader::new(stdout).lines(),
            hooks,
            _door: door,
            errors,
        })
    }

    /// Ends all of it by force. Codex first: it goes on with a step when only the hook is gone.
    async fn end(&mut self) {
        let _ = self.child.start_kill();
        self.job.end();
        // It must be gone before its folder is, or before another one writes the same conversation.
        let _ = timeout(Duration::from_secs(1), self.child.wait()).await;
    }
}

async fn run(mut chat: Chat, mut codex: Codex, mut rx: UnboundedReceiver<In>) {
    let mut closing = false;
    // When Codex is gone, what it wrote is still read, but not for longer than this.
    let mut ended: Option<tokio::time::Instant> = None;
    chat.connect(&mut codex);
    while chat.over.is_none() && !(closing && (chat.restart || !chat.busy && chat.stop.is_none())) {
        if chat.restart {
            ended = None;
            codex.end().await;
            match Codex::launch(&chat.how, &chat.fresh) {
                Ok(new) => codex = new,
                Err(problem) => {
                    chat.over = Some(problem);
                    break;
                }
            }
            chat.connect(&mut codex);
        }
        tokio::select! {
            biased;
            got = rx.recv(), if !closing => match got {
                None | Some(In::Close) => {
                    closing = true;
                    chat.command(In::Stop);
                }
                Some(command) => chat.command(command),
            },
            _ = tokio::time::sleep(Duration::from_millis(50)), if chat.stop.is_some() || chat.sweep_soon => {}
            _ = tokio::time::sleep(Duration::from_millis(200)), if chat.opening.waits() => {}
            line = codex.lines.next_line() => match line {
                Ok(Some(line)) => chat.line(&line),
                // It ended by itself.
                Ok(None) => break,
                // Not text. Then we can't follow what it does.
                Err(e) => chat.over = Some(crashed(e.to_string())),
            },
            Some(knock) = codex.hooks.recv() => match knock {
                Knock::Step(hook) => chat.hook(hook),
                Knock::Gone(item) => chat.given_up(&item),
            },
            // Its programs got a copy of its output and keep it open: a hook that waits for our answer, for example.
            // Then the end of the output never comes. Without them the rest of what Codex wrote is read to the end.
            _ = codex.child.wait(), if ended.is_none() => {
                codex.job.end();
                ended = Some(tokio::time::Instant::now() + Duration::from_secs(2));
            }
            _ = tokio::time::sleep_until(ended.unwrap_or_else(tokio::time::Instant::now)), if ended.is_some() => break,
        }
        chat.tick();
    }
    let over = chat.over.take();
    // Without a pipe Codex finishes writing and leaves. If not, it's ended below.
    chat.to = None;
    if over.is_none() && closing {
        let rest = async { while let Ok(Some(_)) = codex.lines.next_line().await {} };
        let _ = timeout(Duration::from_secs(2), rest).await;
    }
    let code = match over {
        None => timeout(Duration::from_secs(1), codex.child.wait())
            .await
            .ok(),
        Some(_) => None,
    };
    codex.end().await;
    let said = timeout(Duration::from_secs(1), codex.errors).await;
    chat.close_steps();
    let problem = match over {
        Some(problem) => Some(problem),
        None if closing => None,
        None => {
            let code = code
                .and_then(Result::ok)
                .map_or_else(|| "no exit code".into(), |c| c.to_string());
            let said = said.ok().and_then(Result::ok).unwrap_or_default();
            Some(crashed(format!("{code}\n{said}").trim().into()))
        }
    };
    chat.tell_notes(true);
    chat.emit(Out::Gone { problem });
}

/// Codex reads skills from `.agents` in the project by itself, before anybody is asked, and gives the model their names
/// and descriptions. And we hand it AGENTS.md. A link among those that leads out of the copy would give a file of the
/// user to the model. Gives the first such path.
pub(crate) fn leads_out(root: &Path) -> Option<String> {
    let mut todo: Vec<String> = ["AGENTS.md", ".codex", ".agents"].map(String::from).into();
    let mut seen = 0;
    while let Some(file) = todo.pop() {
        seen += 1;
        if seen > 5000 {
            return Some(format!(
                "{file}, one of more than 5000 files in .agents and .codex,"
            ));
        }
        let Place::Inside(_, real) = find(root, root, &file) else {
            return Some(file);
        };
        // Now it can be looked at: there is no link in the way.
        if std::fs::symlink_metadata(&real).is_ok_and(|m| m.is_dir()) {
            for entry in std::fs::read_dir(&real).into_iter().flatten().flatten() {
                todo.push(format!("{file}/{}", entry.file_name().to_string_lossy()));
            }
        }
    }
    None
}

/// An empty folder of our own that Codex starts in. Codex writes every project it starts in to the user's settings,
/// and reads rules and settings from there. Only here both are ours.
struct Fresh(PathBuf, Option<std::fs::File>);

/// Held open while the folder is used, so that another Savrion doesn't clean it up.
const IN_USE: &str = "in-use";

impl Fresh {
    fn new(project: &Path, setting: Setting) -> Io<Fresh> {
        Fresh::clean_up();
        let folder = std::env::temp_dir().join(format!("savrion-codex-{}", new_id()));
        std::fs::create_dir_all(folder.join(".codex/rules"))?;
        let mut fresh = Fresh(folder, None);
        let mut lock = std::fs::OpenOptions::new();
        lock.write(true).create_new(true);
        #[cfg(windows)]
        std::os::windows::fs::OpenOptionsExt::share_mode(&mut lock, 0);
        fresh.1 = Some(lock.open(fresh.0.join(IN_USE))?);
        std::fs::write(fresh.0.join(".codex/rules/savrion.rules"), HARMLESS)?;
        let mut advice = ADVICE.to_string();
        // With another setting later on, a question still goes the usual way.
        if setting == Setting::OnItsOwn {
            advice = advice.replace(ASKED, crate::ALONE);
        }
        advice += crate::DRAWS;
        advice += "\n\n";
        let own = project.join("AGENTS.md");
        // Not through a link: that could lead to a file which the user never wanted to share.
        if std::fs::symlink_metadata(&own).is_ok_and(|m| m.is_file() && m.len() <= MAX_FILE) {
            advice += &String::from_utf8_lossy(&std::fs::read(own)?);
        }
        std::fs::write(fresh.0.join("AGENTS.md"), advice)?;
        // The name as Codex writes it: without short names and without the `\\?\` that Windows puts in front.
        let real = std::fs::canonicalize(&fresh.0)?;
        let real = real.to_string_lossy();
        fresh.0 = PathBuf::from(real.strip_prefix(r"\\?\").unwrap_or(&real));
        Ok(fresh)
    }

    /// Folders that a crash left behind. One that is in use can't lose its lock on Windows. Elsewhere the system
    /// empties the folder for temporary files by itself.
    fn clean_up() {
        if !cfg!(windows) {
            return;
        }
        let all = std::fs::read_dir(std::env::temp_dir())
            .into_iter()
            .flatten()
            .flatten();
        for old in all.filter(|e| {
            e.file_name()
                .to_string_lossy()
                .starts_with("savrion-codex-")
        }) {
            let folder = old.path();
            // A young one may be just made, before its lock.
            let old = std::fs::symlink_metadata(&folder).is_ok_and(|m| {
                let age = m.modified().ok().and_then(|t| t.elapsed().ok());
                m.is_dir() && age.is_some_and(|a| a > Duration::from_secs(60))
            });
            let free = || match std::fs::remove_file(folder.join(IN_USE)) {
                Ok(()) => true,
                Err(e) => e.kind() == std::io::ErrorKind::NotFound,
            };
            if old && free() {
                let _ = std::fs::remove_dir_all(&folder);
            }
        }
    }
}

impl Drop for Fresh {
    fn drop(&mut self) {
        self.1 = None;
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

// ---------- the first lock

enum Knock {
    Step(Hook),
    /// Codex doesn't wait for the answer about this step anymore.
    Gone(String),
}

/// Codex wants to do something. Dropping `answer` means no.
struct Hook {
    step: Value,
    /// The model's whole call, when Codex wrote it down.
    call: Option<Value>,
    answer: mpsc::Sender<String>,
}

/// Where the hooks come in: only from this computer, and only with the secret that Codex got from us.
/// Knowing the secret only lets you ask. It answers nothing.
struct Door {
    address: String,
    port: u16,
    closed: Arc<AtomicBool>,
}

impl Door {
    fn open(tx: UnboundedSender<Knock>) -> Io<Door> {
        let listener = TcpListener::bind(("127.0.0.1", 0))?;
        let port = listener.local_addr()?.port();
        let secret = format!("{:016x}{:016x}", random(), random());
        let address = format!("http://127.0.0.1:{port}/{secret}");
        let closed = Arc::new(AtomicBool::new(false));
        let end = closed.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                if end.load(Ordering::Relaxed) {
                    return;
                }
                let (tx, secret) = (tx.clone(), secret.clone());
                // If this fails the hook gets no answer, and that means no.
                std::thread::spawn(move || answer_hook(stream, &secret, &tx));
            }
        });
        Ok(Door {
            address,
            port,
            closed,
        })
    }
}

impl Drop for Door {
    fn drop(&mut self) {
        self.closed.store(true, Ordering::Relaxed);
        // Wakes up the thread, so that it sees this.
        let _ = TcpStream::connect(("127.0.0.1", self.port));
    }
}

fn answer_hook(mut stream: TcpStream, secret: &str, tx: &UnboundedSender<Knock>) -> Option<()> {
    stream
        .set_read_timeout(Some(Duration::from_secs(20)))
        .ok()?;
    let (mut all, mut part) = (vec![], [0; 16384]);
    let mut more = |all: &mut Vec<u8>| {
        let n = stream.read(&mut part).ok().filter(|n| *n > 0)?;
        all.extend_from_slice(&part[..n]);
        (all.len() <= protocol::MAX_FRAME).then_some(())
    };
    let body = loop {
        if let Some(end) = all.windows(4).position(|w| w == b"\r\n\r\n") {
            break end + 4;
        }
        more(&mut all)?;
    };
    let head = String::from_utf8_lossy(&all[..body]).to_string();
    if !head.starts_with(&format!("POST /{secret} ")) {
        return None;
    }
    let number = |name: &str| {
        head.lines()
            .find_map(|l| l.to_lowercase().strip_prefix(name)?.trim().parse().ok())
    };
    let length: usize = number("content-length:")?;
    let asker = number("savrion-hook:")
        .and_then(|n| u32::try_from(n).ok())
        .and_then(Alive::of);
    while all.len() < body.checked_add(length)? {
        more(&mut all)?;
    }
    let step: Value = serde_json::from_slice(&all[body..]).ok()?;
    let item = text(&step["tool_use_id"]).to_string();
    let call = find_call(&step);
    let (answer, answered) = mpsc::channel();
    tx.send(Knock::Step(Hook { step, call, answer })).ok()?;
    let text = wait_for(&answered, || asker.as_ref().is_some_and(Alive::ended), LOOK);
    let Some(text) = text else {
        let _ = tx.send(Knock::Gone(item));
        return None;
    };
    let head = format!(
        "HTTP/1.1 200 OK\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
        text.len()
    );
    stream.write_all((head + &text).as_bytes()).ok()
}

/// The answer, however long it takes. None when nobody needs it anymore, also if it comes at that very moment.
fn wait_for(
    answered: &mpsc::Receiver<String>,
    gone: impl Fn() -> bool,
    look: Duration,
) -> Option<String> {
    loop {
        match answered.recv_timeout(look) {
            _ if gone() => return None,
            Ok(text) => return Some(text),
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => return None,
        }
    }
}

/// The model's whole call, from Codex's own record of the conversation: the hook only tells the command. Codex writes
/// it down before it runs the hook, but not always before the hook is there.
fn find_call(step: &Value) -> Option<Value> {
    let id = step["tool_use_id"].as_str()?;
    let path = Path::new(step["transcript_path"].as_str()?);
    // A script of the model calls tools from inside itself. Those calls aren't written down.
    if id.starts_with("exec-") || path.extension()? != "jsonl" {
        return None;
    }
    let needle = format!("\"call_id\":{}", Value::from(id));
    for _ in 0..20 {
        let all = last_part(path).unwrap_or_default();
        let found = all
            .lines()
            .rev()
            .filter(|l| l.contains(&needle))
            .find_map(|l| {
                let line: Value = serde_json::from_str(l).ok()?;
                let call = &line["payload"];
                let kind = text(&call["type"]);
                let ok =
                    call["call_id"] == id && ["function_call", "custom_tool_call"].contains(&kind);
                ok.then(|| call.clone())
            });
        if found.is_some() {
            return found;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    None
}

fn last_part(path: &Path) -> Option<String> {
    use std::io::{Seek, SeekFrom};
    let mut file = std::fs::File::open(path).ok()?;
    let length = file.metadata().ok()?.len();
    file.seek(SeekFrom::Start(length.saturating_sub(MAX_FILE)))
        .ok()?;
    let mut all = vec![];
    file.take(MAX_FILE).read_to_end(&mut all).ok()?;
    Some(String::from_utf8_lossy(&all).into_owned())
}

/// Everything the model gave a step besides what's in the title, such as a time limit. None when the call that was
/// written down isn't the one that the hook asks about.
fn other_inputs(what: &What, item: &str, call: Option<&Value>) -> Option<Vec<String>> {
    let Some(call) = call else {
        let script = item.starts_with("exec-");
        // A script gives a patch as one text, and nothing else with it.
        if script && matches!(what, What::Patch(..)) {
            return Some(vec![]);
        }
        let why = if script {
            "Part of a script of the model. Codex doesn't tell whether the script gives it a time limit."
        } else {
            "Codex didn't tell whether the model gave it more, such as a time limit."
        };
        return Some(vec![why.into()]);
    };
    let given: Value = match &call["arguments"] {
        Value::String(json) => serde_json::from_str(json).ok()?,
        _ => json!({ "input": call["input"] }),
    };
    let given = given.as_object()?;
    let others = |known: &str| {
        let rest = given.iter().filter(|(k, _)| *k != known);
        rest.map(|(k, v)| input_line(k, v)).collect()
    };
    match what {
        // Its step says all of it, and it does only what was read there.
        What::Page(_, input, ..) => (input.as_object() == Some(given)).then(Vec::new),
        What::Command(said) if given.get("command")? == said => Some(others("command")),
        What::Patch(said, _) if given.get("input")? == said => Some(others("input")),
        What::Tool(_, input) if input.as_object() == Some(given) => Some(vec![]),
        // Codex changed it on the way. Then show what the model wrote too.
        What::Tool(..) => Some(vec![format!(
            "The model wrote: {}",
            Value::from(given.clone())
        )]),
        _ => None,
    }
}

fn input_line(key: &str, value: &Value) -> String {
    match (key, value) {
        ("timeout_ms", Value::Number(ms)) => {
            format!("Time limit: {} s", ms.as_f64().unwrap_or_default() / 1000.0)
        }
        ("workdir", _) => format!("In the folder {value}"),
        ("login", Value::Bool(true)) if cfg!(windows) => {
            "Runs the user's PowerShell profile first.".into()
        }
        ("login", Value::Bool(false)) if cfg!(windows) => {
            "Without the user's PowerShell profile.".into()
        }
        ("login", Value::Bool(true)) => "Runs the user's shell profile first.".into(),
        ("login", Value::Bool(false)) => "Without the user's shell profile.".into(),
        ("justification", _) => format!("The model says: {value}"),
        _ => format!("{key}: {value}"),
    }
}

/// What the hook hands to Codex. In ASCII only, so that no program in between can change a letter.
fn hook_says(what: Value) -> String {
    let mut what = what;
    what["hookEventName"] = "PreToolUse".into();
    let mut text = String::new();
    for c in json!({ "hookSpecificOutput": what }).to_string().chars() {
        if c.is_ascii() {
            text.push(c);
        } else {
            for unit in c.encode_utf16(&mut [0; 2]) {
                text += &format!("\\u{unit:04x}");
            }
        }
    }
    text
}

// ---------- one conversation

struct Chat {
    out: UnboundedSender<Out>,
    /// None after hanging up.
    to: Option<UnboundedSender<Value>>,
    how: Start,
    page: Page,
    fresh: Fresh,
    /// How this process searches the web.
    search: &'static str,
    /// The programs, and which one is Codex. None in tests without a real one.
    job: Option<(Arc<Job>, u32)>,
    /// Programs that ran before the first step was allowed, such as the user's own tool servers. Stop leaves them alone.
    keep: Option<Vec<u32>>,
    /// Our questions to Codex that wait for an answer.
    asked: HashMap<u64, Wait>,
    requests: u64,
    /// Codex's number of this conversation. None until it's ready for a message.
    main: Option<String>,
    told: bool,
    /// Codex's number of the last turn of this chat that ended.
    place: Option<String>,
    /// The turn in which a message was read already.
    read_in: Option<String>,
    model: String,
    effort: Value,
    /// Codex works on a message, also if the user doesn't see it as a turn anymore.
    busy: bool,
    /// The turn that runs now, for every conversation: ours and those of helpers.
    turns: HashMap<String, String>,
    /// Nothing may happen anymore for these. Codex still sends questions for them.
    ended: HashSet<String>,
    turn: Option<Instant>,
    stop: Option<Stop>,
    fail: Option<Problem>,
    queue: VecDeque<Waiting>,
    /// With Codex, but not read yet.
    sent: Vec<Waiting>,
    asks: HashMap<Id, Ask>,
    /// By Codex's number of the step.
    steps: HashMap<String, Open>,
    /// Hooks that run now.
    hooks: HashSet<String>,
    helpers: Vec<Helper>,
    /// Our number of a text that is being written, and since when.
    texts: HashMap<String, (Id, Instant)>,
    /// The plan of this turn.
    plan: Option<String>,
    used: [u64; 3],
    limits: BTreeMap<(String, bool), Limit>,
    /// Filled when the process has to end now.
    over: Option<Problem>,
    /// This process has to go, and another one goes on with the conversation.
    restart: bool,
    /// A script of the model ran steps in this process. There is no way to stop one.
    scripts: bool,
    /// The names of all skills, in small letters. Asked again before each message, because a step can add one.
    skills: Option<HashSet<String>>,
    asking_skills: bool,
    /// Programs that run in the background end as soon as no hook runs anymore.
    sweep_soon: bool,
    /// Our turn is over, but helpers still work. It ends like this when they're done.
    after_helpers: Option<Ending>,
    /// What Codex said before a forced end but didn't save. Told with the next message.
    unsaved: Option<String>,
    opening: Opening,
    seen: crate::kept::Seen,
}

enum Wait {
    Hello,
    Unarchive,
    Compact(Id),
    Skills,
    Account,
    Hooks,
    Thread,
    Limits,
    Turn(Option<Id>),
    Steer(Id),
    Other,
}

struct Stop {
    at: Instant,
    /// A message for right now follows, so the turn goes on.
    again: bool,
    /// The turn ended by itself, like this. Only what it left running is stopped.
    then: Option<Ending>,
}

enum Ending {
    Done,
    Stopped,
    Failed(Problem),
    /// Asks whether to start with it.
    Plan(String),
}

#[derive(Clone)]
struct Waiting {
    /// None for what we say ourselves after a plan.
    id: Option<Id>,
    text: String,
    /// Codex looks at these at once. Others it opens itself, with a question where that's needed.
    pictures: Vec<PathBuf>,
    when: When,
}

enum Ask {
    /// About this step.
    Step(String),
    Choice {
        request: Value,
        questions: Value,
    },
    /// Of a server of the user's own tools.
    Form {
        request: Value,
        form: Form,
    },
    Plan,
}

/// Who waits for the answer about a step.
enum Lock {
    Hook(mpsc::Sender<String>),
    Codex(Value),
    /// Codex asks us to use the page. Nothing happens before we do it.
    Page(Value),
}

struct Open {
    /// More than one when a single edit changes several files.
    steps: Vec<Step>,
    /// Where the file of each step is.
    places: Vec<crate::Place>,
    /// What else the model gave this step, in words. The same for each file.
    more: Vec<String>,
    helper: Option<Id>,
    turn: String,
    what: What,
    /// The folder it runs in. Only the second lock tells it.
    cwd: PathBuf,
    lock: Option<Lock>,
    /// Codex holds back what it tells the model in this conversation until there is an answer.
    held: Option<String>,
    /// Passed the first lock.
    allowed: bool,
    /// Passed everything, and runs.
    begun: Option<Instant>,
    /// Already reported as ended.
    closed: bool,
}

enum What {
    Command(String),
    /// The text of the model, and what Codex made of it once it says so.
    Patch(String, Value),
    /// Only what Codex made of it: those are other files than in the text, or the text is too odd for us.
    Changes(Value),
    Tool(String, Value),
    /// A tool of ours: its name, what it got, and its step.
    Page(String, Value, Step, crate::Place),
}

impl What {
    fn steps(&self, root: &Path, cwd: &Path) -> Vec<(Step, crate::Place)> {
        match self {
            What::Command(said) => vec![command_step(said, root, cwd)],
            What::Patch(said, _) => patch_steps(said, root),
            What::Changes(changes) => change_steps(changes, root),
            What::Tool(name, input) => vec![tool_step(name, input, root)],
            What::Page(_, _, step, place) => vec![(step.clone(), *place)],
        }
    }

    /// What the user is asked, judged again from the start.
    fn judge(&self, root: &Path, cwd: &Path, more: &[String]) -> (Vec<Step>, Vec<crate::Place>) {
        let all = self.steps(root, cwd).into_iter().map(|(mut step, place)| {
            step.more.extend_from_slice(more);
            (step, place)
        });
        all.unzip()
    }
}

struct Helper {
    thread: String,
    id: Id,
    title: String,
    done: bool,
    /// The one that started it.
    parent: Option<Id>,
    asked: Option<String>,
    role: Option<String>,
    model: Option<String>,
    /// What it used: told last, and saved last.
    tokens: (u64, u64),
    told: Instant,
}

fn text(v: &Value) -> &str {
    v.as_str().unwrap_or_default()
}

fn list(v: &Value) -> impl Iterator<Item = &Value> {
    v.as_array().into_iter().flatten()
}

/// What Codex can show to a model. One that is gone stays only a name in the message.
fn is_picture(file: &Path) -> bool {
    let end = file.extension().and_then(|e| e.to_str());
    let end = end.unwrap_or_default().to_ascii_lowercase();
    matches!(end.as_str(), "png" | "jpg" | "jpeg" | "gif" | "webp") && file.is_file()
}

/// Codex's own bookkeeping. It touches no file of the user, runs nothing and reaches nobody. A helper is only a second
/// conversation: each of its steps asks by itself.
fn internal(tool: &str) -> bool {
    let name = ["multi_agent_v1", "collaboration"]
        .iter()
        .find_map(|p| tool.strip_prefix(p))
        .unwrap_or(tool);
    [
        "update_plan",
        "request_user_input",
        "spawn_agent",
        "wait_agent",
        "send_input",
        "resume_agent",
        "close_agent",
        "send_message",
        "followup_task",
        "interrupt_agent",
        "stop_agent",
        "list_agents",
        "list_agent_models",
        "get_context_remaining",
        // These two are in a group with the name "clock".
        "clocksleep",
        "clockcurr_time",
    ]
    .contains(&name)
}

fn only_reads(steps: &[Step]) -> bool {
    steps
        .iter()
        .all(|s| matches!(s.kind, StepKind::Read | StepKind::Web))
}

impl Chat {
    fn new(out: UnboundedSender<Out>, how: Start, fresh: Fresh) -> Chat {
        Chat {
            out,
            to: None,
            page: Page::new(&how.plugs),
            search: search::level(how.setting),
            how,
            fresh,
            job: None,
            keep: None,
            asked: HashMap::new(),
            requests: 0,
            main: None,
            told: false,
            place: None,
            read_in: None,
            model: String::new(),
            effort: Value::Null,
            busy: false,
            turns: HashMap::new(),
            ended: HashSet::new(),
            turn: None,
            stop: None,
            fail: None,
            queue: VecDeque::new(),
            sent: vec![],
            asks: HashMap::new(),
            steps: HashMap::new(),
            hooks: HashSet::new(),
            helpers: vec![],
            texts: HashMap::new(),
            plan: None,
            used: [0; 3],
            limits: BTreeMap::new(),
            over: None,
            restart: false,
            scripts: false,
            skills: None,
            asking_skills: false,
            sweep_soon: false,
            after_helpers: None,
            unsaved: None,
            opening: Opening::default(),
            seen: Default::default(),
        }
    }

    /// Begins with a new process, the first one or one that replaces another.
    fn connect(&mut self, codex: &mut Codex) {
        self.to = codex.to.take();
        self.job = Some((codex.job.clone(), codex.child.id().unwrap_or(0)));
        self.search = search::level(self.how.setting);
        if self.told {
            self.how.resume = self.main.take().or(self.how.resume.take());
        }
        // Everything that belonged to the old one. Its steps are closed already.
        (self.main, self.keep, self.stop) = (None, None, None);
        (self.busy, self.restart, self.scripts) = (false, false, false);
        (self.skills, self.asking_skills) = (None, false);
        self.opening = std::mem::take(&mut self.opening).once_more();
        self.asked.clear();
        self.turns.clear();
        self.hooks.clear();
        self.steps.clear();
        self.texts.clear();
        self.request(Wait::Hello, "initialize", hello());
    }

    // ---------- what the engine wants

    fn command(&mut self, command: In) {
        match command {
            In::Send {
                id,
                mut text,
                files,
                when,
            } => {
                let pictures = files.iter().filter(|f| is_picture(f)).cloned().collect();
                if !files.is_empty() {
                    let files: String =
                        files.iter().map(|f| format!("\n{}", f.display())).collect();
                    text = with_more(text) + &format!("\n\nThe user added these files:{files}");
                }
                self.send(Waiting {
                    id: Some(id),
                    text,
                    pictures,
                    when,
                });
            }
            In::Drop { id } => {
                // What Codex has can't be taken back.
                let at = self.queue.iter().position(|w| w.id.as_ref() == Some(&id));
                if at.and_then(|i| self.queue.remove(i)).is_some() {
                    self.emit(Out::Dropped { id });
                    if !self.busy && self.queue.is_empty() && !self.plan_open() {
                        self.end_turn(|ms| Body::TurnStopped { ms, text: None });
                    }
                }
            }
            In::Allow { ask } => {
                if let Some(Ask::Step(item)) = self.asks.get(&ask) {
                    let item = item.clone();
                    self.asks.remove(&ask);
                    self.pass(&item);
                }
            }
            In::Deny { ask, why } => match self.asks.remove(&ask) {
                Some(Ask::Step(item)) => {
                    let why = if why.trim().is_empty() {
                        "The user said no to this."
                    } else {
                        &why
                    };
                    self.refuse(&item, why);
                }
                Some(Ask::Choice { request, .. }) => self.reply(&request, json!({ "answers": {} })),
                Some(Ask::Form { request, .. }) => self.form_reply(&request, form::refused()),
                Some(Ask::Plan) => {
                    self.end_turn(done);
                    self.next();
                }
                None => {}
            },
            In::Answer { ask, given } => match self.asks.remove(&ask) {
                // Only Allow opens a lock.
                Some(step @ Ask::Step(_)) => {
                    self.asks.insert(ask, step);
                }
                Some(Ask::Choice { request, questions }) => {
                    let mut answers = json!({});
                    for (q, g) in list(&questions).zip(given) {
                        let label = |id: &String| {
                            let i = id.parse::<usize>().ok()?.checked_sub(1)?;
                            q["options"][i]["label"].as_str().map(Into::into)
                        };
                        let all: Vec<String> =
                            g.answers.iter().filter_map(label).chain(g.text).collect();
                        answers[text(&q["id"])] = json!({ "answers": all });
                    }
                    self.reply(&request, json!({ "answers": answers }));
                }
                Some(Ask::Form { request, mut form }) => match form.answered(given) {
                    Said::Reply(answer) => self.form_reply(&request, answer),
                    Said::Again => self.ask_form(request, form),
                },
                Some(Ask::Plan) => self.plan_answered(given),
                None => {}
            },
            In::Set {
                setting,
                model,
                effort,
            } => {
                // Codex takes these with the next message.
                if let Some(model) = model {
                    if self.how.model.as_ref() != Some(&model) && effort.is_none() {
                        self.effort = Value::Null;
                        self.how.effort = None;
                    }
                    self.model = model.clone();
                    self.how.model = Some(model);
                }
                if let Some(effort) = effort {
                    self.effort = effort_name(effort).into();
                    self.how.effort = Some(effort);
                }
                if let Some(setting) = setting {
                    self.how.setting = setting;
                    if setting == Setting::PlanFirst {
                        self.shut_locks();
                        self.sweep_soon = true;
                    }
                    self.search_changed();
                }
            }
            In::Page { id, said } => {
                if let Some((Waits::Codex(request), words)) = self.page.said(&id, &said) {
                    self.reply(&request, words.codex());
                }
            }
            In::Made { id, said } => {
                if let Some((Waits::Codex(request), words)) = self.page.made(&id, &said) {
                    self.reply(&request, words.codex());
                }
            }
            In::Stop => self.stop(false),
            In::StopHelper { helper } => self.stop_helper(&helper),
            // The caller does this: it has the process.
            In::Close | In::Ends { .. } => {}
        }
    }

    fn send(&mut self, w: Waiting) {
        let working = self.busy && self.stop.is_none();
        let begun = self
            .main
            .as_ref()
            .is_some_and(|m| self.turns.contains_key(m));
        match w.when {
            When::Now if working && begun => {
                self.queue.push_front(w);
                self.stop(true);
            }
            When::Now => {
                self.queue.push_front(w);
                self.expire_plan();
            }
            _ => self.queue.push_back(w),
        }
        if self.busy {
            self.steer();
        } else {
            self.open_turn();
            self.next();
        }
    }

    /// Gives Codex what it should read after this step.
    fn steer(&mut self) {
        let (Some(thread), None) = (self.main.clone(), &self.stop) else {
            return;
        };
        let Some(turn) = self.turns.get(&thread).cloned() else {
            return;
        };
        let now = |w: &Waiting| w.when != When::WhenDone && w.id.is_some() && !is_compact(w);
        if !self.queue.iter().any(now) || !self.skills_known() {
            return;
        }
        while let Some(i) = self.queue.iter().position(now)
            && let Some(w) = self.queue.remove(i)
        {
            let id = w.id.clone().unwrap_or_default();
            let say = json!({ "threadId": thread, "expectedTurnId": turn, "clientUserMessageId": id, "input": self.input(&w.text, &w.pictures) });
            self.sent.push(w);
            self.request(Wait::Steer(id), "turn/steer", say);
        }
        self.skills = None;
    }

    /// Asks Codex for the names of all skills when it's needed again.
    fn skills_known(&mut self) -> bool {
        if self.skills.is_none() && !self.asking_skills {
            self.asking_skills = true;
            let here = json!({ "cwds": [self.how.cwd], "forceReload": true });
            self.request(Wait::Skills, "skills/list", here);
        }
        self.skills.is_some()
    }

    /// Codex reads a skill by itself when a message names it with `$name`, or with `[$name](path)` and any path. A word
    /// joiner after the `$` looks the same, and the model can still open the skill, with a question.
    fn input(&self, text: &str, pictures: &[PathBuf]) -> Value {
        let skills = self.skills.clone().unwrap_or_default();
        let mut said = String::with_capacity(text.len());
        let mut before = None;
        for (i, c) in text.char_indices() {
            said.push(c);
            if c == '$' {
                let name = |c: &char| c.is_alphanumeric() || matches!(c, '_' | '-' | ':');
                let word: String = text[i + 1..].chars().take_while(name).collect();
                if !word.is_empty()
                    && (before == Some('[') || skills.contains(&word.to_lowercase()))
                {
                    said.push('\u{2060}');
                }
            }
            before = Some(c);
        }
        let mut all = vec![json!({ "type": "text", "text": said, "text_elements": [] })];
        all.extend(
            pictures
                .iter()
                .map(|p| json!({ "type": "localImage", "path": p })),
        );
        all.into()
    }

    /// Starts Codex on the next waiting message, if it can take one.
    fn next(&mut self) {
        if self.busy || self.restart || self.stop.is_some() || self.plan_open() {
            return;
        }
        let Some(thread) = self.main.clone() else {
            return;
        };
        if let Some(w) = self.queue.pop_front_if(|w| is_compact(w)) {
            return self.compact(thread, w.id.unwrap_or_default());
        }
        if self.queue.is_empty() {
            return;
        }
        if !self.searches_right() {
            self.restart = true;
            return;
        }
        if !self.skills_known() {
            return;
        }
        let Some(w) = self.queue.pop_front() else {
            return;
        };
        self.open_turn();
        self.busy = true;
        self.plan = None;
        let mode = if self.how.setting == Setting::PlanFirst {
            "plan"
        } else {
            "default"
        };
        // The folder and the sandbox go here and not in `thread/start`: there Codex would write them to the user's
        // settings. This policy means that we are the sandbox, so Codex doesn't make one of its own.
        let mut input = self.input(&w.text, &w.pictures);
        if let (Some(note), Some(all)) = (self.unsaved.take(), input.as_array_mut()) {
            all.extend(
                self.input(&note, &[])
                    .as_array()
                    .cloned()
                    .unwrap_or_default(),
            );
        }
        // A new turn: from now on, what Codex says in it is what it could lack after a forced end.
        self.how.said.clear();
        let mut say = json!({
            "threadId": thread, "input": input,
            "cwd": self.how.cwd, "runtimeWorkspaceRoots": [self.how.cwd],
            "approvalPolicy": "untrusted", "approvalsReviewer": "user",
            "sandboxPolicy": { "type": "externalSandbox", "networkAccess": "enabled" },
            "model": self.model, "effort": self.effort,
            "collaborationMode": { "mode": mode, "settings": {
                "model": self.model, "reasoning_effort": self.effort, "developer_instructions": null,
            }},
        });
        if let Some(id) = &w.id {
            say["clientUserMessageId"] = id.clone().into();
        }
        self.request(Wait::Turn(w.id.clone()), "turn/start", say);
        self.skills = None;
        if w.id.is_some() {
            self.sent.push(w);
        }
    }

    /// Plan first is chosen while something waits: only reading goes on.
    fn shut_locks(&mut self) {
        let shut = |o: &&mut Open| !o.closed && o.begun.is_none() && !only_reads(&o.steps);
        for open in self.steps.values_mut().filter(shut) {
            open.allowed = false;
        }
        let waiting = self.steps.iter().filter(|(_, o)| o.lock.is_some());
        let waiting: Vec<String> = waiting
            .filter(|(_, o)| !only_reads(&o.steps))
            .map(|(i, _)| i.clone())
            .collect();
        for item in waiting {
            self.refuse(&item, PLAN_FIRST);
        }
    }

    /// Ends what Codex does now, and every program it started. `again`: only to make room for a message.
    fn stop(&mut self, again: bool) {
        let calm = self.stop.is_none() && self.turns.is_empty() && !self.scripts;
        self.after_helpers = None;
        // From here on no yes reaches Codex anymore.
        self.stop = Some(Stop {
            at: Instant::now(),
            again,
            then: None,
        });
        self.shut_all();
        for waits in self.page.stop() {
            if let Waits::Codex(request) = waits {
                self.reply(&request, Words::no(STOPPED).codex());
            }
        }
        if !again {
            let queue = std::mem::take(&mut self.queue);
            let sent = std::mem::take(&mut self.sent);
            for id in queue.into_iter().chain(sent).filter_map(|w| w.id) {
                self.emit(Out::Dropped { id });
            }
        }
        // Helpers go on when only their parent is stopped.
        for (thread, turn) in self.turns.clone() {
            self.cut(&thread, &turn);
        }
        if !self.busy {
            // Helpers, a script or a program may still go on in the background.
            self.sweep();
            self.stopped();
            self.restart &= !calm;
        }
    }

    fn cut(&mut self, thread: &str, turn: &str) {
        self.ended.insert(turn.into());
        let which = json!({ "threadId": thread, "turnId": turn });
        self.request(Wait::Other, "turn/interrupt", which);
    }

    /// Called at least every 50 ms while something is being stopped.
    fn tick(&mut self) {
        self.opening_goes_on();
        // Codex goes on with a step when its hook is killed.
        if self.sweep_soon && self.hooks.is_empty() {
            self.sweep_soon = false;
            self.sweep();
        }
        let Some(stop) = &self.stop else { return };
        let passed = stop.at.elapsed();
        // Codex goes on with a step when its hook is killed, so hooks first get time to hear our no.
        let quiet = passed >= SWEEP && self.hooks.is_empty();
        if quiet {
            if stop.then.is_some() {
                self.go_on();
            }
            self.sweep();
        }
        if quiet && !self.busy || passed >= LATE {
            self.stopped();
            self.next();
        }
    }

    /// The turn that had to stop is over, or Codex doesn't react.
    fn stopped(&mut self) {
        let Some(stop) = self.stop.take() else { return };
        let pressed = stop.then.is_none() && !stop.again;
        // A step that got its yes can still be starting its program, after the last sweep. Only ending Codex is sure.
        let running = self.steps.values().any(|o| o.begun.is_some() && !o.closed);
        self.restart = pressed || running || self.busy || self.scripts || !self.hooks.is_empty();
        self.busy = false;
        self.take_back(false);
        self.close_steps();
        match stop.then {
            Some(ending) => self.end_with(ending),
            None if pressed => self.end_turn(|ms| Body::TurnStopped { ms, text: None }),
            None => {}
        }
    }

    /// The turn is over. Its helpers and what it left running end before the engine hears it: then the files stay as they
    /// are when the engine counts the changes. Only what somebody can use goes on, such as a website: see `kept.rs`.
    fn finish(&mut self, ending: Ending) {
        if !self.turns.is_empty() {
            self.after_helpers = Some(ending);
            return;
        }
        if self.hooks.is_empty() {
            self.go_on();
            self.sweep();
            // A script can go on after its turn. Nothing ends it but ending Codex.
            self.restart |= self.scripts;
            return self.end_with(ending);
        }
        // A hook still waits. It's ended as with Stop, and `tick` goes on.
        self.stop = Some(Stop {
            at: Instant::now(),
            again: false,
            then: Some(ending),
        });
        self.shut_all();
        for (thread, turn) in self.turns.clone() {
            self.cut(&thread, &turn);
        }
    }

    fn end_with(&mut self, ending: Ending) {
        match ending {
            Ending::Done => self.end_turn(done),
            Ending::Stopped => self.end_turn(|ms| Body::TurnStopped { ms, text: None }),
            Ending::Failed(problem) => self.end_turn(|_| Body::TurnFailed { problem }),
            Ending::Plan(plan) => self.ask_plan(plan),
        }
    }

    /// Codex throws away what it didn't read. A message for right now stays in front of it.
    fn take_back(&mut self, failed: bool) {
        let front = self.queue.front().is_some_and(|w| w.when == When::Now);
        for w in std::mem::take(&mut self.sent).into_iter().rev() {
            match w.id {
                // Trying it again could go on forever.
                Some(id) if failed => self.emit(Out::Dropped { id }),
                _ => self.queue.insert(front as usize, w),
            }
        }
    }

    fn go_on(&self) {
        if let (Some((job, _)), Some(keep)) = (&self.job, &self.keep) {
            let programs = self.seen.go_on(job, keep);
            if !programs.is_empty() {
                self.emit(Out::Kept { programs });
            }
        }
    }

    fn sweep(&self) {
        if let (Some((job, _)), Some(keep)) = (&self.job, &self.keep) {
            job.end_others(keep);
        }
    }

    // ---------- what Codex says

    fn line(&mut self, line: &str) {
        if line.trim().is_empty() {
            return;
        }
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            return self.body(None, Body::Unknown { raw: line.into() });
        };
        match (v["method"].as_str(), v.get("id")) {
            (Some(method), Some(_)) => self.question(method, &v),
            (Some(method), None) => self.news(method, &v["params"]),
            (None, _) => {
                if let Some(wait) = v["id"].as_u64().and_then(|id| self.asked.remove(&id)) {
                    match v.get("error") {
                        Some(error) => self.failed(wait, error),
                        None => self.answered(wait, &v["result"]),
                    }
                }
            }
        }
    }

    fn answered(&mut self, wait: Wait, v: &Value) {
        match wait {
            Wait::Hello => {
                self.write(json!({ "method": "initialized" }));
                self.request(Wait::Account, "account/read", json!({}));
                let here = json!({ "cwds": [self.fresh.0] });
                self.request(Wait::Hooks, "hooks/list", here);
            }
            Wait::Account if v["account"].is_null() && v["requiresOpenaiAuth"] == true => {
                // Codex reads the sign in only when it starts, so this one is of no use anymore.
                self.over = Some(signed_out(None));
            }
            Wait::Hooks => self.begin(v),
            Wait::Skills => {
                let all = list(&v["data"]).flat_map(|d| list(&d["skills"]));
                // One that is switched off is there too. It can't be used, but its name still means something in a message.
                let all: Vec<&Value> = all.collect();
                let names = all
                    .iter()
                    .map(|s| text(&s["name"]).to_lowercase())
                    .collect();
                let on = all.iter().filter(|s| s["enabled"] != false);
                let one = |s: &&Value| Skill {
                    name: text(&s["name"]).into(),
                    about: text(&s["description"]).into(),
                };
                let skills = on.map(one).collect();
                self.emit(Out::Skills { skills });
                (self.skills, self.asking_skills) = (Some(names), false);
                if self.busy {
                    self.steer();
                } else {
                    self.next();
                }
            }
            Wait::Thread => {
                self.main =
                    Some(text(&v["thread"]["id"]).into()).filter(|id: &String| !id.is_empty());
                if self.main.is_none() {
                    return self.unknown_version("no thread id".into());
                }
                let last = v["thread"]["turns"]
                    .as_array()
                    .and_then(|t| t.last())
                    .and_then(|t| t["id"].as_str());
                // A version that doesn't know such a copy would keep it in the user's list.
                if self.how.aside && v["thread"]["ephemeral"] == false {
                    return self.unknown_version("it keeps a temporary chat".into());
                }
                if let Some(at) = self.how.at.take().filter(|_| !self.how.aside)
                    && last != Some(at.as_str())
                {
                    // Also an older Codex, that doesn't know the question and gives the whole chat.
                    let said = format!("It should end at turn {at}, and it ends at {last:?}.");
                    let text = "Codex can't go back to that place in this chat.";
                    self.over = Some(problem(ProblemKind::ChatLost, text, Some(said)));
                    return;
                }
                self.place = last.map(String::from).or(self.place.take());
                // From here on it's a chat of its own, and Codex has saved it already.
                if std::mem::take(&mut self.how.fork)
                    && let Some(id) = self.main.clone()
                {
                    self.emit(Out::Session { id });
                }
                if let Some(turns) = v["thread"]["turns"]
                    .as_array()
                    .filter(|_| !self.how.said.is_empty())
                {
                    let items = turns.iter().flat_map(|t| list(&t["items"]));
                    let saved: HashSet<&str> = items
                        .filter(|i| i["type"] == "agentMessage")
                        .map(|i| text(&i["text"]).trim())
                        .collect();
                    self.unsaved =
                        crate::unsaved_note(&self.how.said, |s| saved.contains(s.trim()));
                }
                if self.how.model.is_none() {
                    self.model = text(&v["model"]).into();
                }
                // The selected model can change while a thread is opening.
                if self.how.effort.is_none() && self.model == text(&v["model"]) {
                    self.effort = v["reasoningEffort"].clone();
                }
                self.request(Wait::Limits, "account/rateLimits/read", Value::Null);
                self.tell_notes(false);
                self.next();
            }
            Wait::Unarchive => self.unarchived(),
            Wait::Compact(id) => self.emit(Out::Read { id }),
            Wait::Limits => {
                let all = v["rateLimitsByLimitId"].as_object();
                match all.filter(|all| !all.is_empty()) {
                    Some(all) => all.values().for_each(|l| self.limit(l)),
                    None => self.limit(&v["rateLimits"]),
                }
                self.show_limits();
            }
            _ => {}
        }
    }

    /// Opens the conversation. Codex only runs hooks that the user trusts. Ours gets that for this conversation only,
    /// and all others are off: one that approves permissions would answer before the user does.
    fn begin(&mut self, v: &Value) {
        let mut state = json!({});
        let mut ours = false;
        for hook in list(&v["data"]).flat_map(|d| list(&d["hooks"])) {
            let own = hook["source"] == "sessionFlags" && hook["command"] == HOOK;
            ours |= own;
            state[text(&hook["key"])] = if own {
                json!({ "enabled": true, "trusted_hash": hook["currentHash"] })
            } else {
                json!({ "enabled": false })
            };
        }
        if !ours {
            return self.unknown_version("the hook isn't there".into());
        }
        let mut say = json!({
            "cwd": self.fresh.0, "approvalPolicy": "untrusted", "approvalsReviewer": "user",
            "config": { "hooks.state": state },
        });
        if let Some(model) = &self.how.model {
            self.model = model.clone();
            say["model"] = model.clone().into();
        }
        if let Some(effort) = self.how.effort {
            self.effort = effort_name(effort).into();
        }
        if let Some(id) = &self.how.resume {
            say["threadId"] = id.clone().into();
            // Only needed to see if Codex lacks what it said last.
            say["excludeTurns"] = (self.how.said.is_empty() && self.how.at.is_none()).into();
            if let Some(at) = &self.how.at {
                say["lastTurnId"] = at.clone().into();
            }
            self.told = true;
        }
        if self.how.aside {
            say["ephemeral"] = true.into();
            // Codex wants this for such a copy, so it doesn't say where the copy ends. Knowing more than asked harms nothing.
            if self.how.resume.is_some() {
                say["excludeTurns"] = true.into();
            }
        }
        self.open_chat(say);
    }

    fn unknown_version(&mut self, detail: String) {
        // With a line in config.toml that it doesn't know, Codex drops everything it was told, also what makes it ask
        // Savrion first. Often a newer Codex wrote that line.
        let (text, detail) = match self.opening.bad_settings.take() {
            Some(why) => (
                "Codex can't read its settings file, so Savrion didn't start it. Update Codex, or repair the line in Details.",
                why,
            ),
            None => (
                "This version of Codex doesn't work with Savrion. Update Codex.",
                detail,
            ),
        };
        self.over = Some(problem(ProblemKind::AgentOld, text, Some(detail)));
    }

    fn failed(&mut self, wait: Wait, error: &Value) {
        let detail = text(&error["message"]).to_string();
        match wait {
            Wait::Thread | Wait::Unarchive => self.not_opened(detail),
            Wait::Hello | Wait::Hooks | Wait::Skills => self.unknown_version(detail),
            Wait::Compact(id) => {
                self.busy = false;
                self.emit(Out::Dropped { id });
                let problem = known_problem(&json!({ "message": detail }));
                self.end_turn(|_| Body::TurnFailed { problem });
                self.next();
            }
            Wait::Turn(id) => {
                self.busy = false;
                if let Some(id) = id {
                    self.sent.retain(|w| w.id.as_ref() != Some(&id));
                    self.emit(Out::Dropped { id });
                }
                let problem = known_problem(&json!({ "message": detail }));
                self.end_turn(|_| Body::TurnFailed { problem });
                self.next();
            }
            // The turn was just over. Then it's the next message.
            Wait::Steer(id) => {
                if let Some(i) = self.sent.iter().position(|w| w.id.as_ref() == Some(&id)) {
                    let mut w = self.sent.remove(i);
                    w.when = When::WhenDone;
                    self.queue.push_front(w);
                    self.next();
                }
            }
            _ => {}
        }
    }

    fn news(&mut self, method: &str, p: &Value) {
        let thread = text(&p["threadId"]);
        let main = self.main.as_deref() == Some(thread);
        match method {
            "turn/started" => self.turn_started(thread, text(&p["turn"]["id"])),
            "turn/completed" => self.turn_completed(thread, &p["turn"]),
            "item/started" => self.item(thread, text(&p["turnId"]), &p["item"], false),
            "item/completed" => self.item(thread, text(&p["turnId"]), &p["item"], true),
            "item/agentMessage/delta" if main => self.delta(p, DeltaKind::Text),
            "item/reasoning/summaryTextDelta" | "item/reasoning/textDelta" if main => {
                self.delta(p, DeltaKind::Thinking);
            }
            "item/commandExecution/outputDelta" => {
                let open = self.steps.get(text(&p["itemId"]));
                match open.filter(|o| o.begun.is_some()) {
                    None => self.escaped(text(&p["itemId"])),
                    Some(o) if o.closed || o.helper.is_some() => {}
                    Some(o) => self.emit(Out::Delta {
                        id: o.steps[0].id.clone(),
                        kind: DeltaKind::Output,
                        add: text(&p["delta"]).into(),
                    }),
                }
            }
            // Something was typed into a running program. Nobody allowed that.
            "item/commandExecution/terminalInteraction" if !text(&p["stdin"]).is_empty() => {
                self.escaped(text(&p["stdin"]));
            }
            "hook/started" => {
                self.hooks.insert(text(&p["run"]["id"]).into());
            }
            "hook/completed" => {
                let id = text(&p["run"]["id"]);
                self.hooks.remove(id);
                let gone = |(i, o): &(&String, &Open)| {
                    id.ends_with(i.as_str()) && matches!(o.lock, Some(Lock::Hook(_)))
                };
                if let Some(item) = self.steps.iter().find(gone).map(|(i, _)| i.clone()) {
                    self.refuse(&item, "Codex stopped waiting for an answer.");
                }
                if p["run"]["status"] == "failed" {
                    // Codex goes on without it. Being fast matters here: not every step has a second lock.
                    self.escaped(&p["run"]["entries"].to_string());
                }
            }
            // The whole list, every time. A helper has one of its own.
            "turn/plan/updated" if main && self.turn.is_some() => {
                let items = old::todo(&p["plan"]);
                self.body(None, Body::Todo { items });
            }
            "serverRequest/resolved" => self.resolved(&p["requestId"]),
            "thread/started" => self.helper_thread(&p["thread"]),
            "thread/tokenUsage/updated" => self.tokens(main, text(&p["turnId"]), &p["tokenUsage"]),
            "account/rateLimits/updated" => {
                self.limit(&p["rateLimits"]);
                self.show_limits();
            }
            "error" if main && p["willRetry"] == true => self.retry(&p["error"]),
            "mcpServer/startupStatus/updated" => {
                let servers: Vec<_> = crate::plugs::codex_says(p).into_iter().collect();
                if !servers.is_empty() {
                    self.emit(Out::Servers { servers });
                }
            }
            "configWarning" | "warning" | "deprecationNotice" | "model/rerouted" => {
                self.warned(method, p)
            }
            _ => {}
        }
    }

    fn turn_started(&mut self, thread: &str, turn: &str) {
        self.turns.insert(thread.into(), turn.into());
        let main = self.main.as_deref() == Some(thread);
        if main {
            self.busy = true;
        }
        if self.stop.is_some() {
            return self.cut(thread, turn);
        }
        if main {
            // Codex goes on by itself, for instance because a helper is done. Then it's still the same turn.
            self.after_helpers = None;
            self.open_turn();
            self.steer();
        } else {
            self.helper_goes(thread);
        }
    }

    fn turn_completed(&mut self, thread: &str, turn: &Value) {
        let (id, status) = (text(&turn["id"]), text(&turn["status"]));
        self.turns.remove(thread);
        self.ended.insert(id.into());
        // What it still asked can't be answered anymore. And a step that was allowed but failed before it began, such as
        // looking at a picture that isn't there, is never heard of again.
        let left = self
            .steps
            .iter()
            .filter(|(_, o)| o.turn == id && !o.closed && (o.lock.is_some() || o.begun.is_none()));
        for item in left.map(|(i, _)| i.clone()).collect::<Vec<_>>() {
            self.refuse(&item, "It wasn't done.");
        }
        if self.main.as_deref() != Some(thread) {
            self.helper_ended(thread, turn);
            if self.turns.is_empty()
                && let Some(ending) = self.after_helpers.take()
            {
                self.finish(ending);
                self.next();
            }
            return;
        }
        self.busy = false;
        self.place = Some(id.into());
        self.emit(Out::Point {
            at: id.into(),
            whole: true,
        });
        let [input, cached, output] = std::mem::take(&mut self.used);
        if input + cached > 0 {
            self.body(
                None,
                Body::Usage {
                    input,
                    cached,
                    output,
                    cost: None,
                },
            );
        }
        let (fail, plan) = (self.fail.take(), self.plan.take());
        if self.stop.is_some() {
            // `tick` goes on. A program that was just being started first has to be there before it can be ended.
            return;
        }
        self.take_back(fail.is_some() || status == "failed");
        let ending = if let Some(problem) = fail {
            Ending::Failed(problem)
        } else if status == "failed" {
            Ending::Failed(known_problem(&turn["error"]))
        } else if status != "completed" {
            Ending::Stopped
        } else if let Some(plan) = plan.filter(|p| !p.trim().is_empty()) {
            Ending::Plan(plan)
        } else {
            Ending::Done
        };
        self.finish(ending);
        self.next();
    }

    fn item(&mut self, thread: &str, turn: &str, i: &Value, done: bool) {
        let item = text(&i["id"]);
        match (text(&i["type"]), done) {
            ("userMessage", false) => {
                let at = self
                    .sent
                    .iter()
                    .position(|w| w.id.is_some() && i["clientId"].as_str() == w.id.as_deref());
                if let Some(id) = at.and_then(|at| self.sent.remove(at).id) {
                    let whole = self.read_in.as_deref() != Some(turn);
                    if let Some(at) = self.place.clone() {
                        self.emit(Out::Point { at, whole });
                    }
                    self.emit(Out::Read { id });
                    // Once this turn ended, also by force, the chat goes on from there.
                    self.read_in = Some(turn.into());
                    self.emit(Out::Point {
                        at: turn.into(),
                        whole: true,
                    });
                }
            }
            ("userMessage", true) => {
                // Only from here on Codex can find this conversation again.
                if !self.told
                    && let Some(id) = self.main.clone()
                {
                    self.told = true;
                    self.emit(Out::Session { id });
                }
            }
            ("agentMessage" | "reasoning", false) => {
                self.text_id(item);
            }
            (kind @ ("agentMessage" | "reasoning"), true) => {
                let (id, begun) = self.text_id(item);
                self.texts.remove(item);
                let parts: Vec<&str> = list(&i["summary"]).map(text).collect();
                let said = if kind == "reasoning" {
                    parts.join("\n\n")
                } else {
                    text(&i["text"]).to_string()
                };
                let main = self.main.as_deref() == Some(thread);
                // After Stop a last piece may still come. The user doesn't see a turn anymore.
                if said.trim().is_empty() || main && self.turn.is_none() {
                    return;
                }
                let body = if kind == "reasoning" {
                    let ms = begun.elapsed().as_millis() as u64;
                    Body::Thinking { id, text: said, ms }
                } else {
                    if main {
                        self.how.said.push(said.clone());
                    }
                    Body::Agent { id, text: said }
                };
                let helper = self.helper_of(thread);
                self.body(helper, body);
            }
            ("plan", true) if self.main.as_deref() == Some(thread) => {
                self.plan = Some(text(&i["text"]).into());
            }
            ("fileChange", false) => {
                // The question about it doesn't tell which files.
                if let Some(Open {
                    what: What::Patch(_, changes),
                    ..
                }) = self.steps.get_mut(item)
                {
                    *changes = i["changes"].clone();
                }
            }
            ("commandExecution", false) => {}
            // We do this one ourselves, so it begins when we do.
            ("dynamicToolCall", done) if self.page.has(text(&i["tool"])) => {
                if done {
                    self.finished(item, i);
                }
            }
            ("commandExecution" | "fileChange", true) => self.finished(item, i),
            ("webSearch", done) => self.searched(thread, item, i, done),
            // Here Codex has no question of its own, so it runs from this moment.
            ("imageView" | "mcpToolCall" | "dynamicToolCall" | "imageGeneration", done) => {
                let open = self.steps.get(item).filter(|o| o.allowed);
                if open.is_none()
                    || self.ended.contains(turn) && open.is_some_and(|o| o.begun.is_none())
                {
                    return self.escaped(item);
                }
                self.starts(item);
                if done {
                    self.finished(item, i);
                }
            }
            ("collabAgentToolCall", true) if i["tool"] == "spawnAgent" => {
                self.spawned(i);
            }
            ("subAgentActivity", true) if i["kind"] == "started" => {
                self.spawned_at(thread, i);
            }
            ("contextCompaction", false) => self.body(None, Body::Compacting {}),
            ("contextCompaction", true) => self.body(None, Body::Compacted {}),
            (
                "plan"
                | "collabAgentToolCall"
                | "subAgentActivity"
                | "hookPrompt"
                | "sleep"
                | "enteredReviewMode"
                | "exitedReviewMode",
                _,
            ) => {}
            (_, true) => self.body(None, Body::Unknown { raw: i.clone() }),
            _ => {}
        }
    }

    fn finished(&mut self, item: &str, i: &Value) {
        let status = text(&i["status"]);
        let ran = match text(&i["type"]) {
            "commandExecution" => status != "declined",
            "fileChange" => status == "completed",
            _ => false,
        };
        let open = self.steps.get_mut(item);
        if ran && open.as_ref().is_none_or(|o| o.begun.is_none()) {
            return self.escaped(item);
        }
        let Some(open) = open.filter(|o| !o.closed) else {
            return;
        };
        open.closed = true;
        let parts = || list(&i["result"]["content"]).chain(list(&i["contentItems"]));
        // The picture of a page stands in the chat by itself.
        let of_page = matches!(open.what, What::Page(..));
        let all = picture::pictures(parts().filter(|_| !of_page));
        let said: Vec<String> = parts()
            .filter(|p| picture::picture(p).is_none())
            .map(|p| {
                p["text"]
                    .as_str()
                    .map_or_else(|| format!("[{}]", text(&p["type"])), Into::into)
            })
            .collect();
        let output = i["aggregatedOutput"]
            .as_str()
            .or(i["error"]["message"].as_str())
            .map_or_else(|| said.join("\n"), Into::into);
        let ok = !matches!(status, "failed" | "declined");
        let ms = open.begun.map_or(0, |b| b.elapsed().as_millis() as u64);
        let (steps, helper) = (open.steps.clone(), open.helper.clone());
        let code = i["exitCode"].as_i64().and_then(|c| i32::try_from(c).ok());
        if let Some(step) = steps.first().filter(|_| !all.is_empty()) {
            let (helper, step) = (helper.clone(), Some(step.id.clone()));
            self.emit(Out::Pictures { helper, step, all });
        }
        for step in steps {
            let output = Some(output.clone()).filter(|o| !o.is_empty());
            let code = code.filter(|_| step.kind == StepKind::Command);
            self.step_done(helper.clone(), step, ok, ms, output, code);
        }
    }

    /// It must never happen. But a new version of Codex could change how it asks.
    fn escaped(&mut self, item: &str) {
        let what = self.steps.get(item).and_then(|o| o.steps.first());
        let what = what.map_or(item.to_string(), |s| s.title.clone());
        let text = "Codex didn't wait for an answer, so Savrion ended it to be safe. Check what it changed.";
        self.over = Some(problem(ProblemKind::Other, text, Some(what)));
    }

    // ---------- the two locks

    fn is_over(&self, turn: &str) -> bool {
        self.stop.is_some() || self.ended.contains(turn)
    }

    /// The first lock.
    fn hook(&mut self, hook: Hook) {
        let h = &hook.step;
        let (item, name) = (text(&h["tool_use_id"]), text(&h["tool_name"]));
        let turn = text(&h["turn_id"]);
        let no = |why: &str| {
            let why = json!({ "permissionDecision": "deny", "permissionDecisionReason": why });
            let _ = hook.answer.send(hook_says(why));
        };
        if h["hook_event_name"] != "PreToolUse" || item.is_empty() || name.is_empty() {
            return no("Savrion can't tell which step this is.");
        }
        if self.is_over(turn) {
            return no(STOPPED);
        }
        if self.steps.contains_key(item) {
            return no("Savrion was already asked about this.");
        }
        // It could also reach the subagents of the chat that it's a copy of.
        if self.how.aside && internal(name) && name != "update_plan" {
            return no(crate::ASIDE);
        }
        if internal(name) {
            let _ = hook.answer.send("{}".into());
            return;
        }
        let input = &h["tool_input"];
        let root = self.how.cwd.clone();
        let said = text(&input["command"]);
        let what = match name {
            "Bash" => What::Command(said.into()),
            "apply_patch" => What::Patch(said.into(), Value::Null),
            _ if self.page.has(name) => self.page_what(name, input),
            _ => What::Tool(name.into(), input.clone()),
        };
        let Some(more) = other_inputs(&what, item, hook.call.as_ref()) else {
            return no("Savrion can't tell what this does.");
        };
        // Other steps have a number that begins with `call`. The model hears nothing while one of those waits.
        let script = item.starts_with("exec-");
        self.scripts |= script;
        let thread = h["agent_id"].as_str().or(self.main.as_deref());
        let held = thread.filter(|_| script).map(String::from);
        let helper = h["agent_id"].as_str().and_then(|t| self.helper_of(t));
        let (steps, places) = what.judge(&root, &root, &more);
        let open = Open {
            steps,
            places,
            more,
            helper,
            turn: turn.into(),
            what,
            cwd: root,
            lock: Some(Lock::Hook(hook.answer)),
            held: held.clone(),
            allowed: false,
            begun: None,
            closed: false,
        };
        let item = item.to_string();
        self.steps.insert(item.clone(), open);
        if let Some(thread) = held {
            // A version without this answers with an error, and goes on as before.
            let which = json!({ "threadId": thread });
            self.request(Wait::Other, "thread/increment_elicitation", which);
        }
        self.ask(&item);
    }

    /// There is an answer, so the model may hear from its script again.
    fn let_go(&mut self, item: &str) {
        let held = self.steps.get_mut(item).and_then(|o| o.held.take());
        // After Stop it would only make the model go on for a moment, and this Codex is ended anyway.
        if let Some(thread) = held.filter(|_| self.stop.is_none()) {
            let which = json!({ "threadId": thread });
            self.request(Wait::Other, "thread/decrement_elicitation", which);
        }
    }

    /// Codex ended the hook of this step without a word. The model ended its script, for instance.
    fn given_up(&mut self, item: &str) {
        self.hooks.retain(|id| !id.ends_with(item));
        if self.steps.get(item).is_some_and(|o| o.begun.is_none()) {
            self.refuse(item, GIVEN_UP);
        }
    }

    /// Every question of Codex. Whatever we don't know gets an error, which means no.
    fn question(&mut self, method: &str, v: &Value) {
        let (request, p) = (&v["id"], &v["params"]);
        let over = self.is_over(text(&p["turnId"]));
        match method {
            "item/commandExecution/requestApproval" | "item/fileChange/requestApproval" => {
                self.second_lock(request, p, over);
            }
            "item/tool/requestUserInput" if over => self.reply(request, json!({ "answers": {} })),
            "item/tool/requestUserInput" => self.ask_choice(request, p),
            "mcpServer/elicitation/request" => {
                // A question of the server itself: the user answers it. Stop is the only moment when nobody can.
                if p["_meta"]["codex_approval_kind"].is_null() && !over && self.stop.is_none() {
                    return self.elicit(request, p);
                }
                // Codex asks this way about tools of the user's own servers. It doesn't tell which step it is, so it has
                // to be one that was allowed and that runs now, with exactly the same input.
                let server = format!("mcp__{}__", text(&p["serverName"]));
                let with = &p["_meta"]["tool_params"];
                let same = |o: &&Open| {
                    let tool = |n: &str, i: &Value| {
                        n.starts_with(&server) && (i == with || with.is_null() && i == &json!({}))
                    };
                    o.begun.is_some()
                        && !o.closed
                        && o.turn == text(&p["turnId"])
                        && matches!(&o.what, What::Tool(n, i) if tool(n, i))
                };
                let known = p["_meta"]["codex_approval_kind"] == "mcp_tool_call"
                    && !over
                    && self.steps.values().any(|o| same(&o));
                let action = if known { "accept" } else { "decline" };
                let content = if known { json!({}) } else { Value::Null };
                let answer = json!({ "action": action, "content": content, "_meta": null });
                self.reply(request, answer);
            }
            "item/tool/call" if self.page.has(text(&p["tool"])) => {
                self.page_call(request, p, over);
            }
            "item/permissions/requestApproval" => {
                self.reply(request, json!({ "permissions": {}, "scope": "turn" }));
            }
            _ => {
                let error =
                    json!({ "code": -32601, "message": format!("Savrion doesn't do {method}") });
                self.write(json!({ "id": request, "error": error }));
            }
        }
    }

    fn second_lock(&mut self, request: &Value, p: &Value, over: bool) {
        let item = text(&p["itemId"]).to_string();
        let no = json!({ "decision": "decline" });
        // Something else than a plain step, such as a program inside a command that wants the internet.
        let odd = [
            "networkApprovalContext",
            "approvalId",
            "additionalPermissions",
            "grantRoot",
        ]
        .iter()
        .any(|k| !p[k].is_null());
        let root = self.how.cwd.clone();
        let open = self.steps.get_mut(&item);
        let Some(open) = open.filter(|o| {
            !over && !odd && o.allowed && !o.closed && o.lock.is_none() && o.begun.is_none()
        }) else {
            self.reply(request, no);
            if self.steps.get(&item).is_some_and(|o| !o.closed) && !over {
                self.refuse(&item, "Codex couldn't ask for this in the normal way.");
            }
            return;
        };
        open.lock = Some(Lock::Codex(request.clone()));
        // What was allowed, and what Codex will really do.
        match &open.what {
            What::Command(said) => {
                // `command` has the quotes of some shell around it. This is the text itself.
                let parts: Vec<&str> = list(&p["commandActions"])
                    .map(|a| text(&a["command"]))
                    .collect();
                if parts != [format!("{MARK}{said}")] {
                    return self.refuse(&item, "The command changed after it was allowed.");
                }
                open.cwd = text(&p["cwd"]).into();
            }
            What::Patch(_, changes) if changes.as_array().is_some_and(|c| !c.is_empty()) => {
                let files = |steps: &mut dyn Iterator<Item = &Step>| {
                    steps
                        .map(|s| s.file.clone())
                        .collect::<Option<HashSet<_>>>()
                };
                let real = change_steps(changes, &root);
                let real = files(&mut real.iter().map(|(s, _)| s));
                if real.is_none() || real != files(&mut open.steps.iter()) {
                    open.what = What::Changes(changes.clone());
                }
            }
            _ => return self.refuse(&item, "Savrion can't tell what this does."),
        }
        // Asks again if this isn't what the user saw.
        self.pass(&item);
    }

    /// Asks the engine about a step. An edit of several files is one question.
    fn ask(&mut self, item: &str) {
        let Some(open) = self.steps.get(item) else {
            return;
        };
        let looks =
            matches!(&open.what, What::Page(_, _, step, place) if page::only_looks(step, *place));
        if self.how.setting == Setting::PlanFirst && !only_reads(&open.steps) && !looks {
            return self.refuse(item, PLAN_FIRST);
        }
        let mut all = open.steps.clone().into_iter().zip(open.places.clone());
        let Some((step, place)) = all.next() else {
            return;
        };
        let (also, helper) = (all.collect(), open.helper.clone());
        let ask = new_id();
        self.asks.insert(ask.clone(), Ask::Step(item.into()));
        self.emit(Out::Step {
            ask,
            helper,
            step,
            place,
            also,
        });
    }

    /// Opens the lock that a step waits at. Only called after a yes of the engine to all of it.
    fn pass(&mut self, item: &str) {
        let open = self.steps.get_mut(item);
        let Some(open) = open.filter(|o| !o.closed && o.lock.is_some()) else {
            return;
        };
        // Looked at again, because a file or a link can change while somebody thinks about the answer.
        let (mut now, places) = open.what.judge(&self.how.cwd, &open.cwd, &open.more);
        for (new, old) in now.iter_mut().zip(&open.steps) {
            new.id = old.id.clone();
        }
        if now != open.steps || places != open.places {
            (open.steps, open.places) = (now, places);
            open.allowed = false;
            return self.ask(item);
        }
        let Some(lock) = open.lock.take() else {
            return;
        };
        open.allowed = true;
        if self.keep.is_none()
            && let Some((job, codex)) = &self.job
        {
            let mut keep = job.programs();
            keep.push(*codex);
            self.keep = Some(keep);
        }
        match lock {
            Lock::Hook(answer) => {
                let yes = match &open.what {
                    What::Command(said) => hook_says(json!({
                        "permissionDecision": "allow",
                        "updatedInput": { "command": format!("{MARK}{said}") },
                    })),
                    _ => "{}".into(),
                };
                // If it's gone, Codex doesn't go on either.
                let _ = answer.send(yes);
                self.let_go(item);
            }
            Lock::Codex(request) => {
                self.starts(item);
                self.reply(&request, json!({ "decision": "accept" }));
            }
            Lock::Page(request) => self.use_page(item, request),
        }
    }

    /// Says no, and tells the engine that the step is over.
    fn refuse(&mut self, item: &str, why: &str) {
        self.shut(item, why);
        let Some(open) = self.steps.get_mut(item).filter(|o| !o.closed) else {
            return;
        };
        open.closed = true;
        let (steps, helper) = (open.steps.clone(), open.helper.clone());
        for step in steps {
            self.step_done(helper.clone(), step, false, 0, Some(why.into()), None);
        }
    }

    /// Says no to Codex, and takes back what the engine was asked.
    fn shut(&mut self, item: &str, why: &str) {
        let about = |a: &Ask| matches!(a, Ask::Step(i) if i == item);
        let asks = self.asks.iter().filter(|(_, a)| about(a));
        for question in asks.map(|(id, _)| id.clone()).collect::<Vec<_>>() {
            self.asks.remove(&question);
            self.body(None, Body::Expired { question });
        }
        let Some(open) = self.steps.get_mut(item) else {
            return;
        };
        open.allowed = false;
        match open.lock.take() {
            Some(Lock::Hook(answer)) => {
                let no = json!({ "permissionDecision": "deny", "permissionDecisionReason": why });
                let _ = answer.send(hook_says(no));
                self.let_go(item);
            }
            Some(Lock::Codex(request)) => self.reply(&request, json!({ "decision": "decline" })),
            Some(Lock::Page(request)) => self.reply(&request, Words::no(why).codex()),
            None => {}
        }
    }

    /// No to everything that waits, and to everything that was allowed but hasn't begun.
    fn shut_all(&mut self) {
        for item in self.steps.keys().cloned().collect::<Vec<_>>() {
            self.shut(&item, STOPPED);
        }
        for (question, ask) in std::mem::take(&mut self.asks) {
            match ask {
                Ask::Choice { request, .. } => self.reply(&request, json!({ "answers": {} })),
                Ask::Form { request, .. } => self.form_reply(&request, form::refused()),
                Ask::Step(_) | Ask::Plan => {}
            }
            self.body(None, Body::Expired { question });
        }
    }

    fn starts(&mut self, item: &str) {
        let Some(open) = self.steps.get_mut(item).filter(|o| o.begun.is_none()) else {
            return;
        };
        open.begun = Some(Instant::now());
        let (steps, helper) = (open.steps.clone(), open.helper.clone());
        for step in steps {
            self.body(helper.clone(), Body::StepStarted { step });
        }
    }

    /// Codex doesn't wait for this answer anymore.
    fn resolved(&mut self, request: &Value) {
        let gone = self
            .asks
            .iter()
            .find(|(_, a)| matches!(a, Ask::Choice { request: r, .. } | Ask::Form { request: r, .. } if r == request));
        if let Some(question) = gone.map(|(id, _)| id.clone()) {
            self.asks.remove(&question);
            self.body(None, Body::Expired { question });
        }
        let waits = |o: &Open| matches!(&o.lock, Some(Lock::Codex(r)) if r == request) && !o.closed;
        let gone = self.steps.iter().find(|(_, o)| waits(o));
        if let Some(item) = gone.map(|(i, _)| i.clone()) {
            self.refuse(&item, "Codex stopped waiting for an answer.");
        }
    }

    // ---------- choices and plans

    fn elicit(&mut self, request: &Value, p: &Value) {
        let server = text(&p["serverName"]);
        let url = (p["mode"] == "url").then(|| text(&p["url"]));
        match Form::read(server, text(&p["message"]), url, &p["requestedSchema"]) {
            Some(form) => self.ask_form(request.clone(), form),
            None => {
                self.form_reply(request, form::refused());
                self.body(None, form::not_shown(server));
            }
        }
    }

    fn ask_form(&mut self, request: Value, form: Form) {
        let ask = new_id();
        let question = form.question(ask.clone());
        self.asks.insert(ask.clone(), Ask::Form { request, form });
        self.emit(Out::Ask {
            ask,
            helper: None,
            question,
        });
    }

    /// Codex wants all three to be there.
    fn form_reply(&mut self, request: &Value, mut answer: Value) {
        let content = answer["content"].take();
        (answer["content"], answer["_meta"]) = (content, Value::Null);
        self.reply(request, answer);
    }

    fn ask_choice(&mut self, request: &Value, p: &Value) {
        // Codex gives no preview or picture for a choice.
        let option = |(i, o): (u32, &Value)| Answer {
            id: i.to_string(),
            label: text(&o["label"]).into(),
            line: o["description"].as_str().map(Into::into),
            main: false,
            preview: None,
            picture: None,
        };
        let part = |q: &Value| Part {
            title: text(&q["question"]).into(),
            line: None,
            answers: (1..).zip(list(&q["options"])).map(option).collect(),
            many: false,
            free: true,
        };
        let parts = list(&p["questions"]).map(part).collect();
        let helper = self.helper_of(text(&p["threadId"]));
        let ask = Ask::Choice {
            request: request.clone(),
            questions: p["questions"].clone(),
        };
        self.ask_question(ask, QuestionKind::Choice, parts, helper);
    }

    /// In plan mode Codex writes a plan and ends its turn. For the user the turn goes on until there is an answer.
    fn ask_plan(&mut self, plan: String) {
        let start = Answer {
            id: "start".into(),
            label: "Start with this plan".into(),
            line: None,
            main: true,
            preview: None,
            picture: None,
        };
        let part = Part {
            title: "Start with this plan?".into(),
            line: Some(plan),
            answers: vec![start],
            many: false,
            free: true,
        };
        self.ask_question(Ask::Plan, QuestionKind::Plan, vec![part], None);
    }

    fn ask_question(
        &mut self,
        waits: Ask,
        kind: QuestionKind,
        parts: Vec<Part>,
        helper: Option<Id>,
    ) {
        let ask = new_id();
        self.asks.insert(ask.clone(), waits);
        let question = Question {
            id: ask.clone(),
            kind,
            asked: now(),
            parts,
            step: None,
            steps: vec![],
            plan: None,
        };
        self.emit(Out::Ask {
            ask,
            helper,
            question,
        });
    }

    fn plan_answered(&mut self, given: Vec<Given>) {
        let start = given.iter().any(|g| g.answers.iter().any(|a| a == "start"));
        let said: Vec<String> = given.into_iter().filter_map(|g| g.text).collect();
        let said = said.join("\n");
        let text = if start {
            if self.how.setting == Setting::PlanFirst {
                self.how.setting = Setting::AskMe;
            }
            format!("Implement the plan.\n{said}").trim().to_string()
        } else if said.trim().is_empty() {
            self.end_turn(done);
            return self.next();
        } else {
            format!("The user wants the plan changed: {said}")
        };
        self.queue.push_front(Waiting {
            id: None,
            text,
            pictures: vec![],
            when: When::Now,
        });
        self.next();
    }

    fn plan_open(&self) -> bool {
        self.asks.values().any(|a| matches!(a, Ask::Plan))
    }

    fn expire_plan(&mut self) {
        let plan = self.asks.iter().find(|(_, a)| matches!(a, Ask::Plan));
        if let Some(question) = plan.map(|(id, _)| id.clone()) {
            self.asks.remove(&question);
            self.body(None, Body::Expired { question });
        }
    }

    // ---------- helping

    fn delta(&mut self, p: &Value, kind: DeltaKind) {
        let add = text(&p["delta"]);
        if self.turn.is_some() && !add.is_empty() {
            let (id, _) = self.text_id(text(&p["itemId"]));
            let add = add.into();
            self.emit(Out::Delta { id, kind, add });
        }
    }

    fn text_id(&mut self, item: &str) -> (Id, Instant) {
        self.texts
            .entry(item.into())
            .or_insert_with(|| (new_id(), Instant::now()))
            .clone()
    }

    fn tokens(&mut self, main: bool, turn: &str, v: &Value) {
        // After a restart the old numbers come once more.
        if !self.turns.values().any(|t| t == turn) {
            return;
        }
        let number = |key: &str| v["last"][key].as_u64().unwrap_or(0);
        let cached = number("cachedInputTokens");
        if !main {
            self.helper_used(turn, &v["total"]);
        }
        self.used[0] += number("inputTokens").saturating_sub(cached);
        self.used[1] += cached;
        self.used[2] += number("outputTokens");
        self.emit(Out::Used {
            tokens: self.used[0] + self.used[2],
            cost: None,
        });
        if let (true, Some(max)) = (main, v["modelContextWindow"].as_u64()) {
            let context = Context {
                used: number("totalTokens") as u32,
                max: max as u32,
            };
            self.body(None, Body::ContextSize { context });
        }
    }

    fn limit(&mut self, v: &Value) {
        let id = v["limitId"].as_str().unwrap_or("codex");
        for (second, key) in [(false, "primary"), (true, "secondary")] {
            if let Some(limit) = limit(&v[key], v["limitName"].as_str()) {
                self.limits.insert((id.into(), second), limit);
            }
        }
    }

    fn show_limits(&self) {
        if !self.limits.is_empty() {
            let limits = self.limits.values().cloned().collect();
            self.body(None, Body::PlanLimit { limits });
        }
    }

    fn helper_of(&mut self, thread: &str) -> Option<Id> {
        let main = self.main.as_deref() == Some(thread) || thread.is_empty();
        (!main).then(|| self.helper(thread))
    }

    fn open_turn(&mut self) {
        if self.turn.is_none() {
            self.turn = Some(Instant::now());
            self.body(None, Body::TurnStarted {});
            self.tell_notes(false);
        }
    }

    fn end_turn(&mut self, how: impl FnOnce(u64) -> Body) {
        if let Some(begun) = self.turn.take() {
            let body = how(begun.elapsed().as_millis() as u64);
            // After a normal end helpers may go on in the background.
            if !matches!(body, Body::TurnDone { .. }) {
                self.close_steps();
            }
            self.body(None, body);
        }
    }

    /// Everything that was open ends before its time.
    fn close_steps(&mut self) {
        self.shut_all();
        let mut bodies = vec![];
        for open in self.steps.values_mut().filter(|o| !o.closed) {
            open.closed = true;
            if let Some(begun) = open.begun {
                let ms = begun.elapsed().as_millis() as u64;
                for step in open.steps.clone() {
                    bodies.push((open.helper.clone(), step, ms));
                }
            }
        }
        for (helper, step, ms) in bodies {
            self.step_done(helper, step, false, ms, None, None);
        }
        let open = self.helpers.iter_mut().filter(|h| !h.done);
        let open: Vec<Id> = open
            .map(|h| {
                h.done = true;
                h.id.clone()
            })
            .collect();
        for id in open {
            self.body(None, stopped_helper(id));
        }
    }

    fn step_done(
        &self,
        helper: Option<Id>,
        step: Step,
        ok: bool,
        ms: u64,
        output: Option<String>,
        code: Option<i32>,
    ) {
        let full = None;
        self.body(
            helper,
            Body::StepDone {
                step,
                ok,
                ms,
                output,
                full,
                code,
            },
        );
    }

    fn request(&mut self, wait: Wait, method: &str, params: Value) {
        self.requests += 1;
        self.asked.insert(self.requests, wait);
        self.write(json!({ "id": self.requests, "method": method, "params": params }));
    }

    fn reply(&self, request: &Value, result: Value) {
        self.write(json!({ "id": request, "result": result }));
    }

    fn write(&self, line: Value) {
        // If it can't be delivered anymore, the process is going away.
        let _ = self.to.as_ref().map(|to| to.send(line));
    }

    fn body(&self, helper: Option<Id>, body: Body) {
        self.seen.hear(&body);
        self.emit(Out::Body { helper, body });
    }

    fn emit(&self, out: Out) {
        // Nobody listens: the other channel closes too, and that ends the chat.
        let _ = self.out.send(out);
    }
}

fn done(ms: u64) -> Body {
    let lines = Lines::default();
    Body::TurnDone { ms, lines }
}

fn hello() -> Value {
    json!({
        "clientInfo": { "name": "savrion", "title": "Savrion", "version": env!("CARGO_PKG_VERSION") },
        "capabilities": { "experimentalApi": true, "requestAttestation": false },
    })
}

// ---------- steps that a person, or a rule, can judge

fn step(kind: StepKind, title: &str, file: Option<String>) -> Step {
    Step {
        id: new_id(),
        kind,
        title: title.into(),
        why: None,
        file,
        diff: None,
        more: vec![],
    }
}

fn tool_step(name: &str, input: &Value, root: &Path) -> (Step, crate::Place) {
    if name == "view_image" {
        let path = text(&input["path"]);
        let found = place(root, root, path);
        return (step(StepKind::Read, path, found.file()), found.kind());
    }
    let shown = name
        .strip_prefix("mcp__")
        .map_or(name.to_string(), |n| n.replacen("__", ": ", 1));
    let title = if input.as_object().is_none_or(|o| o.is_empty()) {
        shown
    } else {
        format!("{shown} {input}")
    };
    (step(StepKind::Tool, &title, None), crate::Place::Unknown)
}

/// `cwd` is the folder it runs in.
fn command_step(said: &str, root: &Path, cwd: &Path) -> (Step, crate::Place) {
    let folder = place(root, root, &cwd.to_string_lossy()).file();
    let title = if folder.as_deref() == Some(".") {
        said.to_string()
    } else {
        let folder = folder
            .clone()
            .unwrap_or_else(|| cwd.to_string_lossy().into_owned());
        format!("cd '{}'; {said}", folder.replace('\'', "''"))
    };
    match plain_read(said) {
        // Below a folder we can't judge, no path can be judged either.
        Some(path) if folder.is_some() => {
            let path = path.as_deref().unwrap_or(".");
            // To PowerShell these are wildcards.
            let wild = path.contains(['[', ']']);
            let found = if wild {
                Place::Unknown
            } else {
                place(root, cwd, path)
            };
            (step(StepKind::Read, &title, found.file()), found.kind())
        }
        _ => (step(StepKind::Command, &title, None), crate::Place::Unknown),
    }
}

/// Whether a command only reads one file or folder, and which. Such a step may run without a question, so everything
/// that isn't completely plain is a command: variables, wildcards, several at once, and every letter the shell might
/// see in another way than we do. PowerShell on Windows, a POSIX shell elsewhere.
fn plain_read(said: &str) -> Option<Option<String>> {
    if !said.bytes().all(|b| (b' '..=b'~').contains(&b)) {
        return None;
    }
    let mut words: Vec<(String, bool)> = vec![];
    let mut rest = said.trim_matches(' ');
    while !rest.is_empty() {
        let quote = rest.chars().next().filter(|c| matches!(c, '\'' | '"'));
        let (word, after) = match quote {
            Some(q) => {
                let (word, after) = rest[1..].split_once(q)?;
                // A quote that goes on, such as `'a'b` or `'a''b'`.
                if !(after.is_empty() || after.starts_with(' ')) || word.contains(['$', '`', '"']) {
                    return None;
                }
                // To a POSIX shell a backslash between double quotes takes away the next letter.
                if !cfg!(windows) && word.contains('\\') {
                    return None;
                }
                (word, after)
            }
            None => rest.split_at(rest.find(' ').unwrap_or(rest.len())),
        };
        // Outside quotes a POSIX shell takes a backslash away too.
        let marks = if cfg!(windows) { "_-./\\:" } else { "_-./:" };
        let plain = |c: char| c.is_ascii_alphanumeric() || marks.contains(c);
        if quote.is_none() && word != "|" && !word.chars().all(plain) {
            return None;
        }
        words.push((word.into(), quote.is_some()));
        rest = after.trim_start_matches(' ');
    }
    // Only the first or last lines of it.
    if let Some(at) = words.iter().position(|w| w == &("|".into(), false)) {
        let tail = words.split_off(at);
        let tail: Vec<&str> = tail[1..].iter().map(|w| w.0.as_str()).collect();
        if cfg!(windows) {
            let cut = |p: &[&str]| {
                p.len() == 2 && ["-First", "-Last", "-Skip"].contains(&p[0]) && number(p[1])
            };
            let name = tail.first().is_some_and(|n| *n == "Select-Object");
            if !name || tail.len() < 3 || !tail[1..].chunks(2).all(cut) {
                return None;
            }
        } else if !matches!(tail.as_slice(), ["head" | "tail", "-n", n] if number(n)) {
            return None;
        }
    }
    let mut words = words.into_iter();
    let (name, false) = words.next()? else {
        return None;
    };
    let (alone, numbers, texts, mut before, must) = if cfg!(windows) {
        windows_reader(&name)?
    } else {
        posix_reader(&name)?
    };
    let paths = name != "rg" && !matches!(name.as_str(), "Get-Location" | "get-location" | "pwd");
    let mut path = None;
    let mut first = true;
    while let Some((word, quoted)) = words.next() {
        // For programs such as rg a quoted `-x` is an option too.
        if word.starts_with('-') {
            if quoted {
                return None;
            }
            let word = word.as_str();
            if word == "--files" {
                before = 0;
            }
            if alone.contains(&word) {
                continue;
            }
            let (value, quoted) = words.next()?;
            if !quoted && value.starts_with('-') || value.is_empty() {
                return None;
            }
            match word {
                _ if numbers.contains(&word) && number(&value) => {}
                "-Pattern" | "-e" if texts.contains(&word) && first => before = 0,
                // These match names. With a folder in it they could leave the project.
                "-Filter" | "-g" | "--glob" | "--include"
                    if texts.contains(&word)
                        && !value.contains(['/', '\\', ':'])
                        && !value.contains("..") => {}
                "-Path" | "-LiteralPath" if cfg!(windows) && paths && path.is_none() => {
                    path = Some(value)
                }
                _ => return None,
            }
        } else if before > 0 {
            before -= 1;
            first = false;
        } else if path.is_none()
            && !matches!(name.as_str(), "Get-Location" | "get-location" | "pwd")
        {
            path = Some(word);
        } else {
            return None;
        }
    }
    (before == 0 && (path.is_some() || !must) && path.as_deref() != Some("")).then_some(path)
}

/// Without a value, with a number, with a text. Then how many words come before the path, and if there must be one.
type Known = (
    &'static [&'static str],
    &'static [&'static str],
    &'static [&'static str],
    usize,
    bool,
);

/// The PowerShell commands that only read, as [`plain_read`] knows them.
fn windows_reader(name: &str) -> Option<Known> {
    Some(match name {
        "Get-Content" | "get-content" | "gc" | "cat" | "type" => (
            &["-Raw"],
            &["-TotalCount", "-Tail", "-Head", "-First"],
            &[],
            0,
            true,
        ),
        "Get-ChildItem" | "get-childitem" | "gci" | "ls" | "dir" => (
            &["-Recurse", "-Force", "-File", "-Directory", "-Name"],
            &["-Depth"],
            &["-Filter"],
            0,
            false,
        ),
        "Select-String" | "select-string" | "sls" => (
            &["-SimpleMatch", "-CaseSensitive"],
            &["-Context"],
            &["-Pattern"],
            1,
            true,
        ),
        "Get-Item" | "get-item" | "Test-Path" | "test-path" => (&[], &[], &[], 0, true),
        "Get-Location" | "get-location" | "pwd" => (&[], &[], &[], 0, false),
        "rg" => (
            &[
                "-n",
                "-i",
                "-S",
                "-F",
                "-w",
                "-l",
                "--files",
                "--hidden",
                "--line-number",
                "--ignore-case",
                "--fixed-strings",
                "--no-heading",
            ],
            &["-A", "-B", "-C", "-m"],
            &["-g", "--glob"],
            1,
            false,
        ),
        _ => return None,
    })
}

/// The same for a POSIX shell, on Linux and macOS.
fn posix_reader(name: &str) -> Option<Known> {
    Some(match name {
        "cat" => (&["-n", "-b"], &[], &[], 0, true),
        "head" | "tail" => (&[], &["-n", "-c"], &[], 0, true),
        "wc" => (&["-l", "-w", "-c", "-m"], &[], &[], 0, true),
        "ls" => (
            &[
                "-a", "-A", "-l", "-la", "-al", "-lh", "-lah", "-alh", "-1", "-R", "-F", "-h", "-d",
            ],
            &[],
            &[],
            0,
            false,
        ),
        // Not `-R`: GNU grep then follows every link it meets, also one in the project that leads out of it.
        "grep" => (
            &[
                "-n", "-i", "-r", "-l", "-F", "-w", "-c", "-E", "-H", "-s", "-rn", "-nr", "-ri",
                "-ir", "-in", "-ni", "-rni", "-rin",
            ],
            &["-A", "-B", "-C", "-m"],
            &["-e", "--include"],
            1,
            false,
        ),
        "pwd" => (&[], &[], &[], 0, false),
        "rg" => (
            &[
                "-n",
                "-i",
                "-S",
                "-F",
                "-w",
                "-l",
                "--files",
                "--hidden",
                "--line-number",
                "--ignore-case",
                "--fixed-strings",
                "--no-heading",
            ],
            &["-A", "-B", "-C", "-m"],
            &["-g", "--glob"],
            1,
            false,
        ),
        _ => return None,
    })
}

fn number(word: &str) -> bool {
    !word.is_empty() && word.bytes().all(|b| b.is_ascii_digit())
}

/// Codex uses a path as it's written, but some of its tools trim it. Then nobody can tell, and neither where a program
/// could fill something in.
fn place(root: &Path, cwd: &Path, path: &str) -> Place {
    // Elsewhere than on Windows `..` is looked up after the link in front of it.
    let up = !cfg!(windows) && path.split('/').any(|p| p == "..");
    let fills_in = path.starts_with('$') || path.contains('%');
    if path.is_empty() || path.trim() != path || fills_in || up {
        return Place::Unknown;
    }
    find(root, cwd, path)
}

/// One change of a file.
struct Change {
    path: String,
    to: Option<String>,
    kind: Kind,
}

enum Kind {
    Add(String),
    Delete,
    Update(Vec<Piece>),
    /// Codex made this diff itself.
    Ready(String),
}

/// Lines that go, and lines that come. `after`: they're somewhere below this line.
#[derive(Default)]
struct Piece {
    after: Option<String>,
    old: Vec<String>,
    new: Vec<String>,
}

/// Before Codex looked at it we only have the text of the patch.
fn patch_steps(patch: &str, root: &Path) -> Vec<(Step, crate::Place)> {
    match read_patch(patch) {
        Some(changes) if !changes.is_empty() => edit_steps(changes, root),
        _ => {
            let mut step = step(StepKind::Edit, "apply_patch", None);
            step.diff = Some(patch.into());
            vec![(step, crate::Place::Unknown)]
        }
    }
}

/// What Codex says that it will change.
fn change_steps(changes: &Value, root: &Path) -> Vec<(Step, crate::Place)> {
    let change = |c: &Value| {
        let said = text(&c["diff"]).to_string();
        Change {
            path: text(&c["path"]).into(),
            to: c["kind"]["move_path"].as_str().map(Into::into),
            kind: match text(&c["kind"]["type"]) {
                "add" => Kind::Add(said),
                "delete" => Kind::Delete,
                _ => Kind::Ready(said),
            },
        }
    };
    edit_steps(list(changes).map(change).collect(), root)
}

/// One step for each file.
fn edit_steps(changes: Vec<Change>, root: &Path) -> Vec<(Step, crate::Place)> {
    let mut steps = vec![];
    for c in changes {
        for moved in [false, true] {
            let path = match (moved, &c.to) {
                (false, _) => &c.path,
                (true, Some(to)) => to,
                (true, None) => continue,
            };
            let found = place(root, root, path);
            let name = found.file().unwrap_or_else(|| path.clone());
            let mut step = step(StepKind::Edit, &name, found.file());
            step.why = match (&c.kind, &c.to, moved) {
                (Kind::Delete, ..) => Some("Deletes this file.".into()),
                (_, Some(to), false) => Some(format!("Moves this file to {to}.")),
                (_, _, true) => Some(format!("Moved from {}.", c.path)),
                _ => None,
            };
            // The file itself is only opened when it's proved to be in the project.
            let diff = match &found {
                Place::Inside(_, real) => show_change(&name, small_text(real), &c.kind),
                _ => show_outside(&name, &c.kind),
            };
            step.diff = Some(diff).filter(|d| !d.is_empty());
            steps.push((step, found.kind()));
        }
    }
    steps
}

fn small_text(path: &Path) -> Option<String> {
    let m = std::fs::symlink_metadata(path).ok()?;
    if !m.is_file() || m.len() > MAX_FILE {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    Some(String::from_utf8_lossy(&bytes).replace("\r\n", "\n"))
}

fn show_change(file: &str, now: Option<String>, kind: &Kind) -> String {
    match kind {
        Kind::Add(text) => unified(file, &now.unwrap_or_default(), text),
        Kind::Delete => unified(file, &now.unwrap_or_default(), "")
            .replace(&format!("+++ b/{file}"), "+++ /dev/null"),
        Kind::Ready(diff) => format!("--- a/{file}\n+++ b/{file}\n{diff}"),
        Kind::Update(pieces) => {
            if let Some(now) = now
                && let Some(after) = change_text(&now, pieces)
            {
                return unified(file, &now, &after);
            }
            // Codex finds the place in a looser way than we do. Then only the pieces themselves.
            show_pieces(file, pieces)
        }
    }
}

fn show_pieces(file: &str, pieces: &[Piece]) -> String {
    let join = |l: &[String]| l.iter().map(|l| format!("{l}\n")).collect::<String>();
    pieces
        .iter()
        .map(|p| unified(file, &join(&p.old), &join(&p.new)))
        .collect()
}

/// Never shows what is in the file, only what the model wrote. Codex's own diff has lines of the file around it.
fn show_outside(file: &str, kind: &Kind) -> String {
    let new = match kind {
        Kind::Add(text) => text.clone(),
        Kind::Delete => return String::new(),
        Kind::Update(pieces) => return show_pieces(file, pieces),
        Kind::Ready(diff) => diff
            .lines()
            .filter_map(|l| l.strip_prefix('+'))
            .map(|l| format!("{l}\n"))
            .collect(),
    };
    // We don't know whether there is a file already, so don't say that it's new.
    unified(file, "", &new).replacen("/dev/null", &format!("a/{file}"), 1)
}

fn change_text(now: &str, pieces: &[Piece]) -> Option<String> {
    let mut lines: Vec<&str> = now.lines().collect();
    let mut at = 0;
    for p in pieces {
        if let Some(after) = &p.after {
            at += lines[at..].iter().position(|l| l == after)? + 1;
        }
        let found = match p.old.len() {
            0 if p.after.is_some() => at,
            0 => lines.len(),
            n => at + lines[at..].windows(n).position(|w| w == p.old)?,
        };
        lines.splice(found..found + p.old.len(), p.new.iter().map(String::as_str));
        at = found + p.new.len();
    }
    Some(lines.iter().map(|l| format!("{l}\n")).collect())
}

/// None when anything in it is unknown to us: then nobody can judge it by our summary.
fn read_patch(patch: &str) -> Option<Vec<Change>> {
    let mut lines = patch.trim().lines();
    if lines.next()? != "*** Begin Patch" {
        return None;
    }
    let mut changes: Vec<Change> = vec![];
    let mut ended = false;
    for line in lines {
        if ended {
            return None;
        }
        let new = |path: &str, kind| Change {
            path: path.into(),
            to: None,
            kind,
        };
        if line == "*** End Patch" {
            ended = true;
        } else if let Some(path) = line.strip_prefix("*** Add File: ") {
            changes.push(new(path, Kind::Add(String::new())));
        } else if let Some(path) = line.strip_prefix("*** Delete File: ") {
            changes.push(new(path, Kind::Delete));
        } else if let Some(path) = line.strip_prefix("*** Update File: ") {
            changes.push(new(path, Kind::Update(vec![])));
        } else {
            let change = changes.last_mut()?;
            match &mut change.kind {
                Kind::Add(text) => *text += &format!("{}\n", line.strip_prefix('+')?),
                Kind::Update(pieces) => {
                    if let Some(to) = line.strip_prefix("*** Move to: ") {
                        if change.to.is_some() || !pieces.is_empty() {
                            return None;
                        }
                        change.to = Some(to.into());
                    } else if line == "*** End of File" {
                    } else if let Some(after) = line.strip_prefix("@@") {
                        let after = after.strip_prefix(' ').filter(|a| !a.is_empty());
                        pieces.push(Piece {
                            after: after.map(Into::into),
                            ..Piece::default()
                        });
                    } else {
                        if pieces.is_empty() {
                            pieces.push(Piece::default());
                        }
                        let piece = pieces.last_mut()?;
                        let (sign, rest) = match line.chars().next() {
                            None => (' ', ""),
                            Some(sign) => (sign, &line[sign.len_utf8()..]),
                        };
                        match sign {
                            ' ' => {
                                piece.old.push(rest.into());
                                piece.new.push(rest.into());
                            }
                            '-' => piece.old.push(rest.into()),
                            '+' => piece.new.push(rest.into()),
                            _ => return None,
                        }
                    }
                }
                _ => return None,
            }
        }
    }
    ended.then_some(changes)
}

// ---------- limits and problems

/// All limits of an answer, in the same order as a chat shows them.
fn limits(v: &Value) -> Vec<Limit> {
    let all = v["rateLimitsByLimitId"].as_object();
    let mut all: Vec<&Value> = match all.filter(|all| !all.is_empty()) {
        Some(all) => all.values().collect(),
        None => vec![&v["rateLimits"]],
    };
    all.sort_by_key(|l| l["limitId"].as_str().unwrap_or("codex").to_string());
    let both = |l: &&Value| {
        let of = l["limitName"].as_str().map(String::from);
        ["primary", "secondary"].map(|key| limit(&l[key], of.as_deref()))
    };
    all.iter().flat_map(both).flatten().collect()
}

fn limit(v: &Value, of: Option<&str>) -> Option<Limit> {
    let percent = v["usedPercent"].as_f64()?;
    if !(0.0..=100.0).contains(&percent) {
        return None;
    }
    let name = match v["windowDurationMins"].as_u64() {
        Some(300) => "5 hours".to_string(),
        Some(10_080) => "Week".into(),
        Some(m) if m % 1440 == 0 => format!("{} days", m / 1440),
        Some(m) => format!("{} hours", m.div_ceil(60)),
        None => "Plan".into(),
    };
    Some(Limit {
        name: of.map_or(name.clone(), |of| format!("{name}, {of}")),
        used: percent as f32,
        resets: v["resetsAt"].as_u64().and_then(limit_reset),
    })
}

// ---------- what is installed

fn empty_info() -> AgentInfo {
    AgentInfo {
        kind: AgentKind::Codex,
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
    }
}

/// A Codex that only answers questions about itself. It never starts a conversation.
fn server(exe: &Path, env: &[(String, String)]) -> tokio::process::Command {
    let mut c = command(exe);
    c.arg("app-server")
        .args(["-c", "features.plugins=false", "-c", "features.apps=false"])
        // Newer ones don't start with "untrusted" in the user's own settings.
        .args(["-c", "approval_policy=\"on-request\""])
        .current_dir(std::env::temp_dir())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    crate::accounts::give(&mut c, env);
    c
}

/// Version, sign in, models and limits. Never starts a conversation.
pub async fn check(env: &[(String, String)]) -> AgentInfo {
    match crate::installed::find(AgentKind::Codex) {
        Some(exe) => check_at(&exe, env).await,
        None => empty_info(),
    }
}

/// The same with the program at this place.
pub async fn check_at(exe: &Path, env: &[(String, String)]) -> AgentInfo {
    let mut info = empty_info();
    info.found = true;
    let asks = async {
        let mut child = server(exe, env).spawn().ok()?;
        let _job = Job::new(&child).ok()?;
        let stdin = child.stdin.take()?;
        let lines = BufReader::new(child.stdout.take()?).lines();
        check_replies(&mut info, stdin, lines).await
    };
    let _ = timeout(Duration::from_secs(20), asks).await;
    let version = info.version.as_deref();
    info.old = version.and_then(|v| crate::old(AgentKind::Codex, v));
    info
}

async fn check_replies(
    info: &mut AgentInfo,
    mut stdin: impl tokio::io::AsyncWrite + Unpin,
    mut lines: Reader<impl tokio::io::AsyncBufRead + Unpin>,
) -> Option<()> {
    let mut asks = VecDeque::from([
        ("initialize", hello()),
        ("account/read", json!({})),
        ("model/list", json!({"includeHidden":true})),
        ("account/rateLimits/read", Value::Null),
    ]);
    let mut cursors = HashSet::new();
    let mut models = HashSet::new();
    let mut extra = Vec::new();
    let mut id = 0usize;
    while let Some((method, params)) = asks.pop_front() {
        let ask = json!({ "id": id, "method": method, "params": params });
        stdin.write_all(format!("{ask}\n").as_bytes()).await.ok()?;
        stdin.flush().await.ok()?;
        let answer = loop {
            let line = lines.next_line().await.ok()??;
            // A line that isn't an answer, such as a warning, says nothing.
            let v: Value = serde_json::from_str(&line).unwrap_or_default();
            if v["id"] == id && v["method"].is_null() {
                break v["result"].clone();
            }
        };
        id += 1;
        match method {
            "initialize" => {
                let agent = text(&answer["userAgent"]);
                let version = agent.split_once('/').map(|(_, v)| v);
                let version = version.and_then(|v| v.split_whitespace().next());
                info.version = version.map(Into::into);
                stdin
                    .write_all(b"{\"method\":\"initialized\"}\n")
                    .await
                    .ok()?;
            }
            "account/read" => {
                // It says more, such as an address. We only look at this.
                info.signed_in = answer["requiresOpenaiAuth"]
                    .as_bool()
                    .map(|needed| !needed || !answer["account"].is_null());
            }
            "model/list" => {
                // Older servers can reject the optional field. Retry the ordinary list once.
                if answer.is_null() && params["includeHidden"] == true && cursors.is_empty() {
                    asks.push_front((method, json!({})));
                    continue;
                }
                for row in list(&answer["data"]) {
                    let Some(choice) = model(row) else { continue };
                    if row["hidden"] == true {
                        // Codex keeps these out of its own list. A numbered model works all the same;
                        // the others are for its own work, such as its automatic review.
                        if choice.id.to_lowercase().starts_with("gpt-")
                            && choice.id[4..].starts_with(|c: char| c.is_ascii_digit())
                        {
                            extra.push(choice);
                        }
                    } else if models.insert(choice.id.clone()) {
                        info.models.push(choice);
                    }
                }
                // A page may contain only hidden models. Follow the opaque
                // cursor until the server stops or repeats one we already used.
                if let Some(cursor) = answer["nextCursor"].as_str()
                    && cursors.insert(cursor.to_owned())
                {
                    let mut next = params;
                    next["cursor"] = json!(cursor);
                    asks.push_front((method, next));
                } else {
                    // A normal listing wins over a hidden duplicate on any page.
                    info.models
                        .extend(extra.drain(..).filter(|m| models.insert(m.id.clone())));
                }
            }
            _ => (info.limits, info.resets) = (limits(&answer), resets::saved(&answer)),
        }
    }
    Some(())
}

fn model(m: &Value) -> Option<Model> {
    let all = [
        Effort::Low,
        Effort::Medium,
        Effort::High,
        Effort::Extra,
        Effort::Max,
    ];
    let has = |e: &Effort| {
        list(&m["supportedReasoningEfforts"]).any(|l| l["reasoningEffort"] == effort_name(*e))
    };
    let id = m["model"].as_str()?.trim();
    if id.is_empty() {
        return None;
    }
    let name = m["displayName"]
        .as_str()
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .unwrap_or(id);
    let hidden = m["hidden"] == true;
    Some(Model {
        id: id.into(),
        name: name.into(),
        efforts: all.into_iter().filter(has).collect(),
        default: !hidden && m["isDefault"] == true,
    })
}

#[path = "codex_servers.rs"]
mod servers;
pub(crate) use servers::{sign_in_to, try_servers};

#[path = "codex_helpers.rs"]
mod helpers;
use helpers::stopped_helper;

#[path = "codex_page.rs"]
mod paged;
#[path = "codex_resets.rs"]
pub mod resets;
#[path = "codex_search.rs"]
mod search;
#[path = "codex_told.rs"]
mod told;
use told::{Opening, crashed, is_compact, known_problem, signed_out};

#[cfg(test)]
#[path = "codex_waits.rs"]
mod waits;

#[cfg(test)]
#[path = "codex_tests_quiet.rs"]
mod quiet;
#[cfg(test)]
#[path = "codex_tests_helpers.rs"]
mod tests_helpers;
#[cfg(test)]
#[path = "codex_tests_told.rs"]
mod tests_told;
#[cfg(test)]
mod tests {
    use super::*;

    // A transcript of the status check only. No process, login or conversation.
    async fn catalog(pages: Vec<Value>) -> (AgentInfo, Vec<Value>) {
        let results = [
            json!({"userAgent":"pretend/1.2.3"}),
            json!({"requiresOpenaiAuth": false}),
        ];
        let limits = json!({"rateLimits":{"primary":{"usedPercent":35}}});
        let mut replies = String::new();
        for (id, result) in results.into_iter().chain(pages).chain([limits]).enumerate() {
            replies.push_str(&format!("{}\n", json!({"id":id, "result":result})));
        }
        let mut info = empty_info();
        let mut sent = vec![];
        check_replies(&mut info, &mut sent, replies.as_bytes().lines())
            .await
            .unwrap();
        let sent = std::str::from_utf8(&sent)
            .unwrap()
            .lines()
            .map(|s| serde_json::from_str(s).unwrap())
            .collect();
        (info, sent)
    }

    #[tokio::test]
    async fn catalog_includes_extra_choices_without_changing_the_default() {
        let (info, sent) = catalog(vec![
            json!({"data":[{"model":"gpt-9-extra","hidden":true,"displayName":"GPT-9-Extra","isDefault":true,"supportedReasoningEfforts":[{"reasoningEffort":"high"}]}],"nextCursor":"more"}),
            json!({"data":[{"model":"main","displayName":"Main","isDefault":true},{"model":"gpt-9-extra","hidden":true},{"model":"gpt-8","hidden":true},{"model":"auto-review","hidden":true},{"model":"gpt-reserve","hidden":true},{"model":"  "},{"displayName":"Invalid"}]}),
        ]).await;
        assert_eq!(info.models.len(), 3);
        assert_eq!(info.models[0].name, "Main");
        assert!(info.models[0].default);
        assert_eq!(info.models[1].id, "gpt-9-extra");
        assert_eq!(info.models[1].name, "GPT-9-Extra");
        assert_eq!(info.models[1].efforts, [Effort::High]);
        assert_eq!(info.models[2].name, "gpt-8");
        assert!(info.models[1..].iter().all(|m| !m.default));
        for request in &sent[3..5] {
            assert_eq!(request["params"]["includeHidden"], true);
        }
    }

    #[tokio::test]
    async fn catalog_retries_older_servers_and_prefers_visible_duplicates() {
        let (info, sent) = catalog(vec![
            Value::Null,
            json!({"data":[{"model":"main","hidden":true}],"nextCursor":"p"}),
            json!({"data":[{"model":"main","displayName":"Main","isDefault":true}]}),
        ])
        .await;
        assert_eq!(sent[4]["params"], json!({}));
        assert_eq!(sent[5]["params"], json!({"cursor":"p"}));
        assert_eq!(info.models.len(), 1);
        assert_eq!(info.models[0].name, "Main");
        assert!(info.models[0].default);
        assert_eq!(info.limits[0].used, 35.0);
    }

    #[tokio::test]
    async fn catalog_reads_later_pages_before_limits() {
        let (info, sent) = catalog(vec![
            json!({"data":[{"model":"one","displayName":"One","isDefault":true}],"nextCursor":"page+/="}),
            json!({"data":[{"model":"gpt-7-private","hidden":true}],"nextCursor":"third"}),
            json!({"data":[{"model":"two","displayName":"Two","supportedReasoningEfforts":[{"reasoningEffort":"high"}]}],"nextCursor":null}),
        ]).await;
        assert_eq!(
            info.models
                .iter()
                .map(|m| m.id.as_str())
                .collect::<Vec<_>>(),
            ["one", "two", "gpt-7-private"]
        );
        assert!(info.models[0].default);
        assert_eq!(info.models[1].efforts, [Effort::High]);
        assert_eq!(
            sent[3],
            json!({"id":2,"method":"model/list","params":{"includeHidden":true}})
        );
        assert_eq!(
            sent[4],
            json!({"id":3,"method":"model/list","params":{"includeHidden":true,"cursor":"page+/="}})
        );
        assert_eq!(
            sent[5],
            json!({"id":4,"method":"model/list","params":{"includeHidden":true,"cursor":"third"}})
        );
        assert_eq!(sent[6]["method"], "account/rateLimits/read");
        assert_eq!(info.limits[0].used, 35.0);
    }

    #[tokio::test]
    async fn catalog_accepts_one_page_without_a_cursor() {
        let (info, sent) = catalog(vec![json!({"data":[{"model":"only"}]})]).await;
        assert_eq!(info.models.len(), 1);
        assert_eq!(sent.len(), 5);
        assert_eq!(sent[4]["method"], "account/rateLimits/read");
        assert_eq!(info.limits[0].used, 35.0);
    }

    #[tokio::test]
    async fn catalog_stops_on_a_repeated_cursor() {
        let (info, sent) = catalog(vec![
            json!({"data":[{"model":"one"}],"nextCursor":"again"}),
            json!({"data":[{"model":"one"},{"model":"two"}],"nextCursor":"again"}),
        ])
        .await;
        assert_eq!(
            info.models
                .iter()
                .map(|m| m.id.as_str())
                .collect::<Vec<_>>(),
            ["one", "two"]
        );
        assert_eq!(sent[5]["method"], "account/rateLimits/read");
        assert_eq!(info.limits[0].used, 35.0);
    }

    fn bare(steps: Vec<(Step, crate::Place)>) -> Vec<Step> {
        steps.into_iter().map(|(s, _)| s).collect()
    }

    fn project() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("project");
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::write(root.join("a.txt"), "one\r\ntwo\r\nthree\r\n").unwrap();
        std::fs::write(dir.path().join("secret"), "secret").unwrap();
        (dir, root)
    }

    /// On Unix a parent component could follow a symlink, so Codex paths
    /// containing one are unknown. Use a definite outside path for diff tests.
    fn outside_file(root: &Path, name: &str) -> String {
        if cfg!(windows) {
            format!("../{name}")
        } else {
            root.parent().unwrap().join(name).display().to_string()
        }
    }

    #[test]
    fn a_path_that_can_mean_something_else_is_never_inside() {
        let (dir, root) = project();
        let name = |path: &str| place(&root, &root, path).file();
        assert_eq!(name("src/new/b.rs").as_deref(), Some("src/new/b.rs"));
        if cfg!(windows) {
            assert_eq!(name("src/../a.txt").as_deref(), Some("a.txt"));
        } else {
            assert!(matches!(
                place(&root, &root, "src/../a.txt"),
                Place::Unknown
            ));
        }
        assert_eq!(name(".").as_deref(), Some("."));
        let whole = root.join("a.txt").to_string_lossy().into_owned();
        assert_eq!(name(&whole).as_deref(), Some("a.txt"));
        // Trimmed, filled in or looked up by Codex, PowerShell or Windows.
        for path in [
            "",
            " ../secret",
            "../secret ",
            " a.txt",
            "a.txt ",
            "a.txt.",
            "src /a",
            "~",
            "~/x",
            "$HOME/x",
            "%USERPROFILE%/x",
            "*.txt",
            "a?.txt",
            "\"a.txt\"",
            "a.txt:hidden",
            "C:a.txt",
            "env:PATH",
            "nul",
            "src/CON.txt",
            "com1",
            "a\nb",
        ] {
            assert_eq!(name(path), None, "{path:?}");
        }
        let secret = dir.path().join("secret");
        for path in ["../secret", "src/../../secret", secret.to_str().unwrap()] {
            let found = place(&root, &root, path);
            if cfg!(unix) && Path::new(path).is_relative() {
                assert!(matches!(found, Place::Unknown), "{path}");
            } else {
                assert!(matches!(found, Place::Outside(p) if p == secret), "{path}");
            }
        }
        let next = format!("{}2/a", root.display());
        assert!(Path::new(&name(&next).unwrap()).is_absolute());
    }

    /// Looking at `\\server\x` sends the Windows sign in to that server. Only `Place::Inside` is ever opened.
    #[test]
    fn other_computers_devices_and_links_are_never_touched() {
        let (dir, root) = project();
        for path in [
            r"\\192.0.2.1\share\x",
            "//192.0.2.1/share/x",
            r"\/192.0.2.1\x",
            r"\\?\C:\x",
            r"\\.\pipe\x",
            r"\\.\PhysicalDrive0",
            r"src\..\\\192.0.2.1\x",
        ] {
            let begun = Instant::now();
            let found = place(&root, &root, path);
            // The last one is just an odd way to write a file in the project.
            assert!(
                matches!(found, Place::Unknown) || path.starts_with("src"),
                "{path}"
            );
            let patch = format!("*** Begin Patch\n*** Update File: {path}\n-a\n+b\n*** End Patch");
            let steps = bare(patch_steps(&patch, &root));
            assert!(steps[0].diff.is_some());
            command_step(&format!("Get-Content '{path}'"), &root, &root);
            tool_step("view_image", &json!({ "path": path }), &root);
            // Asking Windows for that address takes seconds.
            assert!(begun.elapsed() < Duration::from_millis(300), "{path}");
        }
        // Outside the project nothing is read either: the diff only has what the patch says.
        let path = dir.path().join("secret");
        assert!(crate::step::tests::junction(&root.join("link"), dir.path()));
        let found = place(&root, &root, "link/secret");
        assert!(matches!(found, Place::Outside(_)));
        for file in ["../secret", path.to_str().unwrap(), "link/secret"] {
            let patch = format!(
                "*** Begin Patch\n*** Delete File: {file}\n*** Add File: {file}\n+new\n*** End Patch"
            );
            let [gone, new] = &bare(patch_steps(&patch, &root))[..] else {
                panic!()
            };
            assert!(gone.diff.is_none());
            if cfg!(unix) && file == "../secret" {
                assert!(gone.file.is_none() && new.file.is_none());
            } else {
                assert!(Path::new(gone.file.as_ref().unwrap()).is_absolute());
                assert_eq!(gone.file, new.file);
            }
            let shown = new.diff.as_ref().unwrap();
            assert!(
                shown.ends_with("+new\n")
                    && !shown.contains("/dev/null")
                    && !shown.contains("\n-secret"),
                "{shown}"
            );
        }
        // And neither when Codex itself shows more of it.
        // The absolute path in the diff header can itself contain "old" (macOS /var/folders).
        let diff = "@@ -1,2 +1,2 @@\n secret\n-private-old-content\n+new\n";
        let changes = json!([{ "path": path, "kind": { "type": "update" }, "diff": diff }]);
        let shown = bare(change_steps(&changes, &root)).remove(0).diff.unwrap();
        assert!(
            shown.contains("+new") && !shown.contains("private-old-content"),
            "{shown}"
        );
        assert!(!shown.contains(" secret\n"), "{shown}");
        drop(dir);
    }

    #[test]
    #[cfg(windows)]
    fn only_completely_plain_commands_count_as_reading() {
        let (_dir, root) = project();
        let kind = |said: &str| {
            let s = command_step(said, &root, &root).0;
            (s.kind, s.file)
        };
        for (said, file) in [
            ("Get-Content a.txt", "a.txt"),
            ("Get-Content -Raw -LiteralPath 'src/b c.rs'", "src/b c.rs"),
            (
                "Get-Content a.txt | Select-Object -Skip 10 -First 20",
                "a.txt",
            ),
            ("cat src\\b.rs -TotalCount 5", "src/b.rs"),
            ("Get-ChildItem", "."),
            ("Get-ChildItem src -Recurse -Filter '*.rs'", "src"),
            (
                "Select-String -Path a.txt -Pattern \"one (two|three)\"",
                "a.txt",
            ),
            ("Select-String 'x' a.txt", "a.txt"),
            ("rg -n 'fn (main|x)' src", "src"),
            ("rg --files", "."),
            ("pwd", "."),
        ] {
            assert_eq!(kind(said), (StepKind::Read, Some(file.into())), "{said}");
        }
        for said in [
            "Get-Content a.txt; Remove-Item a.txt",
            "Get-Content a.txt | Remove-Item",
            "Get-Content (Remove-Item a.txt)",
            "Get-Content a.txt > b.txt",
            "Get-Content a.txt\nRemove-Item a.txt",
            "Get-Content $env:X",
            "Get-Content \"$(ls)\"",
            "Get-Content a.txt,b.txt",
            "Get-Content a.txt b.txt",
            "GET-CONTENT a.txt",
            "Get-Content",
            "& Get-Content a.txt",
            "Get-Content a.txt | ForEach-Object { rm a.txt }",
            "Get-Content 'a'b",
            "Get-Content a.txt \u{2013}Raw",
            "Get-Content \u{2018}a\u{2019}",
            "rg --pre calc x src",
            "rg x src \"--pre=calc\"",
            "rg -z x",
            "rg x a b",
            "Get-ChildItem -Filter '..\\*'",
            "Get-Content -Path:a.txt",
            "Get-Content -Wait a.txt",
            "pwd x",
            "git status",
            "Get-Content `a.txt",
            "Get-Content a.txt &",
            "Select-String x",
            "Get-Content a.txt | Select-Object -First 5 | rm",
            "Get-Content @args",
            "Get-Content a.txt #",
            "Get-Content \"a`\"b\"",
        ] {
            assert_eq!(kind(said), (StepKind::Command, None), "{said}");
        }
        // Reading, but not something that can be judged.
        for said in [
            "Get-Content '\\\\192.0.2.1\\x'",
            "Get-Content env:PATH",
            "Get-Content '*.txt'",
            "Get-Content '[ab].txt'",
            "Get-Content ' ../secret'",
        ] {
            assert_eq!(kind(said), (StepKind::Read, None), "{said}");
        }
        // In another folder the same words are another file.
        let s = command_step("Get-Content a.txt", &root, &root.join("src")).0;
        assert_eq!(
            (s.title.as_str(), s.file.as_deref()),
            ("cd 'src'; Get-Content a.txt", Some("src/a.txt"))
        );
        let s = command_step("Get-Content secret", &root, root.parent().unwrap()).0;
        assert!(Path::new(&s.file.unwrap()).is_absolute());
        let s = command_step("Get-Content x", &root, Path::new(r"\\192.0.2.1\share")).0;
        assert_eq!((s.kind, s.file), (StepKind::Command, None));
    }

    /// The same in the POSIX shell that Codex uses on Linux and macOS, so that Plan first can read there too.
    #[test]
    #[cfg(not(windows))]
    fn only_completely_plain_posix_commands_count_as_reading() {
        let (_dir, root) = project();
        let kind = |said: &str| {
            let s = command_step(said, &root, &root).0;
            (s.kind, s.file)
        };
        for (said, file) in [
            ("cat a.txt", "a.txt"),
            ("cat -n 'src/b c.rs'", "src/b c.rs"),
            ("head -n 20 a.txt", "a.txt"),
            ("tail -n 5 a.txt", "a.txt"),
            ("cat a.txt | head -n 5", "a.txt"),
            ("wc -l a.txt", "a.txt"),
            ("ls", "."),
            ("ls -la src", "src"),
            ("grep -rn 'fn main' src", "src"),
            ("grep -n -e x a.txt", "a.txt"),
            ("grep -r --include '*.rs' x src", "src"),
            ("rg -n 'fn (main|x)' src", "src"),
            ("rg --files", "."),
            ("pwd", "."),
        ] {
            assert_eq!(kind(said), (StepKind::Read, Some(file.into())), "{said}");
        }
        for said in [
            "cat a.txt; rm a.txt",
            "cat a.txt && rm a.txt",
            "cat a.txt | sh",
            "cat a.txt | head -n 5 | sh",
            "cat a.txt > b.txt",
            "cat a.txt\nrm a.txt",
            "cat $HOME/x",
            "cat \"$(ls)\"",
            "cat `ls`",
            "cat ~/x",
            "cat *.txt",
            "cat a?.txt",
            "cat a.txt b.txt",
            "cat src\\a.txt",
            "cat \"src\\a.txt\"",
            "cat 'a'b",
            "cat",
            "cat a.txt &",
            "cat a.txt #",
            "tail -f a.txt",
            "grep -f x a.txt",
            "grep -R x src",
            "grep -R -n x .",
            "grep x a.txt --include '../*'",
            "rg --pre calc x src",
            "rg x a b",
            "sed -n 1p a.txt",
            "find . -delete",
            "git status",
            "Get-Content a.txt",
            "pwd x",
        ] {
            assert_eq!(kind(said), (StepKind::Command, None), "{said}");
        }
        // Reading, but not something that can be judged.
        for said in ["cat '../secret'", "cat 'a%b'"] {
            assert_eq!(kind(said), (StepKind::Read, None), "{said}");
        }
    }

    #[test]
    fn a_patch_gives_one_step_for_each_file() {
        let (_dir, root) = project();
        let target = outside_file(&root, "out.txt");
        let patch = format!(
            "*** Begin Patch\n*** Update File: a.txt\n@@ one\n-two\n+2\n*** Add File: src/b.txt\n+hi\n*** Update File: a.txt\n*** Move to: {target}\n three\n*** Delete File: src/c.txt\n*** End Patch"
        );
        let steps = bare(patch_steps(&patch, &root));
        assert_eq!(steps.len(), 5);
        let named: Vec<_> = steps.iter().map(|s| s.file.as_deref().unwrap()).collect();
        assert_eq!(named[..3], ["a.txt", "src/b.txt", "a.txt"]);
        assert!(Path::new(named[3]).is_absolute() && named[4] == "src/c.txt");
        assert_eq!(
            steps[0].diff.as_deref(),
            Some("--- a/a.txt\n+++ b/a.txt\n@@ -1,3 +1,3 @@\n one\n-two\n+2\n three\n")
        );
        assert_eq!(
            steps[1].diff.as_deref(),
            Some("--- /dev/null\n+++ b/src/b.txt\n@@ -0,0 +1 @@\n+hi\n")
        );
        assert_eq!(steps[4].why.as_deref(), Some("Deletes this file."));
        for odd in [
            "",
            "x",
            "*** Begin Patch\n*** End Patch",
            "*** Begin Patch\n*** Environment ID: x\n*** Add File: a\n+a\n*** End Patch",
            "*** Begin Patch\n*** Add File: a\n+a",
            "*** Begin Patch\n*** Add File: a\na\n*** End Patch",
            "*** Begin Patch\n*** Add File: a\n+a\n*** End Patch\n*** Add File: b",
        ] {
            let steps = bare(patch_steps(odd, &root));
            assert!(steps.len() == 1 && steps[0].file.is_none(), "{odd}");
        }
    }

    #[test]
    fn links_out_of_the_copy_mean_no_start() {
        let (dir, root) = project();
        let away = dir.path().join("away");
        std::fs::create_dir_all(away.join("far")).unwrap();
        std::fs::write(
            away.join("far/SKILL.md"),
            "---\nname: far\ndescription: x\n---\n",
        )
        .unwrap();
        std::fs::create_dir_all(root.join(".agents/skills/mine")).unwrap();
        assert_eq!(leads_out(&root), None);
        // A link that stays inside is fine.
        assert!(crate::step::tests::junction(
            &root.join(".agents").join("skills").join("near"),
            &root.join("src")
        ));
        assert_eq!(leads_out(&root), None);
        for (link, to) in [
            (".agents/skills/far", away.join("far")),
            (".codex", away.clone()),
        ] {
            let path = root.join(link.replace('/', std::path::MAIN_SEPARATOR_STR));
            assert!(crate::step::tests::junction(&path, &to));
            assert_eq!(leads_out(&root).as_deref(), Some(link));
            let how = Start {
                cwd: root.clone(),
                setting: Setting::AskMe,
                model: None,
                effort: None,
                real: false,
                resume: None,
                fork: false,
                aside: false,
                at: None,
                plugs: Default::default(),
                money: false,
                said: vec![],
                env: vec![],
            };
            let start = tokio::runtime::Runtime::new().unwrap().block_on(start(how));
            let Err(problem) = start else {
                panic!("started")
            };
            assert!(problem.text.contains(link), "{problem:?}");
            crate::step::tests::remove_junction(&path);
        }
    }

    #[test]
    fn answers_of_the_hook_are_plain_ascii() {
        let said = hook_says(json!({ "permissionDecisionReason": "n\u{f6} \u{1f600} \"x\"\n" }));
        assert!(said.is_ascii(), "{said}");
        let back: Value = serde_json::from_str(&said).unwrap();
        let back = &back["hookSpecificOutput"];
        assert_eq!(
            back["permissionDecisionReason"],
            "n\u{f6} \u{1f600} \"x\"\n"
        );
        assert_eq!(back["hookEventName"], "PreToolUse");
    }

    /// Codex saves what it said a moment later. What it lacks after a forced end goes with the next message, once.
    #[test]
    fn what_codex_lacks_after_a_kill_is_told_again() {
        let (_dir, root) = project();
        let (out, _out) = unbounded_channel();
        let (to, mut to_rx) = unbounded_channel();
        let fresh = Fresh::new(&root, Setting::AskMe).unwrap();
        let how = Start {
            cwd: root,
            setting: Setting::AskMe,
            model: None,
            effort: None,
            real: false,
            resume: Some("t".into()),
            fork: false,
            aside: false,
            at: None,
            plugs: Default::default(),
            money: false,
            said: vec!["KEPT".into(), "LOST".into()],
            env: vec![],
        };
        let mut chat = Chat::new(out, how, fresh);
        chat.to = Some(to);
        chat.request(Wait::Thread, "thread/resume", json!({}));
        let item = json!({ "type": "agentMessage", "id": "i", "text": "KEPT" });
        let thread = json!({ "id": "t", "turns": [{ "id": "a", "items": [item] }] });
        let answer = json!({ "id": chat.requests, "result": { "thread": thread } });
        chat.line(&answer.to_string());
        let mut inputs = vec![];
        for n in 0..2 {
            chat.skills = Some(HashSet::new());
            chat.busy = false;
            let id = format!("m{n}");
            chat.command(In::Send {
                id,
                text: format!("NEXT{n}"),
                files: vec![],
                when: When::WhenDone,
            });
            let start =
                std::iter::from_fn(|| to_rx.try_recv().ok()).find(|v| v["method"] == "turn/start");
            inputs.push(start.expect("no turn")["params"]["input"].to_string());
        }
        assert!(
            inputs[0].contains("NEXT0") && inputs[0].contains("LOST"),
            "{inputs:?}"
        );
        assert!(
            !inputs[0].contains("KEPT") && !inputs[1].contains("LOST"),
            "{inputs:?}"
        );
    }

    /// The names of files come in the same text as the message.
    #[test]
    fn a_command_with_a_file_is_only_read() {
        for (typed, files, begins) in [
            (
                "/review",
                vec!["a.txt"],
                "The user asks: /review\n\nThe user added these files:\na.txt",
            ),
            (
                " !echo hello",
                vec!["a.txt"],
                "The user asks:  !echo hello\n\nThe user added",
            ),
            ("Look", vec!["a.txt"], "Look\n\nThe user added"),
            ("/review", vec![], "/review"),
        ] {
            let (_dir, root) = project();
            let (out, _heard) = unbounded_channel();
            let fresh = Fresh::new(&root, Setting::AskMe).unwrap();
            let how = Start {
                cwd: root,
                setting: Setting::AskMe,
                model: None,
                effort: None,
                real: false,
                resume: None,
                fork: false,
                aside: false,
                at: None,
                plugs: Default::default(),
                money: false,
                said: vec![],
                env: vec![],
            };
            let mut chat = Chat::new(out, how, fresh);
            chat.command(In::Send {
                id: "m".into(),
                text: typed.into(),
                files: files.iter().map(PathBuf::from).collect(),
                when: When::WhenDone,
            });
            let text = &chat.queue.back().unwrap().text;
            assert!(text.starts_with(begins), "{text}");
            assert!(!files.is_empty() || text == typed);
        }
    }

    /// A question on the side goes on in a copy that Codex doesn't keep, and nothing of the chat itself changes.
    #[test]
    fn a_copy_for_a_question_on_the_side_isnt_kept() {
        let hooks = json!({ "data": [{ "hooks": [
            { "source": "sessionFlags", "command": HOOK, "key": "k", "currentHash": "h" }
        ] }] });
        let opened = |kept: Option<bool>| {
            let mut a = alone(Setting::AskMe);
            let how = &mut a.chat.how;
            (how.resume, how.fork, how.aside) = (Some("t".into()), true, true);
            how.at = Some("turn".into());
            a.chat.begin(&hooks);
            let sent = std::iter::from_fn(|| a.to.try_recv().ok()).last().unwrap();
            assert_eq!(sent["method"], "thread/fork");
            let say = &sent["params"];
            assert_eq!(
                (&say["ephemeral"], &say["excludeTurns"], &say["lastTurnId"]),
                (&json!(true), &json!(true), &json!("turn"))
            );
            let mut thread = json!({ "id": "copy" });
            if let Some(kept) = kept {
                thread["ephemeral"] = (!kept).into();
            }
            let answer = json!({ "id": sent["id"], "result": { "thread": thread } });
            a.chat.line(&answer.to_string());
            a.chat.over
        };
        assert_eq!(opened(Some(false)), None);
        assert_eq!(opened(None), None);
        // One that keeps it anyway would put every question in the user's list of chats.
        assert!(opened(Some(true)).is_some());
    }

    #[test]
    fn a_question_on_the_side_starts_no_subagents() {
        let hears = |aside: bool, tool: &str| {
            let mut a = alone(Setting::OnItsOwn);
            a.chat.how.aside = aside;
            let rx = a.hook("i", tool, json!({ "message": "look around" }));
            rx.try_recv().unwrap()
        };
        assert_eq!(hears(false, "spawn_agent"), "{}");
        assert_eq!(hears(true, "update_plan"), "{}");
        for tool in ["spawn_agent", "multi_agent_v1spawn_agent", "send_message"] {
            assert!(hears(true, tool).contains("deny"), "{tool}");
        }
    }

    /// A chat without a process, and everything that goes in and out.
    pub(super) struct Alone {
        pub(super) chat: Chat,
        pub(super) to: UnboundedReceiver<Value>,
        pub(super) out: UnboundedReceiver<Out>,
        _dir: tempfile::TempDir,
    }

    pub(super) fn alone(setting: Setting) -> Alone {
        let (dir, root) = project();
        let (out, out_rx) = unbounded_channel();
        let (to, to_rx) = unbounded_channel();
        let fresh = Fresh::new(&root, Setting::AskMe).unwrap();
        let how = Start {
            cwd: root,
            setting,
            model: None,
            effort: None,
            real: false,
            resume: None,
            fork: false,
            aside: false,
            at: None,
            plugs: Default::default(),
            money: false,
            said: vec![],
            env: vec![],
        };
        let mut a = Alone {
            chat: Chat::new(out, how, fresh),
            to: to_rx,
            out: out_rx,
            _dir: dir,
        };
        a.chat.to = Some(to);
        a.chat.main = Some("t".into());
        a.says(json!({ "method": "turn/started", "params": { "threadId": "t", "turn": { "id": "turn" } } }));
        a
    }

    #[test]
    fn codex_effort_follows_the_selected_model_on_the_wire() {
        let mut a = alone(Setting::AskMe);
        for (model, effort, expected) in [
            (Some("first"), Some(Effort::Max), json!("max")),
            (None, None, json!("max")),
            (Some("second"), Some(Effort::Extra), json!("xhigh")),
            (Some("plain"), None, Value::Null),
        ] {
            a.chat.command(In::Set {
                setting: Some(Setting::AskMe),
                model: model.map(String::from),
                effort,
            });
            a.chat.skills = Some(HashSet::new());
            a.chat.busy = false;
            a.chat.command(In::Send {
                id: "m".into(),
                text: "go".into(),
                files: vec![],
                when: When::WhenDone,
            });
            let turn = std::iter::from_fn(|| a.to.try_recv().ok())
                .find(|v| v["method"] == "turn/start")
                .expect("next turn");
            let params = &turn["params"];
            assert_eq!(params["effort"], expected);
            assert_eq!(
                params["collaborationMode"]["settings"]["reasoning_effort"],
                expected
            );
            if let Some(model) = model {
                assert_eq!(params["model"], model);
                assert_eq!(a.chat.how.effort, effort);
            }
        }
    }

    #[test]
    fn codex_effort_from_an_old_thread_cannot_override_a_new_model() {
        let mut a = alone(Setting::AskMe);
        a.chat.command(In::Set {
            setting: None,
            model: Some("plain".into()),
            effort: None,
        });
        a.chat.request(Wait::Thread, "thread/resume", json!({}));
        a.says(json!({"id": a.chat.requests, "result": {
            "thread": {"id":"t"}, "model":"old", "reasoningEffort":"max"
        }}));
        assert_eq!(a.chat.model, "plain");
        assert_eq!(a.chat.effort, Value::Null);

        a.chat.request(Wait::Thread, "thread/resume", json!({}));
        a.says(json!({"id": a.chat.requests, "result": {
            "thread": {"id":"t"}, "model":"plain", "reasoningEffort":"medium"
        }}));
        assert_eq!(a.chat.effort, "medium");
    }

    impl Alone {
        pub(super) fn says(&mut self, v: Value) {
            self.chat.line(&v.to_string());
        }
        pub(super) fn hook(
            &mut self,
            item: &str,
            tool: &str,
            input: Value,
        ) -> mpsc::Receiver<String> {
            let (answer, rx) = mpsc::channel();
            let step = json!({ "hook_event_name": "PreToolUse", "tool_use_id": item, "tool_name": tool, "turn_id": "turn", "tool_input": input });
            self.chat.hook(Hook {
                step,
                call: None,
                answer,
            });
            rx
        }
        fn asks(&mut self) -> Vec<(Id, Step)> {
            let mut found = vec![];
            while let Ok(o) = self.out.try_recv() {
                if let Out::Step { ask, step, .. } = o {
                    found.push((ask, step));
                }
            }
            found
        }
        fn next_step(&mut self) -> Result<Out, ()> {
            let next = std::iter::from_fn(|| self.out.try_recv().ok());
            next.into_iter()
                .find(|o| matches!(o, Out::Step { .. }))
                .ok_or(())
        }
        fn approval(&mut self, kind: &str, item: &str, more: Value) {
            let mut p = json!({ "threadId": "t", "turnId": "turn", "itemId": item });
            for (k, v) in more.as_object().unwrap() {
                p[k] = v.clone();
            }
            self.says(
                json!({ "id": 7, "method": format!("item/{kind}/requestApproval"), "params": p }),
            );
        }
        /// The last answer to question 7.
        fn decision(&mut self) -> Option<String> {
            let mut last = None;
            while let Ok(v) = self.to.try_recv() {
                if v["id"] == 7 && v["method"].is_null() {
                    last = Some(text(&v["result"]["decision"]).to_string());
                }
            }
            last
        }
    }

    #[test]
    fn the_second_lock_only_opens_for_what_was_allowed() {
        let mut a = alone(Setting::AskMe);
        let root = a.chat.how.cwd.clone();
        let cmd = |c: &str, cwd: &Path| json!({ "commandActions": [{ "type": "unknown", "command": c }], "cwd": cwd });
        // Never seen at the first lock.
        a.approval("commandExecution", "x", cmd("$null=0; echo 1", &root));
        assert_eq!(a.decision().as_deref(), Some("decline"));
        // Asked, but not answered yet.
        let hook = a.hook("1", "Bash", json!({ "command": "echo 1" }));
        a.approval("commandExecution", "1", cmd("$null=0; echo 1", &root));
        assert_eq!(a.decision().as_deref(), Some("decline"));
        assert!(hook.try_recv().unwrap().contains("\"deny\""));
        // Allowed, and the same.
        let hook = a.hook("2", "Bash", json!({ "command": "echo 2" }));
        let ask = a.asks().pop().unwrap().0;
        assert!(hook.try_recv().is_err());
        a.chat.command(In::Allow { ask });
        assert!(hook.try_recv().unwrap().contains("echo 2"));
        if cfg!(windows) {
            a.approval("commandExecution", "2", cmd("$null=0; echo 2", &root));
            assert_eq!(a.decision().as_deref(), Some("accept"));
            // Allowed, but then it's another command, or another folder.
            for (item, said, cwd, want) in [
                ("3", "$null=0; echo 4", root.clone(), Some("decline")),
                ("6", "rm x; $null=0; echo 6", root.clone(), Some("decline")),
                ("7", "$null=0; 'echo' 7", root.clone(), Some("decline")),
                ("5", "$null=0; echo 5", root.join("src"), None),
            ] {
                a.hook(item, "Bash", json!({ "command": format!("echo {item}") }));
                let ask = a.asks().pop().unwrap().0;
                a.chat.command(In::Allow { ask });
                a.approval("commandExecution", item, cmd(said, &cwd));
                assert_eq!(a.decision().as_deref(), want, "{item}");
            }
            let (ask, step) = a.asks().pop().unwrap();
            assert_eq!(step.title, "cd 'src'; echo 5");
            a.chat.command(In::Allow { ask });
            assert_eq!(a.decision().as_deref(), Some("accept"));
        }
        assert!(a.chat.over.is_none());
        // It ran without us.
        let item = json!({ "type": "commandExecution", "id": "y", "status": "completed" });
        a.says(json!({ "method": "item/completed", "params": { "threadId": "t", "turnId": "turn", "item": item } }));
        assert!(a.chat.over.is_some());
    }

    /// Review shows if a check passed from the exit code, not from the output.
    #[cfg(windows)]
    #[test]
    fn a_command_says_its_exit_code() {
        let mut a = alone(Setting::AskMe);
        let root = a.chat.how.cwd.clone();
        let cmd = json!({ "commandActions": [{ "type": "unknown", "command": "$null=0; npm test" }], "cwd": root });
        a.hook("2", "Bash", json!({ "command": "npm test" }));
        let ask = a.asks().pop().unwrap().0;
        a.chat.command(In::Allow { ask });
        a.approval("commandExecution", "2", cmd);
        assert_eq!(a.decision().as_deref(), Some("accept"));
        let item = |status: &str, code: Value| json!({ "type": "commandExecution", "id": "2", "status": status, "exitCode": code, "aggregatedOutput": "1 failing" });
        let says = |item: Value, how: &str| json!({ "method": how, "params": { "threadId": "t", "turnId": "turn", "item": item } });
        a.says(says(item("inProgress", Value::Null), "item/started"));
        a.says(says(item("failed", json!(3)), "item/completed"));
        let mut codes = vec![];
        while let Ok(o) = a.out.try_recv() {
            if let Out::Body {
                body: Body::StepDone { step, ok, code, .. },
                ..
            } = o
            {
                codes.push((step.kind, ok, code));
            }
        }
        assert_eq!(codes, [(StepKind::Command, false, Some(3))]);
    }

    #[test]
    fn an_edit_is_one_question_and_the_files_must_stay_the_same() {
        let mut a = alone(Setting::AskMe);
        let root = a.chat.how.cwd.clone();
        let target = outside_file(&root, "c");
        let two = format!(
            "*** Begin Patch\n*** Add File: b\n+b\n*** Add File: {target}\n+c\n*** End Patch"
        );
        let change = |p: PathBuf| json!({ "path": p, "kind": { "type": "add" }, "diff": "b\n" });
        let begins = |item: &str, changes: Value| {
            let item = json!({ "type": "fileChange", "id": item, "status": "inProgress", "changes": changes });
            json!({ "method": "item/started", "params": { "threadId": "t", "turnId": "turn", "item": item } })
        };
        let hook = a.hook("1", "apply_patch", json!({ "command": two }));
        let Ok(Out::Step {
            ask, place, also, ..
        }) = a.next_step()
        else {
            panic!("no question")
        };
        // One question, with every file and where each of them is.
        assert!(a.asks().is_empty());
        assert_eq!(place, crate::Place::Inside);
        assert_eq!(also.len(), 1);
        assert_eq!(also[0].1, crate::Place::Outside);
        assert!(hook.try_recv().is_err());
        a.chat.command(In::Deny {
            ask,
            why: "no".into(),
        });
        assert!(hook.try_recv().unwrap().contains("deny"));

        let one = "*** Begin Patch\n*** Add File: b\n+b\n*** End Patch";
        for (item, real, want) in [("2", "b", Some("accept")), ("3", "other", None)] {
            a.hook(item, "apply_patch", json!({ "command": one }));
            let ask = a.asks().pop().unwrap().0;
            a.chat.command(In::Allow { ask });
            a.says(begins(item, json!([change(root.join(real))])));
            a.approval("fileChange", item, json!({}));
            assert_eq!(a.decision().as_deref(), want);
        }
        assert_eq!(a.asks().pop().unwrap().1.file.as_deref(), Some("other"));
    }

    /// Harmless when it was asked, and something else by the time of the answer.
    #[test]
    fn what_changed_while_somebody_thinks_is_asked_again() {
        let mut a = alone(Setting::AskMe);
        let root = a.chat.how.cwd.clone();
        let picture = a.hook("1", "view_image", json!({ "path": "src/x.png" }));
        let patch = "*** Begin Patch\n*** Update File: a.txt\n@@\n-two\n+2\n*** End Patch";
        let edit = a.hook("2", "apply_patch", json!({ "command": patch }));
        let asks = a.asks();
        assert_eq!(asks[0].1.file.as_deref(), Some("src/x.png"));
        std::fs::remove_dir(root.join("src")).unwrap();
        let outside = root.parent().unwrap();
        assert!(crate::step::tests::junction(&root.join("src"), outside));
        std::fs::write(root.join("a.txt"), "other\ntwo\n").unwrap();
        for (ask, _) in &asks {
            a.chat.command(In::Allow { ask: ask.clone() });
        }
        assert!(picture.try_recv().is_err() && edit.try_recv().is_err());
        let again = a.asks();
        assert!(Path::new(again[0].1.file.as_ref().unwrap()).is_absolute());
        assert!(again[1].1.diff.as_ref().unwrap().contains(" other\n"));
        assert_eq!(
            (&again[0].1.id, &again[1].1.id),
            (&asks[0].1.id, &asks[1].1.id)
        );
        for (ask, _) in again {
            a.chat.command(In::Allow { ask });
        }
        assert_eq!(
            (picture.try_recv().unwrap(), edit.try_recv().unwrap()),
            ("{}".into(), "{}".into())
        );
    }

    #[test]
    fn stop_and_plan_first_shut_every_lock() {
        let mut a = alone(Setting::AskMe);
        let root = a.chat.how.cwd.clone();
        let waits = a.hook("1", "Bash", json!({ "command": "echo 1" }));
        let reads = a.hook("2", "view_image", json!({ "path": "a.png" }));
        let passed = a.hook("3", "Bash", json!({ "command": "echo 3" }));
        let asks = a.asks();
        a.chat.command(In::Allow {
            ask: asks[2].0.clone(),
        });
        assert!(passed.try_recv().unwrap().contains("allow"));
        let setting = Some(Setting::PlanFirst);
        a.chat.command(In::Set {
            setting,
            model: None,
            effort: None,
        });
        assert!(waits.try_recv().unwrap().contains("Plan first"));
        assert!(reads.try_recv().is_err(), "reading goes on");
        let same =
            json!({ "commandActions": [{ "command": format!("{MARK}echo 3") }], "cwd": root });
        a.approval("commandExecution", "3", same);
        assert_eq!(a.decision().as_deref(), Some("decline"));
        let edit = a.hook("4", "apply_patch", json!({ "command": "" }));
        assert!(edit.try_recv().unwrap().contains("Plan first") && a.asks().is_empty());

        // A message for right now: no to everything of the old turn, and the new one begins when that's over.
        let send = |id: &str| In::Send {
            id: id.into(),
            text: "go on".into(),
            files: vec![],
            when: When::Now,
        };
        a.chat.command(send("m"));
        assert!(reads.try_recv().unwrap().contains("pressed Stop"));
        // A late yes does nothing, and neither does a late question of that turn.
        a.chat.command(In::Allow {
            ask: asks[1].0.clone(),
        });
        let turn = json!({ "id": "turn", "status": "interrupted" });
        a.says(json!({ "method": "turn/completed", "params": { "threadId": "t", "turn": turn } }));
        std::thread::sleep(SWEEP);
        a.chat.tick();
        // Codex is asked for its skills first, before the message goes out.
        assert!(!a.chat.busy && a.chat.asking_skills);
        let skills = json!({ "data": [{ "skills": [{ "name": "Fix" }] }] });
        a.says(json!({ "id": a.chat.requests, "result": skills }));
        assert!(a.chat.busy && a.chat.stop.is_none() && !a.chat.restart);
        // Asked again for the next message.
        assert!(a.chat.skills.is_none());
        a.chat.skills = Some(["fix".into()].into());
        assert_eq!(
            a.chat.input("use $fix, $fixes and [$x](y) for $5", &[])[0]["text"],
            "use $\u{2060}fix, $fixes and [$\u{2060}x](y) for $5"
        );
        let late = a.hook("5", "Bash", json!({ "command": "echo 5" }));
        assert!(late.try_recv().unwrap().contains("pressed Stop") && a.asks().is_empty());

        // After Stop a new process goes on, also when Codex says nothing anymore.
        a.chat.command(In::Stop);
        std::thread::sleep(LATE);
        a.chat.tick();
        assert!(a.chat.restart && !a.chat.busy && a.chat.turn.is_none());
        a.chat.command(send("n"));
        assert!(!a.chat.busy, "the old process doesn't get it");
    }

    /// What Codex 0.144.4 really said, from the first line to the last.
    #[test]
    #[cfg(windows)]
    fn a_recorded_turn_becomes_the_right_steps() {
        let (dir, root) = project();
        let how = Start {
            cwd: root.clone(),
            setting: Setting::AskMe,
            model: None,
            effort: None,
            real: false,
            resume: None,
            fork: false,
            aside: false,
            at: None,
            plugs: Default::default(),
            money: false,
            said: vec![],
            env: vec![],
        };
        let (out, mut rx) = unbounded_channel();
        let (to, mut said) = unbounded_channel();
        let fresh = Fresh::new(&how.cwd, how.setting).unwrap();
        let mut chat = Chat::new(out, how, fresh);
        chat.to = Some(to);
        chat.request(Wait::Hello, "initialize", hello());
        chat.command(In::Send {
            id: "m".into(),
            text: "go".into(),
            files: vec![],
            when: When::Now,
        });
        let mut used = 0;
        let mut seen = vec![];
        for line in include_str!("../../../fixtures/codex/steps.jsonl").lines() {
            let here = Value::from(dir.path().to_str().unwrap()).to_string();
            let line = line.replace(r"C:\\work", here.trim_matches('"'));
            let mut v: Value = serde_json::from_str(&line).unwrap();
            if v["line"]["id"] == 3 {
                for hook in v["line"]["result"]["data"][0]["hooks"]
                    .as_array_mut()
                    .unwrap()
                {
                    if hook["command"] == "HOOK" {
                        hook["command"] = HOOK.into();
                    }
                }
            }
            if v["hook"].is_null() {
                chat.line(&v["line"].to_string());
            } else {
                let (step, answer) = (v["hook"].clone(), mpsc::channel().0);
                chat.hook(Hook {
                    step,
                    call: None,
                    answer,
                });
            }
            while let Ok(o) = rx.try_recv() {
                let file = |s: &Step| s.file.clone().unwrap_or(s.title.clone());
                seen.push(match o {
                    Out::Step { ask, step, .. } if step.title.starts_with("Remove") => {
                        let why = "no".into();
                        chat.command(In::Deny { ask, why });
                        format!("no {}", step.title)
                    }
                    Out::Step { ask, step, .. } => {
                        chat.command(In::Allow { ask });
                        format!("yes {:?} {}", step.kind, file(&step))
                    }
                    Out::Session { id } => format!("session {id}"),
                    Out::Read { id } => format!("read {id}"),
                    Out::Body { body, .. } => match body {
                        Body::Agent { text, .. } => text,
                        Body::StepStarted { step } => format!("started {}", file(&step)),
                        Body::StepDone {
                            step, ok, output, ..
                        } => {
                            format!(
                                "done {} {ok} {}",
                                file(&step),
                                output.unwrap_or_default().len()
                            )
                        }
                        Body::TurnStarted {} => "turn".into(),
                        Body::TurnDone { .. } => "end".into(),
                        Body::Usage {
                            input,
                            cached,
                            output,
                            ..
                        } => format!("{input} {cached} {output}"),
                        Body::ContextSize { .. } => continue,
                        body => format!("{body:?}"),
                    },
                    Out::Used { tokens, .. } => {
                        used = tokens;
                        continue;
                    }
                    Out::Delta { .. } | Out::Skills { .. } | Out::Point { .. } => continue,
                    o => format!("{o:?}"),
                });
            }
        }
        assert!(chat.over.is_none(), "{:?}", chat.over);
        assert_eq!(
            seen,
            [
                "turn",
                "read m",
                "session id1",
                "I will look.",
                "yes Read a.txt",
                "started a.txt",
                "done a.txt true 17",
                "no Remove-Item a.txt",
                "done Remove-Item a.txt false 2",
                "yes Edit a.txt",
                "started a.txt",
                "started b.txt",
                "done a.txt true 0",
                "done b.txt true 0",
                "All done.",
                "240 160 40",
                "end",
            ]
        );
        assert_eq!(used, 280, "new tokens, without what was read again");
        // The folder only goes along where Codex doesn't write it to the user's settings, and the sandbox too.
        while let Ok(v) = said.try_recv() {
            if v["method"] == "thread/start" {
                assert!(v["params"]["sandbox"].is_null() && v["params"]["cwd"] != json!(root));
            }
        }
    }

    #[tokio::test]
    #[ignore = "starts the installed Codex"]
    async fn checking_tells_version_models_and_sign_in() {
        let home = tempfile::tempdir().unwrap();
        let env = [
            ("CODEX_HOME", home.path().to_str().unwrap()),
            ("HTTPS_PROXY", "http://127.0.0.1:9"),
        ];
        let info = check(&env.map(|(k, v)| (k.into(), v.into()))).await;
        println!("{info:#?}");
        assert!(
            info.version
                .is_some_and(|v| v.starts_with(|c: char| c.is_ascii_digit()))
        );
        assert_eq!(info.signed_in, Some(false));
        assert_eq!(info.models.iter().filter(|m| m.default).count(), 1);
        assert!(
            info.models
                .iter()
                .all(|m| m.efforts.contains(&Effort::High))
        );
        assert!(!home.path().join("config.toml").exists());
    }

    #[test]
    fn problems_and_limits_are_told_in_plain_words() {
        let kind = |v: Value| known_problem(&v).kind;
        let status = json!({ "responseStreamDisconnected": { "httpStatusCode": 401 } });
        assert_eq!(
            kind(json!({ "message": "Reconnecting... 1/5", "codexErrorInfo": status })),
            ProblemKind::SignedOut
        );
        assert_eq!(
            kind(json!({ "message": "unexpected status 401 Unauthorized: x" })),
            ProblemKind::SignedOut
        );
        assert_eq!(
            kind(json!({ "message": "x", "codexErrorInfo": "usageLimitExceeded" })),
            ProblemKind::PlanLimit
        );
        let away =
            "stream disconnected before completion: error sending request for url (http://x)";
        assert_eq!(
            kind(json!({ "message": "x", "additionalDetails": away })),
            ProblemKind::Offline
        );
        assert_eq!(
            kind(json!({ "message": "x", "codexErrorInfo": "serverOverloaded" })),
            ProblemKind::Other
        );
        let found = limit(
            &json!({ "usedPercent": 42, "windowDurationMins": 300, "resetsAt": 951_782_400 }),
            None,
        )
        .unwrap();
        assert_eq!((found.name.as_str(), found.used), ("5 hours", 42.0));
        assert_eq!(found.resets.as_deref(), Some("2000-02-29T00:00:00.000Z"));
        assert!(limit(&Value::Null, None).is_none());
    }

    #[test]
    fn malformed_limits_codex_percentages_cannot_become_plan_meters() {
        for used in [-1.0, 100.1, 1e100] {
            assert!(limit(&json!({"usedPercent":used}), None).is_none());
        }
    }

    #[test]
    fn malformed_limits_codex_reset_keeps_zero_usage_without_an_invalid_date() {
        for at in [u64::MAX, 1_800_000_000_000] {
            let row = limit(&json!({"usedPercent":0,"resetsAt":at}), None).unwrap();
            assert_eq!(row.used, 0.0);
            assert_eq!(row.resets, None);
        }
    }
}
