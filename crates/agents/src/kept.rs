//! What goes on after a turn: a program that an agent started and that somebody can use, such as a website.
//!
//! The rule: it listens on a port of this computer, or it has a window on the screen. Everything else that an agent left
//! running ends with the turn, so that the files are still when they are counted.
//! - Windows hands out the ports from 49152 on by itself. A tool that nobody asked about, such as a build helper, often has
//!   one. Such a port only counts when the agent named it, in a command or in what it said.
//! - What was started by a command that then ran out of its time ends, also when it listens: nobody meant that to go on.
//! - The agent named a local address where nobody listens yet. Then what it left running gets [`PATIENCE`] to get there.
//!
//! It stays in the job of its agent and gets a job of its own inside that. So the agent can end and this goes on, but when
//! Savrion ends or crashes, Windows ends all of it.

use crate::job::Job;
use protocol::{Body, StepKind};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::{Error, Result};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncRead, AsyncReadExt};

/// How long a program gets to open the address that the agent named.
pub const PATIENCE: Duration = Duration::from_secs(20);
/// From here on Windows hands out the ports itself.
const HANDED_OUT: u16 = 49152;
/// How much of what it says is kept.
const SAID: usize = 8 * 1024;

/// How to start it once more, exactly as it was started.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Run {
    pub exe: PathBuf,
    /// Its whole command line, with its own name in front.
    pub line: String,
    pub folder: PathBuf,
    /// What its command set itself, such as `PORT`.
    pub env: Vec<(String, String)>,
}

/// What somebody can use.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Serves {
    pub ports: Vec<u16>,
    /// What stands above its window.
    pub window: Option<String>,
}

impl Serves {
    pub fn nothing(&self) -> bool {
        self.ports.is_empty() && self.window.is_none()
    }
}

/// A program that goes on, with everything it started. Dropping it ends all of it.
pub struct Kept {
    own: Job,
    /// Those that Windows didn't let into `own`.
    loose: Vec<u32>,
    /// The job of the agent. It may not close before this.
    within: Option<Arc<Job>>,
    /// Ports from [`HANDED_OUT`] on that count too.
    named: Vec<u16>,
    /// Where it has to listen: addresses that the agent named, or where it listened before.
    pub expects: Vec<u16>,
    pub run: Option<Run>,
    /// When its first program began, in 100 ns since 1601.
    pub began: u64,
    /// How its first program was started.
    by: String,
    said: Arc<Mutex<Vec<u8>>>,
}

impl std::fmt::Debug for Kept {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "Kept({:?}, {:?})", self.serves(), self.run)
    }
}

impl PartialEq for Kept {
    fn eq(&self, other: &Kept) -> bool {
        std::ptr::eq(self, other)
    }
}

impl Kept {
    /// This command of the agent started it. A shell puts marks around a command, so only letters and numbers count.
    pub(crate) fn is_of(&self, command: &str) -> bool {
        let bare = |t: &str| -> String { t.chars().filter(|c| c.is_alphanumeric()).collect() };
        let command = bare(command);
        let own = self
            .run
            .as_ref()
            .map(|r| bare(&r.short()))
            .unwrap_or_default();
        !command.is_empty() && bare(&self.by).contains(&command)
            || !own.is_empty() && command.contains(&own)
    }

    pub fn programs(&self) -> Vec<u32> {
        let mut all = self.own.programs();
        if let Some(within) = self.within.as_ref().filter(|_| !self.loose.is_empty()) {
            let there = within.programs();
            all.extend(self.loose.iter().filter(|id| there.contains(id)));
        }
        all
    }

    /// What it serves at this moment.
    pub fn serves(&self) -> Serves {
        let ids = self.programs();
        if ids.is_empty() {
            return Serves::default();
        }
        serves(&ids, &self.named, &self.expects, &sys::listeners())
    }

    /// Ends all of it, and waits until it's gone.
    pub fn end(&self) {
        self.own.end();
        if let Some(within) = self.within.as_ref().filter(|_| !self.loose.is_empty()) {
            within.end_these(&self.loose);
        }
        let until = Instant::now() + Duration::from_secs(1);
        while !self.programs().is_empty() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// The last line it wrote, when Savrion started it.
    pub fn last_line(&self) -> Option<String> {
        let said = self.said.lock().unwrap_or_else(PoisonError::into_inner);
        let text = plain(&String::from_utf8_lossy(&said));
        let line = text
            .lines()
            .map(str::trim)
            .rfind(|l| l.chars().any(char::is_alphanumeric))?;
        Some(line.chars().take(300).collect())
    }

    /// Calls this once, as soon as the program that matters now has ended. It can have started another one for it.
    pub fn when_one_ends(&self, tell: impl FnOnce() + Send + 'static) {
        let (ids, ports) = (self.programs(), sys::listeners());
        let matters =
            |id: &&u32| ports.iter().any(|l| l.1 == **id) || sys::window(&[**id]).is_some();
        let one = ids.iter().find(matters).or(ids.first()).copied();
        let alive = one.and_then(crate::alive::Alive::of);
        let wait = move || {
            if let Some(alive) = alive {
                alive.wait();
            }
            tell();
        };
        // A small one: it only waits, and it ends with the program.
        let _ = std::thread::Builder::new()
            .stack_size(512 << 10)
            .spawn(wait);
    }

    /// While this lives, none of its programs goes on. So the files stay still for a moment.
    pub fn pause(&self) -> Paused {
        let ids = self.programs();
        ids.iter().for_each(|id| sys::hold(*id, true));
        Paused(ids)
    }
}

pub struct Paused(Vec<u32>);

impl Drop for Paused {
    fn drop(&mut self) {
        self.0.iter().for_each(|id| sys::hold(*id, false));
    }
}

fn serves(ids: &[u32], named: &[u16], expects: &[u16], listeners: &[(u16, u32)]) -> Serves {
    let counts = |(port, of): &&(u16, u32)| {
        let its = ids.contains(of) && (*port < HANDED_OUT || named.contains(port));
        // A server in PowerShell or .NET can leave the listening to Windows itself (http.sys). Then only its address says
        // whose it is.
        its || *of == sys::SYSTEM && expects.contains(port)
    };
    let mut ports: Vec<u16> = listeners.iter().filter(counts).map(|l| l.0).collect();
    ports.sort_unstable();
    ports.dedup();
    Serves {
        window: sys::window(ids),
        ports,
    }
}

/// If anything on this computer listens there.
pub fn listens(port: u16) -> bool {
    sys::listeners().iter().any(|l| l.0 == port)
}

// ---------- at the end of a turn

/// What the agent did in this turn, as far as it says which programs were meant to go on.
#[derive(Default)]
pub struct Seen(Mutex<Turn>);

#[derive(Default)]
struct Turn {
    ran: String,
    said: String,
    /// When each command began.
    open: HashMap<String, u64>,
    /// From when until when commands went on that ran out of their time.
    late: Vec<(u64, u64)>,
}

impl Seen {
    pub fn hear(&self, body: &Body) {
        let mut t = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        match body {
            Body::TurnStarted {} => *t = Turn::default(),
            Body::Agent { text, .. } => {
                t.said += text;
                t.said += "\n";
            }
            Body::StepStarted { step } if step.kind == StepKind::Command => {
                t.ran += &step.title;
                t.ran += "\n";
                t.open.insert(step.id.clone(), now());
            }
            Body::StepDone {
                step,
                ok,
                output,
                code,
                ..
            } => {
                let began = t.open.remove(&step.id);
                // Claude says it in words, Codex with the number that programs use for it.
                let said = output
                    .as_ref()
                    .is_some_and(|o| o.to_lowercase().contains("timed out"));
                if let (Some(began), false, true) = (began, *ok, said || *code == Some(124)) {
                    t.late.push((began, now()));
                }
            }
            _ => {}
        }
    }

    /// Takes out of the job what goes on. From here on `Job::end` and `Job::end_others` leave it alone.
    pub fn go_on(&self, job: &Arc<Job>, keep: &[u32]) -> Vec<Arc<Kept>> {
        let spared = job.spared();
        let left = || -> Vec<u32> {
            let all = job.programs().into_iter();
            all.filter(|id| !keep.contains(id) && !spared.contains(id))
                .collect()
        };
        let mine = left();
        if mine.is_empty() {
            return vec![];
        }
        let t = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let told = format!("{}{}", t.ran, t.said);
        let (listeners, all) = (sys::listeners(), sys::all());
        let free = |port: &u16| {
            !listeners
                .iter()
                .any(|(p, of)| p == port && *of != sys::SYSTEM)
        };
        let expects: Vec<u16> = addresses(&told).into_iter().filter(free).collect();
        let mut groups: Vec<(u32, Vec<u32>)> = vec![];
        for id in &mine {
            let top = top(*id, &mine, &all);
            match groups.iter_mut().find(|g| g.0 == top) {
                Some(g) => g.1.push(*id),
                None => groups.push((top, vec![*id])),
            }
        }
        let mut kept = vec![];
        for (top, ids) in groups {
            let began = all.get(&top).map_or(0, |p| p.began);
            if t.late
                .iter()
                .any(|(from, to)| (*from..=*to).contains(&began))
            {
                continue;
            }
            let mut named = numbers(&told);
            named.extend(
                ids.iter()
                    .filter_map(|id| sys::line(*id))
                    .flat_map(|l| numbers(&l)),
            );
            let mut now = serves(&ids, &named, &[], &listeners);
            if now.nothing() {
                // Windows listens there for somebody, and this can be the one.
                let system = |p: &&u16| listeners.contains(&(**p, sys::SYSTEM));
                now.ports.extend(expects.iter().filter(system));
            }
            let waits: Vec<u16> = expects
                .iter()
                .copied()
                .filter(|p| !now.ports.contains(p))
                .collect();
            if now.nothing() && waits.is_empty() {
                continue;
            }
            let counts = |id: &&u32| {
                let listens = |l: &&(u16, u32)| l.1 == **id && now.ports.contains(&l.0);
                listeners.iter().find(listens).is_some() || sys::window(&[**id]).is_some()
            };
            let run = recipe(ids.iter().find(counts).copied(), top, &ids, &all, &t.ran);
            let Ok(own) = Job::empty() else { continue };
            let (mut seen, mut loose): (Vec<u32>, Vec<u32>) = (vec![], vec![]);
            // It can start another one while we do this. Once its parent is in, a new one is too.
            for _ in 0..5 {
                let (mine, all) = (left(), sys::all());
                let its = |id: &u32| ids.contains(id) || self::top(*id, &mine, &all) == top;
                let new: Vec<u32> = mine
                    .iter()
                    .copied()
                    .filter(|id| !seen.contains(id) && its(id))
                    .collect();
                if new.is_empty() {
                    break;
                }
                for id in new {
                    seen.push(id);
                    if own.add(id).is_err() && !own.programs().contains(&id) {
                        loose.push(id);
                    }
                }
            }
            let expects = if now.ports.is_empty() {
                waits
            } else {
                now.ports
            };
            let within = Some(job.clone());
            let new = Arc::new(Kept {
                own,
                loose,
                within,
                named,
                expects,
                run,
                began,
                by: sys::line(top).unwrap_or_default(),
                said: Arc::default(),
            });
            job.spare(&new);
            kept.push(new);
        }
        kept
    }
}

/// The first of these that this one comes from.
fn top(id: u32, of: &[u32], all: &HashMap<u32, sys::Program>) -> u32 {
    let mut at = id;
    for _ in 0..64 {
        let Some(me) = all.get(&at) else { break };
        // Windows uses numbers again. A real parent is older than its child.
        let older = all.get(&me.parent).is_some_and(|p| p.began <= me.began);
        if !older || !of.contains(&me.parent) {
            break;
        }
        at = me.parent;
    }
    at
}

const SHELLS: [&str; 10] = [
    "cmd",
    "powershell",
    "pwsh",
    "bash",
    "sh",
    "zsh",
    "conhost",
    "openconsole",
    "env",
    "nohup",
];

/// The program to start again: the first on the way to the one that serves that isn't a shell. A shell can have done other
/// things first, and those may not happen twice.
fn recipe(
    serving: Option<u32>,
    top: u32,
    ids: &[u32],
    all: &HashMap<u32, sys::Program>,
    ran: &str,
) -> Option<Run> {
    let shell = |id: &u32| {
        all.get(id).is_none_or(|p| {
            let name = p.name.to_lowercase();
            SHELLS.contains(&name.trim_end_matches(".exe"))
        })
    };
    let one = match serving {
        None => {
            let began = |id: &u32| all.get(id).map(|p| p.began);
            ids.iter()
                .copied()
                .filter(|id| !shell(id))
                .min_by_key(began)?
        }
        Some(serving) => {
            let mut way = vec![serving];
            while let Some(p) = way
                .last()
                .filter(|id| **id != top)
                .and_then(|id| all.get(id))
            {
                if way.contains(&p.parent) {
                    break;
                }
                way.push(p.parent);
            }
            way.iter()
                .rev()
                .copied()
                .find(|id| !shell(id))
                .unwrap_or(serving)
        }
    };
    let mut run = sys::recipe(one)?;
    let set = names_set(ran);
    run.env.retain(|(name, value)| {
        let wanted = set.iter().any(|s| s.eq_ignore_ascii_case(name));
        wanted && std::env::var(name).as_ref() != Ok(value)
    });
    Some(run)
}

/// Names that a command gives a value, such as `PORT=3000` and `$env:PORT = 3000`.
fn names_set(ran: &str) -> Vec<String> {
    let plain = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let mut all = vec![];
    for (at, _) in ran.match_indices('=') {
        let before = ran[..at].trim_end();
        let name: String = before.chars().rev().take_while(|c| plain(*c)).collect();
        if !name.is_empty() && name.len() < 64 {
            all.push(name.chars().rev().collect());
        }
    }
    all
}

fn numbers(text: &str) -> Vec<u16> {
    let digits = text
        .split(|c: char| !c.is_ascii_digit())
        .filter(|n| (2..=5).contains(&n.len()));
    let mut all: Vec<u16> = digits.filter_map(|n| n.parse().ok()).collect();
    all.sort_unstable();
    all.dedup();
    all
}

/// The ports of this computer that a text names as an address, such as `http://localhost:5173/`, in their order.
pub fn addresses(text: &str) -> Vec<u16> {
    let low = text.to_ascii_lowercase();
    let mut all: Vec<(usize, u16)> = vec![];
    for host in ["localhost:", "127.0.0.1:", "0.0.0.0:", "[::1]:"] {
        for (at, _) in low.match_indices(host) {
            // Not `mylocalhost` or `10.0.0.0`.
            if low[..at].ends_with(|c: char| c.is_alphanumeric() || c == '.' || c == '-') {
                continue;
            }
            let digits: String = low[at + host.len()..]
                .chars()
                .take_while(char::is_ascii_digit)
                .collect();
            if let Ok(port @ 1..) = digits.parse::<u16>() {
                all.push((at, port));
            }
        }
    }
    all.sort_unstable();
    let mut ports = vec![];
    for (_, port) in all {
        if !ports.contains(&port) {
            ports.push(port);
        }
    }
    ports
}

/// As Windows counts: 100 ns since 1601.
pub(crate) fn now() -> u64 {
    let since = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    (since.as_nanos() / 100) as u64 + 116_444_736_000_000_000
}

/// Without the colours of a terminal.
fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\u{1b}' {
            out.push(if c == '\r' { '\n' } else { c });
            continue;
        }
        match chars.next() {
            Some('[') => while chars.next().is_some_and(|c| !('@'..='~').contains(&c)) {},
            Some(']') => while chars.next().is_some_and(|c| c != '\u{7}' && c != '\\') {},
            _ => {}
        }
    }
    out
}

// ---------- starting it again

/// Starts it as it was, without a window. `ports`: where it listened. `env`: what the commands of the task get. Must be
/// called inside a Tokio runtime.
pub fn start_again(
    run: &Run,
    ports: &[u16],
    top: &Path,
    env: &[(String, String)],
) -> Result<Arc<Kept>> {
    computer::refresh();
    let (name, rest) = first_word(&run.line);
    let make = |exe: &Path| {
        let mut c = crate::job::command(exe);
        #[cfg(windows)]
        c.raw_arg(rest);
        #[cfg(not(windows))]
        c.args(rest.split_whitespace());
        // A saved command must not override today's Git restrictions.
        c.envs(run.env.iter().map(|(k, v)| (k, v)))
            .envs(env.iter().map(|(k, v)| (k, v)))
            .current_dir(if run.folder.is_dir() {
                &run.folder
            } else {
                top
            })
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        c
    };
    // The Python of the Microsoft Store doesn't start by its own file, only by its name.
    let mut child = make(&run.exe).spawn().or_else(|e| match name.is_empty() {
        true => Err(e),
        false => make(Path::new(name)).spawn().map_err(|_| e),
    })?;
    let own = match Job::new(&child) {
        Ok(job) => job.runs_for(top),
        Err(e) => {
            let _ = child.start_kill();
            return Err(e);
        }
    };
    let said: Arc<Mutex<Vec<u8>>> = Arc::default();
    if let (Some(out), Some(err)) = (child.stdout.take(), child.stderr.take()) {
        tokio::spawn(listen(out, said.clone()));
        tokio::spawn(listen(err, said.clone()));
    }
    // Its job ends it, and not this.
    tokio::spawn(async move { child.wait().await });
    let mut named = numbers(&run.line);
    named.extend(ports);
    let (expects, run) = (ports.to_vec(), Some(run.clone()));
    Ok(Arc::new(Kept {
        own,
        loose: vec![],
        within: None,
        named,
        expects,
        run,
        began: now(),
        by: String::new(),
        said,
    }))
}

/// Reads all of it, also when nobody looks: a program that can't write anymore stops working.
async fn listen(mut from: impl AsyncRead + Unpin, to: Arc<Mutex<Vec<u8>>>) {
    let mut part = [0; 4096];
    while let Ok(n @ 1..) = from.read(&mut part).await {
        let mut said = to.lock().unwrap_or_else(PoisonError::into_inner);
        said.extend_from_slice(&part[..n]);
        let more = said.len().saturating_sub(SAID);
        said.drain(..more);
    }
}

/// Why it couldn't start, in words for the user.
pub fn cannot(e: &Error) -> String {
    match e.raw_os_error() {
        Some(2 | 3) => "The program that started it isn't there anymore.".into(),
        _ => e.to_string(),
    }
}

/// The name in front of a command line, and what comes after it.
fn first_word(line: &str) -> (&str, &str) {
    let line = line.trim_start();
    match line.strip_prefix('"') {
        Some(rest) => rest.split_once('"').unwrap_or((rest, "")),
        None => line.split_once(char::is_whitespace).unwrap_or((line, "")),
    }
}

impl Run {
    /// As a person would type it: `npm run dev`, and not where npm is on this computer.
    pub fn short(&self) -> String {
        let name = |p: &str| {
            let file = p.rsplit(['\\', '/']).next().unwrap_or(p);
            let at = file.len().saturating_sub(4);
            let exe = file
                .get(at..)
                .is_some_and(|e| e.eq_ignore_ascii_case(".exe"));
            if exe {
                file[..at].to_string()
            } else {
                file.to_string()
            }
        };
        let (exe, rest) = first_word(&self.line);
        let rest = rest.trim();
        let (script, more) = first_word(rest);
        let text = match name(script).as_str() {
            "npm-cli.js" => format!("npm {}", more.trim()),
            "npx-cli.js" => format!("npx {}", more.trim()),
            file if script.contains(['\\', '/']) => format!("{} {file} {}", name(exe), more.trim()),
            _ => format!("{} {rest}", name(exe)),
        };
        text.trim().chars().take(300).collect()
    }
}

#[cfg(windows)]
#[path = "kept_sys.rs"]
mod sys;

/// Elsewhere nothing goes on yet.
#[cfg(not(windows))]
mod sys {
    use super::{HashMap, Run};
    pub const SYSTEM: u32 = 0;
    pub struct Program {
        pub parent: u32,
        pub began: u64,
        pub name: String,
    }
    pub fn all() -> HashMap<u32, Program> {
        HashMap::new()
    }
    pub fn listeners() -> Vec<(u16, u32)> {
        vec![]
    }
    pub fn window(_: &[u32]) -> Option<String> {
        None
    }
    pub fn line(_: u32) -> Option<String> {
        None
    }
    pub fn recipe(_: u32) -> Option<Run> {
        None
    }
    pub fn hold(_: u32, _: bool) {}
}

#[cfg(all(test, windows))]
#[path = "kept_tests.rs"]
mod tests;
