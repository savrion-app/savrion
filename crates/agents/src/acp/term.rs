//! The terminals that an agent asks for. Savrion runs the command itself, without a window, so it only begins after a yes
//! and Stop really ends it.

use super::own;
use super::steps::{explicit_shell, joined, runs_in, text};
use crate::job::{Job, command};
use crate::step::{POWERSHELL, Place, find};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::process::Command;
use tokio::sync::mpsc::UnboundedSender;
use tokio::sync::oneshot;

/// What a terminal says to the conversation.
pub enum Heard {
    Text(String, Vec<u8>),
    /// With the exit code, when there is one.
    Ended(String, Option<i32>),
    /// Not of a terminal: the agent uses a tool of ours, with its name and what it gets.
    Page(
        String,
        serde_json::Value,
        tokio::sync::oneshot::Sender<serde_json::Value>,
        /// Told when it was allowed and begins.
        std::sync::Arc<tokio::sync::Notify>,
    ),
}

/// A command that the agent wants to run, before anyone said yes.
#[derive(Debug, Clone)]
pub struct Wish {
    /// As a person reads it, and as it runs.
    pub title: String,
    pub more: Vec<String>,
    folder: PathBuf,
    how: How,
    env: Vec<(String, String)>,
    pub limit: usize,
}

#[derive(Debug, Clone)]
enum How {
    Program(own::Program),
    Line(String),
}

/// How much is kept when the agent doesn't say.
const KEPT: usize = 1 << 20;

pub fn powershell() -> Option<PathBuf> {
    let new = computer::find("pwsh.exe", []);
    new.or_else(|| {
        let system = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
        let old = Path::new(&system).join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
        old.is_file().then_some(old)
    })
}

impl Wish {
    /// None: there is no command in it, or its folder isn't there.
    pub fn read(p: &Value, root: &Path) -> Option<Wish> {
        Self::with_program(p, root, own::find)
    }

    pub(super) fn with_program(
        p: &Value,
        root: &Path,
        resolve: impl FnOnce(&str) -> Option<own::Program>,
    ) -> Option<Wish> {
        let first = text(&p["command"]).trim();
        if first.is_empty() || first.contains('\0') {
            return None;
        }
        let args: Vec<String> = p["args"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|a| text(a).to_string())
            .collect();
        let mut more = vec![];
        let folder = match p["cwd"].as_str().filter(|c| !c.trim().is_empty()) {
            None => root.to_path_buf(),
            Some(cwd) => {
                more.extend(runs_in(root, cwd));
                match find(root, root, cwd) {
                    Place::Inside(_, real) | Place::Outside(real) => real,
                    Place::Unknown => return None,
                }
            }
        };
        let title = if args.is_empty() {
            first.to_string()
        } else {
            joined(first, &args)
        };
        // Never reduce an explicit shell to its last argument. That can be a file,
        // and even a command string can run with a different profile or startup flags.
        if let Some(shell) = explicit_shell(first) {
            more.push(shell);
        } else if cfg!(windows) {
            more.insert(0, POWERSHELL.into());
        }
        let how = match resolve(first) {
            Some(mut program) => {
                program.args.extend(args);
                How::Program(program)
            }
            // A word that isn't a program, such as `dir`, or a whole line.
            None => {
                if !args.is_empty() {
                    more.push("The program was not found. A shell will read the arguments.".into());
                }
                How::Line(title.clone())
            }
        };
        let env: Vec<(String, String)> = p["env"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|e| (text(&e["name"]).to_string(), text(&e["value"]).to_string()))
            .filter(|(n, v)| !n.is_empty() && !n.contains(['=', '\0']) && !v.contains('\0'))
            .collect();
        more.extend(env.iter().map(|(n, _)| format!("Sets {n} (value hidden).")));
        let limit = p["outputByteLimit"].as_u64().map_or(KEPT, |n| n as usize);
        Some(Wish {
            title,
            more,
            folder,
            how,
            env,
            limit,
        })
    }

    fn command(&self) -> Option<Command> {
        let mut c = match &self.how {
            How::Program(p) => {
                let mut c = command(&p.exe);
                c.args(&p.args);
                c
            }
            How::Line(line) if cfg!(windows) => {
                let script = format!(
                    "[Console]::OutputEncoding = [Text.Encoding]::UTF8\n$ProgressPreference = 'SilentlyContinue'\n{line}\n\
                     $fine = $?\nif ($LASTEXITCODE) {{ exit $LASTEXITCODE }}\nif (-not $fine) {{ exit 1 }}"
                );
                let bytes: Vec<u8> = script.encode_utf16().flat_map(u16::to_le_bytes).collect();
                let mut c = command(powershell()?);
                c.args([
                    "-NoLogo",
                    "-NoProfile",
                    "-NonInteractive",
                    "-OutputFormat",
                    "Text",
                    "-EncodedCommand",
                ]);
                c.arg(crate::chat::base64(&bytes));
                c
            }
            How::Line(line) => {
                let mut c = command("sh");
                c.arg("-c").arg(line);
                c
            }
        };
        c.envs(self.env.iter().map(|(k, v)| (k, v)))
            .current_dir(&self.folder);
        c.stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        Some(c)
    }
}

/// One that runs, or ran. Dropping it ends the command with everything it started.
pub struct Term {
    /// The tool call that it's part of.
    pub tool: String,
    out: Vec<u8>,
    cut: bool,
    limit: usize,
    /// Some: it ended.
    pub code: Option<Option<i32>>,
    /// Requests of the agent that wait for the end.
    pub waits: Vec<Value>,
    stop: Option<oneshot::Sender<()>>,
    /// Everything that it started, also after its command is done.
    pub job: Arc<Job>,
}

impl Term {
    pub fn start(
        id: &str,
        tool: String,
        wish: &Wish,
        root: &Path,
        guard: &[(String, String)],
        to: UnboundedSender<Heard>,
    ) -> Result<Term, String> {
        let mut c = wish
            .command()
            .ok_or("There is no PowerShell on this computer.")?;
        // Last, so that the agent's own settings can't undo them.
        c.envs(guard.iter().map(|(k, v)| (k, v)));
        let mut child = c.spawn().map_err(|e| e.to_string())?;
        let job = Arc::new(Job::new(&child).map_err(|e| e.to_string())?.runs_for(root));
        let (its, number) = (job.clone(), child.id().unwrap_or(0));
        let (stop, stopped) = oneshot::channel::<()>();
        let readers = [
            child
                .stdout
                .take()
                .map(|o| tokio::spawn(listen(o, id.into(), to.clone()))),
            child
                .stderr
                .take()
                .map(|o| tokio::spawn(listen(o, id.into(), to.clone()))),
        ];
        let id = id.to_string();
        tokio::spawn(async move {
            let code = tokio::select! {
                // What it started can still go on, until the turn is over.
                ended = child.wait() => ended.ok().and_then(|s| s.code()),
                _ = stopped => {
                    if its.spared().contains(&number) {
                        // It goes on after its turn, and what it says is still read. Whoever has it now can end it.
                        drop(its);
                        let _ = child.wait().await;
                    } else {
                        its.end();
                        let _ = child.start_kill();
                    }
                    None
                }
            };
            for reader in readers.into_iter().flatten() {
                let _ = tokio::time::timeout(Duration::from_secs(1), reader).await;
            }
            let _ = to.send(Heard::Ended(id, code));
        });
        Ok(Term {
            tool,
            out: vec![],
            cut: false,
            limit: wish.limit,
            code: None,
            waits: vec![],
            stop: Some(stop),
            job,
        })
    }

    pub fn add(&mut self, bytes: &[u8]) {
        self.out.extend_from_slice(bytes);
        if self.out.len() > self.limit {
            self.cut = true;
            let mut from = self.out.len() - self.limit;
            // Not in the middle of a letter.
            while from < self.out.len() && self.out[from] & 0xc0 == 0x80 {
                from += 1;
            }
            self.out.drain(..from);
        }
    }

    pub fn output(&self) -> (String, bool) {
        (String::from_utf8_lossy(&self.out).into_owned(), self.cut)
    }

    pub fn kill(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
    }
}

async fn listen(mut from: impl AsyncRead + Unpin, id: String, to: UnboundedSender<Heard>) {
    let mut part = [0; 8192];
    while let Ok(n @ 1..) = from.read(&mut part).await {
        // It goes on reading when nobody listens anymore: a server that can't write its log stops working.
        let _ = to.send(Heard::Text(id.clone(), part[..n].to_vec()));
    }
}
