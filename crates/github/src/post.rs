//! Everything that changes something on GitHub. The engine only calls this for a click of the user, with exactly what
//! that click showed.

use crate::read::id;
use crate::{Github, Repo, one_line, problem, text};
use protocol::*;
use serde_json::{Value, json};

pub struct NewPull<'a> {
    /// `branch`, or `owner:branch` for a branch in a fork.
    pub head: &'a str,
    pub into: &'a str,
    pub title: &'a str,
    pub text: &'a str,
    pub draft: bool,
}

impl Github {
    /// The page of what was posted, and the number of a new issue.
    pub fn post(&self, repo: &Repo, post: &Post) -> Result<(Option<String>, Option<u32>), Problem> {
        let r = repo.name();
        let done = match post {
            Post::Comment { number, text } => {
                words(text)?;
                self.fresh(repo, "POST", format!("repos/{r}/issues/{number}/comments"), json!({ "body": text }))?
            }
            Post::Answer { number, to, text } => {
                words(text)?;
                let path = format!("repos/{r}/pulls/{number}/comments/{}/replies", id(to)?);
                self.fresh(repo, "POST", path, json!({ "body": text }))?
            }
            Post::Review { number, head, kind, text, lines } => {
                self.still(repo, *number, head, None)?;
                let event = match kind {
                    ReviewKind::Approved => "APPROVE",
                    ReviewKind::ChangesAsked => "REQUEST_CHANGES",
                    _ => "COMMENT",
                };
                if *kind != ReviewKind::Approved && lines.is_empty() {
                    words(text)?;
                }
                let line = |l: &LineComment| {
                    let side = if l.old { "LEFT" } else { "RIGHT" };
                    json!({ "path": l.file, "line": l.line, "side": side, "body": l.text })
                };
                let comments: Vec<Value> = lines.iter().map(line).collect();
                let body = json!({ "commit_id": head, "event": event, "body": text, "comments": comments });
                self.write("POST", format!("repos/{r}/pulls/{number}/reviews"), body)?
            }
            Post::Edit { number, title, text } => {
                let mut body = json!({});
                if let Some(title) = title {
                    words(title)?;
                    body["title"] = json!(one_line(title));
                }
                if let Some(text) = text {
                    body["body"] = json!(text);
                }
                self.change_issue(repo, *number, body)?
            }
            Post::Ready { number } => {
                let node = text(&self.raw(repo, *number)?["node_id"]);
                let query = "mutation SavrionReady($id: ID!) { markPullRequestReadyForReview(input: { pullRequestId: $id }) \
                             { pullRequest { url } } }";
                self.graph(query, json!({ "id": node }))?;
                Value::Null
            }
            Post::Close { number } => self.change_issue(repo, *number, json!({ "state": "closed" }))?,
            Post::Reopen { number } => self.change_issue(repo, *number, json!({ "state": "open" }))?,
            Post::AskReview { number, people } => {
                let path = format!("repos/{r}/pulls/{number}/requested_reviewers");
                self.fresh(repo, "POST", path, json!({ "reviewers": people }))?
            }
            Post::Rerun { run, .. } => {
                self.same_name(repo)?;
                self.send("POST", &format!("repos/{r}/actions/runs/{}/rerun-failed-jobs", id(run)?), None)?;
                Value::Null
            }
            Post::Issue { title, text } => {
                words(title)?;
                let body = json!({ "title": one_line(title), "body": text });
                let v = self.fresh(repo, "POST", format!("repos/{r}/issues"), body)?;
                let number = v["number"].as_u64().map(|n| n as u32);
                return Ok((page(&v), number));
            }
        };
        Ok((page(&done), None))
    }

    // GitHub accepts pull numbers on the issue endpoint too. Only comments are shared.
    fn change_issue(&self, repo: &Repo, number: u32, body: Value) -> Result<Value, Problem> {
        // now() falls back to the old name on lookup failure. Require positive confirmation here.
        let answer = self.send("GET", &format!("repos/{}", repo.name()), None)?;
        let current = crate::parse(&answer.body)?;
        let name = &current["full_name"];
        if answer.status != 200 || name.as_str().and_then(Repo::named).is_none() {
            return Err(problem(ProblemKind::GithubMoved, "Couldn't verify the repository. Nothing was posted.", None));
        }
        named(repo, name)?;
        let path = format!("repos/{}/issues/{number}", repo.name());
        let issue = self.get(&path)?.0;
        let expected = format!("{}/issues/{number}", repo.url());
        if number == 0
            || issue.get("pull_request").is_some()
            || issue["number"].as_u64() != Some(u64::from(number))
            || !issue["html_url"].as_str().is_some_and(|url| url.eq_ignore_ascii_case(&expected))
        {
            return Err(problem(ProblemKind::GithubMoved, "Couldn't verify this issue. Nothing was posted.", None));
        }
        self.write("PATCH", path, body)
    }

    fn fresh(&self, repo: &Repo, method: &'static str, path: String, body: Value) -> Result<Value, Problem> {
        self.same_name(repo)?;
        self.write(method, path, body)
    }

    fn write(&self, method: &'static str, path: String, body: Value) -> Result<Value, Problem> {
        let done = self.send(method, &path, Some(body)).map_err(|p| {
            // A gateway can give up after GitHub did it.
            let broke = p.kind == ProblemKind::Offline && p.detail.as_ref().is_some_and(|d| d.contains("(HTTP 5"));
            let text = "GitHub had a problem, so it isn't sure if this arrived. Look on GitHub before you do it again.";
            if broke { problem(ProblemKind::Offline, text, p.detail) } else { p }
        })?;
        crate::parse(&done.body)
    }

    /// Opens a pull request. Gives its number and its page.
    pub fn open(&self, repo: &Repo, new: &NewPull) -> Result<(u32, String), Problem> {
        words(new.title)?;
        let body = json!({
            "title": one_line(new.title), "body": new.text, "head": new.head, "base": new.into, "draft": new.draft,
        });
        let v = self.write("POST", format!("repos/{}/pulls", repo.name()), body)?;
        Ok((v["number"].as_u64().unwrap_or(0) as u32, text(&v["html_url"])))
    }

    /// The open pull request of a branch, when an earlier try made it after all.
    pub fn open_of(&self, repo: &Repo, owner: &str, branch: &str) -> Result<Option<(u32, String)>, Problem> {
        let head: String = format!("{owner}:{branch}").bytes().map(escaped).collect();
        let a = self.send("GET", &format!("repos/{}/pulls?state=open&head={head}", repo.name()), None)?;
        let v = crate::parse(&a.body)?;
        Ok(v[0]["number"].as_u64().map(|n| (n as u32, text(&v[0]["html_url"]))))
    }

    /// Merges exactly `head` into `into`. GitHub itself refuses when there is a newer commit. Gives the commit it made.
    pub fn merge(&self, repo: &Repo, number: u32, head: &str, into: &str, way: MergeWay) -> Result<String, Problem> {
        self.still(repo, number, head, Some(into))?;
        let way = match way {
            MergeWay::Squash => "squash",
            MergeWay::Merge => "merge",
            MergeWay::Rebase => "rebase",
        };
        let body = json!({ "sha": head, "merge_method": way });
        let done = self.write("PUT", format!("repos/{}/pulls/{number}/merge", repo.name()), body);
        let done = done.map_err(|p| match &p.detail {
            Some(d) if d.contains("HTTP 409") => moved(),
            _ => p,
        })?;
        Ok(text(&done["sha"]))
    }

    /// What a repository is called now. Without an answer it's the name that we had.
    pub fn now(&self, repo: &Repo) -> Repo {
        let name = self.get(&format!("repos/{}", repo.name())).ok();
        name.and_then(|(v, _)| Repo::named(v["full_name"].as_str()?)).unwrap_or_else(|| repo.clone())
    }

    /// Reading finds a repository that got another name. What is posted at the old name fails, or only reads the new one and
    /// looks as if it worked. So this looks first.
    fn same_name(&self, repo: &Repo) -> Result<(), Problem> {
        named(repo, &json!(self.now(repo).name()))
    }

    /// An error when someone pushed since the user looked, or chose another branch for it.
    pub fn still(&self, repo: &Repo, number: u32, head: &str, into: Option<&str>) -> Result<(), Problem> {
        let now = self.raw(repo, number)?;
        named(repo, &now["base"]["repo"]["full_name"])?;
        if text(&now["head"]["sha"]) != head {
            return Err(moved());
        }
        match into.filter(|into| text(&now["base"]["ref"]) != **into) {
            Some(into) => {
                let text = format!("It doesn't go into {into} anymore. Look at it again first.");
                Err(problem(ProblemKind::GithubMoved, &text, None))
            }
            None => Ok(()),
        }
    }
}

fn named(repo: &Repo, now: &Value) -> Result<(), Problem> {
    match now.as_str() {
        Some(now) if !now.eq_ignore_ascii_case(repo.name()) => Err(renamed(Some(one_line(now)))),
        _ => Ok(()),
    }
}

/// Nothing was posted.
pub(crate) fn renamed(now: Option<String>) -> Problem {
    let text = match now {
        Some(now) => {
            format!("This repository is now {now} on GitHub. Nothing was posted. Look again, then do it once more.")
        }
        None => "This repository has another name on GitHub now. Nothing was posted. Look again, then do it once more."
            .into(),
    };
    problem(ProblemKind::GithubMoved, &text, None)
}

fn page(v: &Value) -> Option<String> {
    v["html_url"].as_str().map(String::from)
}

fn words(text: &str) -> Result<(), Problem> {
    let empty = || problem(ProblemKind::Other, "Write something first.", None);
    if text.trim().is_empty() { Err(empty()) } else { Ok(()) }
}

fn moved() -> Problem {
    let text = "There are newer commits than the ones you looked at. Read those first.";
    problem(ProblemKind::GithubMoved, text, None)
}

fn escaped(b: u8) -> String {
    if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }
}
