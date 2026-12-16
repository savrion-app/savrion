//! If CI really passed. The list of checks alone can't say that: GitHub gives it in parts, a job that waits for another
//! one isn't in it yet, and neither is a check that the branch demands and that nobody started.

use crate::read::{CHECK, all, ci};
use crate::{Github, Repo, one_line, text};
use protocol::*;
use serde_json::{Value, json};

/// May a merge that waits for CI go on?
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ready {
    /// With how many checks. GitHub can add one a moment later, so look twice.
    Yes(usize),
    /// Not yet, or it isn't sure. Says why.
    Wait(String),
    /// It can't anymore. Says why.
    No(String),
}

/// GitHub never gives more at once.
const ASK: &str =
    "query SavrionChecks($owner: String!, $name: String!, $number: Int!, $checks: String, $suites: String) {
  repository(owner: $owner, name: $name) { pullRequest(number: $number) {
    state isDraft headRefOid baseRefName mergeable mergeStateStatus
    baseRef { refUpdateRule { requiredStatusCheckContexts }
      rules(first: 100) { totalCount nodes { parameters { __typename
        ... on RequiredStatusChecksParameters { requiredStatusChecks { context } } } } } }
    commits(last: 1) { nodes { commit { oid
      checkSuites(first: 100, after: $suites) { totalCount pageInfo { hasNextPage endCursor } nodes {
        status conclusion app { name } workflowRun { workflow { name } } checkRuns(first: 1) { totalCount } } }
      statusCheckRollup { state contexts(first: 100, after: $checks) {
        totalCount pageInfo { hasNextPage endCursor } nodes { ...Check } } }
    } } }
  } }
}
";

/// The parts of a list that comes in pieces.
#[derive(Default)]
struct Pieces {
    all: Vec<Value>,
    after: Value,
    /// GitHub said that there is more, or another number than what came.
    open: bool,
    began: bool,
}

impl Pieces {
    fn add(&mut self, v: &Value) {
        if self.began && !self.open {
            return;
        }
        self.began = true;
        self.all.extend(all(&v["nodes"]).cloned());
        let next = &v["pageInfo"];
        let more = next["hasNextPage"].as_bool() == Some(true) && next["endCursor"] != self.after;
        (self.open, self.after) = (more, next["endCursor"].clone());
    }

    fn whole(&self, v: &Value) -> bool {
        !self.open && v["totalCount"].as_u64().is_some_and(|n| n as usize == self.all.len())
    }
}

impl Github {
    /// Asks GitHub everything there is to know about CI of exactly this commit, right now.
    pub fn ready(&self, repo: &Repo, number: u32, head: &str, into: &str) -> Result<Ready, Problem> {
        let (owner, name) = repo.name().split_once('/').unwrap_or_default();
        let (mut checks, mut suites) = (Pieces::default(), Pieces::default());
        loop {
            let vars = json!({
                "owner": owner, "name": name, "number": number, "checks": checks.after, "suites": suites.after,
            });
            // A part that GitHub may not tell would look like nothing is there.
            let v = self.graph_whole(&format!("{ASK}{CHECK}"), vars)?;
            let p = &v["repository"]["pullRequest"];
            let commit = &p["commits"]["nodes"][0]["commit"];
            let rollup = &commit["statusCheckRollup"];
            if let Some(no) = moved(p, commit, head, into) {
                return Ok(Ready::No(no));
            }
            checks.add(&rollup["contexts"]);
            suites.add(&commit["checkSuites"]);
            if checks.open || suites.open {
                continue;
            }
            // Without any check there is no list of them, and that has its own words.
            let whole = (rollup.is_null() || checks.whole(&rollup["contexts"])) && suites.whole(&commit["checkSuites"]);
            return Ok(judge(p, &rollup["state"], &ci(&json!(checks.all)), &suites.all, whole));
        }
    }

    /// The checks of a row that has more of them than the first part.
    pub(crate) fn all_checks(&self, repo: &Repo, number: u32, first: &Value) -> Result<Vec<Ci>, Problem> {
        let (owner, name) = repo.name().split_once('/').unwrap_or_default();
        let mut checks = Pieces::default();
        checks.add(first);
        // The suites that came along aren't used here.
        while checks.open {
            let vars =
                json!({ "owner": owner, "name": name, "number": number, "checks": checks.after, "suites": null });
            let v = self.graph(&format!("{ASK}{CHECK}"), vars)?;
            let commit = &v["repository"]["pullRequest"]["commits"]["nodes"][0]["commit"];
            checks.add(&commit["statusCheckRollup"]["contexts"]);
        }
        Ok(ci(&json!(checks.all)))
    }
}

/// Our words when it isn't what the user clicked on anymore.
fn moved(p: &Value, commit: &Value, head: &str, into: &str) -> Option<String> {
    if text(&p["headRefOid"]) != head || text(&commit["oid"]) != head {
        return Some("There are new commits, so it isn't merged. Read them first.".into());
    }
    let now = text(&p["baseRefName"]);
    if now != into {
        return Some(format!("It goes into {} now and not into {into}, so it isn't merged.", one_line(&now)));
    }
    match p["state"].as_str() {
        _ if p["isDraft"].as_bool() == Some(true) => Some("It's a draft again, so it isn't merged.".into()),
        Some("OPEN") => None,
        _ => Some("It isn't open anymore, so it isn't merged.".into()),
    }
}

fn judge(p: &Value, state: &Value, ci: &[Ci], suites: &[Value], whole: bool) -> Ready {
    let wait = |text: String| Ready::Wait(text);
    if let Some(c) = ci.iter().find(|c| c.state == CiState::Failed) {
        return Ready::No(format!("“{}” failed, so it isn't merged.", c.name));
    }
    let busy: Vec<&Ci> = ci.iter().filter(|c| matches!(c.state, CiState::Running | CiState::Waiting)).collect();
    match busy[..] {
        [] => {}
        [c] => return wait(format!("“{}” isn't done yet.", c.name)),
        [c, ..] => return wait(format!("“{}” and {} more aren't done yet.", c.name, busy.len() - 1)),
    }
    for s in suites {
        // Some apps always have an empty one, which never begins.
        let runs = s["checkRuns"]["totalCount"].as_u64().unwrap_or(0) > 0;
        if !runs && s["workflowRun"].is_null() {
            continue;
        }
        let name = s["workflowRun"]["workflow"]["name"].as_str().or(s["app"]["name"].as_str()).unwrap_or("CI");
        let name = one_line(name);
        match (s["status"].as_str(), s["conclusion"].as_str()) {
            (Some("COMPLETED"), Some("STARTUP_FAILURE")) => {
                return Ready::No(format!("“{name}” couldn't start, so it isn't merged."));
            }
            (Some("COMPLETED"), Some("ACTION_REQUIRED")) => {
                return wait(format!("“{name}” waits for someone to allow it on GitHub."));
            }
            (Some("COMPLETED"), _) => {}
            _ => return wait(format!("“{name}” still has jobs that have to begin.")),
        }
    }
    let there = |name: &str| ci.iter().any(|c| c.name == one_line(name));
    let base = &p["baseRef"];
    let old = all(&base["refUpdateRule"]["requiredStatusCheckContexts"]).filter_map(Value::as_str);
    let rules = all(&base["rules"]["nodes"]).flat_map(|r| all(&r["parameters"]["requiredStatusChecks"]));
    let mut asked = old.chain(rules.filter_map(|c| c["context"].as_str()));
    if let Some(name) = asked.find(|name| !there(name)) {
        return wait(format!("“{}” has to pass too, and hasn't started.", one_line(name)));
    }
    let rules = &base["rules"];
    if !whole || rules["totalCount"].as_u64().is_some_and(|n| n as usize > all(&rules["nodes"]).count()) {
        return wait("GitHub didn't tell all checks. Savrion asks again.".into());
    }
    match state.as_str() {
        Some("SUCCESS") => {}
        Some("FAILURE" | "ERROR") => return Ready::No("CI failed, so it isn't merged.".into()),
        Some(_) => return wait("A check that has to pass hasn't started.".into()),
        // No checks at all: GitHub may not have made them yet.
        None => return wait("No check has started yet.".into()),
    }
    let into = one_line(&text(&p["baseRefName"]));
    match (p["mergeable"].as_str(), p["mergeStateStatus"].as_str()) {
        (Some("CONFLICTING"), _) | (_, Some("DIRTY")) => {
            Ready::No(format!("It doesn't fit on {into} anymore, so it isn't merged."))
        }
        (Some("MERGEABLE"), Some("CLEAN" | "HAS_HOOKS")) => Ready::Yes(ci.len()),
        (_, Some("BEHIND")) => {
            Ready::No(format!("{into} has newer commits that have to come into this branch first, so it isn't merged."))
        }
        (_, Some("BLOCKED")) => {
            wait("CI passed, but GitHub still holds it back. Maybe someone has to approve it.".into())
        }
        _ => wait("CI passed. GitHub is still working out if it can merge.".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(name: &str, state: CiState) -> Ci {
        Ci { id: None, run: None, name: name.into(), state, began: None, ended: None, url: None, says: None }
    }

    fn good() -> Value {
        json!({ "mergeable": "MERGEABLE", "mergeStateStatus": "CLEAN", "baseRefName": "main", "baseRef": { "rules": null } })
    }

    fn suite(status: &str, conclusion: Option<&str>, runs: u32) -> Value {
        json!({ "status": status, "conclusion": conclusion, "app": { "name": "GitHub Actions" },
            "workflowRun": { "workflow": { "name": "Release" } }, "checkRuns": { "totalCount": runs } })
    }

    #[test]
    fn only_what_is_sure_goes_on() {
        let done = [run("test", CiState::Passed), run("docs", CiState::Skipped)];
        let yes = json!("SUCCESS");
        let is = |p: &Value, state: &Value, ci: &[Ci], suites: &[Value], whole| judge(p, state, ci, suites, whole);
        assert_eq!(is(&good(), &yes, &done, &[suite("COMPLETED", Some("SUCCESS"), 2)], true), Ready::Yes(2));

        let waits = |r: Ready, word: &str| match r {
            Ready::Wait(t) => assert!(t.contains(word), "{t}"),
            other => panic!("{word}: {other:?}"),
        };
        let stops = |r: Ready, word: &str| match r {
            Ready::No(t) => assert!(t.contains(word), "{t}"),
            other => panic!("{word}: {other:?}"),
        };
        waits(is(&good(), &Value::Null, &[], &[], true), "No check");
        waits(is(&good(), &yes, &done, &[], false), "all checks");
        waits(is(&good(), &yes, &[run("test", CiState::Waiting)], &[], true), "isn't done");
        // A job that waits for another one isn't a check yet, but what it belongs to isn't done.
        waits(is(&good(), &yes, &done, &[suite("IN_PROGRESS", None, 1)], true), "“Release” still has jobs");
        waits(is(&good(), &yes, &done, &[suite("QUEUED", None, 0)], true), "“Release” still has jobs");
        waits(is(&good(), &yes, &done, &[suite("COMPLETED", Some("ACTION_REQUIRED"), 0)], true), "allow");
        stops(is(&good(), &yes, &done, &[suite("COMPLETED", Some("STARTUP_FAILURE"), 0)], true), "couldn't start");
        // An app that has nothing to say here.
        let empty = json!({ "status": "QUEUED", "app": { "name": "Other" }, "checkRuns": { "totalCount": 0 } });
        assert_eq!(is(&good(), &yes, &done, &[empty], true), Ready::Yes(2));

        // Demanded by the branch, the old way and the new way.
        let mut p = good();
        p["baseRef"]["refUpdateRule"] = json!({ "requiredStatusCheckContexts": ["test", "deploy"] });
        waits(is(&p, &yes, &done, &[], true), "“deploy”");
        let mut p = good();
        let one = json!({ "parameters": { "requiredStatusChecks": [{ "context": "sign" }] } });
        p["baseRef"]["rules"] = json!({ "totalCount": 2, "nodes": [{ "parameters": null }, one] });
        waits(is(&p, &yes, &done, &[], true), "“sign”");
        waits(is(&good(), &json!("EXPECTED"), &done, &[], true), "hasn't started");
        stops(is(&good(), &json!("FAILURE"), &done, &[], true), "CI failed");
        stops(is(&good(), &yes, &[run("test", CiState::Failed)], &[], true), "“test” failed");

        for (state, word) in [("BLOCKED", "holds it back"), ("UNKNOWN", "working out"), ("UNSTABLE", "working out")] {
            let mut p = good();
            p["mergeStateStatus"] = json!(state);
            waits(is(&p, &yes, &done, &[], true), word);
        }
        for (state, word) in [("BEHIND", "newer commits"), ("DIRTY", "doesn't fit")] {
            let mut p = good();
            p["mergeStateStatus"] = json!(state);
            stops(is(&p, &yes, &done, &[], true), word);
        }
    }
}
