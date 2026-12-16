//! What is new in a repository, for automations. One list says if anything changed at all: issues and pull requests, the
//! last changed first. A comment or a review moves its pull request to the top, so only then there is a second question.
//! Each question has an ETag, and GitHub doesn't count "nothing changed" for its limit.

use crate::read::{all, id};
use crate::{Answer, Github, Repo, lines, lock, now, one_line, text};
use protocol::{CiWhy, GitHubNews, Problem};
use serde_json::Value;

/// An issue or a pull request.
#[derive(Debug, Clone)]
pub struct Item {
    pub number: u32,
    pub pull: bool,
    pub open: bool,
    pub title: String,
    pub text: String,
    pub by: String,
    /// The account of a program.
    pub bot: bool,
    pub created: String,
    pub updated: String,
    pub labels: Vec<String>,
    pub url: String,
    /// GitHub says that this person belongs to the repository. Good enough to show, not to let something start.
    pub known: bool,
}

/// A comment or a review on a pull request.
#[derive(Debug, Clone)]
pub struct Word {
    /// Unique, with a letter for its kind.
    pub id: String,
    pub what: GitHubNews,
    pub by: String,
    pub bot: bool,
    pub at: String,
    pub text: String,
    /// What a review says at lines: the file with its line, and the text.
    pub lines: Vec<(String, String)>,
    /// For a review: `APPROVED`, `CHANGES_REQUESTED` or `COMMENTED`.
    pub says: Option<String>,
    pub url: Option<String>,
    pub known: bool,
}

/// The newest commit of a branch, when its checks are done.
#[derive(Debug, Clone)]
pub struct Broken {
    pub commit: String,
    /// When that commit was made, on the clock of whoever made it.
    pub made: String,
    pub failed: Vec<Failed>,
    pub url: Option<String>,
}
#[derive(Debug, Clone)]
pub struct Failed {
    pub name: String,
    /// For its log. None: another service than GitHub Actions.
    pub id: Option<String>,
}

const LIST: &str = "state=all&sort=updated&direction=desc";

impl Github {
    /// How many milliseconds GitHub's clock is ahead of this computer's.
    pub fn ahead(&self) -> i64 {
        *lock(&self.ahead)
    }

    pub(crate) fn hears_time(&self, a: &Answer) {
        if let Some(theirs) = a.heads.get("date").and_then(|d| seconds(d)) {
            *lock(&self.ahead) = (theirs - now() as i64) * 1000;
        }
    }

    /// Everything that changed after `since`, the last changed first. Without `since` only the first page, to know where the repository is now.
    pub fn changed(&self, repo: &Repo, since: Option<&str>) -> Result<Vec<Item>, Problem> {
        let mut items = vec![];
        for page in 1.. {
            let more = if page == 1 { String::new() } else { format!("&page={page}") };
            let got = self.get(&format!("repos/{}/issues?{LIST}&per_page=30{more}", repo.name()))?.0;
            let count = got.as_array().map_or(0, Vec::len);
            let before = items.len();
            items.extend(all(&got).map(item).take_while(|i| since.is_none_or(|s| i.updated.as_str() >= s)));
            if count < 30 || items.len() - before < count || since.is_none() {
                break;
            }
        }
        Ok(items)
    }

    /// The highest number there is now. 0: no issue and no pull request yet.
    pub fn newest(&self, repo: &Repo) -> Result<u32, Problem> {
        let path = format!("repos/{}/issues?state=all&sort=created&direction=desc&per_page=1", repo.name());
        Ok(all(&self.get(&path)?.0).map(item).map(|i| i.number).max().unwrap_or(0))
    }

    /// What was made after that moment, for "what would have started it last week".
    pub fn made_since(&self, repo: &Repo, since: &str) -> Result<Vec<Item>, Problem> {
        let mut items = vec![];
        for page in 1.. {
            let path =
                format!("repos/{}/issues?state=all&sort=created&direction=desc&per_page=100&page={page}", repo.name());
            let got = self.get(&path)?.0;
            let count = got.as_array().map_or(0, Vec::len);
            let before = items.len();
            items.extend(all(&got).map(item).take_while(|i| i.created.as_str() >= since));
            if count < 100 || items.len() - before < count {
                break;
            }
        }
        Ok(items)
    }

    /// Everything that was said on a pull request after that moment, oldest first. `since` as GitHub writes a time. A review
    /// is one thing, with all that it says at lines: those were written before it was sent, so their own time says nothing.
    pub fn words(&self, repo: &Repo, number: u32, since: &str) -> Result<Vec<Word>, Problem> {
        let top = format!("repos/{}", repo.name());
        let mut words = vec![];
        self.pages(&format!("{top}/issues/{number}/comments?since={since}"), |c| {
            words.push(word(c, GitHubNews::Comment, "c", "created_at"));
        })?;
        let mut reviews = vec![];
        self.pages(&format!("{top}/pulls/{number}/reviews?"), |r| {
            let mut w = word(r, GitHubNews::Review, "r", "submitted_at");
            w.says = r["state"].as_str().map(String::from);
            if w.says.as_deref() != Some("PENDING") && w.at.as_str() >= since {
                reviews.push((w, r["id"].to_string()));
            }
        })?;
        for (mut w, id) in reviews {
            self.pages(&format!("{top}/pulls/{number}/reviews/{id}/comments?"), |c| {
                let line = c["line"].as_u64().map_or(String::new(), |l| format!(", line {l}"));
                let place = format!("{}{line}", one_line(c["path"].as_str().unwrap_or_default()));
                w.lines.push((place, lines(c["body"].as_str().unwrap_or_default())));
            })?;
            let empty = w.text.trim().is_empty() && w.lines.is_empty() && w.says.as_deref() == Some("COMMENTED");
            if !empty {
                words.push(w);
            }
        }
        words.retain(|w| w.at.as_str() >= since);
        words.sort_by(|a, b| (&a.at, &a.id).cmp(&(&b.at, &b.id)));
        Ok(words)
    }

    fn pages(&self, path: &str, mut each: impl FnMut(&Value)) -> Result<(), Problem> {
        let and = if path.ends_with('?') { "" } else { "&" };
        for page in 1.. {
            let more = if page == 1 { String::new() } else { format!("&page={page}") };
            let got = self.get(&format!("{path}{and}per_page=100{more}"))?.0;
            all(&got).for_each(&mut each);
            if got.as_array().map_or(0, Vec::len) < 100 {
                break;
            }
        }
        Ok(())
    }

    /// Whether this person may change code there now. An error when the user's own account may not know that.
    pub fn may_write(&self, repo: &Repo, who: &str) -> Result<bool, Problem> {
        if who.is_empty() || !who.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') {
            return Ok(false);
        }
        match self.get(&format!("repos/{}/collaborators/{who}/permission", repo.name())) {
            Ok((v, _)) => Ok(["admin", "write", "maintain"].contains(&v["permission"].as_str().unwrap_or_default())),
            // Nobody knows this person there.
            Err(p) if p.detail.as_deref().is_some_and(|d| d.contains("(HTTP 404)")) => Ok(false),
            Err(p) => Err(p),
        }
    }

    pub fn main_branch(&self, repo: &Repo) -> Result<String, Problem> {
        Ok(text(&self.get(&format!("repos/{}", repo.name()))?.0["default_branch"]))
    }

    /// None: the checks of its newest commit still go on, or there are none.
    pub fn broken(&self, repo: &Repo, branch: &str) -> Result<Option<Broken>, Problem> {
        let top = format!("repos/{}/commits/{}", repo.name(), encoded(branch));
        let runs = self.get(&format!("{top}/check-runs?per_page=100"))?.0;
        // Other services than GitHub Actions can still use the older kind.
        let states = self.get(&format!("{top}/status"))?.0;
        let runs: Vec<&Value> = all(&runs["check_runs"]).collect();
        let sha = runs.first().map_or(&states["sha"], |r| &r["head_sha"]);
        let goes_on = runs.iter().any(|r| r["status"].as_str() != Some("completed"))
            || all(&states["statuses"]).any(|s| s["state"].as_str() == Some("pending"));
        let sha = text(sha);
        let none = runs.is_empty() && all(&states["statuses"]).next().is_none();
        if sha.is_empty() || goes_on || none || states["sha"].as_str().is_some_and(|s| s != sha) {
            return Ok(None);
        }
        let bad = ["failure", "timed_out", "startup_failure"];
        let name = |v: &Value| one_line(v.as_str().unwrap_or_default());
        let mut failed: Vec<Failed> = runs
            .iter()
            .filter(|r| r["conclusion"].as_str().is_some_and(|c| bad.contains(&c)))
            .map(|r| Failed { name: name(&r["name"]), id: r["id"].as_u64().map(|n| n.to_string()) })
            .collect();
        failed.extend(
            all(&states["statuses"])
                .filter(|s| ["failure", "error"].contains(&s["state"].as_str().unwrap_or_default()))
                .map(|s| Failed { name: name(&s["context"]), id: None }),
        );
        let made = match failed.is_empty() {
            true => String::new(),
            false => {
                let commit = self.get(&format!("repos/{}/commits/{sha}", repo.name()))?.0;
                text(&commit["commit"]["committer"]["date"])
            }
        };
        Ok(Some(Broken { url: Some(format!("{}/commit/{sha}", repo.url())), commit: sha, made, failed }))
    }

    /// The commits of a branch on which GitHub Actions failed since that moment: the commit, when, and the names.
    pub fn broken_since(
        &self,
        repo: &Repo,
        branch: &str,
        since: &str,
    ) -> Result<Vec<(String, String, Vec<String>)>, Problem> {
        let path = format!(
            "repos/{}/actions/runs?branch={}&status=failure&created=%3E%3D{since}&per_page=100",
            repo.name(),
            encoded(branch)
        );
        let got = self.get(&path)?.0;
        let mut found: Vec<(String, String, Vec<String>)> = vec![];
        for r in all(&got["workflow_runs"]) {
            let (sha, at) = (text(&r["head_sha"]), text(&r["updated_at"]));
            let name = one_line(r["name"].as_str().unwrap_or_default());
            match found.iter_mut().find(|f| f.0 == sha) {
                Some(f) => f.2.push(name),
                None => found.push((sha, at, vec![name])),
            }
        }
        Ok(found)
    }

    /// The useful lines of failed checks. Only to help, so what can't be read is left out.
    pub fn whys(&self, repo: &Repo, failed: &[Failed]) -> Vec<(String, CiWhy)> {
        let why = |f: &Failed| Some((f.name.clone(), self.why(repo, id(f.id.as_ref()?).ok()?).ok()?));
        // The first ones nearly always fail for the same reason as the rest, and each log is a question of its own.
        failed.iter().take(3).filter_map(why).collect()
    }
}

fn item(v: &Value) -> Item {
    let number = v["number"].as_u64().unwrap_or(0) as u32;
    let words = |t: &Value| one_line(t.as_str().unwrap_or_default());
    Item {
        number,
        pull: !v["pull_request"].is_null(),
        open: v["state"].as_str() == Some("open"),
        title: words(&v["title"]),
        text: lines(v["body"].as_str().unwrap_or_default()),
        by: words(&v["user"]["login"]),
        bot: v["user"]["type"].as_str() == Some("Bot"),
        created: text(&v["created_at"]),
        updated: text(&v["updated_at"]),
        labels: all(&v["labels"]).map(|l| words(&l["name"])).collect(),
        url: text(&v["html_url"]),
        known: known(v),
    }
}

fn known(v: &Value) -> bool {
    ["OWNER", "MEMBER", "COLLABORATOR"].contains(&v["author_association"].as_str().unwrap_or_default())
}

fn word(v: &Value, what: GitHubNews, kind: &str, at: &str) -> Word {
    Word {
        id: format!("{kind}{}", v["id"]),
        what,
        by: one_line(v["user"]["login"].as_str().unwrap_or_default()),
        bot: v["user"]["type"].as_str() == Some("Bot"),
        at: text(&v[at]),
        text: lines(v["body"].as_str().unwrap_or_default()),
        lines: vec![],
        says: None,
        known: known(v),
        url: v["html_url"].as_str().filter(|u| u.starts_with("https://github.com/")).map(String::from),
    }
}

/// A branch in an address. `feature/a` is one name, so its line goes along as `%2F`.
fn encoded(branch: &str) -> String {
    let plain = |b: u8| b.is_ascii_alphanumeric() || b"-_.~".contains(&b);
    branch.bytes().map(|b| if plain(b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

/// `Mon, 14 Dec 2026 06:59:00 GMT` in seconds since 1970.
fn seconds(date: &str) -> Option<i64> {
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let mut w = date.split_once(", ")?.1.split(' ');
    let day: i64 = w.next()?.parse().ok()?;
    let name = w.next()?;
    let month = MONTHS.iter().position(|m| *m == name)? as i64 + 1;
    let year: i64 = w.next()?.parse().ok()?;
    let mut clock = w.next()?.split(':').map(|n| n.parse::<i64>().ok());
    let (h, m, s) = (clock.next()??, clock.next()??, clock.next()??);
    // https://howardhinnant.github.io/date_algorithms.html
    let y = year - i64::from(month <= 2);
    let yoe = y.rem_euclid(400);
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    Some((y.div_euclid(400) * 146_097 + doe - 719_468) * 86_400 + h * 3600 + m * 60 + s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_time_of_an_answer_and_a_branch_in_an_address() {
        assert_eq!(seconds("Mon, 14 Dec 2026 06:59:00 GMT"), Some(1_797_231_540));
        assert_eq!(seconds("Thu, 01 Jan 1970 00:00:01 GMT"), Some(1));
        assert_eq!(seconds("yesterday"), None);
        assert_eq!(encoded("feature/a b#1"), "feature%2Fa%20b%231");
    }
}
