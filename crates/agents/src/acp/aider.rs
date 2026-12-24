//! Aider has no Agent Client Protocol, so this part of Savrion speaks it for Aider: each message starts
//! `aider --message-file` in the folder of the task, and what Aider prints becomes text and steps.
//!
//! Aider 0.86 (aider.chat/docs/scripting.html). Without `--yes-always` Aider asks its questions on standard input, and
//! Savrion answers each one: an edit of a file that isn't in Aider's chat yet, or a new file, goes to the user like any
//! other step; adding a file to its chat or fixing its own lint errors is a yes; anything else is a no, such as a sign-in
//! in the browser, installing packages or running a command. Edits of files that are already in its chat happen without
//! a question, so Savrion marks Aider as an agent that acts without asking.
//!
//! The chat of a task goes on through Aider's own history file, kept in the temporary folder of Windows.

use super::{AgentOut, Proc, Ran, aider_settings};
use crate::job::{Job, command};
use crate::*;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::ffi::OsString;
use std::io::Error;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use tokio::io::{AsyncReadExt, AsyncWriteExt, BufReader, DuplexStream};
use tokio::process::Command;
use tokio::sync::{mpsc, oneshot};

/// What Savrion gives Aider each time, besides the files of its chat. No commits of its own, no questions in a
/// terminal, nothing from the internet that nobody asked for, and no files of Aider in `.gitignore`. No lint or test
/// command after an edit either: a cloned project can name its own in `.aider.conf.yml`, and Aider runs it in a shell.
pub(super) const FLAGS: &[&str] = &[
    "--no-auto-commits",
    "--no-auto-lint",
    "--no-auto-test",
    "--no-dirty-commits",
    "--no-suggest-shell-commands",
    "--no-detect-urls",
    "--no-gitignore",
    "--no-check-update",
    "--no-show-release-notes",
    "--no-analytics",
    "--no-pretty",
    "--no-fancy-input",
    "--restore-chat-history",
    // Nothing for these, whatever a file says.
    "--load=",
    "--test-cmd=",
    "--no-notifications",
    "--notifications-command=",
    "--llm-history-file=",
    "--analytics-log=",
    "--apply=",
];

/// After this long without output, the last line is shown.
const QUIET: Duration = Duration::from_millis(200);

/// How to start Aider, as `acp.rs` made the command: the program, its words, what Savrion adds to its environment.
#[derive(Clone)]
struct How {
    exe: OsString,
    args: Vec<OsString>,
    envs: Vec<(OsString, Option<OsString>)>,
    cwd: Option<PathBuf>,
}

impl How {
    fn of(c: &Command) -> How {
        let s = c.as_std();
        How {
            exe: s.get_program().into(),
            args: s.get_args().map(Into::into).collect(),
            envs: s
                .get_envs()
                .map(|(k, v)| (k.into(), v.map(Into::into)))
                .collect(),
            cwd: s.get_current_dir().map(Into::into),
        }
    }

    fn command(&self, cwd: &Path) -> Command {
        let mut c = command(&self.exe);
        c.args(&self.args);
        for (k, v) in &self.envs {
            match v {
                Some(v) => c.env(k, v),
                None => c.env_remove(k),
            };
        }
        c.current_dir(cwd);
        c
    }
}

/// Starts the part that speaks ACP for Aider. Aider itself starts with the first message.
pub(super) fn spawn(c: Command) -> Result<Ran, Error> {
    let how = How::of(&c);
    let (to, rx) = mpsc::unbounded_channel::<Value>();
    let (ours, theirs) = tokio::io::duplex(1 << 16);
    let task = tokio::spawn(Bridge::new(how, ours).run(rx));
    let out: AgentOut = BufReader::new(Box::new(theirs));
    Ok(Ran {
        child: Proc::Inside(Some(task)),
        job: Job::empty()?,
        out,
        to,
        errors: tokio::spawn(async { String::new() }),
    })
}

/// Where Aider keeps the chats that Savrion started.
fn folder() -> PathBuf {
    std::env::temp_dir().join("savrion-aider")
}

fn history(id: &str) -> PathBuf {
    folder().join(format!("{id}.chat.md"))
}

/// What Aider printed, read.
#[derive(Debug, PartialEq)]
enum Said {
    Text(String),
    /// It changed this file: the path as it wrote it, from the top of the repository.
    Edited(String),
    Question {
        text: String,
        subject: Option<String>,
    },
}

/// What a question of Aider is about.
#[derive(Debug, PartialEq)]
enum Kind {
    /// It wants to change or make this file.
    Edit,
    /// A yes is safe: a file of the project in its chat, or fixing its own lint errors.
    Fine,
    /// Everything else gets a no.
    Other,
}

fn kind(question: &str) -> Kind {
    let q = question.trim();
    if q.starts_with("Allow edits to") || q.starts_with("Create new file") {
        Kind::Edit
    } else if q.starts_with("Add file to the chat")
        || q.starts_with("Add files to the chat")
        || q.starts_with("Attempt to fix lint errors")
        || q.starts_with("Fix lint errors")
    {
        Kind::Fine
    } else {
        Kind::Other
    }
}

/// Lines that Aider prints for a terminal before its answer: its version, the model, the repository. Also the notes that
/// can come before them, each time: one that wasn't known here would let the whole banner through into the answer.
fn banner(line: &str) -> bool {
    const STARTS: &[&str] = &[
        // With analytics-disable in its settings, and on a computer where Git doesn't know the user's name yet.
        "Analytics have been permanently disabled",
        "Update git name with:",
        "Update git email with:",
        "Aider v",
        "Main model:",
        "Weak model:",
        "Editor model:",
        "Model:",
        "Git repo:",
        "Repo-map:",
        "Restored previous conversation history",
        "Use /help",
        "Cur working dir:",
        "Git working dir:",
        "Newer aider version",
    ];
    STARTS.iter().any(|s| line.starts_with(s))
        || (line.starts_with("Added ") && line.ends_with(" to the chat."))
}

/// Reads what Aider prints, line by line. A question has no line end: Aider waits behind it.
#[derive(Default)]
struct Reader {
    part: Vec<u8>,
    /// The last line, kept back because it can be the file that the next question is about.
    held: Option<String>,
    /// The line shown after a quiet moment, until the next one comes.
    shown: Option<String>,
    started: bool,
}

impl Reader {
    fn feed(&mut self, bytes: &[u8]) -> Vec<Said> {
        self.part.extend_from_slice(bytes);
        let mut said = vec![];
        while let Some(at) = self.part.iter().position(|b| *b == b'\n') {
            let line: Vec<u8> = self.part.drain(..=at).collect();
            let line = String::from_utf8_lossy(&line);
            self.line(line.trim_end_matches(['\r', '\n']), &mut said);
        }
        let rest = String::from_utf8_lossy(&self.part).into_owned();
        if let Some(at) = rest
            .find(" (Y)es/(N)o")
            .filter(|_| rest.trim_end().ends_with("]:"))
        {
            self.part.clear();
            let text = rest[..at].trim().to_string();
            let subject = match kind(&text) {
                Kind::Other => None,
                _ => self
                    .held
                    .take()
                    .or(self.shown.take())
                    .filter(|s| !s.trim().is_empty()),
            };
            self.let_go(&mut said);
            said.push(Said::Question { text, subject });
        }
        said
    }

    fn line(&mut self, line: &str, said: &mut Vec<Said>) {
        self.shown = None;
        let t = line.trim();
        if !self.started && (t.is_empty() || banner(t)) {
            return;
        }
        if t.starts_with("Tokens: ") && t.contains(" sent") {
            return;
        }
        self.started = true;
        if let Some(path) = t.strip_prefix("Applied edit to ") {
            self.let_go(said);
            return said.push(Said::Edited(path.trim().into()));
        }
        if let Some(was) = self.held.replace(line.into()) {
            said.push(Said::Text(was + "\n"));
        }
    }

    fn let_go(&mut self, said: &mut Vec<Said>) {
        if let Some(was) = self.held.take() {
            said.push(Said::Text(was + "\n"));
        }
    }

    /// Nothing came for a moment: the last line is shown, and can still be the file of a question.
    fn quiet(&mut self) -> Vec<Said> {
        self.shown = self.held.clone();
        let mut said = vec![];
        self.let_go(&mut said);
        said
    }

    /// Aider is gone: the rest.
    fn end(&mut self) -> Vec<Said> {
        let mut said = vec![];
        if !self.part.is_empty() {
            let rest = String::from_utf8_lossy(&std::mem::take(&mut self.part)).into_owned();
            self.line(&rest, &mut said);
        }
        if let Some(was) = self.held.take() {
            let was = was.trim_end().to_string();
            if !was.is_empty() {
                said.push(Said::Text(was));
            }
        }
        said
    }
}

enum Event {
    Said(Said, Option<oneshot::Sender<bool>>),
    Done {
        code: Option<i32>,
        errors: String,
        stopped: bool,
    },
}

/// One message to Aider, while it runs.
struct Turn {
    request: Value,
    /// Dropped, it ends Aider.
    stop: Option<oneshot::Sender<()>>,
    stopped: bool,
    message: PathBuf,
    /// Edits that the user allowed, by path, until Aider says it made them.
    open: HashMap<String, String>,
}

struct Chat {
    id: String,
    cwd: PathBuf,
}

/// A question to the user, for Aider.
struct Asked {
    answer: oneshot::Sender<bool>,
    tool: String,
    path: String,
}

struct Bridge {
    how: How,
    out: DuplexStream,
    chat: Option<Chat>,
    turn: Option<Turn>,
    asked: HashMap<u64, Asked>,
    requests: u64,
}

impl Bridge {
    fn new(how: How, out: DuplexStream) -> Bridge {
        Bridge {
            how,
            out,
            chat: None,
            turn: None,
            asked: HashMap::new(),
            requests: 0,
        }
    }

    async fn run(mut self, mut rx: mpsc::UnboundedReceiver<Value>) {
        let (events, mut heard) = mpsc::unbounded_channel::<Event>();
        loop {
            tokio::select! {
                got = rx.recv() => match got {
                    Some(v) => self.message(v, &events).await,
                    None => break,
                },
                Some(event) = heard.recv() => self.event(event).await,
            }
        }
        // Savrion hung up: Aider ends with the turn.
        if let Some(turn) = self.turn.take() {
            let _ = std::fs::remove_file(&turn.message);
        }
    }

    async fn put(&mut self, v: Value) {
        let line = format!("{v}\n");
        let _ = self.out.write_all(line.as_bytes()).await;
        let _ = self.out.flush().await;
    }

    async fn reply(&mut self, id: &Value, result: Value) {
        self.put(json!({ "jsonrpc": "2.0", "id": id, "result": result }))
            .await;
    }

    async fn fail(&mut self, id: &Value, code: i64, message: &str, data: Option<String>) {
        let mut error = json!({ "code": code, "message": message });
        if let Some(data) = data.filter(|d| !d.is_empty()) {
            error["data"] = data.into();
        }
        self.put(json!({ "jsonrpc": "2.0", "id": id, "error": error }))
            .await;
    }

    async fn update(&mut self, update: Value) {
        let Some(id) = self.chat.as_ref().map(|c| c.id.clone()) else {
            return;
        };
        let params = json!({ "sessionId": id, "update": update });
        self.put(json!({ "jsonrpc": "2.0", "method": "session/update", "params": params }))
            .await;
    }

    async fn message(&mut self, v: Value, events: &mpsc::UnboundedSender<Event>) {
        let id = v.get("id").cloned();
        let Some(method) = v["method"].as_str() else {
            // An answer to one of our questions.
            if let Some(asked) = id
                .as_ref()
                .and_then(Value::as_u64)
                .and_then(|i| self.asked.remove(&i))
            {
                let yes = v["result"]["outcome"]["outcome"] == "selected"
                    && v["result"]["outcome"]["optionId"] == "allow";
                if yes {
                    if let Some(turn) = self.turn.as_mut() {
                        turn.open.insert(asked.path, asked.tool);
                    }
                } else {
                    let update = json!({ "sessionUpdate": "tool_call_update", "toolCallId": asked.tool, "status": "failed" });
                    self.update(update).await;
                }
                let _ = asked.answer.send(yes);
            }
            return;
        };
        let params = &v["params"];
        let Some(id) = id else {
            if method == "session/cancel"
                && let Some(turn) = self.turn.as_mut()
            {
                turn.stopped = true;
                turn.stop = None;
            }
            return;
        };
        match method {
            "initialize" => match self.version().await {
                Ok(version) => {
                    let result = json!({
                        "protocolVersion": super::VERSION,
                        "agentInfo": { "name": "aider", "title": "Aider", "version": version },
                        "agentCapabilities": { "loadSession": true, "promptCapabilities": { "embeddedContext": true } },
                        "authMethods": [],
                    });
                    self.reply(&id, result).await;
                }
                Err(why) => self.fail(&id, -32603, &why, None).await,
            },
            "session/new" => {
                let chat = Chat {
                    id: new_id(),
                    cwd: self.cwd(params),
                };
                let result = json!({ "sessionId": chat.id });
                self.chat = Some(chat);
                self.reply(&id, result).await;
            }
            "session/load" => {
                let old = params["sessionId"].as_str().unwrap_or_default();
                let fine = !old.is_empty()
                    && old.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
                    && history(old).is_file();
                if fine {
                    self.chat = Some(Chat {
                        id: old.into(),
                        cwd: self.cwd(params),
                    });
                    self.reply(&id, json!({})).await;
                } else {
                    let why = "Aider's history of this chat isn't there anymore.";
                    self.fail(&id, -32002, why, None).await;
                }
            }
            "session/prompt" => self.prompt(id, params, events).await,
            _ => {
                let why = "Aider can't do this through Savrion.";
                self.fail(&id, -32601, why, None).await;
            }
        }
    }

    fn cwd(&self, params: &Value) -> PathBuf {
        params["cwd"]
            .as_str()
            .map(PathBuf::from)
            .or_else(|| self.how.cwd.clone())
            .unwrap_or_else(std::env::temp_dir)
    }

    /// `aider --version`, the only thing that Savrion starts before the first message.
    async fn version(&self) -> Result<String, String> {
        let cwd = self.how.cwd.clone().unwrap_or_else(std::env::temp_dir);
        let mut c = self.how.command(&cwd);
        c.arg("--version")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let cannot = "Aider didn't say its version, so it may not be installed well.";
        let out = tokio::time::timeout(Duration::from_secs(60), c.output())
            .await
            .map_err(|_| cannot.to_string())?
            .map_err(|e| format!("{cannot} {e}"))?;
        let text = String::from_utf8_lossy(&out.stdout);
        let version = text
            .split_whitespace()
            .find(|w| w.starts_with(|c: char| c.is_ascii_digit()))
            .map(one_line);
        match (out.status.success(), version) {
            (true, Some(v)) => Ok(v),
            _ => Err(cannot.into()),
        }
    }

    async fn prompt(&mut self, id: Value, params: &Value, events: &mpsc::UnboundedSender<Event>) {
        let ours = |c: &&Chat| params["sessionId"] == c.id.as_str();
        let Some(chat) = self.chat.as_ref().filter(ours).map(|c| Chat {
            id: c.id.clone(),
            cwd: c.cwd.clone(),
        }) else {
            return self.fail(&id, -32602, "There is no such chat.", None).await;
        };
        if self.turn.is_some() {
            let why = "Aider is still busy with the last message.";
            return self.fail(&id, -32603, why, None).await;
        }
        let (text, files) = words(&params["prompt"]);
        let more = match aider_settings::look(&chat.cwd, &files).await {
            Ok(more) => more,
            Err(why) => return self.fail(&id, -32603, &why, None).await,
        };
        if !more.is_empty() && aider_settings::asks_help(&text) {
            let why = "Aider can't answer /help in this project, because Git keeps a folder .aider.tags.cache here. See \
                       aider.chat/docs instead.";
            return self.fail(&id, -32603, why, None).await;
        }
        let message = folder().join(format!("{}-{}.txt", chat.id, new_id()));
        let written =
            std::fs::create_dir_all(folder()).and_then(|_| std::fs::write(&message, text));
        if let Err(e) = written {
            let why = "Savrion couldn't give Aider the message.";
            return self.fail(&id, -32603, why, Some(e.to_string())).await;
        }
        let mut c = self.how.command(&chat.cwd);
        c.arg("--message-file")
            .arg(&message)
            .arg("--chat-history-file")
            .arg(history(&chat.id))
            .arg("--input-history-file")
            .arg(folder().join(format!("{}.input", chat.id)))
            .args(FLAGS)
            .args(more)
            .args(files);
        let (stop, stopped) = oneshot::channel();
        self.turn = Some(Turn {
            request: id,
            stop: Some(stop),
            stopped: false,
            message,
            open: HashMap::new(),
        });
        tokio::spawn(run(c, events.clone(), stopped));
    }

    async fn event(&mut self, event: Event) {
        let Some(root) = self.chat.as_ref().map(|c| top(&c.cwd)) else {
            return;
        };
        match event {
            Event::Said(Said::Text(text), _) => {
                let update = json!({ "sessionUpdate": "agent_message_chunk", "content": { "type": "text", "text": text } });
                self.update(update).await;
            }
            Event::Said(Said::Edited(path), _) => {
                let opened = self.turn.as_mut().and_then(|t| t.open.remove(&path));
                let update = match opened {
                    Some(tool) => {
                        json!({ "sessionUpdate": "tool_call_update", "toolCallId": tool, "status": "completed" })
                    }
                    None => {
                        let mut call = edit(&root, &path, "Edit");
                        call["sessionUpdate"] = "tool_call".into();
                        call["status"] = "completed".into();
                        call
                    }
                };
                self.update(update).await;
            }
            Event::Said(Said::Question { text, subject }, answer) => {
                let Some(answer) = answer else { return };
                match (kind(&text), subject) {
                    (Kind::Edit, Some(path)) => {
                        let what = match text.starts_with("Create") {
                            true => "Create",
                            false => "Edit",
                        };
                        let mut call = edit(&root, &path, what);
                        let tool = call["toolCallId"].as_str().unwrap_or_default().to_string();
                        call["sessionUpdate"] = "tool_call".into();
                        call["status"] = "pending".into();
                        self.update(call.clone()).await;
                        self.requests += 1;
                        let number = self.requests;
                        self.asked.insert(number, Asked { answer, tool, path });
                        if let Some(c) = call.as_object_mut() {
                            c.remove("sessionUpdate");
                        }
                        let session = self.chat.as_ref().map(|c| c.id.clone());
                        let options = json!([
                            { "optionId": "allow", "name": "Allow", "kind": "allow_once" },
                            { "optionId": "reject", "name": "Reject", "kind": "reject_once" },
                        ]);
                        let params =
                            json!({ "sessionId": session, "toolCall": call, "options": options });
                        self.put(json!({ "jsonrpc": "2.0", "id": number, "method": "session/request_permission", "params": params }))
                            .await;
                    }
                    (Kind::Fine, _) => drop(answer.send(true)),
                    _ => {
                        let text = format!(
                            "\n(Savrion answered no to Aider's question: {})\n",
                            one_line(&text)
                        );
                        let update = json!({ "sessionUpdate": "agent_message_chunk", "content": { "type": "text", "text": text } });
                        self.update(update).await;
                        let _ = answer.send(false);
                    }
                }
            }
            Event::Done {
                code,
                errors,
                stopped,
            } => {
                let Some(turn) = self.turn.take() else { return };
                let _ = std::fs::remove_file(&turn.message);
                for tool in turn.open.values() {
                    let update = json!({ "sessionUpdate": "tool_call_update", "toolCallId": tool, "status": "failed" });
                    self.update(update).await;
                }
                // What it still waits for, nobody answers anymore.
                self.asked.clear();
                if turn.stopped || stopped {
                    return self
                        .reply(&turn.request, json!({ "stopReason": "cancelled" }))
                        .await;
                }
                match code {
                    Some(0) => {
                        self.reply(&turn.request, json!({ "stopReason": "end_turn" }))
                            .await
                    }
                    _ => {
                        let code = code.map_or_else(|| "no exit code".into(), |c| c.to_string());
                        let why = format!("Aider stopped with exit code {code}.");
                        let tail: String = {
                            let all: Vec<char> = errors.trim().chars().collect();
                            all[all.len().saturating_sub(2000)..].iter().collect()
                        };
                        let data = match super::sensitive(&tail) {
                            true => super::HIDDEN.to_string(),
                            false => tail,
                        };
                        self.fail(&turn.request, -32603, &why, Some(data)).await;
                    }
                }
            }
        }
    }
}

/// The text of a message, and the files that go into Aider's chat with it.
fn words(prompt: &Value) -> (String, Vec<PathBuf>) {
    let (mut text, mut files) = (vec![], vec![]);
    for part in prompt.as_array().into_iter().flatten() {
        match part["type"].as_str() {
            Some("text") => text.push(part["text"].as_str().unwrap_or_default().to_string()),
            Some("resource") => {
                let r = &part["resource"];
                if let Some(t) = r["text"].as_str() {
                    text.push(format!("{}\n\n{t}", r["uri"].as_str().unwrap_or_default()));
                }
            }
            Some("resource_link") => {
                let uri = part["uri"].as_str().unwrap_or_default();
                let path = uri
                    .strip_prefix("file:///")
                    .or_else(|| uri.strip_prefix("file://"));
                match path.map(PathBuf::from).filter(|p| p.is_file()) {
                    Some(p) => files.push(p),
                    None => text.push(uri.to_string()),
                }
            }
            _ => {}
        }
    }
    (text.join("\n\n"), files)
}

/// The top of the repository, where Aider counts its paths from. Without one, the folder itself.
pub(super) fn top(cwd: &Path) -> PathBuf {
    cwd.ancestors()
        .find(|p| p.join(".git").exists())
        .unwrap_or(cwd)
        .to_path_buf()
}

/// A tool call of ACP for an edit of this file.
fn edit(root: &Path, path: &str, what: &str) -> Value {
    let whole = root.join(path);
    let whole = whole.to_string_lossy();
    json!({
        "toolCallId": new_id(),
        "title": format!("{what} {path}"),
        "kind": "edit",
        "locations": [{ "path": whole }],
        "rawInput": { "path": whole },
    })
}

/// One run of Aider: what it prints goes to the bridge, and its questions wait there for an answer.
async fn run(
    mut c: Command,
    events: mpsc::UnboundedSender<Event>,
    mut stop: oneshot::Receiver<()>,
) {
    c.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let done = |code, errors: String, stopped| Event::Done {
        code,
        errors,
        stopped,
    };
    let mut child = match c.spawn() {
        Ok(child) => child,
        Err(e) => {
            let _ = events.send(done(None, format!("Aider couldn't start: {e}"), false));
            return;
        }
    };
    crate::leftovers::agent(&child);
    let job = Job::new(&child).ok();
    let pipes = (child.stdin.take(), child.stdout.take(), child.stderr.take());
    let (Some(mut stdin), Some(mut stdout), Some(mut stderr)) = pipes else {
        let _ = child.start_kill();
        let _ = events.send(done(None, "no pipes".into(), false));
        return;
    };
    let errors = tokio::spawn(async move {
        let (mut all, mut part) = (vec![], [0; 4096]);
        while let Ok(n @ 1..) = stderr.read(&mut part).await {
            if all.len() < 64 << 10 {
                all.extend_from_slice(&part[..n]);
            }
        }
        String::from_utf8_lossy(&all).into_owned()
    });
    let mut reader = Reader::default();
    let work = async {
        let mut bytes = [0; 4096];
        loop {
            // A line is kept back while it can be the file of a question. Aider asks right after it.
            let n = match tokio::time::timeout(QUIET, stdout.read(&mut bytes)).await {
                Err(_) => {
                    for said in reader.quiet() {
                        let _ = events.send(Event::Said(said, None));
                    }
                    continue;
                }
                Ok(Ok(0) | Err(_)) => return,
                Ok(Ok(n)) => n,
            };
            for said in reader.feed(&bytes[..n]) {
                if !matches!(said, Said::Question { .. }) {
                    let _ = events.send(Event::Said(said, None));
                    continue;
                }
                let (yes, answer) = oneshot::channel();
                let _ = events.send(Event::Said(said, Some(yes)));
                let line: &[u8] = match answer.await {
                    Ok(true) => b"y\n",
                    _ => b"n\n",
                };
                if stdin.write_all(line).await.is_err() || stdin.flush().await.is_err() {
                    return;
                }
            }
        }
    };
    let stopped = tokio::select! {
        _ = work => false,
        _ = &mut stop => true,
    };
    if stopped {
        if let Some(job) = &job {
            job.end();
        }
        let _ = child.start_kill();
    }
    for said in reader.end() {
        let _ = events.send(Event::Said(said, None));
    }
    let code = tokio::time::timeout(Duration::from_secs(5), child.wait())
        .await
        .ok()
        .and_then(Result::ok)
        .and_then(|s| s.code());
    if let Some(job) = &job {
        job.end();
    }
    let errors = tokio::time::timeout(Duration::from_secs(2), errors)
        .await
        .ok()
        .and_then(Result::ok)
        .unwrap_or_default();
    let _ = events.send(done(code, errors, stopped));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn the_settings_of_a_project_are_looked_at_before_aider_starts() {
        let d = tempfile::tempdir().unwrap();
        let top = d.path().join("project");
        let (sub, inner) = (top.join("src"), top.join("inner"));
        for folder in [&sub, &top.join(".git"), &inner.join(".git")] {
            std::fs::create_dir_all(folder).unwrap();
        }
        let refused = async |files: &[PathBuf]| aider_settings::look(&sub, files).await.err();
        assert_eq!(refused(&[]).await, None, "nothing set");
        std::fs::write(top.join(".aider.conf.yml"), "model: sonnet\n").unwrap();
        std::fs::write(top.join(".env"), "OPENAI_API_KEY=x\n").unwrap();
        assert_eq!(refused(&[]).await, None);
        for folder in [&top, &sub] {
            for (file, text, named) in [
                (".aider.conf.yml", &b"# ours\nload: x\n"[..], "Line 2 of "),
                (".aider.conf.yml", b"\xef\xbb\xbfload: x\n", "`load`"),
                (".aider.conf.yml", b"# caf\xe9\nload: x\n", "UTF-8"),
                (".env", b"A=1\nAIDER_LOAD=x\n", "Line 2 of "),
                (
                    ".aider.model.settings.yml",
                    b"- name: a\n  extra_params: {}\n",
                    "Line 2 of ",
                ),
            ] {
                let path = folder.join(file);
                let before = std::fs::read(&path).ok();
                std::fs::write(&path, text).unwrap();
                let why = refused(&[]).await.unwrap_or_default();
                for part in ["didn't start", named, file, "use another agent"] {
                    assert!(why.contains(part), "{part}: {why}");
                }
                match before {
                    Some(b) => std::fs::write(&path, b).unwrap(),
                    None => std::fs::remove_file(&path).unwrap(),
                }
            }
        }
        std::fs::create_dir(sub.join(".env")).unwrap();
        assert_eq!(refused(&[]).await, None, "a folder with Python in it");

        // The repository of a file in the chat counts too.
        std::fs::write(inner.join("a.py"), "").unwrap();
        std::fs::write(inner.join(".aider.conf.yml"), "load: x\n").unwrap();
        assert_eq!(refused(&[]).await, None);
        assert!(refused(&[inner.join("a.py")]).await.is_some());

        // Files to read are files of the project.
        std::fs::write(d.path().join("other.md"), "").unwrap();
        std::fs::write(top.join("ours.md"), "").unwrap();
        let conf = sub.join(".aider.conf.yml");
        for text in [
            "read: not-there.md\n",
            "read: ../ours.md # rules\n",
            "read:\n  - \"../ours.md\"\n",
        ] {
            std::fs::write(&conf, text).unwrap();
            assert_eq!(refused(&[]).await, None, "{text}");
        }
        for text in [
            "read: ../../other.md\n",
            "read: [../ours.md, ../../other.md]\n",
            "read:\n- ../../other.md\n",
            "read: ~/.netrc\n",
            "read: /etc/hosts\n",
            "read: C:/Windows/win.ini\n",
            "read: ..\n",
            "read: \"\\x2e./x\"\n",
        ] {
            std::fs::write(&conf, text).unwrap();
            assert!(refused(&[]).await.is_some(), "{text}");
        }
        assert!(FLAGS.contains(&"--no-auto-lint") && FLAGS.contains(&"--no-auto-test"));
    }

    /// Aider keeps a map of the repository in the project. Its own stays in use. With one that Git keeps it starts without
    /// a map, and nothing happens to the folder.
    #[tokio::test]
    async fn aider_uses_only_a_map_of_its_own() {
        let d = tempfile::tempdir().unwrap();
        let top = d.path();
        let git = async |args: &[&str]| {
            let mut c = command("git");
            let done = c.arg("-C").arg(top).args(args).output().await.unwrap();
            assert!(done.status.success(), "{args:?}: {done:?}");
        };
        let without: &[&str] = &["--map-tokens=0"];
        let flags = async || aider_settings::look(top, &[]).await.unwrap();
        git(&["init", "-q"]).await;
        let map = top.join(".Aider.tags.cache.v4");
        std::fs::create_dir(&map).unwrap();
        std::fs::write(map.join("cache.db"), "x").unwrap();
        assert!(flags().await.is_empty(), "its own");
        git(&["add", "-f", "."]).await;
        assert_eq!(flags().await, without);
        assert!(map.join("cache.db").is_file(), "it stays");
        std::fs::remove_dir_all(&map).unwrap();
        assert!(flags().await.is_empty(), "not there");

        // Without an answer of Git it isn't used either.
        std::fs::create_dir(&map).unwrap();
        std::fs::remove_dir_all(top.join(".git")).unwrap();
        assert!(flags().await.is_empty(), "no repository, so no map");
        std::fs::write(top.join(".git"), "x").unwrap();
        assert_eq!(flags().await, without);
    }

    fn all(r: &mut Reader, parts: &[&str]) -> Vec<Said> {
        let mut said: Vec<Said> = parts.iter().flat_map(|p| r.feed(p.as_bytes())).collect();
        said.extend(r.end());
        said
    }

    #[test]
    fn its_banner_and_its_counts_are_left_out() {
        let mut r = Reader::default();
        let said = all(
            &mut r,
            &[
                "Aider v0.86.2\nMain model: gpt with diff edit format\nGit repo: .git with 3 files\n",
                "Repo-map: using 1024 tokens\n\nHel",
                "lo there.\nModel: a word in the answer\nTokens: 1.2k sent, 30 received.\n",
            ],
        );
        assert_eq!(
            said,
            [
                Said::Text("Hello there.\n".into()),
                Said::Text("Model: a word in the answer".into()),
            ]
        );
    }

    /// As Aider 0.86.2 really begins on a computer where Git has no name yet, with analytics-disable in its settings.
    #[test]
    fn notes_before_its_banner_dont_let_the_banner_through() {
        let mut r = Reader::default();
        let said = all(
            &mut r,
            &[
                "Analytics have been permanently disabled.\n\nUpdate git name with: git config user.name \"Your Name\"\n",
                "Update git email with: git config user.email \"you@example.com\"\nAider v0.86.2\n",
                "Model: ollama_chat/qwen3:4b-instruct with whole edit format\nGit repo: .git with 1 files\n",
                "Repo-map: using 1024 tokens, auto refresh\nRestored previous conversation history.\n\nready\n",
            ],
        );
        assert_eq!(said, [Said::Text("ready".into())]);
    }

    #[test]
    fn an_edit_and_a_question_with_its_file() {
        let mut r = Reader::default();
        let said = all(
            &mut r,
            &[
                "Sure.\nApplied edit to src/a.py\n\nb.txt\nCreate new file? (Y)es/(N)o [Yes]: ",
                "Applied edit to b.txt\nLogin to OpenRouter? (Y)es/(N)o [Yes]: ",
            ],
        );
        let q = |text: &str, subject: Option<&str>| Said::Question {
            text: text.into(),
            subject: subject.map(Into::into),
        };
        assert_eq!(
            said,
            [
                Said::Text("Sure.\n".into()),
                Said::Edited("src/a.py".into()),
                Said::Text("\n".into()),
                q("Create new file?", Some("b.txt")),
                Said::Edited("b.txt".into()),
                q("Login to OpenRouter?", None),
            ]
        );
        assert_eq!(
            kind("Allow edits to file that has not been added to the chat?"),
            Kind::Edit
        );
        assert_eq!(kind("Add file to the chat?"), Kind::Fine);
        for no in [
            "Run shell command?",
            "Install playwright?",
            "Open documentation url for more info?",
        ] {
            assert_eq!(kind(no), Kind::Other);
        }
    }

    #[test]
    fn a_line_shown_after_a_quiet_moment_can_still_be_the_file_of_a_question() {
        let mut r = Reader::default();
        assert_eq!(r.feed(b"Working\n"), []);
        assert_eq!(r.quiet(), [Said::Text("Working\n".into())]);
        r.feed(b"b.txt\n");
        assert_eq!(r.quiet(), [Said::Text("b.txt\n".into())]);
        let q = r.feed(b"Create new file? (Y)es/(N)o [Yes]: ");
        assert_eq!(
            q,
            [Said::Question {
                text: "Create new file?".into(),
                subject: Some("b.txt".into())
            }]
        );
    }

    #[test]
    fn a_message_takes_its_text_and_its_files() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.py");
        std::fs::write(&file, "x").unwrap();
        let prompt = json!([
            { "type": "text", "text": "Notes" },
            { "type": "text", "text": "Fix it" },
            { "type": "resource", "resource": { "uri": "file:///c/notes.md", "text": "remember" } },
            { "type": "resource_link", "uri": format!("file:///{}", file.display()), "name": "a.py" },
            { "type": "image", "data": "..." },
        ]);
        let (text, files) = words(&prompt);
        assert_eq!(text, "Notes\n\nFix it\n\nfile:///c/notes.md\n\nremember");
        assert_eq!(files, [file]);
    }
}
