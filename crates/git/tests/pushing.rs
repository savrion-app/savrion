//! Work that goes to GitHub and comes from it. GitHub is a bare repository in the temporary folder: the addresses of the
//! project lead there, so nothing here can reach the internet.

mod common;
use common::*;
use git::{Branch, Net, Onto, Push, Pushed};
use protocol::{ClashKind, Problem, ProblemKind};
use std::fs;
use std::path::PathBuf;

const URL: &str = "https://github.com/tide/pool.git";

struct Hub {
    w: World,
    bare: PathBuf,
    net: Net,
}

impl Hub {
    fn new() -> Hub {
        own_settings();
        // The engine runs Git in its own folders, so that gets the way to this repository from the file for all tests.
        // It's written once, before any of them reads it: every test has its own address under it.
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| {
            let file = std::env::var("GIT_CONFIG_GLOBAL").unwrap();
            let temp = std::env::temp_dir().to_string_lossy().replace('\\', "/");
            let rule = format!("[url \"{}/\"]\n\tinsteadOf = https://github.com/tide/\n", temp.trim_end_matches('/'));
            let before = std::fs::read_to_string(&file).unwrap();
            std::fs::write(&file, before + &rule).unwrap();
        });
        let w = World::new();
        let bare = w.dir.path().join("pool.git");
        sh(&w.user, &["init", "-q", "--bare", "-b", "main", bare.to_str().unwrap()]);
        sh(&w.user, &["remote", "add", "origin", URL]);
        let own = format!("https://github.com/tide/{}/pool.git", w.dir.path().file_name().unwrap().to_str().unwrap());
        sh(&w.user, &["remote", "set-url", "origin", &own]);
        sh(&w.user, &["push", "-q", "origin", "main"]);
        Hub { w, bare, net: Net { gh: None, files: true } }
    }

    fn url(&self) -> String {
        self.w.git.remotes(&self.w.project).unwrap()[0].1.clone()
    }

    fn push(&self, c: &git::Copy, branch: &str, leave: &[&str], after: Option<&str>) -> Result<Pushed, Problem> {
        let (seen, url) = (self.w.seen("t", c), self.url());
        let leave: Vec<String> = leave.iter().map(|l| l.to_string()).collect();
        let how = Push {
            net: &self.net,
            from: &c.start,
            seen: &seen,
            url: &url,
            into_url: &url,
            into: "main",
            branch,
            message: "Charge once",
            leave: &leave,
            after,
            first: false,
        };
        self.w.git.push(&self.w.project, &"t".to_string(), &how)
    }

    fn done(&self, c: &git::Copy, branch: &str, leave: &[&str], after: Option<&str>) -> String {
        match self.push(c, branch, leave, after) {
            Ok(Pushed::Done { commit, .. }) => commit,
            Ok(Pushed::Theirs(t)) => panic!("{t:?}"),
            Err(p) => panic!("{p:?}"),
        }
    }

    fn on_hub(&self, args: &[&str]) -> String {
        sh(&self.bare, args)
    }

    /// A colleague with their own clone.
    fn mira(&self, branch: &str, file: &str, text: &str) -> String {
        let hers = self.w.dir.path().join("hers");
        if !hers.exists() {
            sh(&self.bare, &["clone", "-q", self.bare.to_str().unwrap(), hers.to_str().unwrap()]);
            sh(&hers, &["config", "user.name", "Mira"]);
        }
        sh(&hers, &["fetch", "-q"]);
        sh(&hers, &["checkout", "-q", "-B", branch, &format!("origin/{branch}")]);
        write(&hers, file, text);
        commit_all(&hers, "Rename keyFor");
        sh(&hers, &["push", "-q", "origin", branch]);
        sh(&hers, &["rev-parse", "HEAD"])
    }
}

#[test]
fn only_the_work_of_the_task_goes_and_later_only_what_is_new() {
    let h = Hub::new();
    // A commit that the user didn't push yet is nobody else's business.
    write(&h.w.user, "secret-plan.txt", "not yet");
    commit_all(&h.w.user, "Not pushed");
    let c = h.w.copy("t");
    write(&c.folder, "src/a.ts", lines(&[(3, "three")]));
    write(&c.folder, "try.ts", "tried something\n");
    let first = h.done(&c, "fix/charge", &["try.ts"], None);
    assert_eq!(h.on_hub(&["rev-parse", "fix/charge"]), first);
    assert_eq!(h.on_hub(&["log", "--format=%an %s", "fix/charge"]), "Jan de Tester Charge once\nJan de Tester base");
    assert_eq!(h.on_hub(&["diff", "--name-only", "main", "fix/charge"]), "src/a.ts");
    // The user's own folder and branches are as they were.
    assert_eq!(sh(&h.w.user, &["branch", "--format=%(refname)"]), "refs/heads/main");
    assert_eq!(sh(&h.w.user, &["status", "--porcelain"]), "");

    assert!(h.push(&c, "fix/charge", &["try.ts"], None).is_err_and(|p| p.text.contains("nothing new")));
    write(&c.folder, "src/a.ts", lines(&[(3, "three!"), (30, "thirty")]));
    // Now it goes along after all.
    h.done(&c, "fix/charge", &[], None);
    assert_eq!(h.on_hub(&["diff", "--name-only", "main", "fix/charge"]), "src/a.ts\ntry.ts");
    assert_eq!(h.on_hub(&["rev-list", "--count", "main..fix/charge"]), "2");
    assert_eq!(h.on_hub(&["rev-parse", "fix/charge~1"]), first);
}

#[test]
fn main_moved_on_and_a_name_that_is_taken() {
    let h = Hub::new();
    let c = h.w.copy("t");
    write(&c.folder, "src/a.ts", lines(&[(3, "three")]));
    h.mira("main", "src/b.ts", &lines(&[(1, "hers")]));
    h.done(&c, "fix", &[], None);
    // On top of the main of now, with only our change.
    assert_eq!(h.on_hub(&["diff", "--name-only", "main", "fix"]), "src/a.ts");
    assert_eq!(h.on_hub(&["merge-base", "main", "fix"]), h.on_hub(&["rev-parse", "main"]));

    let p = h.push(&c, "main", &[], None).err().unwrap();
    assert_eq!(p.kind, ProblemKind::GithubMoved, "{p:?}");
    for odd in ["--force", "a b", "+main"] {
        let before = h.on_hub(&["for-each-ref"]);
        assert!(h.push(&c, odd, &[], None).is_err() || odd == "+main");
        assert!(h.on_hub(&["rev-parse", "main"]) == h.on_hub(&["rev-parse", "fix~1"]), "{odd}");
        assert!(odd == "+main" || h.on_hub(&["for-each-ref"]) == before);
    }
}

#[test]
fn a_commit_of_someone_else_is_never_lost() {
    let h = Hub::new();
    let c = h.w.copy("t");
    write(&c.folder, "src/a.ts", lines(&[(3, "three")]));
    h.done(&c, "fix", &[], None);
    let hers = h.mira("fix", "src/a.ts", &lines(&[(3, "three"), (35, "hers")]));
    write(&c.folder, "src/a.ts", lines(&[(3, "three"), (10, "ten")]));
    let Ok(Pushed::Theirs(t)) = h.push(&c, "fix", &[], None) else { panic!() };
    assert_eq!((t.head.as_str(), t.commits.len(), t.clash.len()), (hers.as_str(), 1, 0));
    let one = &t.commits[0];
    assert_eq!((one.by.as_str(), one.title.as_str()), ("Mira", "Rename keyFor"));
    assert_eq!(one.files, ["src/a.ts"]);
    assert_eq!(h.on_hub(&["rev-parse", "fix"]), hers, "nothing was pushed");

    // She pushes again while the user reads that.
    let newer = h.mira("fix", "src/b.ts", &lines(&[(1, "again")]));
    let Ok(Pushed::Theirs(t)) = h.push(&c, "fix", &[], Some(&t.head)) else { panic!() };
    assert_eq!((t.head.as_str(), t.commits.len()), (newer.as_str(), 2));
    let ours = h.done(&c, "fix", &[], Some(&t.head));
    assert_eq!(h.on_hub(&["rev-parse", &format!("{ours}~1")]), newer);
    let text = h.on_hub(&["show", "fix:src/a.ts"]);
    assert!(text.contains("\nten\n") && text.contains("\nhers\n"), "{text}");

    // The same line: ours can't go behind it by itself.
    h.mira("fix", "src/a.ts", &text.replace("ten", "eleven"));
    write(&c.folder, "src/a.ts", lines(&[(3, "three"), (10, "twelve")]));
    let Ok(Pushed::Theirs(t)) = h.push(&c, "fix", &[], None) else { panic!() };
    assert_eq!(t.clash, ["src/a.ts"]);
    let before = h.on_hub(&["rev-parse", "fix"]);
    let p = h.push(&c, "fix", &[], Some(&t.head)).err().unwrap();
    assert_eq!(p.kind, ProblemKind::MergeConflict);
    assert_eq!(h.on_hub(&["rev-parse", "fix"]), before);

    // And one that threw ours away: theirs stays.
    sh(&h.bare, &["update-ref", "refs/heads/fix", "refs/heads/main"]);
    let Ok(Pushed::Theirs(t)) = h.push(&c, "fix", &[], None) else { panic!() };
    assert_eq!(t.head, h.on_hub(&["rev-parse", "main"]));
}

#[test]
fn files_with_keys_never_go_along() {
    let h = Hub::new();
    write(&h.w.user, "old.txt", format!("k = ghp_{}\n", "Ab3dEf6hIj9kLm2nOp5qRs8tUv1wXy4zAb7d"));
    commit_all(&h.w.user, "An old mistake");
    sh(&h.w.user, &["push", "-q", "origin", "main"]);
    let c = h.w.copy("t");
    write(&c.folder, "src/a.ts", lines(&[(3, "three")]));
    write(&c.folder, "old.txt", format!("k = ghp_{}\nmore\n", "Ab3dEf6hIj9kLm2nOp5qRs8tUv1wXy4zAb7d"));
    write(&c.folder, "config.ts", format!("const k = 'ghp_{}'\n", "Zb3dEf6hIj9kLm2nOp5qRs8tUv1wXy4zAb7Q"));
    write(&c.folder, "deploy/id_rsa", "x");
    write(&c.folder, "certs/site.pem", concat!("-----BEGIN", " RSA PRIVATE KEY-----\nabc\n"));
    write(&c.folder, "certs/public.pem", "-----BEGIN CERTIFICATE-----\nabc\n");
    sh(&c.folder, &["add", "-f", "."]);
    let never = h.w.git.never(&"t".to_string(), &c.start).unwrap();
    let names: Vec<&str> = never.iter().map(|n| n.path.as_str()).collect();
    assert_eq!(names, ["certs/site.pem", "config.ts", "deploy/id_rsa"]);
    h.done(&c, "fix", &[], None);
    let went = h.on_hub(&["diff", "--name-only", "main", "fix"]);
    assert_eq!(went, "certs/public.pem\nold.txt\nsrc/a.ts", "the key in old.txt was there already");
}

#[test]
fn a_task_on_the_branch_of_a_colleague() {
    let h = Hub::new();
    sh(&h.bare, &["branch", "nina", "main"]);
    let hers = h.mira("nina", "src/b.ts", &lines(&[(1, "hers")]));
    sh(&h.bare, &["update-ref", "refs/pull/5/head", &hers]);
    let url = h.url();
    let (net, name) = (&h.net, "refs/pull/5/head");
    let id = "t".to_string();
    let nowhere = "a".repeat(40);
    let wrong =
        h.w.git
            .copy_of(
                &h.w.project,
                &"u".to_string(),
                &Branch { net, url: &url, name, commit: &nowhere, push_url: &url, branch: "nina" },
            )
            .unwrap_err();
    assert_eq!(wrong.kind, ProblemKind::GithubMoved);
    let c =
        h.w.git
            .copy_of(&h.w.project, &id, &Branch { net, url: &url, name, commit: &hers, push_url: &url, branch: "nina" })
            .unwrap();
    assert_eq!(read_text(&c.folder, "src/b.ts"), lines(&[(1, "hers")]));
    assert!(h.w.files("t", &c).is_empty(), "her work isn't a change of the task");
    write(&c.folder, "src/b.ts", lines(&[(1, "hers"), (20, "ours")]));
    assert_eq!(h.on_hub(&["rev-parse", "nina"]), hers, "she sees nothing before the push");
    let ours = h.done(&c, "nina", &[], None);
    assert_eq!(h.on_hub(&["rev-parse", "nina~1"]), hers);
    assert_eq!(h.on_hub(&["rev-parse", "nina"]), ours);
    assert_eq!(h.on_hub(&["diff", "--name-only", &hers, "nina"]), "src/b.ts");
}

#[test]
fn what_github_says_is_told_in_plain_words() {
    let h = Hub::new();
    let c = h.w.copy("t");
    write(&c.folder, "src/a.ts", lines(&[(3, "three")]));
    // Without the test switch Git may not go to a folder on this computer, also when the user's settings lead there.
    let strict = Hub { net: Net::default(), ..h };
    let p = strict.push(&c, "fix", &[], None).err().unwrap();
    assert!(p.detail.unwrap().contains("not allowed"), "{}", p.text);
    let h = Hub { net: Net { gh: None, files: true }, ..strict };
    write(&h.bare, "hooks/pre-receive", "#!/bin/sh\necho 'error: GH013: Push cannot contain secrets' >&2\nexit 1\n");
    let p = h.push(&c, "fix", &[], None).err().unwrap();
    assert_eq!(p.kind, ProblemKind::GithubNoRights, "{p:?}");
    assert!(p.text.contains("key"), "{}", p.text);
    // It never arrived, so the next time it is a first push again.
    std::fs::remove_file(h.bare.join("hooks/pre-receive")).unwrap();
    h.done(&c, "fix", &[], None);
}

/// A task in the user's own folder, with unfinished work of the user around it.
#[test]
fn a_task_in_the_users_folder_goes_up_without_touching_their_git() {
    let h = Hub::new();
    let user = h.w.user.clone();
    // The line ends of Windows in the folder, and those of Git on GitHub.
    sh(&user, &["config", "core.autocrlf", "true"]);
    for f in ["a", "b", "c"] {
        std::fs::remove_file(user.join(format!("src/{f}.ts"))).unwrap();
    }
    sh(&user, &["checkout", "--", "src"]);
    let crlf = |changed: &[(usize, &str)]| lines(changed).replace('\n', "\r\n");
    assert_eq!(read_text(&user, "src/a.ts"), crlf(&[]));
    write(&user, "src/b.ts", crlf(&[(1, "mine, not committed")]));
    write(&user, "plan.txt", "mine\r\n");
    sh(&user, &["add", "plan.txt"]);
    write(&user, ".env", "KEY=1\n");
    let desk = git::Desk { key: "p".into(), top: user.clone() };
    let t = "t".to_string();
    h.w.git.sit(&desk, &t).unwrap();
    h.w.git.desk_look(&desk, Some(&t)).unwrap();
    let edit = |path: &str, text: String| {
        h.w.git.desk_begin(&desk, &t, "e", &[path.to_string()]).unwrap();
        write(&user, path, text);
        h.w.git.desk_end(&desk, &t, "e", &[path.to_string()]).unwrap();
    };
    edit("src/a.ts", crlf(&[(3, "three")]));
    edit("src/b.ts", crlf(&[(1, "mine, not committed"), (20, "twenty")]));
    edit("new.ts", "new\r\n".into());
    edit(".env", "KEY=2\n".into());
    h.mira("main", "src/c.ts", &lines(&[(1, "hers")]));

    let before = all(&user);
    let push = |branch: &str, leave: &[&str], after: Option<&str>| {
        h.w.git.desk_look(&desk, None).unwrap();
        let (seen, url) = (h.w.git.desk_did(&desk, &t, None).unwrap().state, h.url());
        let leave: Vec<String> = leave.iter().map(|l| l.to_string()).collect();
        let how = Push {
            net: &h.net,
            from: "",
            seen: &seen,
            url: &url,
            into_url: &url,
            into: "main",
            branch,
            message: "Charge once",
            leave: &leave,
            after,
            first: false,
        };
        h.w.git.desk_push(&desk, &h.w.project, &t, &how)
    };
    let done = |p: Result<Pushed, Problem>| match p {
        Ok(Pushed::Done { commit, .. }) => commit,
        Ok(Pushed::Theirs(t)) => panic!("{t:?}"),
        Err(p) => panic!("{p:?}"),
    };
    assert_eq!(h.w.git.desk_never(&desk, &t).unwrap().iter().map(|l| l.path.as_str()).collect::<Vec<_>>(), [".env"]);
    let first = done(push("fix", &["new.ts"], None));
    assert_same(&before, &all(&user));
    assert_eq!(h.on_hub(&["rev-parse", "fix"]), first);
    assert_eq!(h.on_hub(&["diff", "--name-only", "main", "fix"]), "src/a.ts\nsrc/b.ts");
    assert_eq!(h.on_hub(&["show", "fix:src/b.ts"]), lines(&[(20, "twenty")]).trim_end(), "only its own lines");
    assert_eq!(h.on_hub(&["show", "fix:src/a.ts"]), lines(&[(3, "three")]).trim_end());
    assert!(push("fix", &["new.ts"], None).is_err_and(|p| p.text.contains("nothing new")));

    // The same lines again, one more file, and one that the user took back.
    edit("src/a.ts", crlf(&[(3, "three, better")]));
    h.w.git.desk_undo(&desk, &t, None, Some(&["src/b.ts".to_string()]), false).unwrap();
    done(push("fix", &[], None));
    assert_eq!(h.on_hub(&["diff", "--name-only", "main", "fix"]), "new.ts\nsrc/a.ts");
    assert_eq!(h.on_hub(&["show", "fix:src/a.ts"]), lines(&[(3, "three, better")]).trim_end());

    // A colleague pushes to the branch.
    let hers = h.mira("fix", "src/a.ts", &lines(&[(3, "three, better"), (35, "hers")]));
    edit("src/a.ts", crlf(&[(3, "three, better"), (10, "ten")]));
    let Ok(Pushed::Theirs(said)) = push("fix", &[], None) else { panic!() };
    assert_eq!((said.head.as_str(), said.commits.len(), said.clash.len()), (hers.as_str(), 1, 0));
    assert_eq!(h.on_hub(&["rev-parse", "fix"]), hers);
    done(push("fix", &[], Some(&hers)));
    assert_eq!(h.on_hub(&["rev-parse", "fix~1"]), hers);
    let both = lines(&[(3, "three, better"), (10, "ten"), (35, "hers")]);
    assert_eq!(h.on_hub(&["show", "fix:src/a.ts"]), both.trim_end());
    // The user's branch, their staged file and their unfinished work are as they were.
    assert_eq!(sh(&user, &["branch", "--format=%(refname)"]), "refs/heads/main");
    assert_eq!(sh(&user, &["diff", "--cached", "--name-only"]), "plan.txt");
    assert_eq!(read_text(&user, "src/b.ts"), crlf(&[(1, "mine, not committed")]));
}

/// The task of `h` with its branch `fix` on GitHub, put together with the main there.
fn solve(h: &Hub, c: &git::Copy, onto: &str) -> (git::Copy, Vec<(String, ClashKind)>) {
    let (url, net) = (&h.url(), &h.net);
    let onto = match onto {
        "main" => Onto::Into { net, url, branch: "fix", into_url: url, into: "main" },
        _ => Onto::Theirs { net, url, branch: "fix" },
    };
    let f = h.w.git.solve(&h.w.project, &"t".to_string(), &c.start, &onto).unwrap();
    (git::Copy { start: f.start, ..c.clone() }, f.files.into_iter().map(|f| (f.path, f.kind)).collect())
}

#[test]
fn a_pull_request_that_clashes_becomes_one_commit_with_both() {
    let h = Hub::new();
    let c = h.w.copy("t");
    write(&c.folder, "src/a.ts", lines(&[(3, "three")]));
    write(&c.folder, "private.ts", "only here\n");
    write(&c.folder, "src/c.ts", lines(&[(1, "left out")]));
    let first = h.done(&c, "fix", &["private.ts", "src/c.ts"], None);
    h.mira("main", "src/a.ts", &lines(&[(3, "drei")]));
    let main = h.mira("main", "src/c.ts", &lines(&[(20, "hers")]));
    // Something that isn't pushed yet.
    write(&c.folder, "src/b.ts", lines(&[(9, "nine")]));

    let (n, files) = solve(&h, &c, "main");
    assert_eq!(files, [("src/a.ts".to_string(), ClashKind::Lines)]);
    assert_eq!((h.on_hub(&["rev-parse", "fix"]), h.on_hub(&["rev-parse", "main"])), (first.clone(), main.clone()));
    let names: Vec<String> = h.w.files("t", &n).into_iter().map(|f| f.path).collect();
    assert_eq!(
        names,
        ["private.ts", "src/a.ts", "src/b.ts", "src/c.ts"],
        "all of the pull request, against the new main"
    );
    let p = h.push(&n, "fix", &[], None).err().unwrap();
    assert!(p.kind == ProblemKind::MergeConflict && p.text.contains("src/a.ts"), "{p:?}");
    assert_eq!(h.on_hub(&["rev-parse", "fix"]), first);

    write(&n.folder, "src/a.ts", lines(&[(3, "three, drei")]));
    let p = h.push(&n, "fix", &["src/a.ts"], None).err().unwrap();
    assert!(p.text.contains("can't stay out"), "{p:?}");
    let done = h.done(&n, "fix", &["private.ts", "src/c.ts"], None);
    assert_eq!(h.on_hub(&["log", "-1", "--format=%P", "fix"]), format!("{first} {main}"));
    assert_eq!(h.on_hub(&["diff", "--name-only", "main", "fix"]), "src/a.ts\nsrc/b.ts");
    assert_eq!(h.on_hub(&["show", "fix:src/a.ts"]) + "\n", lines(&[(3, "three, drei")]));
    // GitHub can merge it now, and the user's own main is where it was.
    h.on_hub(&["merge-tree", "--write-tree", "main", "fix"]);
    assert_eq!(sh(&h.w.user, &["log", "--format=%s"]), "base");

    // And from there as always.
    assert!(h.push(&n, "fix", &["private.ts", "src/c.ts"], None).is_err_and(|p| p.text.contains("nothing new")));
    write(&n.folder, "src/b.ts", lines(&[(9, "nine"), (10, "ten")]));
    h.done(&n, "fix", &["private.ts", "src/c.ts"], None);
    assert_eq!(h.on_hub(&["log", "-1", "--format=%P", "fix"]), done);
    assert!(solve(&h, &n, "main").1.is_empty(), "it fits, so nothing has to be done");
}

#[test]
fn putting_a_pull_request_back_also_forgets_the_other_branch() {
    let h = Hub::new();
    let c = h.w.copy("t");
    write(&c.folder, "src/a.ts", lines(&[(3, "three")]));
    let first = h.done(&c, "fix", &[], None);
    h.mira("main", "src/a.ts", &lines(&[(3, "drei")]));
    solve(&h, &c, "main");
    assert_eq!(h.w.git.solve_back(&"t".to_string()).unwrap(), Some(c.start.clone()));
    write(&c.folder, "src/b.ts", lines(&[(1, "one")]));
    h.done(&c, "fix", &[], None);
    assert_eq!(h.on_hub(&["log", "-1", "--format=%P", "fix"]), first);
    assert_eq!(h.on_hub(&["diff", "--name-only", &first, "fix"]), "src/b.ts");
}

#[test]
fn someone_pushed_at_the_same_lines_of_the_branch() {
    let h = Hub::new();
    let c = h.w.copy("t");
    write(&c.folder, "src/a.ts", lines(&[(3, "three")]));
    h.done(&c, "fix", &[], None);
    let hers = h.mira("fix", "src/a.ts", &lines(&[(3, "hers")]));
    write(&c.folder, "src/a.ts", lines(&[(3, "three!")]));
    let Ok(Pushed::Theirs(t)) = h.push(&c, "fix", &[], None) else { panic!() };
    assert_eq!(t.clash, ["src/a.ts"]);
    let (n, files) = solve(&h, &c, "theirs");
    assert_eq!(files.len(), 1);
    let text = read_text(&n.folder, "src/a.ts");
    assert!(text.contains("\nhers\n") && text.contains("\nthree!\n"), "{text}");
    assert!(h.push(&n, "fix", &[], None).is_err_and(|p| p.kind == ProblemKind::MergeConflict));
    write(&n.folder, "src/a.ts", lines(&[(3, "hers and three!")]));
    // She goes on in the meantime, somewhere else in the file.
    let newer = h.mira("fix", "src/a.ts", &lines(&[(3, "hers"), (30, "thirty")]));
    let Ok(Pushed::Theirs(t)) = h.push(&n, "fix", &[], None) else { panic!() };
    assert!(t.head == newer && t.clash.is_empty(), "{t:?}");
    h.done(&n, "fix", &[], Some(&t.head));
    assert_eq!(h.on_hub(&["log", "-1", "--format=%P", "fix"]), newer);
    assert_eq!(h.on_hub(&["show", "fix:src/a.ts"]) + "\n", lines(&[(3, "hers and three!"), (30, "thirty")]));
    assert_eq!(h.on_hub(&["merge-base", &hers, "fix"]), hers);
}

#[test]
fn both_branches_went_to_another_version_of_a_submodule() {
    let h = Hub::new();
    let hers = h.w.dir.path().join("sub");
    sh(&h.bare, &["clone", "-q", h.bare.to_str().unwrap(), hers.to_str().unwrap()]);
    let link = |n: &str, branch: &str, from: &str| {
        sh(&hers, &["checkout", "-q", "-B", branch, from]);
        sh(&hers, &["update-index", "--add", "--cacheinfo", &format!("160000,{},lib/part", n.repeat(40))]);
        sh(&hers, &["commit", "-qm", n]);
        sh(&hers, &["push", "-q", "origin", branch]);
        sh(&hers, &["rev-parse", "HEAD"])
    };
    link("1", "main", "origin/main");
    let head = link("2", "fix", "main");
    link("3", "main", "main");
    sh(&h.bare, &["update-ref", "refs/pull/5/head", &head]);
    let (url, net) = (h.url(), &h.net);
    let b = Branch { net, url: &url, name: "refs/pull/5/head", commit: &head, push_url: &url, branch: "fix" };
    let c = h.w.git.copy_of(&h.w.project, &"t".to_string(), &b).unwrap();
    let (n, files) = solve(&h, &c, "main");
    assert_eq!(files, [("lib/part".to_string(), ClashKind::Submodule)]);
    let f = h.w.git.judge(&h.w.project, &"t".to_string(), &n.start).unwrap().unwrap().files;
    assert_eq!((f[0].kept, &f[0].left), (Some(protocol::Kept::Project), &None));
    h.done(&n, "fix", &[], None);
    assert!(h.on_hub(&["ls-tree", "fix", "lib/part"]).contains(&"3".repeat(40)));
    h.on_hub(&["merge-base", "--is-ancestor", "main", "fix"]);
}

#[test]
fn what_is_new_on_github_comes_into_the_users_folder_or_nothing_changes() {
    let h = Hub::new();
    let (user, git, p) = (h.w.user.clone(), &h.w.git, &h.w.project);
    let get = || git.bring(p, &h.net);
    assert!(get().unwrap_err().text.contains("doesn't know where main is"));
    sh(&user, &["branch", "-q", "--set-upstream-to=origin/main", "main"]);
    assert_eq!(get().unwrap().commits, 0);

    let newer = h.mira("main", "src/a.ts", &lines(&[(3, "hers")]));
    // Work that isn't committed, in another file: that stays.
    write(&user, "src/c.ts", "busy");
    let b = get().unwrap();
    assert_eq!((b.commits, b.files, b.from.as_str()), (1, 1, "origin/main"));
    assert_eq!(sh(&user, &["rev-parse", "HEAD", "origin/main"]), format!("{newer}\n{newer}"));
    assert_eq!(read_text(&user, "src/a.ts"), lines(&[(3, "hers")]));
    assert_eq!(sh(&user, &["status", "--porcelain"]), " M src/c.ts");

    // In the same file: nothing changes.
    h.mira("main", "src/c.ts", "hers\n");
    let before = all(&user);
    let said = get().unwrap_err();
    assert!(said.kind == ProblemKind::FolderBusy && said.text.contains("src/c.ts"), "{said:?}");
    assert_same_bytes(&before, &all(&user));
    sh(&user, &["checkout", "-q", "--", "src/c.ts"]);

    // A commit of their own, somewhere else: both.
    write(&user, "src/b.ts", lines(&[(1, "mine")]));
    commit_all(&user, "mine");
    assert_eq!(get().unwrap().commits, 1);
    assert_eq!(sh(&user, &["log", "-1", "--format=%s"]), "Merge origin/main into main");
    assert_eq!(sh(&user, &["log", "-1", "--format=%P"]).split(' ').count(), 2);
    assert_eq!((read_text(&user, "src/b.ts"), read_text(&user, "src/c.ts")), (lines(&[(1, "mine")]), "hers\n".into()));

    // And one at the same lines: not a trace of a merge.
    write(&user, "src/a.ts", lines(&[(3, "mine")]));
    commit_all(&user, "mine too");
    h.mira("main", "src/a.ts", &lines(&[(3, "hers again")]));
    let before = all(&user);
    let said = get().unwrap_err();
    assert!(said.kind == ProblemKind::MergeConflict && said.text.contains("src/a.ts"), "{said:?}");
    assert_same_bytes(&before, &all(&user));
    assert_eq!(sh(&user, &["status", "--porcelain"]), "");
    assert!(!user.join(".git/MERGE_HEAD").exists());
}

#[test]
fn getting_the_newest_leaves_what_the_user_has() {
    let h = Hub::new();
    let user = h.w.user.clone();
    write(&user, "place/a.txt", "a\n");
    commit_all(&user, "a folder");
    sh(&user, &["push", "-q", "-u", "origin", "main"]);
    let hers = h.w.dir.path().join("hers");
    sh(&h.bare, &["clone", "-q", "-b", "main", h.bare.to_str().unwrap(), hers.to_str().unwrap()]);
    fs::remove_dir_all(hers.join("place")).unwrap();
    write(&hers, "place", "a file\n");
    commit_all(&hers, "a file");
    sh(&hers, &["push", "-q", "origin", "main"]);

    let get = || h.w.git.bring(&h.w.project, &h.net);
    let far = h.w.dir.path().join("far");
    write(&far, "p.txt", "precious\n");
    let refused = || {
        let before = all(&user);
        let said = get().unwrap_err();
        assert!(said.kind == ProblemKind::FolderBusy && said.text.contains("something of your own"), "{said:?}");
        assert_same_bytes(&before, &all(&user));
        assert_eq!(read_text(&far, "p.txt"), "precious\n");
    };
    write(&user, "place/.env", "KEY=mine\n");
    refused();
    fs::remove_file(user.join("place/.env")).unwrap();
    junction(&user.join("place/x.local"), &far);
    refused();
    computer::unlink_folder(&user.join("place/x.local")).unwrap();
    get().unwrap();
    assert_eq!(read_text(&user, "place"), "a file\n");
}

#[test]
fn getting_the_newest_leaves_a_submodule_whole() {
    let h = Hub::new();
    let user = h.w.user.clone();
    let lib = user.join("lib");
    fs::create_dir(&lib).unwrap();
    sh(&lib, &["init", "-q", "-b", "main"]);
    write(&lib, "in.txt", "in\n");
    commit_all(&lib, "inside");
    commit_all(&user, "with one inside");
    sh(&user, &["push", "-q", "-u", "origin", "main"]);
    write(&lib, "loose.txt", "mine\n");
    let whole = || {
        assert_eq!((read_text(&lib, "in.txt"), read_text(&lib, "loose.txt")), ("in\n".into(), "mine\n".into()));
        assert_eq!(sh(&lib, &["log", "--format=%s"]), "inside");
    };
    let hers = h.w.dir.path().join("hers");
    sh(&h.bare, &["clone", "-q", "-b", "main", h.bare.to_str().unwrap(), hers.to_str().unwrap()]);
    let get = || h.w.git.bring(&h.w.project, &h.net);
    write(&hers, "src/a.ts", lines(&[(3, "hers")]));
    commit_all(&hers, "something else");
    sh(&hers, &["push", "-q", "origin", "main"]);
    get().unwrap();
    assert_eq!(read_text(&user, "src/a.ts"), lines(&[(3, "hers")]));
    whole();
    fs::remove_dir_all(hers.join("lib")).unwrap();
    write(&hers, "lib", "a file\n");
    commit_all(&hers, "a file");
    sh(&hers, &["push", "-q", "origin", "main"]);
    let said = get().unwrap_err();
    assert!(said.kind == ProblemKind::Git && said.text.contains("repositories inside this one"), "{said:?}");
    whole();
}
