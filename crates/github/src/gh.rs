//! GitHub through the user's own `gh` program. It keeps the sign-in (in the password store of Windows) and adds it to
//! each request itself. Savrion never asks it for the token and never runs a command of it that prints one.

use crate::{Answer, Ask, Way, hidden, problem, signed_out};
use protocol::{Problem, ProblemKind};
use std::ffi::OsString;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// A `gh` that says nothing for this long doesn't reach GitHub.
const SILENT: Duration = Duration::from_secs(90);

#[derive(Clone)]
pub struct Gh {
    /// None: look for it each time, so that it works right after it's installed.
    exe: Option<PathBuf>,
    /// A folder of ours, never one of a project: `gh` reads the Git settings of the folder it runs in.
    cwd: PathBuf,
    env: Vec<(String, OsString)>,
}

impl Gh {
    pub fn new(cwd: &Path) -> Gh {
        Gh { exe: None, cwd: cwd.into(), env: vec![] }
    }

    /// Only for tests: this program, or with None no program at all.
    pub fn only(exe: Option<PathBuf>, cwd: &Path) -> Gh {
        Gh { exe: Some(exe.unwrap_or_default()), cwd: cwd.into(), env: vec![] }
    }

    /// Only for tests: something its pretend program needs to know.
    pub fn with(mut self, name: &str, value: impl Into<OsString>) -> Gh {
        self.env.push((name.into(), value.into()));
        self
    }

    /// Where it is. None: not installed.
    pub fn find(&self) -> Option<PathBuf> {
        if let Some(exe) = &self.exe {
            return exe.is_file().then(|| exe.clone());
        }
        let name = if cfg!(windows) { "gh.exe" } else { "gh" };
        // Right after installing it, a program that already runs doesn't have the new PATH yet.
        let mut places: Vec<PathBuf> =
            [r"C:\Program Files\GitHub CLI", "/usr/bin", "/usr/local/bin", "/opt/homebrew/bin"]
                .map(PathBuf::from)
                .into();
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            places.push(Path::new(&local).join(r"Microsoft\WinGet\Links"));
            places.push(Path::new(&local).join(r"Programs\GitHub CLI"));
        }
        places.retain(|p| p.is_absolute());
        computer::refresh();
        computer::find(name, places.clone()).or_else(|| {
            // Asking GitHub blocks anyway, so it can wait until the user's shell said where programs are.
            computer::settle();
            computer::find(name, places)
        })
    }

    fn command(&self) -> Result<Command, Problem> {
        let Some(exe) = self.find() else {
            let text = "Savrion works with GitHub through GitHub's own program, gh. That isn't installed on this computer yet.";
            return Err(problem(ProblemKind::GithubMissing, text, None));
        };
        let mut c = hidden::command(exe);
        c.current_dir(&self.cwd).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        // With these it would print whole requests, also the sign-in.
        for name in ["GH_DEBUG", "DEBUG", "GH_FORCE_TTY", "CLICOLOR_FORCE", "GH_PAGER", "GH_HOST", "GH_REPO"] {
            c.env_remove(name);
        }
        for name in ["GH_PROMPT_DISABLED", "GH_NO_UPDATE_NOTIFIER", "GH_NO_EXTENSION_UPDATE_NOTIFIER", "NO_COLOR"] {
            c.env(name, "1");
        }
        c.env("GH_TELEMETRY", "false").env("DO_NOT_TRACK", "true");
        c.envs(self.env.iter().map(|(k, v)| (k, v)));
        Ok(c)
    }

    /// `gh auth login --web`, without a terminal. It prints a code and waits until GitHub says that it was typed. `heard`
    /// gets the code and the page. Blocks until it's over.
    pub fn sign_in(&self, keep: &SignIn, mut heard: impl FnMut(String, String)) -> Result<(), Problem> {
        let mut c = self.command()?;
        c.args(["auth", "login", "--hostname", "github.com", "--web", "--git-protocol", "https", "--skip-ssh-key"]);
        // So that checks in `.github/workflows` can be pushed too.
        c.args(["--scopes", "workflow"]);
        let mut child = c.spawn().map_err(not_started)?;
        let (stdout, stderr) = (child.stdout.take(), child.stderr.take());
        std::thread::spawn(move || stdout.map(|mut o| std::io::copy(&mut o, &mut std::io::sink())));
        *crate::lock(&keep.0) = Some(child);
        let (mut said, mut code, mut page, mut told) = (vec![], None, None, false);
        for line in stderr.into_iter().flat_map(|e| BufReader::new(e).lines()).map_while(Result::ok) {
            if let Some(url) = line.split_whitespace().find(|w| w.starts_with("https://github.com/")) {
                page = Some(url.trim_end_matches('.').to_string());
            }
            match code_in(&line) {
                Some(c) => code = Some(c),
                // The code itself stays out of what we may show or save.
                None => said.push(line),
            }
            if let (Some(c), Some(p), false) = (&code, &page, told) {
                heard(c.clone(), p.clone());
                told = true;
            }
        }
        let child = crate::lock(&keep.0).take();
        if child.and_then(|mut c| c.wait().ok()).is_some_and(|s| s.success()) {
            return Ok(());
        }
        let said = said.join("\n");
        if said.contains("error connecting") || said.contains("dial tcp") {
            return Err(problem(ProblemKind::Offline, "GitHub can't be reached. Are you offline?", Some(said)));
        }
        Err(problem(ProblemKind::GithubSignedOut, "The sign-in on GitHub wasn't finished.", Some(said)))
    }
}

/// A sign-in that goes on. The user types the code on GitHub's own page, in their own browser.
#[derive(Clone, Default)]
pub struct SignIn(Arc<Mutex<Option<Child>>>);

impl SignIn {
    pub fn stop(&self) {
        if let Some(child) = crate::lock(&self.0).as_mut() {
            let _ = child.kill();
        }
    }
}

impl Way for Gh {
    fn ask(&self, ask: &Ask) -> Result<Answer, Problem> {
        let mut c = self.command()?;
        c.args(["api", "--include", "--hostname", "github.com", "--method", ask.method]);
        c.args(["-H", "Accept: application/vnd.github+json", "-H", "X-GitHub-Api-Version: 2022-11-28"]);
        if let Some(etag) = ask.etag {
            c.args(["-H", &format!("If-None-Match: {etag}")]);
        }
        let body = ask.body.as_ref().map(|b| b.to_string().into_bytes());
        if body.is_some() {
            c.args(["--input", "-"]).stdin(Stdio::piped());
        }
        c.arg(ask.path);
        let writes = ask.method != "GET" && ask.path != "graphql";
        let (code, out, err) = run(c, body, writes)?;
        // The exit code says the same as the status, so it only counts when there is no answer.
        answer(&out).ok_or_else(|| no_answer(code, &err, writes))
    }
}

fn not_started(e: std::io::Error) -> Problem {
    problem(ProblemKind::GithubMissing, "GitHub's own program, gh, can't be started.", Some(e.to_string()))
}

/// What it said until it ended by itself.
fn run(mut c: Command, body: Option<Vec<u8>>, writes: bool) -> Result<(i32, Vec<u8>, String), Problem> {
    let mut child = c.spawn().map_err(not_started)?;
    let (stdin, stdout, stderr) = (child.stdin.take(), child.stdout.take(), child.stderr.take());
    if let (Some(mut i), Some(body)) = (stdin, body) {
        std::thread::spawn(move || i.write_all(&body));
    }
    let (tx, rx) = channel();
    let errs = tx.clone();
    std::thread::spawn(move || {
        let mut all = vec![];
        stdout.map(|mut o| o.read_to_end(&mut all));
        let _ = tx.send((true, all));
    });
    std::thread::spawn(move || {
        let mut all = vec![];
        stderr.map(|mut e| e.read_to_end(&mut all));
        let _ = errs.send((false, all));
    });
    let (mut out, mut err) = (vec![], vec![]);
    for _ in 0..2 {
        match rx.recv_timeout(SILENT) {
            Ok((true, all)) => out = all,
            Ok((false, all)) => err = all,
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(no_answer(-1, "no answer", writes));
            }
        }
    }
    let code = child.wait().ok().and_then(|s| s.code()).unwrap_or(-1);
    Ok((code, out, String::from_utf8_lossy(&err).trim().to_string()))
}

/// `HTTP/2.0 200 OK`, the heads, an empty line and the body, as `gh api --include` writes them.
fn answer(out: &[u8]) -> Option<Answer> {
    let rest = out.strip_prefix(b"HTTP/")?;
    let mut a = Answer::default();
    let mut from = 0;
    for (n, line) in rest.split_inclusive(|b| *b == b'\n').enumerate() {
        from += line.len();
        let line = String::from_utf8_lossy(line);
        let line = line.trim_end();
        if n == 0 {
            a.status = line.split(' ').nth(1)?.parse().ok()?;
        } else if line.is_empty() {
            a.body = rest[from..].to_vec();
            return Some(a);
        } else if let Some((name, value)) = line.split_once(':') {
            a.heads.insert(name.trim().to_lowercase(), value.trim().to_string());
        }
    }
    Some(a)
}

/// `writes`: it would change something on GitHub, so say if that can have happened.
fn no_answer(code: i32, err: &str, writes: bool) -> Problem {
    let has = |words: &[&str]| words.iter().any(|w| err.contains(w));
    let detail = Some(err.to_string()).filter(|e| !e.is_empty());
    if code == 4 || has(&["gh auth login", "not logged in", "no oauth token"]) {
        return signed_out(detail);
    }
    if has(&["error connecting to", "no such host", "dial tcp", "connection refused", "network is unreachable"]) {
        return problem(ProblemKind::Offline, "GitHub can't be reached. Are you offline?", detail);
    }
    if writes {
        let text = "GitHub didn't answer, so it isn't sure whether this arrived. Look on GitHub before you try again.";
        return problem(ProblemKind::Offline, text, detail);
    }
    if code == -1 || has(&["timeout", "EOF", "connection", "TLS"]) {
        return problem(ProblemKind::Offline, "GitHub doesn't answer. Try again in a moment.", detail);
    }
    problem(ProblemKind::Other, "GitHub's own program, gh, couldn't do this.", detail)
}

/// `ABCD-1234`
fn code_in(line: &str) -> Option<String> {
    let good = |w: &&str| {
        let w = w.as_bytes();
        let letter = |b: &u8| b.is_ascii_uppercase() || b.is_ascii_digit();
        w.len() == 9 && w[4] == b'-' && w[..4].iter().all(letter) && w[5..].iter().all(letter)
    };
    line.split_whitespace().find(good).map(String::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_of_gh() {
        let a =
            answer(b"HTTP/2.0 200 OK\r\nEtag: W/\"ab: c\"\r\nX-Ratelimit-Remaining: 12\r\n\r\n{\"a\":1}\n").unwrap();
        assert_eq!((a.status, a.heads["etag"].as_str(), a.body.as_slice()), (200, "W/\"ab: c\"", &b"{\"a\":1}\n"[..]));
        assert_eq!(answer(b"HTTP/2.0 304 Not Modified\r\n\r\n").unwrap().status, 304);
        assert!(answer(b"").is_none() && answer(b"gh: something").is_none());
    }

    #[test]
    fn the_code_of_a_sign_in() {
        assert_eq!(code_in("! First copy your one-time code: AB12-9XYZ").as_deref(), Some("AB12-9XYZ"));
        assert_eq!(code_in("Open this URL to continue in your web browser: https://github.com/login/device"), None);
    }
}
