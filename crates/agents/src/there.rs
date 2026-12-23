//! An agent that works somewhere else: on another computer of the user, in WSL, or in the cloud of its maker. How to get
//! to a computer is in `crates/computer/src/reach.rs`. What Savrion knows of files and links only counts here, so nothing
//! of an agent there is ever looked up on this computer: its steps have no `file`, and a path is judged by its name.

use crate::job::{Job, command};
use crate::*;
use computer::reach::{self, Says};
pub use computer::reach::{Address, Way, Why, is_linux_name};
use serde_json::Value;
use std::path::Path;
use std::process::Stdio;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, ChildStdout};
use tokio::sync::mpsc::unbounded_channel;
use tokio::time::timeout;

/// How long it may take to get there and find the agent. A jump over another computer, or a Linux that has to wake up,
/// takes a while.
const PATIENCE: Duration = Duration::from_secs(90);
/// The most that is read of what comes before our own line, and of an answer to a question of ours.
const MOST: usize = 1 << 20;

#[derive(Debug, Clone, PartialEq)]
pub struct There {
    pub way: Way,
    /// What the user calls that computer.
    pub name: String,
    /// The whole path of the folder there.
    pub folder: String,
    /// Tests put a made-up `ssh` here. None: the one of this computer.
    pub program: Option<PathBuf>,
}

/// Where an agent works that doesn't work on this computer.
#[derive(Debug, Clone, PartialEq)]
pub enum Spot {
    There(There),
    /// In the cloud of its maker, with the repository on GitHub that this folder of this computer comes from.
    Cloud {
        folder: Option<PathBuf>,
    },
}

/// Must be called inside a Tokio runtime, like `start`.
pub async fn start_at(kind: AgentKind, how: Start, spot: Spot) -> Result<Session, Problem> {
    crate::ready().await;
    match (kind, spot) {
        (AgentKind::Claude, Spot::There(there)) => crate::claude::there::start(how, &there).await,
        (AgentKind::Codex, spot) => crate::codex_exec::start(how, spot),
        (_, Spot::There(there)) => Err(other(
            &format!(
                "This agent can't work on {} yet. Claude Code and Codex can.",
                there.name
            ),
            None,
        )),
        (_, Spot::Cloud { .. }) => Err(other(
            "Savrion can't start this agent in the cloud. It can with Codex.",
            None,
        )),
    }
}

pub(crate) fn other(text: &str, detail: Option<String>) -> Problem {
    problem(ProblemKind::Other, text, detail)
}

/// Why it can't get to `name`, in words that say what to do.
pub fn words(name: &str, why: Why) -> String {
    match why {
        Why::NewKey => format!(
            "This computer doesn't know {name} yet. Connect to it once in a terminal, compare the key it shows with the \
             key of that computer, and then check again."
        ),
        Why::OtherKey => format!(
            "{name} has another key than before. That happens when it was installed again, but also when something sits \
             in between. Savrion doesn't connect until you looked at it in a terminal."
        ),
        Why::WantsKey => format!(
            "{name} asks for a key or a password that ssh can't give by itself. Set up a key for it, or add your key to \
             ssh-agent, and then check again. Savrion never asks for it."
        ),
        Why::NoName => format!(
            "There is no computer with the address of {name}. Look at the address in Settings, Agents and models, Other computers."
        ),
        Why::NoAnswer => {
            format!("{name} doesn't answer. It can be off, asleep or on another network.")
        }
        Why::HungUp => format!("{name} ended the connection. Try it again in a moment."),
        Why::NoShell => format!(
            "{name} seems to run Windows. Savrion can work there through WSL on that computer, or on Linux and Mac."
        ),
        Why::Unknown => format!("Savrion can't connect to {name}."),
    }
}

fn unreachable(name: &str, complaint: String) -> (Why, Problem) {
    let why = reach::why(&complaint);
    let detail = Some(complaint).filter(|c| !c.is_empty());
    (why, other(&words(name, why), detail))
}

fn too_long() -> Problem {
    other(
        "The name of the folder or the model has a line end in it, and that can't go to another computer.",
        None,
    )
}

/// A connection with an agent at its end.
pub(crate) struct Line {
    pub child: Child,
    pub job: Arc<Job>,
    pub stdin: ChildStdin,
    pub out: BufReader<ChildStdout>,
    /// The last part of what it complained about.
    pub errors: tokio::task::JoinHandle<String>,
    /// The home folder there.
    pub home: String,
}

fn dial(way: &Way, name: &str, program: Option<&Path>) -> Result<Line, (Why, Problem)> {
    let cannot = |text: String, e: Option<String>| (Why::Unknown, other(&text, e));
    let program = program.map(Path::to_path_buf).or_else(|| way.program()).ok_or_else(|| {
        cannot(
            match way {
                Way::Ssh(_) => "This computer has no ssh program. On Windows you add it in Settings, Optional features, \
                                as OpenSSH Client."
                    .into(),
                Way::Wsl(_) => "WSL isn't installed on this computer.".into(),
            },
            None,
        )
    })?;
    let mut c = command(program);
    c.args(way.args())
        // A window that asks for a password would come from `ssh`, and nobody expects one from Savrion.
        .env("SSH_ASKPASS_REQUIRE", "never")
        .env_remove("SSH_ASKPASS")
        .env("WSL_UTF8", "1")
        .current_dir(std::env::temp_dir())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let failed = |e: std::io::Error| {
        cannot(
            format!("Savrion can't connect to {name}."),
            Some(e.to_string()),
        )
    };
    let mut child = c.spawn().map_err(failed)?;
    crate::leftovers::agent(&child);
    let job = Arc::new(Job::new(&child).map_err(failed)?);
    let pipes = (child.stdin.take(), child.stdout.take(), child.stderr.take());
    let (Some(stdin), Some(stdout), Some(mut stderr)) = pipes else {
        return Err(failed(std::io::Error::other("no pipes")));
    };
    let errors = tokio::spawn(async move {
        let (mut all, mut part) = (vec![], [0; 4096]);
        while let Ok(n @ 1..) = stderr.read(&mut part).await {
            all.extend_from_slice(&part[..n]);
            all.drain(..all.len().saturating_sub(4096));
        }
        String::from_utf8_lossy(&all).trim().to_string()
    });
    Ok(Line {
        child,
        job,
        stdin,
        out: BufReader::new(stdout),
        errors,
        home: String::new(),
    })
}

/// Our own first line, after whatever the shell of the sign-in printed. None: it ended without one.
async fn first(out: &mut BufReader<ChildStdout>) -> Option<Says> {
    let mut read = 0;
    while read < MOST {
        let mut line = vec![];
        let n = (&mut *out)
            .take((MOST - read) as u64)
            .read_until(b'\n', &mut line)
            .await
            .ok()?;
        if n == 0 {
            return None;
        }
        read += n;
        if let Some(says) = reach::says(String::from_utf8_lossy(&line).trim_end()) {
            return Some(says);
        }
    }
    None
}

async fn complaint(mut line: Line) -> String {
    // It can keep its pipes open after it said why.
    let _ = timeout(Duration::from_secs(2), line.child.wait()).await;
    line.job.end();
    timeout(Duration::from_secs(1), line.errors)
        .await
        .ok()
        .and_then(Result::ok)
        .unwrap_or_default()
}

/// Gets there and gives `said` to the other side, a line of `reach`. The agent has begun when this is done.
pub(crate) async fn open(there: &There, agent: &str, said: String) -> Result<Line, Problem> {
    let name = &there.name;
    let mut line = dial(&there.way, name, there.program.as_deref()).map_err(|(_, p)| p)?;
    let wrote = line
        .stdin
        .write_all(format!("{said}\n").as_bytes())
        .await
        .is_ok()
        && line.stdin.flush().await.is_ok();
    let says = match timeout(PATIENCE, first(&mut line.out)).await {
        Ok(says) => says.filter(|_| wrote),
        Err(_) => {
            line.job.end();
            return Err(other(
                &words(name, Why::NoAnswer),
                Some("It took too long.".into()),
            ));
        }
    };
    match says {
        Some(Says::Go(home)) => {
            line.home = home;
            Ok(line)
        }
        Some(Says::NoProgram) => {
            line.job.end();
            Err(other(
                &format!(
                    "{agent} isn't installed on {name}, or can't be found there. Install it on that computer and sign in \
                     to it there."
                ),
                None,
            ))
        }
        Some(Says::NoFolder) => {
            line.job.end();
            Err(other(
                &format!("This folder isn't on {name}, or you may not open it there."),
                Some(there.folder.clone()),
            ))
        }
        None => Err(unreachable(name, complaint(line).await).1),
    }
}

/// Asks the other side something short. The answer comes without our own line.
async fn ask(
    way: &Way,
    name: &str,
    program: Option<&Path>,
    said: String,
) -> Result<(String, String), (Why, Problem)> {
    let mut line = dial(way, name, program)?;
    let _ = line.stdin.write_all(format!("{said}\n").as_bytes()).await;
    let _ = line.stdin.flush().await;
    let work = async {
        let says = first(&mut line.out).await?;
        let mut all = vec![];
        (&mut line.out)
            .take(MOST as u64)
            .read_to_end(&mut all)
            .await
            .ok()?;
        Some((says, String::from_utf8_lossy(&all).into_owned()))
    };
    match timeout(PATIENCE, work).await {
        Ok(Some((Says::Go(home), rest))) => {
            line.job.end();
            Ok((home, rest))
        }
        Ok(Some(_)) => {
            line.job.end();
            Err((
                Why::Unknown,
                other(
                    &format!("This folder isn't on {name}, or you may not open it there."),
                    None,
                ),
            ))
        }
        Ok(None) => Err(unreachable(name, complaint(line).await)),
        Err(_) => {
            line.job.end();
            Err((
                Why::NoAnswer,
                other(
                    &words(name, Why::NoAnswer),
                    Some("It took too long.".into()),
                ),
            ))
        }
    }
}

/// What is there.
#[derive(Debug, Clone, PartialEq)]
pub struct Seen {
    /// As `uname` says it, such as `Linux` or `Darwin`.
    pub system: String,
    pub home: String,
    /// The agents, with their versions.
    pub agents: Vec<(AgentKind, String)>,
}

/// Looks if it can be reached and which agents it has. No conversation starts.
pub async fn look(way: &Way, name: &str, program: Option<&Path>) -> Result<Seen, (Why, Problem)> {
    let line = reach::look(&["claude", "codex"]).ok_or_else(|| (Why::Unknown, too_long()))?;
    let (home, rest) = ask(way, name, program, line).await?;
    let (system, all) = reach::seen(&rest);
    let one = |(program, said): (String, String)| {
        let kind = match program.as_str() {
            "claude" => AgentKind::Claude,
            "codex" => AgentKind::Codex,
            _ => return None,
        };
        // `2.1.350 (Claude Code)` and `codex-cli 0.179.0`.
        let version = said
            .split_whitespace()
            .find(|w| w.starts_with(|c: char| c.is_ascii_digit()));
        Some((kind, version.unwrap_or_default().to_string()))
    };
    Ok(Seen {
        system,
        home,
        agents: all.into_iter().filter_map(one).collect(),
    })
}

/// The whole path of a folder there, and the folders in it. Empty: the home folder.
pub async fn folders(
    way: &Way,
    name: &str,
    program: Option<&Path>,
    folder: &str,
) -> Result<(String, Vec<String>), Problem> {
    let line = reach::list(folder).ok_or_else(too_long)?;
    let (_, rest) = ask(way, name, program, line).await.map_err(|(_, p)| p)?;
    reach::folders(&rest)
        .ok_or_else(|| other(&format!("Savrion can't read the folders on {name}."), None))
}

/// The Linuxes of WSL 2 on this computer. Empty on anything but Windows, and without WSL.
pub async fn linuxes(program: Option<&Path>) -> Vec<String> {
    let Some(program) = program
        .map(Path::to_path_buf)
        .or_else(|| Way::Wsl(String::new()).program())
    else {
        return vec![];
    };
    let mut c = command(program);
    c.args(["--list", "--verbose"])
        .env("WSL_UTF8", "1")
        .stdin(Stdio::null())
        .stderr(Stdio::null());
    match timeout(Duration::from_secs(10), c.output()).await {
        Ok(Ok(out)) if out.status.success() => reach::linuxes(&reach::as_text(&out.stdout)),
        _ => vec![],
    }
}

/// The line that starts an agent there.
pub(crate) fn starts(
    there: &There,
    env: &[(&str, &str)],
    program: &str,
    args: &[String],
) -> Result<String, Problem> {
    reach::run(&there.folder, env, program, args).ok_or_else(too_long)
}

/// What a file is there, by its name alone: a link that leads somewhere else can't be seen from here. `cwd`: where the
/// agent is.
pub(crate) fn place(folder: &str, cwd: &str, path: &str) -> Place {
    if path.is_empty() || path.starts_with('~') || path.contains(|c: char| c.is_control()) {
        return Place::Unknown;
    }
    let whole = if path.starts_with('/') {
        path.to_string()
    } else {
        format!("{cwd}/{path}")
    };
    if !whole.starts_with('/') {
        return Place::Unknown;
    }
    let mut clean: Vec<&str> = vec![];
    for part in whole.split('/') {
        match part {
            "" | "." => {}
            ".." => drop(clean.pop()),
            part => clean.push(part),
        }
    }
    let top: Vec<&str> = folder.split('/').filter(|p| !p.is_empty()).collect();
    match clean.strip_prefix(top.as_slice()) {
        // The disk of a Mac can take `.GIT` for `.git`.
        Some(rest) if rest.iter().any(|p| p.eq_ignore_ascii_case(".git")) => Place::Git,
        Some(_) => Place::Inside,
        None => Place::Outside,
    }
}

/// A step of Claude there. Like `step::translate`, but nothing of it is looked up here, so it has no `file`.
pub(crate) fn step(id: Id, name: &str, input: &Value, folder: &str, cwd: &Path) -> (Step, Place) {
    // Without a folder of this computer it opens nothing, and says of every path that it can't tell.
    let nowhere = Path::new("");
    let (mut step, _) = crate::step::translate(id, name, input, nowhere, nowhere);
    let cwd = cwd.to_string_lossy();
    let cwd = if cwd.starts_with('/') { &*cwd } else { folder };
    let text = |key: &str| input[key].as_str().unwrap_or_default();
    let leads = |t: &str| t.starts_with(['/', '~']) || t.split('/').any(|p| p == "..");
    let found = match name {
        "Read" | "Edit" | "Write" => place(folder, cwd, text("file_path")),
        "NotebookEdit" => place(folder, cwd, text("notebook_path")),
        "Glob" | "Grep" if leads(text("glob")) || name == "Glob" && leads(text("pattern")) => {
            Place::Unknown
        }
        "Glob" | "Grep" => place(
            folder,
            cwd,
            if text("path").is_empty() {
                "."
            } else {
                text("path")
            },
        ),
        "Bash" => {
            if cwd.trim_end_matches('/') != folder.trim_end_matches('/') {
                step.more.push(format!("Runs in {cwd}."));
            }
            Place::Unknown
        }
        _ => Place::Unknown,
    };
    if matches!(name, "Read" | "Edit" | "Write") {
        let short = step
            .title
            .strip_prefix(folder.trim_end_matches('/'))
            .and_then(|t| t.strip_prefix('/'));
        if let Some(short) = short.map(String::from) {
            step.title = short;
        }
    }
    step.file = None;
    (step, found)
}

/// The text of a file that goes along inside the message. None: it's something else, or too large.
pub(crate) fn as_words(file: &Path) -> Option<String> {
    const LARGE: u64 = 200 * 1024;
    let name = named(file);
    let small = std::fs::metadata(file).is_ok_and(|m| m.is_file() && m.len() <= LARGE);
    let text = small
        .then(|| std::fs::read_to_string(file).ok())
        .flatten()
        .filter(|t| !t.contains('\0'))?;
    Some(format!("The user added the file {name}:\n\n{text}"))
}

/// Only its name: where it is on this computer means nothing there, and is nobody's business.
pub(crate) fn named(file: &Path) -> String {
    file.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

pub(crate) fn stays(file: &Path) -> String {
    format!(
        "The user added {}, but it's on another computer and couldn't be sent. You can't open it. Tell the user when you \
         need it.",
        named(file)
    )
}

/// Passes on what an agent there says. Its limits, skills and tool servers are those of that computer, so they don't take
/// the place of what is here. And when it stops, the words say where.
pub(crate) fn pass_on(
    mut from: tokio::sync::mpsc::UnboundedReceiver<Out>,
    name: String,
    agent: &'static str,
) -> tokio::sync::mpsc::UnboundedReceiver<Out> {
    let (to, rx) = unbounded_channel();
    tokio::spawn(async move {
        while let Some(out) = from.recv().await {
            let out = match out {
                Out::Skills { .. } | Out::Servers { .. } => continue,
                Out::Body {
                    body: Body::PlanLimit { .. },
                    ..
                } => continue,
                Out::Body {
                    helper,
                    body: Body::TurnFailed { problem },
                } => Out::Body {
                    helper,
                    body: Body::TurnFailed {
                        problem: over_there(problem, &name, agent),
                    },
                },
                Out::Gone { problem } => Out::Gone {
                    problem: problem.map(|p| over_there(p, &name, agent)),
                },
                out => out,
            };
            if to.send(out).is_err() {
                return;
            }
        }
    });
    rx
}

fn over_there(p: Problem, name: &str, agent: &str) -> Problem {
    match p.kind {
        // Not the kind itself: then the window would offer to sign in here.
        ProblemKind::SignedOut => other(
            &format!(
                "{agent} isn't signed in on {name}. Sign in to it on that computer, and then go on here."
            ),
            p.detail,
        ),
        // Not that kind either: then the window would offer the limits and saved resets of the account here.
        ProblemKind::PlanLimit => other(
            &format!(
                "The limit of the account on {name} is reached for now. Try again when it starts again."
            ),
            p.detail,
        ),
        ProblemKind::AgentCrashed => {
            let why = reach::why(p.detail.as_deref().unwrap_or_default());
            let text = match why {
                Why::HungUp | Why::NoAnswer => format!(
                    "The connection with {agent} on {name} was lost. What ran there may have gone on for a while. Look what \
                     changed there before you go on."
                ),
                Why::Unknown => format!(
                    "{agent} on {name} stopped by itself, or the connection was lost. Look what changed there before you go \
                     on."
                ),
                why => words(name, why),
            };
            other(&text, p.detail)
        }
        _ => p,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_path_there_is_judged_by_its_name() {
        let judge = |path: &str| place("/home/me/work", "/home/me/work/src", path);
        for (path, there) in [
            ("a.rs", Place::Inside),
            ("../b", Place::Inside),
            ("/home/me/work", Place::Inside),
            ("/home/me/work/x y", Place::Inside),
            ("../../other", Place::Outside),
            ("/home/me/workshop", Place::Outside),
            ("/home/me/work/../.bashrc", Place::Outside),
            ("/etc/passwd", Place::Outside),
            ("../.git/hooks/x", Place::Git),
            ("../.GIT/config", Place::Git),
            ("~/x", Place::Unknown),
            ("", Place::Unknown),
            ("a\nb", Place::Unknown),
        ] {
            assert_eq!(judge(path), there, "{path}");
        }
        assert_eq!(place("/work", "C:\\Users", "a"), Place::Unknown);
    }

    /// The same path can be on this computer too. Nothing here may be read, moved or changed for it.
    #[test]
    fn a_step_there_never_names_a_file_here() {
        let dir = tempfile::tempdir().unwrap();
        let mine = dir.path().join("secret.txt");
        std::fs::write(&mine, "only mine").unwrap();
        let path = mine.to_string_lossy();
        for (name, input) in [
            ("Read", json!({ "file_path": path })),
            ("Write", json!({ "file_path": path, "content": "new" })),
            (
                "Edit",
                json!({ "file_path": path, "old_string": "a", "new_string": "b" }),
            ),
        ] {
            let (step, _) = step(
                "1".into(),
                name,
                &input,
                &dir.path().to_string_lossy(),
                Path::new(""),
            );
            assert_eq!(step.file, None);
            assert!(!format!("{step:?}").contains("only mine"), "{name}");
        }
    }

    #[test]
    fn a_step_there_says_what_it_does_and_where() {
        let at = Path::new("/home/me/work");
        let (read, place) = step(
            "1".into(),
            "Read",
            &json!({ "file_path": "/home/me/work/a.rs" }),
            "/home/me/work",
            at,
        );
        assert_eq!((read.title.as_str(), place), ("a.rs", Place::Inside));
        let (run, place) = step(
            "1".into(),
            "Bash",
            &json!({ "command": "ls" }),
            "/home/me/work",
            Path::new("/tmp"),
        );
        assert_eq!((run.title.as_str(), place), ("ls", Place::Unknown));
        assert!(run.more.contains(&"Runs in /tmp.".to_string()));
        let (_, place) = step(
            "1".into(),
            "Glob",
            &json!({ "pattern": "../**/*.pem" }),
            "/home/me/work",
            at,
        );
        assert_eq!(place, Place::Unknown);
    }

    #[test]
    fn a_problem_there_says_where_and_offers_nothing_here() {
        let signed_out = over_there(
            problem(ProblemKind::SignedOut, "x", None),
            "Studio",
            "Claude Code",
        );
        assert!(signed_out.kind == ProblemKind::Other && signed_out.text.contains("on Studio"));
        let full = over_there(
            problem(ProblemKind::PlanLimit, "x", None),
            "Studio",
            "Codex",
        );
        assert!(full.kind == ProblemKind::Other && full.text.contains("on Studio"));
        let lost = problem(
            ProblemKind::AgentCrashed,
            "x",
            Some("Timeout, server studio not responding.".into()),
        );
        assert!(
            over_there(lost, "Studio", "Claude Code")
                .text
                .starts_with("The connection with Claude Code on Studio was lost")
        );
    }
}
