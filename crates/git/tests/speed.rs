//! Measures a project of 10,000 files, next to plain `git` doing the same at the same time.
//! `cargo test -p git --test speed -- --ignored --nocapture`

mod common;
use common::*;
use std::fs;
use std::time::Instant;

/// One run of ours, one of plain Git, and so on. So a busy computer slows both.
fn both(what: &str, n: usize, mut ours: impl FnMut(usize), mut plain: impl FnMut(usize)) {
    let (mut a, mut b) = (Vec::new(), Vec::new());
    let time = |f: &mut dyn FnMut(usize), i| {
        let t = Instant::now();
        f(i);
        t.elapsed().as_secs_f64()
    };
    for i in 0..n {
        a.push(time(&mut ours, i));
        b.push(time(&mut plain, i));
    }
    a.sort_by(f64::total_cmp);
    b.sort_by(f64::total_cmp);
    println!(
        "{what}: {:.2} s (worst {:.2}), plain git {:.2} s (worst {:.2}), {n} runs",
        a[n / 2],
        a[n - 1],
        b[n / 2],
        b[n - 1]
    );
}

#[test]
#[ignore = "measures"]
fn ten_thousand_files() {
    let w = World::new();
    let name = |i: usize| format!("packages/{}/src/{}/f{i}.ts", i % 25, i % 8);
    for i in 0..10_000 {
        let text = format!("// file {i}\n{}", lines(&[(i % 40, "x")])).repeat(1 + i % 5);
        write(&w.user, &name(i), text);
    }
    commit_all(&w.user, "many");
    let user = w.user.to_str().unwrap();
    let at = |n: &str| w.dir.path().join(n);
    let clone = |n: &str| drop(sh(w.dir.path(), &["clone", "-q", "--shared", user, n]));
    both("first copy, with the mirror", 1, |_| drop(w.copy("t")), |_| clone("plain"));
    both("copy", 3, |i| drop(w.copy(&format!("t{i}"))), |i| clone(&format!("plain{i}")));

    let (t, c, plain) = ("t".to_string(), w.copy("t"), at("plain"));
    let save = || {
        sh(&plain, &["add", "-A"]);
        sh_out(&plain, &["commit", "-qm", "x"]);
    };
    both("snapshot, nothing changed", 7, |_| drop(w.git.snapshot(&t).unwrap()), |_| save());
    for n in [1, 50, 1000] {
        // The changes are made outside of the time.
        let change = |round: usize| {
            for i in 0..n {
                let text = format!("round {round} of {n}, file {i}\n{}", lines(&[]));
                write(&c.folder, &name(i), &text);
                write(&plain, &name(i), &text);
            }
        };
        let (mut a, mut b) = (Vec::new(), Vec::new());
        for round in 0..5 {
            change(round);
            let t0 = Instant::now();
            w.git.snapshot(&t).unwrap();
            a.push(t0.elapsed().as_secs_f64());
            let t0 = Instant::now();
            save();
            b.push(t0.elapsed().as_secs_f64());
        }
        a.sort_by(f64::total_cmp);
        b.sort_by(f64::total_cmp);
        println!(
            "snapshot, {n} changed: {:.2} s (worst {:.2}), plain git {:.2} s (worst {:.2}), 5 runs",
            a[2], a[4], b[2], b[4]
        );
    }
    let one = name(1);
    let diff = |args: &[&str]| drop(sh(&plain, args));
    both(
        "changed files",
        5,
        |_| drop(w.git.files(&t, &c.start).unwrap()),
        |_| {
            sh(&plain, &["add", "-A"]);
            diff(&["diff", "--cached", "--numstat", "origin/main"]);
        },
    );
    both(
        "diff of one file",
        5,
        |_| drop(w.git.diff(&t, &c.start, &one).unwrap()),
        |_| {
            sh(&plain, &["add", "-A"]);
            diff(&["diff", "--cached", "origin/main", "--", &one]);
        },
    );
    let mark = w.git.snapshot(&t).unwrap();
    both(
        "restore, 1,000 files",
        3,
        |i| w.git.restore(&t, if i % 2 == 0 { &c.start } else { &mark }).unwrap(),
        |i| drop(sh(&plain, &["checkout", "-q", if i % 2 == 0 { "origin/main" } else { "main" }])),
    );
    w.git.restore(&t, &mark).unwrap();
    sh(&plain, &["checkout", "-q", "main"]);
    let seen = w.seen(&t, &c);
    both(
        "can merge, 1,000 files",
        3,
        |_| w.git.can_merge(&w.project, &t, &c.start, &seen).unwrap(),
        |_| drop(sh(&w.user, &["status"])),
    );
    // A merge back, for the next run, is outside of the time.
    let other = at("plain0");
    for _ in 0..3 {
        let t0 = Instant::now();
        w.git.merge(&w.project, &t, &c.start, &seen, "m").unwrap();
        let ours = t0.elapsed().as_secs_f64();
        let t0 = Instant::now();
        sh(&other, &["pull", "-q", "--ff-only", plain.to_str().unwrap(), "main"]);
        println!("merge, 1,000 files: {ours:.2} s, plain git {:.2} s", t0.elapsed().as_secs_f64());
        for dir in [&w.user, &other] {
            sh(dir, &["reset", "-q", "--hard", "HEAD~1"]);
        }
        sh(&other, &["reset", "-q", "--hard", "origin/main"]);
    }
    both(
        "remove a task",
        3,
        |i| w.git.remove(&format!("t{i}")).unwrap(),
        |i| fs::remove_dir_all(at(&format!("plain{i}"))).unwrap(),
    );
}

/// 100,000 files. The two branches differ in 3 of them, or in 10,000.
fn many_files() -> World {
    let w = World::new();
    let name = |i: usize| format!("packages/{}/src/{}/f{i}.ts", i % 100, i % 20);
    for i in 0..100_000 {
        write(&w.user, &name(i), format!("// file {i}\n"));
    }
    commit_all(&w.user, "many");
    for (branch, n) in [("few", 3), ("ten", 10), ("fifty", 50), ("lots", 10_000)] {
        sh(&w.user, &["switch", "-qc", branch, "main"]);
        for i in 0..n {
            write(&w.user, &name(i), format!("// file {i} of {branch}\n"));
        }
        commit_all(&w.user, branch);
        sh(&w.user, &["switch", "-q", "main"]);
    }
    w
}

fn open(w: &World, name: &str) {
    let b = protocol::BranchRef { name: name.into(), remote: None };
    w.git.open_branch(&w.project, git::Open::There(&b), &["p".to_string()], || Ok(())).unwrap();
}

#[test]
#[ignore = "measures"]
fn opening_another_branch() {
    let w = many_files();
    for (branch, runs) in [("few", 21), ("lots", 9)] {
        let (mut a, mut b) = (vec![], vec![]);
        // There and back, both ours and plain Git.
        for i in 0..runs * 2 {
            let to = if i % 2 == 0 { branch } else { "main" };
            let t = Instant::now();
            open(&w, to);
            a.push(t.elapsed().as_secs_f64() * 1000.0);
            sh(&w.user, &["switch", "-q", if to == "main" { branch } else { "main" }]);
            let t = Instant::now();
            sh(&w.user, &["switch", "-q", to]);
            b.push(t.elapsed().as_secs_f64() * 1000.0);
        }
        a.sort_by(f64::total_cmp);
        b.sort_by(f64::total_cmp);
        let (half, last) = (a.len() / 2, a.len() - 1);
        println!(
            "{branch}: open {:.0} ms (best {:.0}, worst {:.0}), plain git {:.0} ms (best {:.0}, worst {:.0}), {} runs",
            a[half],
            a[0],
            a[last],
            b[half],
            b[0],
            b[last],
            a.len()
        );
    }
}

/// Opens a branch and goes back, in a folder that `versions_of_opening_a_branch` made.
#[test]
#[ignore = "started by the other one"]
fn there_and_back() {
    own_settings();
    let var = |n: &str| std::env::var(n).unwrap_or_default();
    let dir = std::path::PathBuf::from(var("SAVRION_DIR"));
    if var("SAVRION_CACHE") == "true" {
        sh(&dir, &["config", "--global", "core.fscache", "true"]);
    }
    let git = git::Git::new(dir.join("data")).unwrap();
    let project = protocol::Project {
        id: "p".into(),
        name: "P".into(),
        folder: var("SAVRION_USER"),
        base: Some("main".into()),
        tasks: 0,
        used: String::new(),
        works: None,
    };
    let open = |name: &str| {
        let b = protocol::BranchRef { name: name.into(), remote: None };
        timed(|| drop(git.open_branch(&project, git::Open::There(&b), &["p".to_string()], || Ok(())).unwrap()))
    };
    // The first time it also looks for Git.
    open("few");
    open("main");
    for _ in 0..var("SAVRION_TIMES").parse().unwrap() {
        println!("took {}", open(&var("SAVRION_BRANCH")));
        println!("took {}", open("main"));
    }
}

/// More versions of this program next to each other, on the same computer and in the same folder. `SAVRION_WAYS`: a name
/// and a test program on each line, with a tab between them.
#[test]
#[ignore = "measures"]
fn versions_of_opening_a_branch() {
    let w = many_files();
    let ways = std::env::var("SAVRION_WAYS").unwrap();
    let ways: Vec<(&str, &str)> = ways.lines().filter_map(|l| l.split_once('\t')).collect();
    for cache in if cfg!(windows) { vec!["true", "false"] } else { vec!["false"] } {
        for (branch, rounds, times) in [("few", 12, 2), ("ten", 12, 2), ("fifty", 8, 2), ("lots", 3, 1)] {
            // Without it every look is slow, and that says enough with the first one.
            if cfg!(windows) && cache == "false" && branch != "few" {
                continue;
            }
            let mut took = vec![vec![]; ways.len() + 1];
            for round in 0..rounds {
                for n in 0..ways.len() {
                    // Each round begins with another one.
                    let n = (n + round) % ways.len();
                    let mut c = program(ways[n].1);
                    c.args(["--exact", "there_and_back", "--nocapture", "--ignored"]).env("SAVRION_DIR", w.dir.path());
                    c.env("SAVRION_USER", &w.user).env("SAVRION_CACHE", cache).env("SAVRION_BRANCH", branch);
                    let out = c.env("SAVRION_TIMES", times.to_string()).output().unwrap();
                    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
                    let said = String::from_utf8_lossy(&out.stdout).into_owned();
                    let ms = said.lines().filter_map(|l| l.split_once("took ")?.1.parse::<f64>().ok());
                    took[n].extend(ms);
                }
                for to in [branch, "main"] {
                    let fast = format!("core.fscache={cache}");
                    took[ways.len()].push(timed(|| drop(sh(&w.user, &["-c", &fast, "switch", "-q", to]))));
                }
            }
            println!("\n==== {branch}, core.fscache {cache}");
            for (name, all) in ways.iter().map(|w| w.0).chain(["plain git switch"]).zip(took) {
                let best = all.iter().copied().fold(f64::MAX, f64::min);
                println!("{:7.0} ms (best {best:.0}, {} times)  {name}", middle(all.clone()), all.len());
            }
        }
    }
}

fn middle(mut all: Vec<f64>) -> f64 {
    all.sort_by(f64::total_cmp);
    all.get(all.len() / 2).copied().unwrap_or(f64::NAN)
}

/// One `git` of ours, from its own log. In milliseconds since the opening began.
struct Step {
    what: String,
    from: f64,
    took: f64,
    parts: Vec<(String, f64)>,
}

/// Milliseconds of this day, of `2026-01-31T10:20:30.123456Z`.
fn of_day(time: &str) -> f64 {
    let clock = time.split_once('T').unwrap().1.trim_end_matches('Z');
    clock.split(':').fold(0.0, |all, n| all * 60.0 + n.parse::<f64>().unwrap()) * 1000.0
}

fn steps(log: &str, began: f64) -> Vec<Step> {
    let mut all: Vec<(String, Step)> = vec![];
    for line in log.lines() {
        let e: serde_json::Value = serde_json::from_str(line).unwrap();
        let text = |k: &str| e[k].as_str().unwrap_or_default().to_string();
        let (sid, ms) = (text("sid"), |k: &str| e[k].as_f64().unwrap_or_default() * 1000.0);
        if text("event") == "start" {
            let args: Vec<&str> = e["argv"].as_array().unwrap().iter().filter_map(|a| a.as_str()).skip(1).collect();
            let mut rest = args.as_slice();
            while let Some(first) = rest.first().filter(|a| a.starts_with('-')) {
                rest = &rest[if *first == "-c" { 2 } else { 1 }..];
            }
            let short = |a: &&str| match *a {
                a if a.len() == 40 && a.bytes().all(|b| b.is_ascii_hexdigit()) => "<id>".to_string(),
                a => {
                    ["few", "ten", "fifty", "lots", "main"].iter().fold(a.to_string(), |a, b| a.replace(b, "<branch>"))
                }
            };
            let words: Vec<String> = rest.iter().map(short).collect();
            let mut what: String = words.join(" ").chars().take(58).collect();
            let before =
                all.iter().filter(|(_, s)| s.what.trim_end_matches(|c: char| c == '#' || c.is_ascii_digit()) == what);
            what += &format!("#{}", before.count() + 1);
            let from = of_day(&text("time")) - ms("t_abs") - began;
            all.push((sid, Step { what, from, took: 0.0, parts: vec![] }));
        } else if let Some((_, step)) = all.iter_mut().find(|s| s.0 == sid) {
            match text("event").as_str() {
                "atexit" | "exit" => step.took = ms("t_abs"),
                "region_leave" => step.parts.push((format!("{}/{}", text("category"), text("label")), ms("t_rel"))),
                _ => {}
            }
        }
    }
    all.into_iter().map(|s| s.1).collect()
}

/// Each `git` that opening a branch starts, with how long it takes, and the same questions asked once or beside each other.
#[test]
#[ignore = "measures"]
fn where_the_time_goes_when_a_branch_opens() {
    let w = many_files();
    let settings = std::env::var("GIT_CONFIG_GLOBAL").unwrap();
    let set = |k: &str, v: &str| drop(sh(w.dir.path(), &["config", "--file", &settings, k, v]));
    let unset = |k: &str| drop(sh(w.dir.path(), &["config", "--file", &settings, "--unset", k]));
    // Git for Windows comes with this one on. Tests don't read the settings of the computer.
    for cache in [false, true].into_iter().filter(|c| !c || cfg!(windows)) {
        if cache {
            set("core.fscache", "true");
        }
        for (branch, runs) in [("few", 20), ("lots", 6)] {
            println!("\n==== {branch}, core.fscache {cache}");
            one_by_one(&w, branch, runs, &set, &unset);
            beside(&w, branch, runs);
        }
    }
}

fn one_by_one(w: &World, branch: &str, runs: usize, set: &dyn Fn(&str, &str), unset: &dyn Fn(&str)) {
    let log = w.dir.path().join("steps.log");
    let to = |i: usize| if i.is_multiple_of(2) { branch } else { "main" };
    let quiet: Vec<f64> = (0..runs).map(|i| timed(|| open(w, to(i)))).collect();
    set("trace2.eventNesting", "4");
    let mut seen: std::collections::BTreeMap<String, Vec<Step>> = Default::default();
    let (mut whole, mut last) = (vec![], vec![]);
    for i in 0..runs {
        let _ = fs::remove_file(&log);
        set("trace2.eventTarget", &log.to_string_lossy().replace('\\', "/"));
        let began = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap();
        let began = (began.as_micros() % 86_400_000_000) as f64 / 1000.0;
        let took = timed(|| open(w, to(i)));
        unset("trace2.eventTarget");
        // The first one is that of `config`, which puts the log on.
        let all: Vec<Step> = steps(&fs::read_to_string(&log).unwrap(), began)
            .into_iter()
            .filter(|s| s.from > -20.0 && s.from < took && !s.what.starts_with("config --file"))
            .collect();
        last.push(took - all.iter().map(|s| s.from + s.took).fold(0.0, f64::max));
        whole.push(took);
        for s in all {
            seen.entry(s.what.clone()).or_default().push(s);
        }
    }
    println!("open: {:.0} ms, with the log on {:.0} ms, {runs} runs", middle(quiet), middle(whole));
    let mid = |s: &[Step], f: fn(&Step) -> f64| middle(s.iter().map(f).collect());
    let mut rows: Vec<(f64, f64, &String, &Vec<Step>)> =
        seen.iter().map(|(what, s)| (mid(s, |s| s.from), mid(s, |s| s.took), what, s)).collect();
    rows.sort_by(|a, b| a.0.total_cmp(&b.0));
    println!("   begins   waited     took  times  (ms; waited: since the one before ended)");
    let mut end = 0.0;
    for (from, took, what, all) in rows {
        println!("{from:9.1}{:9.1}{took:9.1}{:7}  {what}", from - end, all.len());
        end = f64::max(end, from + took);
        let mut parts: std::collections::BTreeMap<&str, Vec<f64>> = Default::default();
        for (name, ms) in all.iter().flat_map(|s| &s.parts) {
            parts.entry(name).or_default().push(*ms);
        }
        for (name, ms) in parts {
            let n = ms.len();
            let ms = middle(ms);
            if ms >= 5.0 {
                println!("{:>36}{ms:9.1} ({n}x)  {name}", "");
            }
        }
    }
    println!("after the last one: {:.1} ms", middle(last));
}

fn timed(f: impl FnOnce()) -> f64 {
    let t = Instant::now();
    f();
    t.elapsed().as_secs_f64() * 1000.0
}

/// The same questions with plain `git`, in the ways they could be asked.
fn beside(w: &World, branch: &str, runs: usize) {
    const STATUS: &str = "status --porcelain=v1 -z --no-renames --untracked-files=no --ignore-submodules=all";
    const UNMERGED: &str = "ls-files -u -z";
    const PLANTED: &str = "config --show-scope --includes -z --get-regexp ^(filter|diff|merge|hook)\\..*";
    const OPEN: &str = "symbolic-ref -q HEAD";
    const HEAD: &str = "rev-parse -q --verify HEAD^{commit}";
    const DIR: &str = "rev-parse --path-format=absolute --git-dir";
    const REFS: &str = "for-each-ref --sort=-committerdate --format=%(refname)%00%(upstream)%00%(symref)%00%(worktreepath)%00 \
                        refs/heads/ refs/remotes/";
    const SETTINGS: &str = "config --list -z";
    let to = format!("rev-parse -q --verify refs/heads/{branch}^{{commit}}");
    let to = to.as_str();
    let tree = format!("diff-tree -r -z --no-renames --raw main {branch}");
    let tree = tree.as_str();
    let ask = |what: &str| {
        let mut c = program("git");
        c.current_dir(&w.user).env("GIT_OPTIONAL_LOCKS", "0").args(what.split_whitespace());
        // `config --get-regexp` says 1 when there is nothing.
        assert!(c.output().unwrap().status.code().is_some_and(|c| c < 2), "{what}");
    };
    let line = |all: &[&str]| all.iter().for_each(|a| ask(a));
    let ask = &ask;
    let together = |all: &[&str]| {
        std::thread::scope(|s| {
            for a in all {
                s.spawn(move || ask(a));
            }
        })
    };
    let small_now = [DIR, OPEN, HEAD, PLANTED, OPEN, REFS, SETTINGS, to, PLANTED, PLANTED, OPEN, REFS, SETTINGS];
    let small_once = [DIR, OPEN, HEAD, PLANTED, REFS, SETTINGS, to];
    let before = [DIR, UNMERGED, OPEN, HEAD, PLANTED, STATUS, OPEN, REFS, SETTINGS, to];
    let before_once = [DIR, OPEN, HEAD, PLANTED, STATUS, REFS, SETTINGS, to];
    let ways: [(&str, &dyn Fn()); 12] = [
        ("one small question", &|| ask(OPEN)),
        ("the small questions as now, in a row", &|| line(&small_now)),
        ("the small questions once, in a row", &|| line(&small_once)),
        ("the small questions once, beside each other", &|| together(&small_once)),
        ("status", &|| ask(STATUS)),
        ("status, then ls-files -u", &|| line(&[STATUS, UNMERGED])),
        ("status beside ls-files -u", &|| together(&[STATUS, UNMERGED])),
        ("diff-tree", &|| ask(tree)),
        ("all before diff-tree as now, in a row", &|| line(&before)),
        ("all before diff-tree as now, beside each other", &|| {
            together(&[DIR, UNMERGED, OPEN, HEAD, PLANTED, STATUS, REFS, SETTINGS, to])
        }),
        ("all before diff-tree without ls-files -u, in a row", &|| line(&before_once)),
        ("all before diff-tree without ls-files -u, beside each other", &|| together(&before_once)),
    ];
    let mut took = vec![vec![]; ways.len()];
    for _ in 0..runs.max(10) {
        for (way, all) in ways.iter().zip(&mut took) {
            all.push(timed(way.1));
        }
    }
    for (way, all) in ways.iter().zip(took) {
        println!("{:7.0} ms  {}", middle(all), way.0);
    }
    // Right after another branch came, when Git reads again what it wrote in the same second as its list.
    let files: Vec<String> = sh(&w.user, &["diff", "--name-only", "main", branch]).lines().map(String::from).collect();
    let only = format!("{STATUS} -- {}", files.iter().take(50).cloned().collect::<Vec<_>>().join(" "));
    let ways: [(&str, &dyn Fn()); 4] = [
        ("after the switch: status", &|| ask(STATUS)),
        ("after the switch: status of these files only (at most 50)", &|| ask(&only)),
        ("after the switch: symbolic-ref, settings, status in a row", &|| line(&[OPEN, PLANTED, STATUS])),
        ("after the switch: the same beside each other", &|| together(&[OPEN, PLANTED, STATUS])),
    ];
    let mut took = vec![vec![]; ways.len()];
    let mut plain = vec![];
    for i in 0..runs.max(8) * ways.len() {
        // Four ways, and there and back: so each way is measured in both directions.
        let n = (i / 2) % ways.len();
        plain.push(timed(|| drop(sh(&w.user, &["switch", "-q", if i.is_multiple_of(2) { branch } else { "main" }]))));
        took[n].push(timed(ways[n].1));
    }
    println!("{:7.0} ms  plain git switch", middle(plain));
    for (way, all) in ways.iter().zip(took) {
        println!("{:7.0} ms  {}", middle(all), way.0);
    }
}
