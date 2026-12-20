//! Everything against a pretend `gh` with made-up data. Nothing here reaches GitHub.

use github::{Gh, Github, NewPull, Ready, Repo, SignIn};
use protocol::*;
use serde_json::{Value, json};
use std::path::PathBuf;

struct Pretend {
    dir: tempfile::TempDir,
    gh: Gh,
    hub: Github,
    repo: Repo,
}

fn exe() -> PathBuf {
    let me = std::env::current_exe().unwrap();
    let exe = me
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("examples")
        .join(format!("pretend-gh{}", std::env::consts::EXE_SUFFIX));
    // `cargo test --test talks` leaves an old one there.
    let changed = |p: &std::path::Path| std::fs::metadata(p).and_then(|m| m.modified()).ok();
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/pretend-gh.rs");
    assert!(changed(&exe) >= changed(&source), "first: cargo build -p github --example pretend-gh");
    exe
}

impl Pretend {
    /// Each test is its own folder. The program finds it because it's called by a name that says so.
    fn new() -> Pretend {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("answers.json"), include_str!("pool.json")).unwrap();
        let gh = Gh::only(Some(exe()), dir.path()).with("PRETEND_GH_DIR", dir.path());
        Pretend { hub: Github::new(Box::new(gh.clone())), gh, dir, repo: Repo::named("tide/pool").unwrap() }
    }

    fn mode(&self, mode: &str) {
        std::fs::write(self.dir.path().join("mode"), mode).unwrap();
    }

    fn set(&self, key: &str, value: Value) {
        let file = self.dir.path().join("answers.json");
        let mut all: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        all[key] = value;
        std::fs::write(file, all.to_string()).unwrap();
    }

    fn calls(&self) -> Vec<Value> {
        let text = std::fs::read_to_string(self.dir.path().join("calls.jsonl")).unwrap_or_default();
        text.lines().map(|l| serde_json::from_str(l).unwrap()).collect()
    }

    /// The last thing that was asked, and with what.
    fn last(&self) -> (String, Value) {
        let last = self.calls().pop().unwrap();
        (last["key"].as_str().unwrap().into(), last["body"].clone())
    }
}

#[test]
fn lists_and_only_what_changed() {
    let p = Pretend::new();
    let l = p.hub.pulls(&p.repo, false).unwrap().unwrap();
    assert_eq!((l.me.as_str(), l.repo.as_str(), l.can_write), ("sam", "tide/pool", true));
    assert_eq!(l.ways, [MergeWay::Squash, MergeWay::Merge]);
    assert_eq!(l.merged[0].merged_by.as_deref(), Some("sam"));
    let [mine, asked, fork] = &l.pulls[..] else { panic!("{:?}", l.pulls.len()) };
    assert!(mine.mine && !mine.asks_me && mine.verdict == Verdict::Needed && mine.fits == Fits::Blocked);
    assert_eq!(
        (mine.ci[0].name.as_str(), mine.ci[0].state),
        ("migrations", CiState::Failed),
        "the failed one is first"
    );
    assert_eq!((mine.ci[0].run.as_deref(), mine.closes.as_slice()), (Some("7001"), &[389][..]));
    assert!(asked.asks_me && asked.risk == Risk::High && asked.open_talks == 1);
    assert_eq!(asked.title, "Refunds send a mail", "nothing that turns the text around");
    assert_eq!(asked.matter, ["server/payments/refunds.ts", "web/RefundMail.tsx"]);
    assert_eq!((fork.state, fork.fork.as_deref()), (PullState::Draft, Some("kofi/pool")));
    assert_eq!((fork.ci[0].state, fork.ci[0].url.as_deref()), (CiState::Running, None), "only a web address is a link");

    // Nothing changed: one question that GitHub doesn't count, and no second one.
    let before = p.calls().len();
    assert!(p.hub.pulls(&p.repo, false).unwrap().is_none());
    assert_eq!(p.calls().len(), before + 1);
    assert_eq!(p.calls().last().unwrap()["again"], true);
    assert!(p.hub.pulls(&p.repo, true).unwrap().is_some());

    let (issues, more) = p.hub.issues(&p.repo, 0).unwrap();
    assert_eq!(issues.iter().map(|i| (i.number, i.mine)).collect::<Vec<_>>(), [(389, true), (391, false)]);
    assert!(!more);
}

#[test]
fn a_list_that_failed_halfway_is_asked_again() {
    let p = Pretend::new();
    let good: Value = serde_json::from_str(include_str!("pool.json")).unwrap();
    p.set("graphql SavrionPulls", json!({ "status": 502, "body": { "message": "Bad gateway" } }));
    assert_eq!(p.hub.pulls(&p.repo, false).err().unwrap().kind, ProblemKind::Offline);
    p.set("graphql SavrionPulls", good["graphql SavrionPulls"].clone());
    assert!(p.hub.pulls(&p.repo, false).unwrap().is_some(), "nothing changed, but we never saw it");
}

#[test]
fn one_pull_request_and_one_issue() {
    let p = Pretend::new();
    let page = p.hub.page(&p.repo, 418, None, false).unwrap();
    assert_eq!((page.files.len(), page.comments.len(), page.can_push, page.more), (3, 1, true, false));
    assert_eq!(page.files[0].why.as_deref(), Some("handles money"));
    assert_eq!(page.files[2].why, None, "a test");
    assert_eq!(page.reviews.len(), 1, "a review without words is only its comments");
    assert_eq!((page.talks[0].line, page.talks[0].said[0].id.as_str()), (Some(12), "51"));
    let before = p.calls().len();
    let same = p.hub.page(&p.repo, 418, Some(page.clone()), false).unwrap();
    assert!(same == page && p.calls()[before..].iter().all(|c| c["again"] == true), "only questions if it changed");

    let issue = p.hub.issue(&p.repo, 389).unwrap();
    assert_eq!(issue.points, ["The basket stays", "There is a test"]);
    assert_eq!((issue.comments.len(), issue.comments[1].author.as_str()), (2, "ghost"));
    assert!(p.hub.issue(&p.repo, 418).is_err(), "a pull request is no issue");
    assert_eq!(p.hub.people(&p.repo).unwrap(), ["mira"], "not the user and no programs");
}

fn check(name: &str, status: &str, conclusion: Option<&str>) -> Value {
    json!({ "__typename": "CheckRun", "databaseId": 1, "name": name, "status": status, "conclusion": conclusion })
}

#[test]
fn the_check_after_the_first_hundreds_is_seen_too() {
    let p = Pretend::new();
    let mut all: Vec<Value> = (0..250).map(|n| check(&format!("job {n}"), "COMPLETED", Some("SUCCESS"))).collect();
    all.push(check("the last one", "COMPLETED", Some("FAILURE")));
    let good: Value = serde_json::from_str(include_str!("pool.json")).unwrap();
    for (key, to) in [
        ("graphql SavrionPulls", "/body/data/repository/open/nodes/1"),
        ("graphql SavrionPull", "/body/data/repository/pullRequest"),
    ] {
        let mut answer = good[key].clone();
        let one = answer.pointer_mut(to).unwrap();
        one["commits"]["nodes"][0]["commit"]["statusCheckRollup"]["contexts"]["nodes"] = json!(all);
        // The rest is asked for this one alone.
        let one = one.clone();
        p.set("graphql SavrionChecks", json!({ "body": { "data": { "repository": { "pullRequest": one } } } }));
        p.set(key, answer);
    }
    let page = p.hub.page(&p.repo, 418, None, false).unwrap().pull;
    assert_eq!((page.ci.len(), page.ci[0].name.as_str(), page.ci[0].state), (251, "the last one", CiState::Failed));
    let list = p.hub.pulls(&p.repo, false).unwrap().unwrap();
    assert_eq!((list.pulls[1].ci.len(), list.pulls[1].ci[0].state), (251, CiState::Failed));
}

#[test]
fn ci_is_only_ready_when_github_told_everything() {
    let p = Pretend::new();
    let head = "b".repeat(40);
    let ask = || p.hub.ready(&p.repo, 418, &head, "main").unwrap();
    let set = |change: &dyn Fn(&mut Value)| {
        let checks: Vec<Value> = (0..130).map(|n| check(&format!("job {n}"), "COMPLETED", Some("SUCCESS"))).collect();
        let mut one = json!({ "state": "OPEN", "headRefOid": head, "baseRefName": "main", "mergeable": "MERGEABLE",
            "mergeStateStatus": "CLEAN", "baseRef": {}, "commits": { "nodes": [{ "commit": { "oid": head,
            "checkSuites": { "nodes": [] }, "statusCheckRollup": { "state": "SUCCESS", "contexts": { "nodes": checks } } } }] } });
        change(&mut one);
        p.set("graphql SavrionChecks", json!({ "body": { "data": { "repository": { "pullRequest": one } } } }));
    };
    set(&|_| {});
    assert_eq!(ask(), Ready::Yes(130));
    let nodes = "/commits/nodes/0/commit/statusCheckRollup/contexts/nodes";
    set(&|p| p.pointer_mut(nodes).unwrap()[129] = check("the last one", "COMPLETED", Some("FAILURE")));
    assert!(matches!(ask(), Ready::No(t) if t.contains("the last one")));
    set(&|p| p.pointer_mut(nodes).unwrap()[129] = check("the last one", "QUEUED", None));
    assert!(matches!(ask(), Ready::Wait(t) if t.contains("the last one")));
    // More than a hundred suites too, and the last one still has work.
    set(&|p| {
        let suite = |status: &str| json!({ "status": status, "workflowRun": { "workflow": { "name": "Build" } } });
        let mut all = vec![suite("COMPLETED"); 120];
        all.push(suite("IN_PROGRESS"));
        p["commits"]["nodes"][0]["commit"]["checkSuites"]["nodes"] = json!(all);
    });
    assert!(matches!(ask(), Ready::Wait(t) if t.contains("“Build”")));
    set(&|p| p["baseRefName"] = json!("staging"));
    assert!(matches!(ask(), Ready::No(t) if t.contains("staging")));
    set(&|p| p["headRefOid"] = json!("f".repeat(40)));
    assert!(matches!(ask(), Ready::No(t) if t.contains("new commits")));
    // A part that GitHub may not tell isn't the same as nothing.
    let error = json!([{ "type": "FORBIDDEN", "path": ["repository"], "message": "Resource not accessible" }]);
    p.set(
        "graphql SavrionChecks",
        json!({ "body": { "data": { "repository": { "pullRequest": {} } }, "errors": error } }),
    );
    assert!(p.hub.ready(&p.repo, 418, &head, "main").is_err());
}

#[test]
fn why_a_check_failed() {
    let p = Pretend::new();
    let why = p.hub.why(&p.repo, "9002").unwrap();
    let line = why.line.unwrap();
    assert!(line.contains("ERROR: function gen_random_uuid() does not exist"), "{line}");
    assert_eq!((why.at, why.of, why.place.as_deref()), (4, 6, Some("migrations/0043_fill_keys.sql:2")));
    let log = p.hub.log(&p.repo, "9002").unwrap();
    assert!(log.starts_with("##[group]Run npm run migrate\n") && !log.contains('\u{1b}'));
    // No log, but it left a note.
    let why = p.hub.why(&p.repo, "9011").unwrap();
    assert_eq!((why.line.as_deref(), why.place.as_deref()), (Some("'x' is never used"), Some("web/a.ts:4")));
    // Neither.
    assert!(p.hub.why(&p.repo, "9999").unwrap_err().text.contains("no log"));
    assert!(p.hub.why(&p.repo, "../../user").is_err());
}

#[test]
fn each_thing_that_can_be_wrong_has_its_own_words() {
    let p = Pretend::new();
    let ask = || p.hub.pulls(&p.repo, true).err().unwrap();
    p.mode("signed out");
    assert_eq!(ask().kind, ProblemKind::GithubSignedOut);
    p.mode("offline");
    assert_eq!(ask().kind, ProblemKind::Offline);
    p.mode("");
    let gate = "GET repos/tide/pool/pulls?state=open&sort=updated&direction=desc&per_page=100";
    p.set(gate, json!({ "status": 401, "body": { "message": "Bad credentials" } }));
    assert_eq!(ask().kind, ProblemKind::GithubSignedOut);
    p.set(gate, json!({ "status": 404, "body": { "message": "Not Found" } }));
    assert_eq!(ask().kind, ProblemKind::GithubNoRights);
    p.set(
        gate,
        json!({ "status": 403, "body": { "message": "Resource protected by organization SAML enforcement." } }),
    );
    assert!(ask().text.contains("organisation"));
    p.set(gate, json!({ "text": "not json" }));
    assert!(ask().text.contains("can't read"));
    let gone = Github::new(Box::new(Gh::only(None, p.dir.path())));
    assert_eq!(gone.pulls(&p.repo, false).err().unwrap().kind, ProblemKind::GithubMissing);
}

#[test]
fn github_asks_to_wait_and_nothing_goes_out() {
    let p = Pretend::new();
    p.mode("limited");
    assert_eq!(p.hub.me().unwrap_err().kind, ProblemKind::GithubWait);
    assert!(p.hub.waits().is_some());
    p.mode("");
    assert_eq!(p.hub.issues(&p.repo, 1).err().unwrap().kind, ProblemKind::GithubWait);
    assert_eq!(p.calls().len(), 1, "it isn't even asked");
    p.hub.forget();
    assert_eq!(p.hub.me().unwrap(), "sam");
    let slow =
        json!({ "status": 403, "heads": { "Retry-After": "120" }, "body": { "message": "secondary rate limit" } });
    p.set("POST repos/tide/pool/issues/418/comments", slow);
    let post = Post::Comment { number: 418, text: "Hi".into() };
    assert_eq!(p.hub.post(&p.repo, &post).unwrap_err().kind, ProblemKind::GithubWait);
}

#[test]
fn issue_changes_refuse_pulls_but_allow_pull_comments() {
    let p = Pretend::new();
    p.set("GET repos/tide/pool", json!({ "body": { "full_name": "tide/pool" } }));
    for post in [
        Post::Edit { number: 418, title: Some("Other title".into()), text: None },
        Post::Close { number: 418 },
        Post::Reopen { number: 418 },
    ] {
        assert!(p.hub.post(&p.repo, &post).is_err(), "{post:?}");
    }
    assert!(p.calls().iter().all(|c| c["key"].as_str().unwrap().starts_with("GET ")));
    p.hub.post(&p.repo, &Post::Comment { number: 418, text: "Thanks".into() }).unwrap();
    assert_eq!(p.last(), ("POST repos/tide/pool/issues/418/comments".into(), json!({ "body": "Thanks" })));
}

#[test]
fn issue_changes_stop_when_the_repository_cannot_be_confirmed() {
    let p = Pretend::new();
    let repo = "GET repos/tide/pool";
    p.set("PATCH repos/tide/pool/issues/389", json!({ "body": { "number": 389 } }));
    for reply in [
        json!({ "status": 502, "body": {} }),
        json!({ "status": 202, "body": { "full_name": "tide/pool" } }),
        json!({ "body": {} }),
        json!({ "body": { "full_name": false } }),
        json!({ "body": { "full_name": "other/project" } }),
    ] {
        p.set(repo, reply.clone());
        for post in [
            Post::Edit { number: 389, title: None, text: Some("New words".into()) },
            Post::Close { number: 389 },
            Post::Reopen { number: 389 },
        ] {
            let before = p.calls().len();
            assert!(p.hub.post(&p.repo, &post).is_err(), "{post:?} with {reply}");
            let calls = p.calls();
            assert_eq!(calls.len(), before + 1);
            assert_eq!(calls[before]["key"], repo);
        }
    }
}

#[test]
fn issue_changes_require_the_exact_issue_before_each_write() {
    let p = Pretend::new();
    p.set("GET repos/tide/pool", json!({ "body": { "full_name": "Tide/Pool" } }));
    let get = "GET repos/tide/pool/issues/389";
    let patch = "PATCH repos/tide/pool/issues/389";
    let url = "https://github.com/Tide/Pool/issues/389";
    p.set(patch, json!({ "body": { "html_url": url } }));
    p.set(get, json!({ "body": { "number": 389, "html_url": url } }));
    for (post, expected) in [
        (Post::Edit { number: 389, title: Some("Title".into()), text: None }, json!({ "title": "Title" })),
        (Post::Edit { number: 389, title: None, text: Some("Body".into()) }, json!({ "body": "Body" })),
        (Post::Close { number: 389 }, json!({ "state": "closed" })),
        (Post::Reopen { number: 389 }, json!({ "state": "open" })),
    ] {
        let before = p.calls().len();
        p.hub.post(&p.repo, &post).unwrap();
        let calls = p.calls();
        let new = &calls[before..];
        assert_eq!(new[0]["key"], "GET repos/tide/pool");
        assert!(new.iter().any(|c| c["key"] == get));
        assert_eq!(new.iter().filter(|c| c["key"] == patch).count(), 1);
        assert_eq!(p.last(), (patch.into(), expected));
    }

    let before = p.calls().len();
    for body in [
        json!({ "number": 389, "html_url": url, "pull_request": null }),
        json!({ "number": 389, "html_url": "https://github.com/tide/pool/pull/389" }),
        json!({ "number": 389, "html_url": "https://github.com/other/pool/issues/389" }),
        json!({ "number": 390, "html_url": url }),
        json!({ "number": 389 }),
        json!({ "html_url": url }),
    ] {
        p.set(get, json!({ "body": body }));
        assert!(p.hub.post(&p.repo, &Post::Close { number: 389 }).is_err(), "{body}");
    }
    p.mode("offline");
    assert!(p.hub.post(&p.repo, &Post::Reopen { number: 389 }).is_err());
    assert!(p.calls()[before..].iter().all(|c| c["key"].as_str().unwrap().starts_with("GET ")));
}

#[test]
fn posts_are_exactly_what_was_clicked() {
    let p = Pretend::new();
    let post = |post: Post| p.hub.post(&p.repo, &post);
    let (url, _) = post(Post::Comment { number: 418, text: "Looks good\n\n@mira \"quotes\" é".into() }).unwrap();
    assert_eq!(url.as_deref(), Some("https://github.com/tide/pool/pull/418#issuecomment-99"));
    let (key, body) = p.last();
    assert_eq!(key, "POST repos/tide/pool/issues/418/comments");
    assert_eq!(body, json!({ "body": "Looks good\n\n@mira \"quotes\" é" }));

    post(Post::Answer { number: 418, to: "51".into(), text: "It tries again.".into() }).unwrap();
    assert_eq!(p.last().0, "POST repos/tide/pool/pulls/418/comments/51/replies");

    let line = LineComment { file: "web/RefundMail.tsx".into(), line: 11, old: false, text: "Why?".into() };
    let review = |head: &str| Post::Review {
        number: 418,
        head: head.into(),
        kind: ReviewKind::ChangesAsked,
        text: String::new(),
        lines: vec![line.clone()],
    };
    post(review(&"b".repeat(40))).unwrap();
    let (_, body) = p.last();
    assert_eq!((&body["event"], &body["commit_id"]), (&json!("REQUEST_CHANGES"), &json!("b".repeat(40))));
    let want = json!([{ "path": "web/RefundMail.tsx", "line": 11, "side": "RIGHT", "body": "Why?" }]);
    assert_eq!(body["comments"], want);
    // Someone pushed since: nothing is posted about what the user didn't see.
    assert_eq!(post(review(&"f".repeat(40))).unwrap_err().kind, ProblemKind::GithubMoved);
    assert!(p.last().0.starts_with("GET "));

    let before = p.calls().len();
    assert!(post(Post::Comment { number: 418, text: "  ".into() }).is_err());
    assert!(post(Post::Answer { number: 418, to: "51/../9".into(), text: "x".into() }).is_err());
    assert_eq!(p.calls().len(), before);

    // GitHub broke, maybe after it did this. Never just "try again".
    let key = "POST repos/tide/pool/issues/418/comments";
    p.set(key, json!({ "status": 502, "body": { "message": "Bad gateway" } }));
    let text = post(Post::Comment { number: 418, text: "Hi".into() }).unwrap_err().text;
    assert!(text.contains("Look on GitHub"), "{text}");

    post(Post::Ready { number: 420 }).unwrap();
    assert_eq!(p.last().1["variables"], json!({ "id": "PR_420" }));
    post(Post::Rerun { number: 412, run: "7001".into() }).unwrap();
    // 389 is the issue. 418 is a pull request and can only be closed on GitHub.
    p.set("GET repos/tide/pool", json!({ "body": { "full_name": "tide/pool" } }));
    p.set("PATCH repos/tide/pool/issues/389", json!({ "body": { "number": 389, "state": "closed" } }));
    post(Post::Close { number: 389 }).unwrap();
    assert_eq!(p.last().0, "PATCH repos/tide/pool/issues/389");
    assert_eq!(p.last().1, json!({ "state": "closed" }));
    let (_, number) = post(Post::Issue { title: "New\nthing".into(), text: "Text".into() }).unwrap();
    assert_eq!((number, p.last().1["title"].as_str()), (Some(430), Some("New thing")));
}

#[test]
fn pull_handoff_checks_the_exact_repository_and_number() {
    let p = Pretend::new();
    let mut page = p.hub.page(&p.repo, 418, None, false).unwrap();
    assert_eq!(page.pull.url, "https://github.com/tide/pool/pull/418");
    page.pull.url = "https://other.example/tide/pool/pull/418".into();
    let refreshed = p.hub.page(&p.repo, 418, Some(page), false).unwrap();
    assert_eq!(refreshed.pull.url, "https://github.com/tide/pool/pull/418");
    let good: Value = serde_json::from_str(include_str!("pool.json")).unwrap();
    let key = "graphql SavrionPull";
    for url in [
        "https://github.com/tide/lake/pull/418",
        "https://github.com/tide/pool/pull/418?extra",
        "https://github.com/tide/pool/pull/418#another",
        "https://github.com/tide/pool/pull/419",
        "https://github.com@other.example/tide/pool/pull/418",
    ] {
        let mut bad = good[key].clone();
        bad["body"]["data"]["repository"]["pullRequest"]["url"] = json!(url);
        p.set(key, bad);
        assert_eq!(p.hub.page(&p.repo, 418, None, true).unwrap().pull.url, "", "{url}");
    }
    let mut wrong = good[key].clone();
    let pull = &mut wrong["body"]["data"]["repository"]["pullRequest"];
    pull["number"] = json!(419);
    pull["url"] = json!("https://github.com/tide/pool/pull/419");
    p.set(key, wrong);
    assert!(p.hub.page(&p.repo, 418, None, true).is_err());

    let key = "graphql SavrionPulls";
    let mut list = good[key].clone();
    let repo = &mut list["body"]["data"]["repository"];
    repo["open"]["nodes"][0]["url"] = json!("https://github.com/tide/pool/pull/0");
    repo["open"]["nodes"][0]["number"] = json!(0);
    repo["open"]["nodes"][1]["url"] = json!("https://github.com/Tide/Pool/pull/418");
    repo["merged"]["nodes"][0]["url"] = json!("https://github.com/tide/pool/issues/405");
    p.set(key, list);
    let rows = p.hub.pulls(&p.repo, true).unwrap().unwrap();
    assert!(rows.pulls[0].url.is_empty());
    assert_eq!(rows.pulls[1].url, "https://github.com/tide/pool/pull/418");
    assert!(rows.merged[0].url.is_empty());
}

/// Reading finds it by its new name. A post at the old one would fail, or look as if it worked.
#[test]
fn a_repository_with_another_name() {
    let p = Pretend::new();
    p.set("GET repos/tide/pool", json!({ "body": { "full_name": "tide/lake" } }));
    let good: Value = serde_json::from_str(include_str!("pool.json")).unwrap();
    let mut one = good["GET repos/tide/pool/pulls/418"].clone();
    one["body"]["base"]["repo"] = json!({ "full_name": "tide/lake" });
    p.set("GET repos/tide/pool/pulls/418", one);
    let review = Post::Review {
        number: 418,
        head: "b".repeat(40),
        kind: ReviewKind::Approved,
        text: String::new(),
        lines: vec![],
    };
    let posts = [
        Post::Comment { number: 418, text: "Hi".into() },
        Post::Close { number: 418 },
        Post::Issue { title: "New".into(), text: String::new() },
        Post::Rerun { number: 412, run: "7001".into() },
        Post::AskReview { number: 418, people: vec!["mira".into()] },
        review,
    ];
    for post in &posts {
        let e = p.hub.post(&p.repo, post).unwrap_err();
        assert!(e.kind == ProblemKind::GithubMoved && e.text.contains("is now tide/lake"), "{post:?}: {}", e.text);
    }
    let e = p.hub.merge(&p.repo, 418, &"b".repeat(40), "main", MergeWay::Squash).unwrap_err();
    assert!(e.text.contains("is now tide/lake"), "{}", e.text);
    let wrote = |c: &Value| !c["key"].as_str().unwrap().starts_with("GET ");
    assert!(!p.calls().iter().any(wrote), "nothing was posted");
    assert_eq!(p.hub.now(&p.repo).name(), "tide/lake");
    // GitHub sends it on, and this program didn't go along.
    p.set("GET repos/tide/pool", json!({ "status": 502, "body": {} }));
    p.set("POST repos/tide/pool/issues/418/comments", json!({ "status": 307, "body": { "message": "Moved" } }));
    assert_eq!(p.hub.post(&p.repo, &posts[0]).unwrap_err().kind, ProblemKind::GithubMoved);
}

#[test]
fn open_and_merge() {
    let p = Pretend::new();
    assert_eq!(p.hub.open_of(&p.repo, "tide", "sam/new").unwrap(), None);
    let new = NewPull { head: "sam/new", into: "main", title: "New", text: "Text", draft: true };
    assert_eq!(p.hub.open(&p.repo, &new).unwrap().0, 431);
    assert_eq!(p.last().1["draft"], true);
    let merge = |head: &str| p.hub.merge(&p.repo, 418, head, "main", MergeWay::Squash);
    assert_eq!(merge(&"f".repeat(40)).unwrap_err().kind, ProblemKind::GithubMoved);
    assert_eq!(merge(&"b".repeat(40)).unwrap(), "e".repeat(40));
    assert_eq!(p.last().1, json!({ "sha": "b".repeat(40), "merge_method": "squash" }));
    // It goes into another branch by now.
    let other = p.hub.merge(&p.repo, 418, &"b".repeat(40), "staging", MergeWay::Squash);
    assert_eq!(other.unwrap_err().kind, ProblemKind::GithubMoved);
    // Pushed between our question and the merge: GitHub itself says no.
    let moved = json!({ "status": 409, "body": { "message": "Head branch was modified." } });
    p.set("PUT repos/tide/pool/pulls/418/merge", moved);
    assert_eq!(merge(&"b".repeat(40)).unwrap_err().kind, ProblemKind::GithubMoved);
}

#[test]
fn sign_in_through_the_browser() {
    let p = Pretend::new();
    p.mode("signed out");
    let mut heard = vec![];
    let done = p.gh.sign_in(&SignIn::default(), |code, url| {
        heard.push((code, url));
        std::fs::write(p.dir.path().join("typed"), "").unwrap();
    });
    assert!(done.is_ok());
    assert_eq!(heard, [("AB12-9XYZ".to_string(), "https://github.com/login/device".to_string())]);
    assert_eq!(p.hub.me().unwrap(), "sam");

    // The user stops it.
    std::fs::remove_file(p.dir.path().join("typed")).unwrap();
    let keep = SignIn::default();
    let stop = keep.clone();
    let done = p.gh.sign_in(&keep, |_, _| stop.stop());
    let problem = done.unwrap_err();
    assert_eq!(problem.kind, ProblemKind::GithubSignedOut);
    assert!(!problem.detail.unwrap().contains("AB12"), "the code isn't kept");
}
