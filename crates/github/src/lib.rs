//! Talks to GitHub. See docs/PARTS.md.
//!
//! [`Way`] is the only thing that reaches GitHub. Today there is one, [`gh::Gh`]: the user's own `gh` program, with its
//! own sign-in, which never comes by here. Another way only has to send a request and give the answer.
//!
//! Everything that reads asks "did this change?" first (an ETag). GitHub doesn't count those answers when nothing did.
//! Everything that writes is in `post.rs`, and only the engine calls it, on a click of the user.

mod checks;
pub mod gh;
mod hidden;
mod log;
mod news;
mod points;
mod post;
mod read;
mod risk;

pub use checks::Ready;
pub use gh::{Gh, SignIn};
pub use news::{Broken, Failed, Item, Word};
pub use post::NewPull;
pub use read::{Lists, Repo};
pub use risk::{matters, weigh};

use protocol::{Problem, ProblemKind};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

pub struct Ask<'a> {
    pub method: &'static str,
    /// From the top of the API, without `/` in front: `repos/owner/name/pulls`.
    pub path: &'a str,
    pub body: Option<Value>,
    pub etag: Option<&'a str>,
}

#[derive(Debug, Default, Clone)]
pub struct Answer {
    pub status: u16,
    /// Names in small letters.
    pub heads: HashMap<String, String>,
    pub body: Vec<u8>,
}

/// One way to reach GitHub. An `Err` means that there was no answer at all, and says why.
pub trait Way: Send + Sync {
    fn ask(&self, ask: &Ask) -> Result<Answer, Problem>;
}

struct Kept {
    etag: String,
    body: Arc<Value>,
    used: u64,
}

pub struct Github {
    way: Box<dyn Way>,
    kept: Mutex<HashMap<String, Kept>>,
    /// Seconds since 1970. GitHub asked to wait until then.
    wait: Mutex<u64>,
    me: Mutex<Option<String>>,
    /// How many milliseconds GitHub's clock is ahead of this computer's.
    ahead: Mutex<i64>,
}

impl Github {
    pub fn new(way: Box<dyn Way>) -> Github {
        Github { way, kept: Mutex::default(), wait: Mutex::default(), me: Mutex::default(), ahead: Mutex::default() }
    }

    /// GitHub asked to wait until then, in seconds since 1970.
    pub fn waits(&self) -> Option<u64> {
        Some(*lock(&self.wait)).filter(|w| *w > now())
    }

    /// Another account signed in, so nothing of the one before counts.
    pub fn forget(&self) {
        lock(&self.kept).clear();
        *lock(&self.wait) = 0;
        *lock(&self.me) = None;
    }

    fn send(&self, method: &'static str, path: &str, body: Option<Value>) -> Result<Answer, Problem> {
        self.send_if(method, path, body, None)
    }

    /// The answer when it's a good one. Everything else becomes a `Problem`.
    fn send_if(
        &self,
        method: &'static str,
        path: &str,
        body: Option<Value>,
        etag: Option<&str>,
    ) -> Result<Answer, Problem> {
        if self.waits().is_some() {
            return Err(waiting());
        }
        let a = self.way.ask(&Ask { method, path, body, etag })?;
        self.hears_time(&a);
        if (200..300).contains(&a.status) || a.status == 304 {
            return Ok(a);
        }
        Err(self.failed(&a))
    }

    /// What is at this path now, and if it's the same as the last time.
    fn get(&self, path: &str) -> Result<(Arc<Value>, bool), Problem> {
        let known = lock(&self.kept).get(path).map(|k| (k.etag.clone(), k.body.clone()));
        let a = self.send_if("GET", path, None, known.as_ref().map(|k| k.0.as_str()))?;
        if let (304, Some((_, body))) = (a.status, known) {
            if let Some(k) = lock(&self.kept).get_mut(path) {
                k.used = now();
            }
            return Ok((body, true));
        }
        let body = Arc::new(parse(&a.body)?);
        if let Some(etag) = a.heads.get("etag") {
            let mut kept = lock(&self.kept);
            // What nobody looked at for an hour.
            kept.retain(|_, k| k.used + 3600 > now());
            kept.insert(path.into(), Kept { etag: etag.clone(), body: body.clone(), used: now() });
        }
        Ok((body, false))
    }

    /// One question in GitHub's own language. It has no ETag, so ask [`Github::get`] first if anything changed.
    fn graph(&self, query: &str, vars: Value) -> Result<Value, Problem> {
        self.graph_if(query, vars, false)
    }

    /// The same, but a part that's missing is a problem too.
    fn graph_whole(&self, query: &str, vars: Value) -> Result<Value, Problem> {
        self.graph_if(query, vars, true)
    }

    fn graph_if(&self, query: &str, vars: Value, whole: bool) -> Result<Value, Problem> {
        let a = self.send("POST", "graphql", Some(json!({ "query": query, "variables": vars })))?;
        let mut v = parse(&a.body)?;
        // It answers 200 for everything. Parts that failed are only a problem when the rest is missing too.
        if let Some(errors) = v["errors"].as_array().filter(|e| !e.is_empty()) {
            let kind = |k: &str| errors.iter().any(|e| e["type"].as_str() == Some(k));
            if kind("RATE_LIMITED") {
                return Err(self.slow_down(&a));
            }
            let hurt = v["data"].is_null() || v["data"].as_object().is_some_and(|d| d.values().any(Value::is_null));
            if hurt || whole {
                let said = text(&errors[0]["message"]);
                return Err(match () {
                    () if kind("NOT_FOUND") => not_there(&said),
                    () if kind("FORBIDDEN") || kind("INSUFFICIENT_SCOPES") => no_rights(&said),
                    () => problem(ProblemKind::Other, "GitHub didn't accept this question.", Some(said)),
                });
            }
        }
        Ok(v["data"].take())
    }

    fn slow_down(&self, a: &Answer) -> Problem {
        let number = |name: &str| a.heads.get(name).and_then(|v| v.trim().parse::<u64>().ok());
        let until = number("retry-after").map(|s| now() + s).or_else(|| number("x-ratelimit-reset"));
        // GitHub's own advice when it doesn't say how long.
        *lock(&self.wait) = until.filter(|u| *u > now()).unwrap_or(now() + 60);
        waiting()
    }

    fn failed(&self, a: &Answer) -> Problem {
        let body = serde_json::from_slice::<Value>(&a.body).unwrap_or_default();
        let mut said = text(&body["message"]);
        for e in body["errors"].as_array().into_iter().flatten() {
            let more = e.as_str().map(String::from).unwrap_or_else(|| text(&e["message"]));
            if !more.is_empty() && !said.contains(&more) {
                said = format!("{said}: {more}");
            }
        }
        let detail = format!("{} (HTTP {})", said.trim(), a.status);
        let low = said.to_lowercase();
        let empty = a.heads.get("x-ratelimit-remaining").is_some_and(|r| r == "0");
        let slow = a.heads.contains_key("retry-after") || low.contains("rate limit") || low.contains("abuse");
        match a.status {
            403 | 429 if empty || slow || a.status == 429 => self.slow_down(a),
            301 | 302 | 307 | 308 => post::renamed(None),
            401 => signed_out(Some(detail)),
            403 if a.heads.contains_key("x-github-sso") || low.contains("saml") => {
                let text = "This organisation wants you to sign in with its own account first. Do that on GitHub, then try again.";
                problem(ProblemKind::GithubNoRights, text, Some(detail))
            }
            403 => no_rights(&detail),
            404 | 410 => not_there(&detail),
            405 | 409 | 422 => {
                problem(ProblemKind::Other, &format!("GitHub didn't accept this. {}", one_line(&said)), Some(detail))
            }
            500.. => {
                let text = "GitHub itself has a problem right now. Try again in a moment.";
                problem(ProblemKind::Offline, text, Some(detail))
            }
            _ => problem(ProblemKind::Other, "GitHub gave an answer that Savrion doesn't know.", Some(detail)),
        }
    }
}

// ---------- small things

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()
}

fn parse(body: &[u8]) -> Result<Value, Problem> {
    if body.iter().all(u8::is_ascii_whitespace) {
        return Ok(Value::Null);
    }
    serde_json::from_slice(body)
        .map_err(|e| problem(ProblemKind::Other, "GitHub gave an answer that Savrion can't read.", Some(e.to_string())))
}

fn text(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_string()
}

/// Titles and names of strangers: no line ends, and nothing that turns the direction of the text or can't be seen.
pub fn one_line(text: &str) -> String {
    let flat: String = text.chars().map(|c| if c.is_whitespace() { ' ' } else { c }).filter(|c| visible(*c)).collect();
    flat.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Longer texts of strangers keep their lines.
pub fn lines(text: &str) -> String {
    text.replace("\r\n", "\n").chars().filter(|c| *c == '\n' || *c == '\t' || visible(*c)).collect()
}

fn visible(c: char) -> bool {
    let hides = matches!(c, '\u{200b}'..='\u{200c}' | '\u{200e}'..='\u{200f}' | '\u{202a}'..='\u{202e}'
        | '\u{2060}'..='\u{206f}' | '\u{feff}' | '\u{fff9}'..='\u{fffb}' | '\u{e0000}'..='\u{e007f}' | '\u{ad}');
    !c.is_control() && !hides
}

pub fn problem(kind: ProblemKind, text: &str, detail: Option<String>) -> Problem {
    Problem { kind, text: text.into(), detail }
}

fn waiting() -> Problem {
    problem(ProblemKind::GithubWait, "GitHub asked Savrion to wait a while. It goes on by itself after that.", None)
}

fn signed_out(detail: Option<String>) -> Problem {
    problem(ProblemKind::GithubSignedOut, "You aren't signed in to GitHub.", detail)
}

fn no_rights(detail: &str) -> Problem {
    problem(ProblemKind::GithubNoRights, "Your GitHub account may not do this here.", Some(detail.into()))
}

fn not_there(detail: &str) -> Problem {
    let text = "This isn't on GitHub, or your account can't see it.";
    problem(ProblemKind::GithubNoRights, text, Some(detail.into()))
}
