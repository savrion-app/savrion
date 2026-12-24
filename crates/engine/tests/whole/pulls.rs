//! Pull requests and issues in the whole engine, with a pretend `gh` and a bare repository on this disk. Nothing here reaches
//! GitHub, and the real `gh` of this computer is never started.

use crate::window::*;
use protocol::*;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// A project whose `origin` is tide/pool on GitHub. Git finds a folder of this test there.
pub struct Hub {
    pub p: Place,
}

pub fn gh() -> PathBuf {
    let me = std::env::current_exe().unwrap();
    me.parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("examples")
        .join(format!("engine-gh{}", std::env::consts::EXE_SUFFIX))
}

impl Hub {
    pub fn new() -> Hub {
        let hub = Hub { p: Place::new() };
        // `cargo test --test whole` leaves an old one there.
        let changed = |p: &Path| std::fs::metadata(p).and_then(|m| m.modified()).ok();
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../github/examples/pretend-gh.rs");
        assert!(
            changed(&gh()) >= changed(&source),
            "first: cargo build -p engine --example engine-gh"
        );
        std::fs::create_dir_all(hub.dir()).unwrap();
        let pool = include_str!("../../../github/tests/pool.json");
        // The branch of mira: a real commit, at the place where GitHub has those of a pull request.
        let bare = hub.bare();
        hub.p
            .git(&["init", "-q", "--bare", "-b", "main", bare.to_str().unwrap()]);
        let url = bare.to_string_lossy().replace('\\', "/");
        let settings = format!(
            "[url \"file:///{}\"]\n\tinsteadOf = https://github.com/tide/pool.git\n",
            url.trim_start_matches('/')
        );
        std::fs::write(hub.root().join("no-settings"), settings).unwrap();
        hub.p.git(&[
            "remote",
            "add",
            "origin",
            "https://github.com/tide/pool.git",
        ]);
        hub.p.git(&["push", "-q", "origin", "main"]);
        hub.p.git(&["switch", "-q", "-c", "mira/refund-mail"]);
        std::fs::write(
            hub.p.project().join("src/mail.js"),
            "export const mail = 1\n",
        )
        .unwrap();
        hub.p.git(&["add", "-A"]);
        hub.p
            .git(&["-c", "user.name=Mira", "commit", "-q", "-m", "Refund mail"]);
        hub.p.git(&[
            "push",
            "-q",
            "origin",
            "HEAD:refs/heads/mira/refund-mail",
            "HEAD:refs/pull/418/head",
        ]);
        let head = hub.p.git(&["rev-parse", "HEAD"]);
        hub.p.git(&["switch", "-q", "main"]);
        hub.p.git(&["branch", "-q", "-D", "mira/refund-mail"]);
        std::fs::write(
            hub.dir().join("answers.json"),
            pool.replace(&"b".repeat(40), &head),
        )
        .unwrap();
        hub
    }

    fn root(&self) -> PathBuf {
        self.p.project().parent().unwrap().into()
    }

    pub fn dir(&self) -> PathBuf {
        self.root().join("gh")
    }

    fn bare(&self) -> PathBuf {
        self.root().join("pool.git")
    }

    fn start(&self) -> Engine {
        let mut c = self.p.command("50", &["--fake"]);
        c.env("SAVRION_GH", gh()).env("PRETEND_GH_DIR", self.dir());
        Engine(c.spawn().unwrap())
    }

    pub fn mode(&self, mode: &str) {
        std::fs::write(self.dir().join("mode"), mode).unwrap();
    }

    pub fn edit(&self, change: impl FnOnce(&mut Value)) {
        let file = self.dir().join("answers.json");
        let mut all: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        change(&mut all);
        let new = self.dir().join("answers.test");
        std::fs::write(&new, all.to_string()).unwrap();
        std::fs::rename(new, file).unwrap();
    }

    /// What the program was asked that changes something on GitHub, with what went along.
    pub fn changes(&self) -> Vec<(String, Value)> {
        let text = std::fs::read_to_string(self.dir().join("calls.jsonl")).unwrap_or_default();
        let all = text
            .lines()
            .map(|l| serde_json::from_str::<Value>(l).unwrap());
        let all = all.map(|c| {
            (
                c["key"].as_str().unwrap_or_default().to_string(),
                c["body"].clone(),
            )
        });
        let asks = |b: &Value| {
            b["query"]
                .as_str()
                .is_some_and(|q| q.trim_start().starts_with("query"))
        };
        all.filter(|(k, b)| !k.starts_with("GET") && !asks(b))
            .collect()
    }

    fn in_bare(&self, args: &[&str]) -> String {
        let bare = self.bare();
        self.p
            .git(&[&["--git-dir", bare.to_str().unwrap()], args].concat())
    }
}

async fn read(w: &mut Window, project: &Id, what: GitHubWhat, age: GitHubAge) -> GitHub {
    match w
        .ask(Call::GithubRead {
            project: project.clone(),
            what,
            age,
            pages: 1,
        })
        .await
    {
        Ok(Reply::GitHub { github }) => github,
        other => panic!("{other:?}"),
    }
}
async fn pull(w: &mut Window, project: &Id, number: u32) -> PullPage {
    match w
        .ask(Call::GithubPull {
            project: project.clone(),
            number,
            age: GitHubAge::Looked,
        })
        .await
    {
        Ok(Reply::Pull { page }) => page,
        other => panic!("{other:?}"),
    }
}
fn merge(project: &Id, number: u32, head: &str, when_passed: bool) -> Call {
    Call::GithubMerge {
        project: project.clone(),
        repo: "tide/pool".into(),
        number,
        head: head.into(),
        into: "main".into(),
        way: MergeWay::Squash,
        when_passed,
    }
}
fn kind(r: Result<Reply, Problem>) -> ProblemKind {
    r.expect_err("this had to be refused").kind
}
fn of(w: &Window, project: &Id, number: u32) -> Option<Pull> {
    let g = w.github.get(project)?;
    g.pulls
        .iter()
        .chain(&g.merged)
        .find(|p| p.number == number)
        .cloned()
}

#[tokio::test]
async fn a_pull_request_is_read_answered_and_merged() {
    let h = Hub::new();
    let engine = h.start();
    let mut w = h.p.window().await;
    let project = w.add_project(&h.p.project()).await.id;

    let g = read(&mut w, &project, GitHubWhat::Pulls, GitHubAge::Looked).await;
    assert_eq!(
        (g.repo.as_deref(), g.me.as_deref(), g.pulls.len()),
        (Some("tide/pool"), Some("sam"), 3)
    );
    assert!(g.problem.is_none() && g.pulls_at.is_some());
    let page = pull(&mut w, &project, 418).await;
    let head = page.pull.head.clone();

    // Reading never changes anything there.
    assert_eq!(h.changes(), []);

    // Not before the files that matter are read, and that counts for one commit only.
    let no = w.ask(merge(&project, 418, &head, false)).await.unwrap_err();
    assert_eq!(no.text, "Read the files that matter first.");
    let moved = w.ask(merge(&project, 418, &"0".repeat(40), false)).await;
    assert_eq!(kind(moved), ProblemKind::GithubMoved);
    for file in &page.pull.matter {
        let seen = Call::GithubSeen {
            project: project.clone(),
            number: 418,
            head: head.clone(),
            file: file.clone(),
            read: true,
        };
        w.ask(seen).await.unwrap();
    }

    // Undo within the 10 seconds: GitHub never hears of it.
    w.ask(merge(&project, 418, &head, false)).await.unwrap();
    w.until("the merge that waits", |w| {
        of(w, &project, 418).is_some_and(|p| p.merging.is_some())
    })
    .await;
    assert!(
        w.ask(merge(&project, 418, &head, false)).await.is_err(),
        "a second click does nothing"
    );
    w.ask(Call::GithubMergeUndo {
        project: project.clone(),
        number: 418,
    })
    .await
    .unwrap();
    w.until("no merge", |w| {
        of(w, &project, 418).is_some_and(|p| p.merging.is_none())
    })
    .await;

    // Another repository than the one that was shown.
    let post = Post::Comment {
        number: 418,
        text: "Looks good".into(),
    };
    let wrong = Call::GithubPost {
        project: project.clone(),
        repo: "someone/else".into(),
        post: post.clone(),
    };
    assert_eq!(kind(w.ask(wrong).await), ProblemKind::GithubMoved);
    assert_eq!(h.changes(), []);
    w.ask(Call::GithubPost {
        project: project.clone(),
        repo: "tide/pool".into(),
        post,
    })
    .await
    .unwrap();
    let [(key, body)] = &h.changes()[..] else {
        panic!("{:?}", h.changes())
    };
    assert_eq!(key, "POST repos/tide/pool/issues/418/comments");
    assert_eq!(body, &json!({ "body": "Looks good" }));

    let began = Instant::now();
    w.ask(merge(&project, 418, &head, false)).await.unwrap();
    w.until("the merge", |w| {
        of(w, &project, 418).is_some_and(|p| p.state == PullState::Merged)
    })
    .await;
    assert!(
        began.elapsed() > Duration::from_secs(9),
        "there was time for Undo"
    );
    let (key, body) = h.changes().pop().unwrap();
    assert_eq!(key, "PUT repos/tide/pool/pulls/418/merge");
    assert_eq!(
        (body["sha"].as_str(), body["merge_method"].as_str()),
        (Some(head.as_str()), Some("squash"))
    );

    // Each thing that can be wrong says what it is, and what was read stays.
    for (mode, is) in [
        ("offline", ProblemKind::Offline),
        ("signed out", ProblemKind::GithubSignedOut),
        ("limited", ProblemKind::GithubWait),
    ] {
        h.mode(mode);
        let g = read(&mut w, &project, GitHubWhat::Pulls, GitHubAge::Again).await;
        assert_eq!(
            (g.problem.map(|p| p.kind), g.pulls.len()),
            (Some(is), 2),
            "{mode}"
        );
        assert_eq!(g.wait_until.is_some(), mode == "limited", "{mode}");
    }
    drop(w);
    drop(engine);

    // After a restart without `gh`: the list of before, and what is wrong.
    let _engine = h.p.start("50");
    let mut w = h.p.window().await;
    let g = read(&mut w, &project, GitHubWhat::Pulls, GitHubAge::Kept).await;
    assert_eq!(g.pulls.len(), 2);
    let g = read(&mut w, &project, GitHubWhat::Pulls, GitHubAge::Again).await;
    assert_eq!(g.problem.map(|p| p.kind), Some(ProblemKind::GithubMissing));
}

#[tokio::test]
async fn a_merge_waits_for_ci_and_new_commits_stop_it() {
    let h = Hub::new();
    // #412 can be merged as soon as its one open check passes.
    let check = |status: &'static str, conclusion: Value| {
        move |p: &mut Value| {
            let c = &mut p["commits"]["nodes"][0]["commit"]["statusCheckRollup"]["contexts"]["nodes"]
                [1];
            (c["status"], c["conclusion"]) = (json!(status), conclusion.clone());
            (p["reviewDecision"], p["mergeStateStatus"]) = (Value::Null, json!("CLEAN"));
        }
    };
    let suite = std::cell::Cell::new("COMPLETED");
    let release = |status: &str| json!([{ "status": status, "workflowRun": { "workflow": { "name": "Release" } } }]);
    let set = |change: &dyn Fn(&mut Value)| {
        h.edit(|all| {
            let one = &mut all["graphql SavrionPulls"]["body"]["data"]["repository"]["open"]["nodes"][0];
            change(one);
            let one = one.clone();
            let page = &mut all["graphql SavrionPull"]["body"]["data"]["repository"]["pullRequest"];
            for key in ["commits", "reviewDecision", "mergeStateStatus", "headRefOid"] {
                page[key] = one[key].clone();
            }
            page["number"] = json!(412);
            page["files"] = one["files"].clone();
            let sha = one["headRefOid"].as_str().unwrap().to_string();
            all["GET repos/tide/pool/pulls/412"] = json!({ "body": { "number": 412, "state": "open", "head": { "sha": sha }, "base": { "ref": "main" }, "n": one["commits"] } });
            // The question just before a merge. Its answer has nothing about jobs that still have to begin.
            let mut all_of = one.clone();
            let commit = &mut all_of["commits"]["nodes"][0]["commit"];
            let passed = commit["statusCheckRollup"]["contexts"]["nodes"].as_array().unwrap().iter().all(|c| c["conclusion"] == "SUCCESS");
            commit["statusCheckRollup"]["state"] = json!(if passed { "SUCCESS" } else { "PENDING" });
            (commit["oid"], commit["checkSuites"]) = (json!(sha), json!({ "nodes": release(suite.get()) }));
            all["graphql SavrionChecks"] = json!({ "body": { "data": { "repository": { "pullRequest": all_of } } } });
            all[format!("GET repos/tide/pool/commits/{sha}/check-runs?per_page=100")] = json!({ "body": { "n": one["commits"] } });
            all[format!("GET repos/tide/pool/commits/{sha}/status")] = json!({ "body": {} });
            all["PUT repos/tide/pool/pulls/412/merge"] = json!({ "body": { "sha": "e".repeat(40), "merged": true } });
        });
    };
    set(&check("IN_PROGRESS", Value::Null));
    let engine = h.start();
    let mut w = h.p.window().await;
    let project = w.add_project(&h.p.project()).await.id;
    read(&mut w, &project, GitHubWhat::Pulls, GitHubAge::Looked).await;
    let p = pull(&mut w, &project, 412).await.pull;
    assert!(
        p.ci.iter().any(|c| c.state == CiState::Running),
        "{:?}",
        p.ci
    );
    w.ask(merge(&project, 412, &p.head, true)).await.unwrap();

    // Someone pushes: this click was for other commits.
    set(&|p: &mut Value| p["headRefOid"] = json!("f".repeat(40)));
    w.until("that it stopped", |w| {
        of(w, &project, 412).is_some_and(|p| p.stopped.is_some())
    })
    .await;
    let p = pull(&mut w, &project, 412).await.pull;
    assert!(p.merging.is_none() && p.stopped.unwrap().contains("new commits"));
    assert!(h.changes().is_empty());

    // Again, for the new commits. It goes on after the window and the engine are gone.
    w.ask(merge(&project, 412, &p.head, true)).await.unwrap();
    drop(w);
    drop(engine);
    let _engine = h.start();
    let mut w = h.p.window().await;
    read(&mut w, &project, GitHubWhat::Pulls, GitHubAge::Kept).await;
    assert!(of(&w, &project, 412).is_none_or(|p| p.merging.is_some()));
    // Every check that is there passed, but what they belong to isn't done: a job that waits for another one.
    suite.set("IN_PROGRESS");
    set(&check("COMPLETED", json!("SUCCESS")));
    let suites = "/body/data/repository/pullRequest/commits/nodes/0/commit/checkSuites/nodes";
    let says = |w: &Window, word: &str| {
        of(w, &project, 412)
            .and_then(|p| p.merging?.says)
            .is_some_and(|s| s.contains(word))
    };
    w.until("why it waits", |w| says(w, "“Release” still has jobs"))
        .await;
    tokio::time::sleep(Duration::from_millis(900)).await;
    assert!(h.changes().is_empty(), "{:?}", h.changes());
    h.edit(|all| *all["graphql SavrionChecks"].pointer_mut(suites).unwrap() = release("COMPLETED"));
    w.until("the merge", |w| {
        of(w, &project, 412).is_some_and(|p| p.state == PullState::Merged)
    })
    .await;
    let [(key, body)] = &h.changes()[..] else {
        panic!("{:?}", h.changes())
    };
    assert_eq!(key, "PUT repos/tide/pool/pulls/412/merge");
    assert_eq!(body["sha"], "f".repeat(40));
}

/// #412 waits only for its checks, and they all passed by now or they still run.
fn checks_of_412(h: &Hub, done: bool) {
    h.edit(|all| {
        let one = &mut all["graphql SavrionPulls"]["body"]["data"]["repository"]["open"]["nodes"][0];
        let checks = &mut one["commits"]["nodes"][0]["commit"]["statusCheckRollup"];
        let last = &mut checks["contexts"]["nodes"][1];
        (last["status"], last["conclusion"]) = match done {
            true => (json!("COMPLETED"), json!("SUCCESS")),
            false => (json!("IN_PROGRESS"), Value::Null),
        };
        checks["state"] = json!(if done { "SUCCESS" } else { "PENDING" });
        (one["reviewDecision"], one["mergeStateStatus"]) = (Value::Null, json!("CLEAN"));
        let one = one.clone();
        let page = &mut all["graphql SavrionPull"]["body"]["data"]["repository"]["pullRequest"];
        for key in ["commits", "reviewDecision", "mergeStateStatus", "headRefOid", "files"] {
            page[key] = one[key].clone();
        }
        page["number"] = json!(412);
        let mut asked = one.clone();
        let commit = &mut asked["commits"]["nodes"][0]["commit"];
        commit["oid"] = one["headRefOid"].clone();
        commit["checkSuites"] = json!({ "nodes": [{ "status": "COMPLETED", "workflowRun": { "workflow": { "name": "Release" } } }] });
        all["graphql SavrionChecks"] = json!({ "body": { "data": { "repository": { "pullRequest": asked } } } });
        // Else GitHub says that nothing changed.
        let sha = "a".repeat(40);
        for what in ["check-runs?per_page=100", "status"] {
            all[format!("GET repos/tide/pool/commits/{sha}/{what}")] = json!({ "body": { "done": done } });
        }
        all["PUT repos/tide/pool/pulls/412/merge"] = json!({ "body": { "sha": "e".repeat(40), "merged": true } });
    });
}

/// Nobody could press Undo, and nobody would see what happens.
#[tokio::test]
async fn no_merge_starts_after_the_last_window_is_gone() {
    let h = Hub::new();
    checks_of_412(&h, true);
    let _engine = h.start();
    let mut w = h.p.window().await;
    let project = w.add_project(&h.p.project()).await.id;
    read(&mut w, &project, GitHubWhat::Pulls, GitHubAge::Looked).await;
    let head = pull(&mut w, &project, 412).await.pull.head;

    // The 10 seconds. A window that comes back later doesn't bring the click back.
    w.ask(merge(&project, 412, &head, false)).await.unwrap();
    drop(w);
    tokio::time::sleep(Duration::from_millis(11_500)).await;
    assert_eq!(h.changes(), []);
    let mut w = h.p.window().await;
    let reply = read(&mut w, &project, GitHubWhat::Pulls, GitHubAge::Again).await;
    assert!(reply.problem.is_none());
    assert!(
        reply
            .pulls
            .iter()
            .any(|p| p.number == 412 && p.merging.is_none())
    );
    // A fresh window gets its first GitHub change separately from the reply.
    w.until("pull 412 in the new window", |w| {
        of(w, &project, 412).is_some()
    })
    .await;
    assert!(of(&w, &project, 412).is_some_and(|p| p.merging.is_none()));

    // Until CI passes. It passes while nobody is there.
    checks_of_412(&h, false);
    let p = pull(&mut w, &project, 412).await.pull;
    assert!(p.ci.iter().any(|c| c.state == CiState::Running));
    w.ask(merge(&project, 412, &head, true)).await.unwrap();
    drop(w);
    checks_of_412(&h, true);
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert_eq!(h.changes(), []);
    // It still counts, and goes on as soon as you're there.
    let mut w = h.p.window().await;
    read(&mut w, &project, GitHubWhat::Pulls, GitHubAge::Kept).await;
    w.until("the merge", |w| {
        of(w, &project, 412).is_some_and(|p| p.state == PullState::Merged)
    })
    .await;
    assert_eq!(h.changes().len(), 1);
}

/// The yes is for the commit that was on the screen, also when the window doesn't know of the newer one.
#[tokio::test]
async fn approving_never_counts_for_a_commit_that_came_after() {
    let h = Hub::new();
    let _engine = h.start();
    let mut w = h.p.window().await;
    let project = w.add_project(&h.p.project()).await.id;
    read(&mut w, &project, GitHubWhat::Pulls, GitHubAge::Looked).await;
    let head = pull(&mut w, &project, 418).await.pull.head;
    h.edit(|all| {
        let one = &mut all["GET repos/tide/pool/pulls/418"]["body"]["head"];
        (one["sha"], one["was"]) = (json!("f".repeat(40)), one["sha"].clone());
    });
    let approve = || Call::GithubPost {
        project: project.clone(),
        repo: "tide/pool".into(),
        post: Post::Review {
            number: 418,
            head: head.clone(),
            kind: ReviewKind::Approved,
            text: String::new(),
            lines: vec![],
        },
    };
    let no = w.ask(approve()).await.unwrap_err();
    assert_eq!(no.kind, ProblemKind::GithubMoved);
    assert!(no.text.contains("newer commits"), "{}", no.text);
    assert_eq!(h.changes(), []);
    // And pushed right after our question: GitHub itself hears for which commit it is.
    h.edit(|all| {
        let one = &mut all["GET repos/tide/pool/pulls/418"]["body"]["head"];
        one["sha"] = one["was"].clone();
    });
    w.ask(approve()).await.unwrap();
    let [(key, body)] = &h.changes()[..] else {
        panic!("{:?}", h.changes())
    };
    assert_eq!(key, "POST repos/tide/pool/pulls/418/reviews");
    assert_eq!(
        (body["commit_id"].as_str(), body["event"].as_str()),
        (Some(head.as_str()), Some("APPROVE"))
    );
}

/// The owner gave it another name on GitHub. The remote of the user still has the old one, and that works for Git.
#[tokio::test]
async fn a_repository_that_got_another_name_goes_on() {
    let h = Hub::new();
    let _engine = h.start();
    let mut w = h.p.window().await;
    let made = w.add_project(&h.p.project()).await;
    let project = made.id.clone();
    read(&mut w, &project, GitHubWhat::Pulls, GitHubAge::Looked).await;
    let task = w.start_task(&made, "fix it", Setting::AskMe).await;
    w.allow_all(&task, TaskState::Ready).await;

    // GitHub answers to the old name when you read, with the new name in it. Posting works at the new one only.
    h.edit(|all| {
        let old = std::mem::take(all.as_object_mut().unwrap());
        for (key, mut v) in old {
            if key.starts_with("graphql") {
                v = serde_json::from_str(&v.to_string().replace("tide/pool", "tide/lake")).unwrap();
            }
            if let Some(path) = key.strip_prefix("GET ") {
                all[key.replace("tide/pool", "tide/lake")] = v.clone();
                all[format!("GET {path}")] = v;
            } else {
                all[key.replace("tide/pool", "tide/lake")] = v;
            }
        }
        for name in ["pool", "lake"] {
            all[format!("GET repos/tide/{name}")] = json!({ "body": { "full_name": "tide/lake" } });
        }
    });
    let comment = |repo: &str| Call::GithubPost {
        project: project.clone(),
        repo: repo.into(),
        post: Post::Comment {
            number: 418,
            text: "Looks good".into(),
        },
    };
    // The window has the old name on the button: it's told, and the next look knows the new one.
    let no = w.ask(comment("tide/pool")).await.unwrap_err();
    assert!(no.text.contains("is now tide/lake"), "{}", no.text);
    assert_eq!(h.changes(), []);
    // A pull request of a task goes to the same repository, whatever its name is now.
    let seen = w.seen(&task).await;
    let call = Call::TaskPull {
        task: task.clone(),
        seen,
        repo: "tide/pool".into(),
        branch_repo: "tide/pool".into(),
        branch: "the-amount".into(),
        into: "main".into(),
        title: "Once".into(),
        text: String::new(),
        message: "Once".into(),
        leave: vec![],
        reviewers: vec![],
        draft: false,
    };
    w.ask(call).await.unwrap();
    w.until("its pull request", |w| {
        w.task(&task).github.as_ref().and_then(|g| g.pull) == Some(431)
    })
    .await;

    let g = read(&mut w, &project, GitHubWhat::Pulls, GitHubAge::Looked).await;
    assert_eq!(g.repo.as_deref(), Some("tide/lake"));
    assert!(g.problem.is_none(), "{:?}", g.problem);
    w.ask(comment("tide/lake")).await.unwrap();
    let Ok(Reply::PullDraft { draft }) = w.ask(Call::GithubDraft { task: task.clone() }).await
    else {
        panic!()
    };
    assert_eq!(draft.repo, "tide/lake");
    let keys: Vec<String> = h.changes().into_iter().map(|c| c.0).collect();
    assert_eq!(
        keys,
        [
            "POST repos/tide/lake/pulls",
            "POST repos/tide/lake/issues/418/comments"
        ]
    );
}

/// GitHub made the pull request, and the connection broke before it said so.
#[tokio::test]
async fn a_pull_request_whose_answer_is_lost_isnt_made_twice() {
    let h = Hub::new();
    h.edit(|all| {
        let there = json!({ "body": [{ "number": 431, "html_url": "https://github.com/tide/pool/pull/431" }] });
        all["GET repos/tide/pool/pulls?state=open&head=tide%3Athe-amount"] = json!({ "body": [] });
        all["POST repos/tide/pool/pulls"] = json!({
            "status": 502, "body": { "message": "Bad gateway" },
            "then": { "GET repos/tide/pool/pulls?state=open&head=tide%3Athe-amount": there },
        });
    });
    let _engine = h.start();
    let mut w = h.p.window().await;
    let made = w.add_project(&h.p.project()).await;
    let task = w.start_task(&made, "fix it", Setting::AskMe).await;
    w.allow_all(&task, TaskState::Ready).await;
    let seen = w.seen(&task).await;
    let call = Call::TaskPull {
        task: task.clone(),
        seen,
        repo: "tide/pool".into(),
        branch_repo: "tide/pool".into(),
        branch: "the-amount".into(),
        into: "main".into(),
        title: "Once".into(),
        text: String::new(),
        message: "Once".into(),
        leave: vec![],
        reviewers: vec![],
        draft: false,
    };
    w.ask(call).await.unwrap();
    w.until("its pull request", |w| {
        w.task(&task).github.as_ref().and_then(|g| g.pull) == Some(431)
    })
    .await;
    assert_eq!(h.changes().len(), 1);
}

/// A click is about one repository, one project and one branch. With any of those gone it does nothing.
#[tokio::test]
async fn a_click_ends_when_what_it_was_about_is_gone() {
    let h = Hub::new();
    h.edit(|all| {
        let one = &mut all["graphql SavrionPulls"]["body"]["data"]["repository"]["open"]["nodes"][0];
        one["commits"]["nodes"][0]["commit"]["statusCheckRollup"]["contexts"]["nodes"][1]["status"] = json!("IN_PROGRESS");
        one["reviewDecision"] = Value::Null;
        let one = one.clone();
        let page = &mut all["graphql SavrionPull"]["body"]["data"]["repository"]["pullRequest"];
        for key in ["commits", "reviewDecision", "mergeStateStatus", "headRefOid", "files"] {
            page[key] = one[key].clone();
        }
        page["number"] = json!(412);
    });
    let _engine = h.start();
    let mut w = h.p.window().await;
    let project = w.add_project(&h.p.project()).await.id;
    read(&mut w, &project, GitHubWhat::Pulls, GitHubAge::Looked).await;
    let head = pull(&mut w, &project, 412).await.pull.head;

    // Another branch than the window showed.
    let Call::GithubMerge {
        project: id,
        repo,
        number,
        head,
        way,
        when_passed,
        ..
    } = merge(&project, 412, &head, true)
    else {
        unreachable!()
    };
    let other = Call::GithubMerge {
        project: id,
        repo,
        number,
        head: head.clone(),
        into: "staging".into(),
        way,
        when_passed,
    };
    assert_eq!(kind(w.ask(other).await), ProblemKind::GithubMoved);

    // The project got another repository after the window showed it. The name on the button isn't where it would go.
    h.p.git(&[
        "remote",
        "set-url",
        "origin",
        "https://github.com/tide/other.git",
    ]);
    let post = Post::Comment {
        number: 412,
        text: "Looks good".into(),
    };
    let call = Call::GithubPost {
        project: project.clone(),
        repo: "tide/pool".into(),
        post,
    };
    assert_eq!(kind(w.ask(call).await), ProblemKind::GithubMoved);
    h.p.git(&[
        "remote",
        "set-url",
        "origin",
        "https://github.com/tide/pool.git",
    ]);

    // Git can't read the project for a moment: what we know stays.
    let settings = h.p.project().join(".git/config");
    let good = std::fs::read(&settings).unwrap();
    std::fs::write(&settings, "[broken").unwrap();
    let g = read(&mut w, &project, GitHubWhat::Pulls, GitHubAge::Looked).await;
    assert!(g.problem.is_some() && g.pulls.len() == 3, "{:?}", g.problem);
    std::fs::write(&settings, good).unwrap();

    // The project goes away while a merge waits: nothing of it is asked anymore, and nothing stays on the disk.
    read(&mut w, &project, GitHubWhat::Pulls, GitHubAge::Looked).await;
    w.ask(merge(&project, 412, &head, true)).await.unwrap();
    let kept = h.p.data().join("github").join(format!("{project}.json"));
    assert!(kept.exists());
    w.ask(Call::ProjectRemove {
        project: project.clone(),
    })
    .await
    .unwrap();
    assert!(!kept.exists());
    let asked = || {
        std::fs::read_to_string(h.dir().join("calls.jsonl"))
            .unwrap()
            .lines()
            .count()
    };
    // One look that was going on may end, however slow this computer is. A new one would begin four times a second, so
    // then it's never quiet for a second.
    let begun = std::time::Instant::now();
    loop {
        let before = asked();
        tokio::time::sleep(Duration::from_millis(1000)).await;
        if asked() == before {
            break;
        }
        assert!(begun.elapsed() < Duration::from_secs(20), "it still asks");
    }
    assert!(!kept.exists());
    assert_eq!(h.changes(), []);
}

fn task_of(project: &Id, number: u32, pull: bool, quote: String) -> Call {
    Call::GithubTask {
        project: project.clone(),
        number,
        pull,
        title: "The amount is there twice".into(),
        quote: Some(quote),
        text: "fix it".into(),
        files: vec![],
        agent: AgentKind::Fake,
        model: None,
        effort: None,
        setting: Setting::AskMe,
        after_plan: None,
        solve: false,
        send: None,
    }
}
async fn quote(w: &mut Window, project: &Id, part: GitHubPart) -> (String, String) {
    match w
        .ask(Call::GithubQuote {
            project: project.clone(),
            part,
        })
        .await
    {
        Ok(Reply::Quote { path, text }) => (path, text),
        other => panic!("{other:?}"),
    }
}
async fn begin(w: &mut Window, call: Call) -> Id {
    match w.ask(call).await {
        Ok(Reply::Task { task }) => task.id,
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
async fn github_task_requires_the_reviewed_issue_and_account() {
    let h = Hub::new();
    let _engine = h.start();
    let mut w = h.p.window().await;
    let project = w.add_project(&h.p.project()).await.id;
    let g = read(&mut w, &project, GitHubWhat::Issues, GitHubAge::Looked).await;
    assert_eq!(g.issues[0].number, 389);
    let issue = || GitHubPart::Issue {
        number: 389,
        picked: vec![],
    };
    let (path, _) = quote(&mut w, &project, issue()).await;
    let start = || task_of(&project, 389, false, path.clone());
    h.edit(|all| all["GET user"]["body"]["login"] = json!("another"));
    assert_eq!(kind(w.ask(start()).await), ProblemKind::GithubMoved);
    h.edit(|all| all["GET user"]["body"]["login"] = json!("sam"));
    // Same visible date. The issue's actual text is different.
    h.edit(|all| all["GET repos/tide/pool/issues/389"]["body"]["body"] = json!("Rewritten"));
    assert_eq!(kind(w.ask(start()).await), ProblemKind::GithubMoved);
    let (new, _) = quote(&mut w, &project, issue()).await;
    let task = begin(&mut w, task_of(&project, 389, false, new.clone())).await;
    w.allow_all(&task, TaskState::Ready).await;
    assert_eq!(w.task(&task).github.as_ref().unwrap().issue, Some(389));
    assert_eq!(
        kind(w.ask(task_of(&project, 389, false, new)).await),
        ProblemKind::GithubMoved
    );
    assert!(h.changes().is_empty());
}

#[tokio::test]
async fn github_task_rejects_retargeted_or_replaced_quotes() {
    let h = Hub::new();
    let _engine = h.start();
    let mut w = h.p.window().await;
    let project = w.add_project(&h.p.project()).await.id;
    let (path, text) = quote(
        &mut w,
        &project,
        GitHubPart::Issue {
            number: 389,
            picked: vec![],
        },
    )
    .await;
    let start = || task_of(&project, 389, false, path.clone());
    let other = Place::new();
    other.git(&[
        "remote",
        "add",
        "origin",
        "https://github.com/tide/pool.git",
    ]);
    let second = w.add_project(&other.project()).await.id;
    assert_ne!(second, project);
    assert_eq!(
        kind(w.ask(task_of(&second, 389, false, path.clone())).await),
        ProblemKind::GithubMoved
    );
    let mut disguised = task_of(&second, 389, false, path.clone());
    if let Call::GithubTask { quote, files, .. } = &mut disguised {
        files.push(quote.take().unwrap());
    }
    assert_eq!(kind(w.ask(disguised).await), ProblemKind::GithubMoved);
    assert_eq!(
        kind(w.ask(task_of(&project, 390, false, path.clone())).await),
        ProblemKind::GithubMoved
    );
    assert_eq!(
        kind(w.ask(task_of(&project, 389, true, path.clone())).await),
        ProblemKind::GithubMoved
    );
    h.p.git(&[
        "remote",
        "set-url",
        "origin",
        "https://github.com/tide/other.git",
    ]);
    assert_eq!(kind(w.ask(start()).await), ProblemKind::GithubMoved);
    h.p.git(&[
        "remote",
        "set-url",
        "origin",
        "https://github.com/tide/pool.git",
    ]);
    std::fs::write(&path, "x".repeat(text.len())).unwrap();
    assert_eq!(kind(w.ask(start()).await), ProblemKind::GithubMoved);
    std::fs::remove_file(&path).unwrap();
    assert_eq!(kind(w.ask(start()).await), ProblemKind::GithubMoved);
    assert!(h.changes().is_empty());
}

/// The quote is used up by the first one, so only the number can tell that it's the same start.
#[tokio::test]
async fn a_start_from_an_issue_that_comes_again_is_the_same_task() {
    let h = Hub::new();
    let _engine = h.start();
    let mut w = h.p.window().await;
    let project = w.add_project(&h.p.project()).await.id;
    let part = GitHubPart::Issue {
        number: 389,
        picked: vec![],
    };
    let (path, _) = quote(&mut w, &project, part).await;
    let mut call = task_of(&project, 389, false, path);
    if let Call::GithubTask { send, .. } = &mut call {
        *send = Some("one".into());
    }
    let task = begin(&mut w, call.clone()).await;
    assert_eq!(begin(&mut w, call.clone()).await, task);
    if let Call::GithubTask { text, .. } = &mut call {
        *text = "other words".into();
    }
    let no = w.ask(call).await.unwrap_err();
    assert!(no.text.contains("other words"), "{no:?}");
    assert_eq!(h.p.window().await.tasks.len(), 1);
}

#[tokio::test]
async fn from_an_issue_to_a_pull_request() {
    let h = Hub::new();
    let _engine = h.start();
    let mut w = h.p.window().await;
    let project = w.add_project(&h.p.project()).await.id;
    let g = read(&mut w, &project, GitHubWhat::Issues, GitHubAge::Looked).await;
    assert_eq!(g.issues[0].number, 389);
    let (path, text) = quote(
        &mut w,
        &project,
        GitHubPart::Issue {
            number: 389,
            picked: vec![],
        },
    )
    .await;
    assert!(text.contains("389"));
    let task = begin(&mut w, task_of(&project, 389, false, path.clone())).await;
    w.allow_all(&task, TaskState::Ready).await;

    // The chat has your words, and what a stranger wrote stands apart from them.
    let said: Vec<(String, Vec<String>)> = w
        .chat(&task)
        .await
        .into_iter()
        .filter_map(|e| match e.body {
            Body::User { text, files, .. } => Some((text, files)),
            _ => None,
        })
        .collect();
    assert_eq!(said[0].0, "fix it");
    assert_eq!(said[0].1, [path]);
    assert_eq!(w.task(&task).github.as_ref().unwrap().issue, Some(389));

    let Ok(Reply::PullDraft { draft }) = w.ask(Call::GithubDraft { task: task.clone() }).await
    else {
        panic!()
    };
    assert_eq!(
        (
            draft.repo.as_str(),
            draft.branch_repo.as_str(),
            draft.into.as_str()
        ),
        ("tide/pool", "tide/pool", "main")
    );
    assert_eq!(draft.branch, "the-amount-is-there-twice");
    assert!(draft.text.iter().any(|t| t.text == "Closes #389."));
    assert!(
        draft
            .text
            .iter()
            .any(|t| t.text == "fix it" && t.from == "your first message")
    );
    assert_eq!(h.changes(), [], "a draft stays here");

    let state = w.seen(&task).await;
    let send = |seen: &str, branch: &str| Call::TaskPull {
        task: task.clone(),
        seen: seen.into(),
        repo: "tide/pool".into(),
        branch_repo: "tide/pool".into(),
        branch: branch.into(),
        into: "main".into(),
        title: "The amount is there once".into(),
        text: "fix it\n\nCloses #389.".into(),
        message: "Show the amount once".into(),
        leave: vec![],
        reviewers: vec!["mira".into()],
        draft: false,
    };
    // Not what you looked at, and not straight into main.
    assert!(w.ask(send("other", "the-amount")).await.is_err());
    assert!(w.ask(send(&state, "main")).await.is_err());
    assert_eq!(h.changes(), []);
    assert_eq!(
        h.in_bare(&["for-each-ref", "--format=%(refname)"])
            .lines()
            .count(),
        3,
        "nothing was pushed"
    );

    // The asking of a reviewer fails in this data, and then the pull request is there all the same.
    let Ok(Reply::Task { task: sent }) = w.ask(send(&state, "the-amount")).await else {
        panic!()
    };
    let on = sent.github.unwrap();
    assert_eq!(
        (on.pull, on.issue, on.state.as_deref()),
        (Some(431), Some(389), Some(state.as_str()))
    );
    assert_eq!(
        h.in_bare(&["log", "-1", "--format=%H %s", "the-amount"]),
        format!("{} Show the amount once", on.head.clone().unwrap())
    );
    let posted = h.changes();
    assert_eq!(posted[0].0, "POST repos/tide/pool/pulls");
    assert_eq!(
        (posted[0].1["head"].as_str(), posted[0].1["base"].as_str()),
        (Some("the-amount"), Some("main"))
    );
    assert_eq!(posted[0].1["body"], "fix it\n\nCloses #389.");
    assert!(
        w.ask(send(&state, "the-amount")).await.is_err(),
        "not a second one"
    );

    // It's merged there, not also here.
    let here = Call::TaskMerge {
        task: task.clone(),
        seen: state.clone(),
        message: None,
    };
    assert!(w.ask(here).await.unwrap_err().text.contains("#431"));

    // Mira pushes to the branch. Yours is refused, and goes after hers when you say so.
    let other = h.root().join("mira");
    h.p.git(&[
        "clone",
        "-q",
        "-b",
        "the-amount",
        "https://github.com/tide/pool.git",
        other.to_str().unwrap(),
    ]);
    let at = |args: &[&str]| {
        h.p.git(
            &[
                &[
                    "-C",
                    other.to_str().unwrap(),
                    "-c",
                    "user.name=Mira",
                    "-c",
                    "user.email=m@example.com",
                ],
                args,
            ]
            .concat(),
        )
    };
    std::fs::write(other.join("hers.txt"), "hers\n").unwrap();
    at(&["add", "-A"]);
    at(&["commit", "-q", "-m", "Hers"]);
    at(&["push", "-q", "origin", "the-amount"]);
    let hers = at(&["rev-parse", "HEAD"]);

    w.ask(send_call(&task, "fix it again", When::AfterStep))
        .await
        .unwrap();
    w.until("that it works again", |w| {
        w.tasks[&task].state != TaskState::Ready
    })
    .await;
    w.allow_all(&task, TaskState::Ready).await;
    // The agent of this test changes nothing the second time, so the file is ours.
    let copy = copy_of(&h, &task);
    std::fs::write(copy.join("ours.txt"), "ours\n").unwrap();
    std::fs::write(
        copy.join(".env"),
        "API_KEY=abcdef0123456789abcdef0123456789\n",
    )
    .unwrap();
    // Nobody told the engine about these. It answers with the list it had, looks, and then says what is new.
    // A list of less than two seconds ago is new enough for it.
    tokio::time::sleep(Duration::from_millis(2100)).await;
    w.seen(&task).await;
    w.until("our file in the list", |w| {
        w.files[&task].0.iter().any(|f| f == "ours.txt")
    })
    .await;
    let state = w.seen(&task).await;
    let push = |after: Option<String>| Call::TaskPush {
        task: task.clone(),
        seen: state.clone(),
        branch_repo: "tide/pool".into(),
        branch: "the-amount".into(),
        message: "Ours".into(),
        leave: vec![],
        after,
    };
    let theirs = match w.ask(push(None)).await {
        Ok(Reply::Theirs { theirs }) => theirs,
        other => panic!("not that hers is there, but {other:?}"),
    };
    assert_eq!(
        (
            theirs.head.as_str(),
            theirs.clash.len(),
            theirs.commits[0].by.as_str()
        ),
        (hers.as_str(), 0, "Mira")
    );
    assert_eq!(h.in_bare(&["rev-parse", "the-amount"]), hers);
    w.ask(push(Some(theirs.head))).await.unwrap();
    assert_eq!(
        h.in_bare(&["rev-parse", "the-amount~1"]),
        hers,
        "ours is after hers"
    );
    let files = h.in_bare(&["ls-tree", "-r", "--name-only", "the-amount"]);
    assert!(files.contains("hers.txt") && files.contains("ours.txt"));
    assert!(!files.contains(".env"), "keys never go along");
}

/// A task that works in the user's own folder, with unfinished work of the user next to it.
#[tokio::test]
async fn a_pull_request_from_your_own_folder_leaves_your_git_alone() {
    let h = Hub::new();
    let top = h.p.project();
    std::fs::write(top.join("mine.txt"), "mine\n").unwrap();
    h.p.git(&["add", "mine.txt"]);
    let _engine = h.start();
    let mut w = h.p.window().await;
    let project = w.add_project(&top).await.id;
    let task = crate::folder::start_in(
        &mut w,
        &project,
        "fix it",
        Setting::OnItsOwn,
        WorksIn::Folder,
    )
    .await;
    w.state(&task, TaskState::Done).await;
    let Ok(Reply::PullDraft { draft }) = w.ask(Call::GithubDraft { task: task.clone() }).await
    else {
        panic!()
    };
    assert_eq!((draft.into.as_str(), draft.never.len()), ("main", 0));
    let state = w.seen(&task).await;
    let mine = |h: &Hub| {
        [
            &["status", "--porcelain"][..],
            &["branch"],
            &["log", "--all", "--oneline"],
            &["diff", "--cached"],
        ]
        .map(|a| h.p.git(a))
    };
    let was = mine(&h);
    let call = Call::TaskPull {
        task: task.clone(),
        seen: state,
        repo: "tide/pool".into(),
        branch_repo: "tide/pool".into(),
        branch: "from-the-folder".into(),
        into: "main".into(),
        title: "Fix the cart".into(),
        text: "fix it".into(),
        message: "Fix the cart".into(),
        leave: vec![],
        reviewers: vec![],
        draft: false,
    };
    w.ask(call).await.unwrap();
    w.until("its number", |w| {
        w.task(&task).github.as_ref().and_then(|g| g.pull) == Some(431)
    })
    .await;
    assert_eq!(
        h.in_bare(&["diff", "--name-only", "main", "from-the-folder"]),
        "src/cart.js\ntest/cart.test.js"
    );
    assert_eq!(
        h.in_bare(&["log", "-1", "--format=%s", "from-the-folder"]),
        "Fix the cart"
    );
    assert_eq!(mine(&h), was);
}

fn copy_of(h: &Hub, task: &Id) -> PathBuf {
    fn find(dir: &Path, name: &str, deep: u8) -> Option<PathBuf> {
        let mut dirs = vec![];
        for f in std::fs::read_dir(dir)
            .ok()?
            .flatten()
            .filter(|f| f.path().is_dir())
        {
            if f.file_name().to_string_lossy().contains(name)
                && f.path().join("package.json").exists()
            {
                return Some(f.path());
            }
            dirs.push(f.path());
        }
        (deep > 0)
            .then(|| dirs.iter().find_map(|d| find(d, name, deep - 1)))
            .flatten()
    }
    find(&h.p.data(), task, 4).expect("the copy of the task")
}

#[tokio::test]
async fn a_task_on_the_branch_of_someone_else() {
    let h = Hub::new();
    let _engine = h.start();
    let mut w = h.p.window().await;
    let project = w.add_project(&h.p.project()).await.id;
    let page = pull(&mut w, &project, 418).await;
    let (path, text) = quote(&mut w, &project, GitHubPart::Pull { number: 418 }).await;
    assert!(text.contains("mira"));
    let task = begin(&mut w, task_of(&project, 418, true, path)).await;
    w.allow_all(&task, TaskState::Ready).await;
    let on = w.task(&task).github.clone().unwrap();
    assert!(
        on.theirs && on.pull == Some(418) && on.head.as_deref() == Some(page.pull.head.as_str())
    );
    assert!(
        copy_of(&h, &task).join("src/mail.js").exists(),
        "her files are in the copy"
    );
    // Only what the task did counts as its change.
    let Ok(Reply::Files { files, .. }) = w
        .ask(Call::TaskFiles {
            task: task.clone(),
            from: None,
        })
        .await
    else {
        panic!()
    };
    assert!(!files.is_empty() && files.iter().all(|f| f.path != "src/mail.js"));
    // The work is done, and nothing went to GitHub by itself.
    assert_eq!(h.changes(), []);
    assert_eq!(
        h.in_bare(&["rev-parse", "mira/refund-mail"]),
        page.pull.head
    );
    let seen = w.seen(&task).await;
    let push = Call::TaskPush {
        task: task.clone(),
        seen,
        branch_repo: "tide/pool".into(),
        branch: "mira/refund-mail".into(),
        message: "Show it once".into(),
        leave: vec![],
        after: None,
    };
    w.ask(push).await.unwrap();
    assert_eq!(
        h.in_bare(&["rev-parse", "mira/refund-mail~1"]),
        page.pull.head
    );
}

#[tokio::test]
async fn a_task_that_is_put_away_comes_back_when_ci_is_done() {
    let h = Hub::new();
    // Every check of #418: it runs, or it passed.
    let ci = |status: &str, conclusion: Value| {
        h.edit(|all| {
            let data = &mut all["graphql SavrionPull"]["body"]["data"]["repository"]["pullRequest"];
            let rollup = &mut data["commits"]["nodes"][0]["commit"]["statusCheckRollup"];
            let check = &mut rollup["contexts"]["nodes"][0];
            (check["status"], check["conclusion"]) = (json!(status), conclusion);
            // The short question before it: did a check change?
            for (key, answer) in all.as_object_mut().unwrap() {
                if key.contains("/check-runs?") {
                    answer["body"]["changed"] = json!(status);
                }
            }
        })
    };
    let _engine = h.start();
    let mut w = h.p.window().await;
    let project = w.add_project(&h.p.project()).await.id;
    let (path, _) = quote(&mut w, &project, GitHubPart::Pull { number: 418 }).await;
    let task = begin(&mut w, task_of(&project, 418, true, path)).await;
    w.allow_all(&task, TaskState::Ready).await;
    ci("IN_PROGRESS", Value::Null);
    let later = Some(LaterUntil {
        ci: true,
        ..LaterUntil::default()
    });
    w.ask(Call::TaskLater {
        task: task.clone(),
        later,
    })
    .await
    .unwrap();
    tokio::time::sleep(Duration::from_secs(3)).await;
    pull(&mut w, &project, 418).await;
    assert!(
        w.task(&task).put.later.as_ref().is_some_and(|l| l.ci),
        "CI still runs"
    );
    ci("COMPLETED", json!("FAILURE"));
    w.until("it comes back", |w| w.task(&task).put.later.is_none())
        .await;
}

#[tokio::test]
async fn signing_in_shows_the_code_and_never_a_key() {
    let h = Hub::new();
    let _engine = h.start();
    let mut w = h.p.window().await;
    w.ask(Call::GithubSignIn {}).await.unwrap();
    w.until("the code", |w| {
        w.signing_in.iter().any(|(code, ..)| code.is_some())
    })
    .await;
    std::fs::write(h.dir().join("typed"), "").unwrap();
    w.until("the end", |w| w.signing_in.iter().any(|(_, done, _)| *done))
        .await;
    assert!(
        w.signing_in.iter().all(|(.., problem)| problem.is_none()),
        "{:?}",
        w.signing_in
    );
}

async fn solved(w: &mut Window, task: &Id) {
    w.until("that it works", |w| {
        w.tasks
            .get(task)
            .is_some_and(|t| t.state != TaskState::Ready)
    })
    .await;
    w.allow_all(task, TaskState::Ready).await;
    w.until("that it's solved", |w| {
        let t = w.task(task);
        t.state == TaskState::Ready
            && (t.solve.as_ref()).is_some_and(|s| s.stage == SolveStage::Solved)
    })
    .await;
}

#[tokio::test]
async fn a_pull_request_that_clashes_is_solved_here_and_goes_only_with_a_click() {
    let h = Hub::new();
    let _engine = h.start();
    let mut w = h.p.window().await;
    let project = w.add_project(&h.p.project()).await.id;
    let mail = h.p.project().join("src/mail.js");
    std::fs::write(&mail, "export const mail = 2\n").unwrap();
    h.p.git(&["add", "-A"]);
    h.p.git(&["commit", "-q", "-m", "Another mail"]);
    h.p.git(&["push", "-q", "origin", "main"]);
    // The user's own folder is at another place than GitHub, and that doesn't matter for this.
    h.p.git(&["reset", "-q", "--hard", "HEAD~1"]);
    let main = h.in_bare(&["rev-parse", "main"]);
    let hers = pull(&mut w, &project, 418).await.pull.head;
    let (path, _) = quote(&mut w, &project, GitHubPart::Pull { number: 418 }).await;
    let mut call = task_of(&project, 418, true, path);
    if let Call::GithubTask { solve, .. } = &mut call {
        *solve = true;
    }
    let task = begin(&mut w, call).await;
    solved(&mut w, &task).await;
    let s = w.task(&task).solve.clone().unwrap();
    assert!(s.github && s.into == "main");
    assert_eq!((s.files.len(), s.files[0].kept), (1, Some(Kept::Both)));
    assert_eq!(h.changes(), []);
    assert_eq!(h.in_bare(&["rev-parse", "mira/refund-mail"]), hers);

    let push = |seen: String| Call::TaskPush {
        task: task.clone(),
        seen,
        branch_repo: "tide/pool".into(),
        branch: "mira/refund-mail".into(),
        message: "Put together with main".into(),
        leave: vec![],
        after: None,
    };
    let seen = w.seen(&task).await;
    w.ask(push(seen)).await.unwrap();
    w.until("that it's over", |w| w.task(&task).solve.is_none())
        .await;
    let line = h.in_bare(&["rev-list", "--parents", "-n", "1", "mira/refund-mail"]);
    let ids: Vec<&str> = line.split(' ').collect();
    assert_eq!(ids[1..], [&hers, &main], "GitHub sees that main is in it");
    let text = h.in_bare(&["show", "mira/refund-mail:src/mail.js"]);
    assert_eq!(text, "export const mail = 2\nexport const mail = 1");
    assert_eq!(h.in_bare(&["rev-parse", "main"]), main);

    // Now Mira pushes at the same lines as the task.
    let other = h.root().join("mira");
    let bare = h.bare();
    let (bare, to) = (bare.to_str().unwrap(), other.to_str().unwrap());
    h.p.git(&["clone", "-q", "-b", "mira/refund-mail", bare, to]);
    let who = [
        "-C",
        to,
        "-c",
        "user.name=Mira",
        "-c",
        "user.email=m@example.com",
    ];
    let at = |args: &[&str]| h.p.git(&[&who[..], args].concat());
    std::fs::write(other.join("src/mail.js"), "export const mail = 'hers'\n").unwrap();
    at(&["commit", "-q", "-am", "Hers"]);
    at(&["push", "-q", "origin", "HEAD"]);
    let hers = at(&["rev-parse", "HEAD"]);
    std::fs::write(
        copy_of(&h, &task).join("src/mail.js"),
        "export const mail = 'ours'\n",
    )
    .unwrap();
    tokio::time::sleep(Duration::from_millis(2100)).await;
    w.seen(&task).await;
    w.until("our change", |w| {
        w.files[&task].0.iter().any(|f| f == "src/mail.js")
    })
    .await;
    let seen = w.seen(&task).await;
    match w.ask(push(seen)).await {
        Ok(Reply::Theirs { theirs }) => assert_eq!(theirs.clash, ["src/mail.js"]),
        other => panic!("{other:?}"),
    }
    w.until("the clash", |w| w.task(&task).solve.is_some())
        .await;
    let s = w.task(&task).solve.clone().unwrap();
    assert_eq!(
        (s.stage, s.into.as_str()),
        (SolveStage::Found, "mira/refund-mail")
    );
    let call = Call::TaskSolve {
        task: task.clone(),
        text: None,
    };
    w.ask(call).await.unwrap();
    solved(&mut w, &task).await;
    assert_eq!(h.in_bare(&["rev-parse", "mira/refund-mail"]), hers);
    let seen = w.seen(&task).await;
    match w.ask(push(seen)).await {
        Ok(Reply::Task { .. }) => {}
        other => panic!("{other:?}"),
    }
    let text = h.in_bare(&["show", "mira/refund-mail:src/mail.js"]);
    assert_eq!(
        text,
        "export const mail = 'hers'\nexport const mail = 'ours'"
    );
    assert_eq!(h.in_bare(&["rev-parse", "mira/refund-mail~1"]), hers);
}

#[tokio::test]
async fn what_is_new_comes_into_the_folder_or_nothing_does() {
    let h = Hub::new();
    let _engine = h.start();
    let mut w = h.p.window().await;
    let project = w.add_project(&h.p.project()).await;
    let new = Call::ProjectPull {
        project: project.id.clone(),
    };
    let file = h.p.project().join("src/new.js");
    std::fs::write(&file, "theirs\n").unwrap();
    h.p.git(&["add", "-A"]);
    h.p.git(&["commit", "-q", "-m", "New"]);
    h.p.git(&["push", "-q", "-u", "origin", "main"]);
    let there = h.p.git(&["rev-parse", "HEAD"]);
    h.p.git(&["reset", "-q", "--hard", "HEAD~1"]);
    let before = h.p.git(&["rev-parse", "HEAD"]);
    // The same name, and never put in a commit.
    std::fs::write(&file, "mine\n").unwrap();
    let said = w.ask(new.clone()).await.unwrap_err();
    assert!(
        said.detail
            .as_deref()
            .is_some_and(|d| d.contains("src/new.js")),
        "{said:?}"
    );
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "mine\n");
    assert_eq!(h.p.git(&["rev-parse", "HEAD"]), before);
    assert!(!h.p.project().join(".git/MERGE_HEAD").exists());
    std::fs::remove_file(&file).unwrap();
    match w.ask(new.clone()).await {
        Ok(Reply::Pulled {
            commits: 1,
            files: 1,
            from,
        }) => assert_eq!(from, "origin/main"),
        other => panic!("{other:?}"),
    }
    assert_eq!(h.p.git(&["rev-parse", "HEAD"]), there);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "theirs\n");
    assert_eq!(h.p.git(&["status", "--porcelain"]), "");
}

#[tokio::test]
async fn existing_issue_chat_checks_the_reviewed_quote_before_accepting_it() {
    let h = Hub::new();
    let _engine = h.start();
    let mut w = h.p.window().await;
    let project = w.add_project(&h.p.project()).await.id;
    let _ = read(&mut w, &project, GitHubWhat::Issues, GitHubAge::Looked).await;
    let issue = || GitHubPart::Issue {
        number: 389,
        picked: vec![],
    };
    let (first, _) = quote(&mut w, &project, issue()).await;
    let task = begin(&mut w, task_of(&project, 389, false, first.clone())).await;
    w.allow_all(&task, TaskState::Ready).await;
    let send = |files| Call::TaskSend {
        task: task.clone(),
        text: "Check the latest notes".into(),
        files,
        when: When::AfterStep,
        until: None,
        limit: None,
        send: None,
    };
    let (path, _) = quote(&mut w, &project, issue()).await;
    h.edit(|all| all["GET user"]["body"]["login"] = json!("another"));
    assert_eq!(
        kind(w.ask(send(vec![path.clone()])).await),
        ProblemKind::GithubMoved
    );
    h.edit(|all| all["GET user"]["body"]["login"] = json!("sam"));
    assert_eq!(
        kind(w.ask(send(vec![first])).await),
        ProblemKind::GithubMoved
    );
    assert_eq!(
        kind(w.ask(send(vec![path.clone(), path.clone()])).await),
        ProblemKind::GithubMoved
    );
    h.edit(|all| {
        all["GET repos/tide/pool/issues/389"]["body"]["body"] = json!("Changed since preview")
    });
    assert_eq!(
        kind(w.ask(send(vec![path])).await),
        ProblemKind::GithubMoved
    );
    let (new, _) = quote(&mut w, &project, issue()).await;
    let (edited, _) = quote(&mut w, &project, issue()).await;
    std::fs::write(&edited, "Not what the user saw").unwrap();
    assert_eq!(
        kind(w.ask(send(vec![edited])).await),
        ProblemKind::GithubMoved
    );
    assert!(!w.chat(&task).await.iter().any(|e| {
        matches!(&e.body, Body::User { text, .. } if text == "Check the latest notes")
    }));
    w.ask(send(vec![new.clone()])).await.unwrap();
    assert_eq!(kind(w.ask(send(vec![new])).await), ProblemKind::GithubMoved);
    assert!(h.changes().is_empty());
}

#[tokio::test]
async fn existing_pull_chat_rejects_a_new_head_even_if_the_page_is_stale() {
    let h = Hub::new();
    let _engine = h.start();
    let mut w = h.p.window().await;
    let project = w.add_project(&h.p.project()).await.id;
    let head = pull(&mut w, &project, 418).await.pull.head;
    let part = || GitHubPart::Pull { number: 418 };
    let (path, _) = quote(&mut w, &project, part()).await;
    let task = begin(&mut w, task_of(&project, 418, true, path)).await;
    w.allow_all(&task, TaskState::Ready).await;
    let send = |file: String| Call::TaskSend {
        task: task.clone(),
        text: "Check this pull request".into(),
        files: vec![file],
        when: When::AfterStep,
        until: None,
        limit: None,
        send: None,
    };
    let (other, _) = quote(
        &mut w,
        &project,
        GitHubPart::Issue {
            number: 389,
            picked: vec![],
        },
    )
    .await;
    assert_eq!(kind(w.ask(send(other)).await), ProblemKind::GithubMoved);
    let (path, _) = quote(&mut w, &project, part()).await;
    h.edit(|all| {
        all["GET repos/tide/pool/pulls/418"]["body"]["head"]["sha"] = json!("f".repeat(40))
    });
    assert_eq!(
        kind(w.ask(send(path.clone())).await),
        ProblemKind::GithubMoved
    );
    let stale = task_of(&project, 418, true, path.clone());
    assert_eq!(kind(w.ask(stale).await), ProblemKind::GithubMoved);
    h.edit(|all| all["GET repos/tide/pool/pulls/418"]["body"]["head"]["sha"] = json!(head));
    w.ask(send(path)).await.unwrap();
    assert!(h.changes().is_empty());
}
