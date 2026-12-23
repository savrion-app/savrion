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
#[test]
#[ignore = "measures"]
fn opening_another_branch() {
    let w = World::new();
    let name = |i: usize| format!("packages/{}/src/{}/f{i}.ts", i % 100, i % 20);
    for i in 0..100_000 {
        write(&w.user, &name(i), format!("// file {i}\n"));
    }
    commit_all(&w.user, "many");
    for (branch, n) in [("few", 3), ("lots", 10_000)] {
        sh(&w.user, &["switch", "-qc", branch, "main"]);
        for i in 0..n {
            write(&w.user, &name(i), format!("// file {i} of {branch}\n"));
        }
        commit_all(&w.user, branch);
        sh(&w.user, &["switch", "-q", "main"]);
    }
    let open = |name: &str| {
        let b = protocol::BranchRef { name: name.into(), remote: None };
        w.git.open_branch(&w.project, git::Open::There(&b), &["p".to_string()], || Ok(())).unwrap();
    };
    for (branch, runs) in [("few", 21), ("lots", 9)] {
        let (mut a, mut b) = (vec![], vec![]);
        // There and back, both ours and plain Git.
        for i in 0..runs * 2 {
            let to = if i % 2 == 0 { branch } else { "main" };
            let t = Instant::now();
            open(to);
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
