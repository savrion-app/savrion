//! Lists, one pull request, one issue and the logs of CI, as the protocol wants them.

use crate::{Github, lines, log, matters, one_line, points, problem, risk, text};
use protocol::*;
use serde_json::{Value, json};
use std::sync::Arc;

/// `owner/name` on github.com.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Repo(String);

impl Repo {
    pub fn named(name: &str) -> Option<Repo> {
        let fine = |p: &str| {
            !p.trim_matches('.').is_empty() && p.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
        };
        let (owner, rest) = name.split_once('/')?;
        (fine(owner) && fine(rest)).then(|| Repo(name.into()))
    }

    /// From the address of a remote. None: it isn't on github.com.
    pub fn of(url: &str) -> Option<Repo> {
        let url = url.trim();
        let (host, path) = match url.split_once("://") {
            Some((kind, rest)) if ["https", "ssh", "git", "http"].contains(&kind) => {
                let (host, path) = rest.split_once('/')?;
                (host.rsplit('@').next()?.split(':').next()?, path)
            }
            Some(_) => return None,
            None => {
                let (host, path) = url.split_once(':')?;
                (host.rsplit('@').next()?, path)
            }
        };
        if !["github.com", "www.github.com", "ssh.github.com"].iter().any(|h| host.eq_ignore_ascii_case(h)) {
            return None;
        }
        let path = path.trim_matches('/');
        Repo::named(path.strip_suffix(".git").unwrap_or(path))
    }

    pub fn name(&self) -> &str {
        &self.0
    }

    pub fn owner(&self) -> &str {
        self.0.split('/').next().unwrap_or_default()
    }

    pub fn url(&self) -> String {
        format!("https://github.com/{}", self.0)
    }

    // GitHub has no conditional edit or close. Hand off only the exact page to the browser.
    // The older issue PATCH operations can also target pulls, but cannot check a reviewed revision.
    fn pull_url(&self, number: u32, reported: &str) -> Option<String> {
        let expected = format!("{}/pull/{number}", self.url());
        (number > 0 && reported.eq_ignore_ascii_case(&expected)).then_some(expected)
    }
}

pub struct Lists {
    pub me: String,
    /// Its name as GitHub writes it.
    pub repo: String,
    pub can_write: bool,
    pub ways: Vec<MergeWay>,
    pub pulls: Vec<Pull>,
    pub merged: Vec<Pull>,
}

/// Everything a row needs.
const ROW: &str = "fragment Row on PullRequest {
  number title url state isDraft headRefOid headRefName baseRefName createdAt updatedAt mergedAt
  author { login } mergedBy { login } headRepository { nameWithOwner } isCrossRepository maintainerCanModify
  additions deletions changedFiles mergeable mergeStateStatus reviewDecision
  comments { totalCount } labels(first: 20) { nodes { name } }
  files(first: 100) { nodes { path additions deletions } }
  reviewThreads(first: 50) { nodes { isResolved } }
  latestOpinionatedReviews(first: 20) { nodes { state author { login } } }
  reviewRequests(first: 20) { nodes { requestedReviewer { ... on User { login } ... on Team { name } } } }
  closingIssuesReferences(first: 10) { nodes { number } }
  commits(last: 1) { nodes { commit { statusCheckRollup { contexts(first: 100) {
    pageInfo { hasNextPage endCursor } nodes { ...Check } } } } } }
}
";

/// One check.
pub(crate) const CHECK: &str = "fragment Check on StatusCheckRollupContext {
  __typename
  ... on CheckRun { databaseId name status conclusion startedAt completedAt detailsUrl title
    checkSuite { workflowRun { databaseId } } }
  ... on StatusContext { context state description targetUrl createdAt }
}";

const LISTS: &str = "query SavrionPulls($owner: String!, $name: String!, $after: String, $first: Boolean!) {
  viewer { login }
  repository(owner: $owner, name: $name) {
    nameWithOwner viewerPermission squashMergeAllowed mergeCommitAllowed rebaseMergeAllowed viewerDefaultMergeMethod
    open: pullRequests(states: OPEN, first: 50, after: $after, orderBy: { field: UPDATED_AT, direction: DESC }) {
      pageInfo { hasNextPage endCursor } nodes { ...Row } }
    merged: pullRequests(states: MERGED, first: 30, orderBy: { field: UPDATED_AT, direction: DESC })
      @include(if: $first) { nodes { number title url state headRefOid headRefName baseRefName createdAt updatedAt
        mergedAt author { login } mergedBy { login } additions deletions changedFiles
        closingIssuesReferences(first: 10) { nodes { number } } } }
  }
}
";

const PAGE: &str = "query SavrionPull($owner: String!, $name: String!, $number: Int!) {
  viewer { login }
  repository(owner: $owner, name: $name) { viewerPermission pullRequest(number: $number) { ...Row
    body fromRepo: headRepository { viewerPermission }
    talk: comments(last: 100) { totalCount nodes { databaseId author { login } body createdAt } }
    reviews(last: 100) { totalCount nodes { databaseId author { login } state body submittedAt } }
    threads: reviewThreads(last: 100) { totalCount nodes { isResolved isOutdated path line diffSide
      comments(first: 50) { totalCount nodes { databaseId author { login } body createdAt } } } }
  } }
}
";

impl Github {
    /// Recheck the active account without reusing the cached viewer or resetting throttling.
    pub fn fresh_viewer(&self) -> Result<String, Problem> {
        let reply = self.send("GET", "user", None)?;
        let me = text(&crate::parse(&reply.body)?["login"]);
        if me.is_empty() {
            return Err(problem(ProblemKind::GithubMoved, "Check the GitHub account again.", None));
        }
        Ok(me)
    }

    /// The login of the account. Asked once.
    pub fn me(&self) -> Result<String, Problem> {
        if let Some(me) = crate::lock(&self.me).clone() {
            return Ok(me);
        }
        let me = text(&self.get("user")?.0["login"]);
        *crate::lock(&self.me) = Some(me.clone());
        Ok(me)
    }

    /// All open pull requests and the last merged ones. None: nothing changed since the last time. `again`: read it all
    /// anyway, for what doesn't count as a change of the list, such as CI.
    pub fn pulls(&self, repo: &Repo, again: bool) -> Result<Option<Lists>, Problem> {
        let gate = format!("repos/{}/pulls?state=open&sort=updated&direction=desc&per_page=100", repo.name());
        let (_, same) = self.get(&gate)?;
        if same && !again {
            return Ok(None);
        }
        self.lists(repo).inspect_err(|_| {
            // The question after it failed, so next time this is still news.
            crate::lock(&self.kept).remove(&gate);
        })
    }

    fn lists(&self, repo: &Repo) -> Result<Option<Lists>, Problem> {
        let (owner, name) = repo.name().split_once('/').unwrap_or_default();
        let query = format!("{LISTS}{ROW}{CHECK}");
        let (mut lists, mut after) = (None::<Lists>, Value::Null);
        loop {
            let vars = json!({ "owner": owner, "name": name, "after": after, "first": lists.is_none() });
            let v = self.graph(&query, vars)?;
            let (me, r) = (text(&v["viewer"]["login"]), &v["repository"]);
            let open = all(&r["open"]["nodes"]).map(|p| self.row(repo, p, &me)).collect::<Result<Vec<Pull>, _>>()?;
            match &mut lists {
                Some(l) => l.pulls.extend(open),
                None => {
                    *crate::lock(&self.me) = Some(me.clone());
                    let mut merged: Vec<Pull> = all(&r["merged"]["nodes"]).map(|p| pull(repo, p, &me)).collect();
                    merged.sort_by(|a, b| b.merged.cmp(&a.merged));
                    lists = Some(Lists {
                        repo: text(&r["nameWithOwner"]),
                        can_write: may_push(r),
                        ways: ways(r),
                        pulls: open,
                        merged,
                        me,
                    });
                }
            }
            let page = &r["open"]["pageInfo"];
            if page["hasNextPage"].as_bool() != Some(true) {
                return Ok(lists);
            }
            after = page["endCursor"].clone();
        }
    }

    /// One of the list, with all of its checks.
    fn row(&self, repo: &Repo, p: &Value, me: &str) -> Result<Pull, Problem> {
        let mut pull = pull(repo, p, me);
        let checks = &p["commits"]["nodes"][0]["commit"]["statusCheckRollup"]["contexts"];
        if checks["pageInfo"]["hasNextPage"].as_bool() == Some(true) {
            pull.ci = self.all_checks(repo, pull.number, checks)?;
        }
        Ok(pull)
    }

    /// `pages` times 100 open issues, and if there are more. Pull requests aren't in it.
    pub fn issues(&self, repo: &Repo, pages: u32) -> Result<(Vec<Issue>, bool), Problem> {
        let me = self.me()?;
        let mut issues = vec![];
        for page in 1..=pages.max(1) {
            let path =
                format!("repos/{}/issues?state=open&sort=updated&direction=desc&per_page=100&page={page}", repo.name());
            let got = self.get(&path)?.0;
            issues.extend(all(&got).filter(|i| i["pull_request"].is_null()).map(|i| issue(i, &me)));
            if got.as_array().map_or(0, Vec::len) < 100 {
                return Ok((issues, false));
            }
        }
        Ok((issues, true))
    }

    /// One pull request. `known`: what we had, given back when nothing changed. CI is always looked at.
    pub fn page(&self, repo: &Repo, number: u32, known: Option<PullPage>, again: bool) -> Result<PullPage, Problem> {
        let (first, same) = self.get(&format!("repos/{}/pulls/{number}", repo.name()))?;
        let head = text(&first["head"]["sha"]);
        let checks = self.get(&format!("repos/{}/commits/{head}/check-runs?per_page=100", repo.name()));
        let states = self.get(&format!("repos/{}/commits/{head}/status", repo.name()));
        // A part that fails isn't a change, and the question after this says why.
        // The question is only about the first 100.
        let more = checks.as_ref().is_ok_and(|(v, _)| v["total_count"].as_u64().is_some_and(|n| n > 100));
        let ci = !more && [checks, states].iter().all(|r| r.as_ref().map_or(true, |(_, same)| *same));
        let known = known.filter(|k| k.pull.number == number && repo.pull_url(number, &k.pull.url).is_some());
        if let Some(k) = known.as_ref().filter(|k| same && ci && !again && k.pull.fits != Fits::Unknown) {
            return Ok(k.clone());
        }
        let (owner, name) = repo.name().split_once('/').unwrap_or_default();
        let vars = json!({ "owner": owner, "name": name, "number": number });
        let v = self.graph(&format!("{PAGE}{ROW}{CHECK}"), vars)?;
        let (me, p) = (text(&v["viewer"]["login"]), &v["repository"]["pullRequest"]);
        if number == 0 || p["number"].as_u64() != Some(u64::from(number)) {
            return Err(crate::not_there("no such pull request"));
        }
        let mut pull = self.row(repo, p, &me)?;
        let files = match known.filter(|k| k.pull.head == pull.head && k.pull.into == pull.into) {
            Some(k) => k.files,
            None => self.files(repo, number, pull.lines.files)?,
        };
        if files.len() > 100 {
            // The row only knows the first 100.
            let size = |f: &PullFile| (f.change.path.clone(), f.change.added + f.change.removed);
            let sizes: Vec<_> = files.iter().map(size).collect();
            (pull.risk, pull.risk_why, pull.matter) = risk::weigh(&sizes);
        }
        let why = |path: &String| {
            let found = || matters(path).map_or("one of the largest changes", |(_, why)| why).to_string();
            pull.matter.contains(path).then(found)
        };
        let files = files.into_iter().map(|f| PullFile { why: why(&f.change.path), ..f }).collect();
        let count = |v: &Value| v["totalCount"].as_u64().unwrap_or(0) as usize;
        let many = |v: &Value| count(v) > all(&v["nodes"]).count();
        let kind = |r: &Value| match r["state"].as_str() {
            Some("APPROVED") => ReviewKind::Approved,
            Some("CHANGES_REQUESTED") => ReviewKind::ChangesAsked,
            Some("DISMISSED") => ReviewKind::Dismissed,
            _ => ReviewKind::Comment,
        };
        let reviews = all(&p["reviews"]["nodes"])
            .filter(|r| r["state"].as_str() != Some("PENDING"))
            .map(|r| Review { kind: kind(r), said: said(r, "submittedAt") })
            // Answering a comment makes a review without words. The conversation has it already.
            .filter(|r| r.kind != ReviewKind::Comment || !r.said.text.trim().is_empty());
        let talks = all(&p["threads"]["nodes"]).map(|t| Talk {
            file: text(&t["path"]),
            line: t["line"].as_u64().map(|l| l as u32),
            old: t["diffSide"].as_str() == Some("LEFT"),
            solved: t["isResolved"].as_bool() == Some(true),
            outdated: t["isOutdated"].as_bool() == Some(true),
            said: all(&t["comments"]["nodes"]).map(|c| said(c, "createdAt")).collect(),
        });
        let ours = may_push(&v["repository"]);
        let can_push = match pull.fork {
            None => ours,
            Some(_) => may_push(&p["fromRepo"]) || (ours && p["maintainerCanModify"].as_bool() == Some(true)),
        };
        Ok(PullPage {
            text: lines(p["body"].as_str().unwrap_or_default()),
            files,
            comments: all(&p["talk"]["nodes"]).map(|c| said(c, "createdAt")).collect(),
            reviews: reviews.collect(),
            talks: talks.collect(),
            more: many(&p["talk"]) || many(&p["reviews"]) || many(&p["threads"]),
            can_push,
            pull,
        })
    }

    /// All files with their changes. GitHub gives at most 3,000.
    fn files(&self, repo: &Repo, number: u32, count: u32) -> Result<Vec<PullFile>, Problem> {
        let mut files = vec![];
        for page in 1..=count.div_ceil(100).clamp(1, 30) {
            let got = self.get(&format!("repos/{}/pulls/{number}/files?per_page=100&page={page}", repo.name()))?.0;
            files.extend(all(&got).map(file));
        }
        Ok(files)
    }

    pub fn issue(&self, repo: &Repo, number: u32) -> Result<IssuePage, Problem> {
        let me = self.me()?;
        let path = format!("repos/{}/issues/{number}", repo.name());
        let v = self.get(&path)?.0;
        if !v["pull_request"].is_null() {
            return Err(problem(ProblemKind::Other, "This is a pull request and not an issue.", None));
        }
        let mut comments = vec![];
        for page in 1..=number_at(&v, "comments").div_ceil(100) {
            let got = self.get(&format!("{path}/comments?per_page=100&page={page}"))?.0;
            comments.extend(all(&got).map(|c| Said {
                id: c["id"].to_string(),
                author: login(&c["user"]),
                at: text(&c["created_at"]),
                text: lines(c["body"].as_str().unwrap_or_default()),
            }));
        }
        let body = lines(v["body"].as_str().unwrap_or_default());
        let texts: Vec<&str> = std::iter::once(body.as_str()).chain(comments.iter().map(|c| c.text.as_str())).collect();
        let points = points::points(&texts);
        let open = v["state"].as_str() == Some("open");
        Ok(IssuePage { issue: issue(&v, &me), open, text: body, comments, more: false, points })
    }

    /// Why a check failed. From its log, and else from the notes it left on the files.
    pub fn why(&self, repo: &Repo, check: &str) -> Result<CiWhy, Problem> {
        let (mut why, broke) = match self.raw_log(repo, check) {
            Ok(log) => (log::why(&log), None),
            Err(p) => (CiWhy { line: None, after: vec![], at: 0, of: 0, place: None }, Some(p)),
        };
        if why.line.is_some() {
            return Ok(why);
        }
        let notes = self.get(&format!("repos/{}/check-runs/{}/annotations?per_page=50", repo.name(), id(check)?));
        let notes = notes.map_err(|p| broke.clone().unwrap_or(p))?.0;
        let real = |n: &&Value| {
            let message = n["message"].as_str().unwrap_or("exit code");
            n["annotation_level"].as_str() == Some("failure") && !message.contains("exit code")
        };
        let Some(n) = all(&notes).find(real) else {
            return broke.map_or(Ok(why), Err);
        };
        let message = lines(n["message"].as_str().unwrap_or_default());
        let mut rows = message.lines().map(one_line).filter(|l| !l.is_empty());
        why.line = rows.next();
        why.after = rows.take(3).collect();
        let file = text(&n["path"]);
        let ours = file.contains('.') && !file.starts_with(".github");
        why.place = ours.then(|| format!("{file}:{}", number_at(n, "start_line")));
        Ok(why)
    }

    /// The whole log, as the program wrote it.
    pub fn log(&self, repo: &Repo, check: &str) -> Result<String, Problem> {
        self.raw_log(repo, check).map(|l| log::plain(&l))
    }

    fn raw_log(&self, repo: &Repo, check: &str) -> Result<String, Problem> {
        // A check of GitHub Actions has the number of its job.
        let path = format!("repos/{}/actions/jobs/{}/logs", repo.name(), id(check)?);
        let a = self.send("GET", &path, None).map_err(|p| match p.kind {
            ProblemKind::GithubNoRights => {
                let text = "GitHub has no log of this check. It may be too old, or run somewhere else.";
                problem(ProblemKind::Other, text, p.detail)
            }
            _ => p,
        })?;
        Ok(String::from_utf8_lossy(&a.body).into_owned())
    }

    /// People who can be asked to review, without the user.
    pub fn people(&self, repo: &Repo) -> Result<Vec<String>, Problem> {
        let me = self.me()?;
        let got = self.get(&format!("repos/{}/assignees?per_page=100", repo.name()))?.0;
        let people = all(&got).filter(|p| p["type"].as_str() != Some("Bot")).map(login);
        Ok(people.filter(|p| *p != me).collect())
    }

    /// A pull request as GitHub's plain API gives it: always the newest commit, even when `page` has an older one.
    pub(crate) fn raw(&self, repo: &Repo, number: u32) -> Result<Arc<Value>, Problem> {
        Ok(self.get(&format!("repos/{}/pulls/{number}", repo.name()))?.0)
    }
}

pub(crate) fn id(check: &str) -> Result<&str, Problem> {
    if check.is_empty() || !check.bytes().all(|b| b.is_ascii_digit()) {
        return Err(problem(ProblemKind::Other, "GitHub doesn't know this.", Some(check.into())));
    }
    Ok(check)
}

pub(crate) fn all(v: &Value) -> impl Iterator<Item = &Value> {
    v.as_array().into_iter().flatten().filter(|v| !v.is_null())
}

fn number_at(v: &Value, name: &str) -> u32 {
    v[name].as_u64().unwrap_or(0) as u32
}

/// `ghost` is what GitHub itself shows for an account that is gone.
fn login(v: &Value) -> String {
    v["login"].as_str().map_or_else(|| "ghost".into(), one_line)
}

fn time(v: &Value) -> Option<String> {
    v.as_str().filter(|t| !t.starts_with("0001")).map(String::from)
}

fn names(v: &Value, name: &str) -> Vec<String> {
    all(v).filter_map(|n| n[name].as_str()).map(one_line).collect()
}

fn may_push(v: &Value) -> bool {
    ["ADMIN", "MAINTAIN", "WRITE"].contains(&v["viewerPermission"].as_str().unwrap_or_default())
}

/// The ways to merge that are allowed, the usual one of this account first.
fn ways(r: &Value) -> Vec<MergeWay> {
    let usual = text(&r["viewerDefaultMergeMethod"]);
    let mut ways = vec![
        (MergeWay::Squash, "squashMergeAllowed", "SQUASH"),
        (MergeWay::Merge, "mergeCommitAllowed", "MERGE"),
        (MergeWay::Rebase, "rebaseMergeAllowed", "REBASE"),
    ];
    ways.retain(|w| r[w.1].as_bool() != Some(false));
    ways.sort_by_key(|w| w.2 != usual);
    ways.into_iter().map(|w| w.0).collect()
}

fn said(v: &Value, at: &str) -> Said {
    Said {
        id: v["databaseId"].to_string(),
        author: login(&v["author"]),
        at: text(&v[at]),
        text: lines(v["body"].as_str().unwrap_or_default()),
    }
}

fn file(f: &Value) -> PullFile {
    let state = match f["status"].as_str() {
        Some("added" | "copied") => FileState::Added,
        Some("removed") => FileState::Removed,
        Some("renamed") => FileState::Renamed,
        _ => FileState::Changed,
    };
    let diff = f["patch"].as_str().map(String::from);
    let (added, removed) = (number_at(f, "additions"), number_at(f, "deletions"));
    let change = FileChange {
        path: text(&f["filename"]),
        from: f["previous_filename"].as_str().map(String::from),
        state,
        added,
        removed,
        binary: diff.is_none() && added + removed == 0 && state != FileState::Renamed,
        why: None,
        maybe: false,
    };
    PullFile { change, diff, why: None }
}

fn issue(v: &Value, me: &str) -> Issue {
    let people: Vec<String> = all(&v["assignees"]).map(login).collect();
    Issue {
        number: number_at(v, "number"),
        title: one_line(v["title"].as_str().unwrap_or_default()),
        url: text(&v["html_url"]),
        author: login(&v["user"]),
        labels: names(&v["labels"], "name"),
        mine: people.iter().any(|p| p == me),
        people,
        comments: number_at(v, "comments"),
        opened: text(&v["created_at"]),
        updated: text(&v["updated_at"]),
    }
}

fn pull(repo: &Repo, p: &Value, me: &str) -> Pull {
    let state = match p["state"].as_str() {
        Some("MERGED") => PullState::Merged,
        Some("CLOSED") => PullState::Closed,
        _ if p["isDraft"].as_bool() == Some(true) => PullState::Draft,
        _ => PullState::Open,
    };
    let fits = match (p["mergeable"].as_str(), p["mergeStateStatus"].as_str()) {
        (Some("CONFLICTING"), _) | (_, Some("DIRTY")) => Fits::Clash,
        (Some("MERGEABLE"), Some("BEHIND")) => Fits::Behind,
        (Some("MERGEABLE"), Some("BLOCKED")) => Fits::Blocked,
        (Some("MERGEABLE"), _) => Fits::Clean,
        _ => Fits::Unknown,
    };
    let who = |state: &str| -> Vec<String> {
        let reviews = all(&p["latestOpinionatedReviews"]["nodes"]);
        reviews.filter(|r| r["state"].as_str() == Some(state)).map(|r| login(&r["author"])).collect()
    };
    let (approved_by, changes_by) = (who("APPROVED"), who("CHANGES_REQUESTED"));
    let verdict = match p["reviewDecision"].as_str() {
        Some("APPROVED") => Verdict::Approved,
        Some("CHANGES_REQUESTED") => Verdict::ChangesAsked,
        Some("REVIEW_REQUIRED") => Verdict::Needed,
        // The repository has no rule. What people said still counts.
        _ if !changes_by.is_empty() => Verdict::ChangesAsked,
        _ if !approved_by.is_empty() => Verdict::Approved,
        _ => Verdict::None,
    };
    let asked: Vec<String> = all(&p["reviewRequests"]["nodes"])
        .filter_map(|r| r["requestedReviewer"]["login"].as_str().or(r["requestedReviewer"]["name"].as_str()))
        .map(one_line)
        .collect();
    let files: Vec<(String, u32)> = all(&p["files"]["nodes"])
        .map(|f| (text(&f["path"]), number_at(f, "additions") + number_at(f, "deletions")))
        .collect();
    let (risk, risk_why, matter) = risk::weigh(&files);
    let author = login(&p["author"]);
    let open = |t: &&Value| t["isResolved"].as_bool() == Some(false);
    let fork = p["isCrossRepository"].as_bool() == Some(true);
    let number = p["number"].as_u64().and_then(|n| u32::try_from(n).ok()).unwrap_or_default();
    Pull {
        number,
        title: one_line(p["title"].as_str().unwrap_or_default()),
        url: p["url"].as_str().and_then(|url| repo.pull_url(number, url)).unwrap_or_default(),
        mine: author == me,
        author,
        state,
        head: text(&p["headRefOid"]),
        branch: text(&p["headRefName"]),
        fork: fork.then(|| text(&p["headRepository"]["nameWithOwner"])),
        into: text(&p["baseRefName"]),
        lines: Lines {
            files: number_at(p, "changedFiles"),
            added: number_at(p, "additions"),
            removed: number_at(p, "deletions"),
        },
        opened: text(&p["createdAt"]),
        updated: text(&p["updatedAt"]),
        merged: time(&p["mergedAt"]),
        merged_by: p["mergedBy"]["login"].as_str().map(one_line),
        fits,
        verdict,
        approved_by,
        changes_by,
        asks_me: asked.iter().any(|a| a == me),
        asked,
        ci: ci(&p["commits"]["nodes"][0]["commit"]["statusCheckRollup"]["contexts"]["nodes"]),
        open_talks: all(&p["reviewThreads"]["nodes"]).filter(open).count() as u32,
        comments: number_at(&p["comments"], "totalCount"),
        labels: names(&p["labels"]["nodes"], "name"),
        closes: all(&p["closingIssuesReferences"]["nodes"]).map(|i| number_at(i, "number")).collect(),
        risk,
        risk_why,
        matter,
        read: vec![],
        merging: None,
        stopped: None,
    }
}

/// Failed ones first, then what runs, then the rest, each in GitHub's order.
pub(crate) fn ci(v: &Value) -> Vec<Ci> {
    let mut found: Vec<Ci> = all(v).map(check).collect();
    found.sort_by_key(|c| match c.state {
        CiState::Failed => 0,
        CiState::Running => 1,
        CiState::Waiting => 2,
        CiState::Passed => 3,
        CiState::Skipped => 4,
    });
    found
}

fn check(c: &Value) -> Ci {
    let words = |v: &Value| v.as_str().map(one_line).filter(|s| !s.is_empty());
    if c["__typename"].as_str() == Some("StatusContext") {
        let state = match c["state"].as_str() {
            Some("SUCCESS") => CiState::Passed,
            Some("ERROR" | "FAILURE") => CiState::Failed,
            _ => CiState::Running,
        };
        return Ci {
            id: None,
            run: None,
            name: words(&c["context"]).unwrap_or_default(),
            state,
            began: None,
            ended: time(&c["createdAt"]).filter(|_| state != CiState::Running),
            url: web(&c["targetUrl"]),
            says: words(&c["description"]),
        };
    }
    let state = match (c["status"].as_str(), c["conclusion"].as_str()) {
        (Some("COMPLETED"), Some("SUCCESS" | "NEUTRAL")) => CiState::Passed,
        (Some("COMPLETED"), Some("SKIPPED" | "STALE")) => CiState::Skipped,
        (Some("COMPLETED"), _) => CiState::Failed,
        (Some("IN_PROGRESS"), _) => CiState::Running,
        _ => CiState::Waiting,
    };
    let ours = match c["conclusion"].as_str() {
        Some("CANCELLED") => Some("someone stopped it"),
        Some("TIMED_OUT") => Some("it took too long"),
        Some("ACTION_REQUIRED") => Some("it waits for someone on GitHub"),
        _ => None,
    };
    let number = |v: &Value| v.as_u64().map(|n| n.to_string());
    let run = number(&c["checkSuite"]["workflowRun"]["databaseId"]);
    Ci {
        // Another service than GitHub Actions has no log on GitHub, but it can have notes.
        id: number(&c["databaseId"]),
        run,
        name: words(&c["name"]).unwrap_or_default(),
        state,
        began: time(&c["startedAt"]),
        ended: time(&c["completedAt"]),
        url: web(&c["detailsUrl"]),
        says: ours.map(String::from).or_else(|| words(&c["title"])),
    }
}

/// Only a real web address may become a link.
fn web(v: &Value) -> Option<String> {
    v.as_str().filter(|u| u.starts_with("https://") && !u.contains(char::is_whitespace)).map(String::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_of_repositories() {
        for url in [
            "https://github.com/tide/pool.git",
            "https://sam@github.com/tide/pool/",
            "git@github.com:tide/pool.git",
            "ssh://git@ssh.github.com:443/tide/pool.git",
        ] {
            assert_eq!(Repo::of(url).map(|r| r.0).as_deref(), Some("tide/pool"), "{url}");
        }
        for url in [
            "https://gitlab.com/tide/pool.git",
            "https://github.com.evil.example/tide/pool",
            "https://github.com/tide",
            "https://github.com/tide/../x",
            "https://github.com/tide/a?b=c",
            "C:\\code\\pool",
            "ext::sh -c x",
        ] {
            assert_eq!(Repo::of(url), None, "{url}");
        }
    }
}
