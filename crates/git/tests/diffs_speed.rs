//! Measures how long the changes of a chat take, file by file, as Review asks for them. It says nothing about right or wrong,
//! so it only runs when it's asked for, on a computer of GitHub: see `bench/gitonce/now.sh`.
//! `GITONCE_FILES`: how many changed files, such as `1,10,100`.

mod common;
use common::*;
use git::Desk;
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

const TASK: &str = "0192f0c1-7b1e-7cc3-98c4-0f6a5d3b2a10";
/// Files in the project.
const ALL: usize = 2000;
/// How many files are asked for at the same time when someone scrolls fast.
const AT_ONCE: usize = 8;
const ODD: usize = 17;

fn name(i: usize) -> String {
    format!("packages/area-{:02}/src/part-{}/component-{i:06}.ts", i % 25, i / 25 % 8)
}

/// From 60 to 300 lines. No line is in two files, so Git takes none of them for another one.
fn text(i: usize) -> Vec<String> {
    (0..60 + i % 5 * 60)
        .map(|n| format!("export const value_{i}_{n} = compute({}, 'part {n}')", i * 31 + n * 7))
        .collect()
}

fn edited(i: usize) -> String {
    let mut lines = text(i);
    let last = lines.len() - 1;
    for n in [10, last / 2, last] {
        lines[n] = format!("export const changed_{i}_{n} = other({n})");
    }
    lines.join("\n") + "\n"
}

/// Of 20 files 16 are edited, two are new, one is gone and one has another name and an edit.
fn change(top: &Path, files: usize) {
    for i in 0..files {
        match i % 20 {
            // A folder in the place of a file. This file is still asked for alone.
            17 if i == ODD => {
                fs::remove_file(top.join(name(i))).unwrap();
                write(top, &format!("{}/in.ts", name(i)), text(1_000_000 + i).join("\n") + "\n");
            }
            16 | 17 => write(top, &format!("packages/new/file-{i:06}.ts"), text(1_000_000 + i).join("\n") + "\n"),
            18 => fs::remove_file(top.join(name(i))).unwrap(),
            19 => {
                fs::remove_file(top.join(name(i))).unwrap();
                write(top, &name(i).replace("component", "moved"), edited(i));
            }
            _ => write(top, &name(i), edited(i)),
        }
    }
}

/// The changes of one chat: where it works, the files as Review lists them, and how to ask for one.
struct Chat<'a> {
    kind: &'static str,
    files: Vec<String>,
    /// The file that became a folder.
    odd: Option<String>,
    ask: Box<dyn Fn(&str) -> String + Sync + 'a>,
    /// Our Git folder and the two states, for Git itself.
    store: PathBuf,
    was: String,
    now: String,
}

fn ms(since: Instant) -> f64 {
    since.elapsed().as_secs_f64() * 1000.0
}

fn show(kind: &str, files: usize, what: &str, all: &[f64]) {
    let raw = serde_json::json!({ "kind": kind, "files": files, "what": what, "ms": all });
    let mut all = all.to_vec();
    all.sort_by(f64::total_cmp);
    let at = |part: f64| all[((all.len() - 1) as f64 * part).round() as usize];
    println!(
        "{kind:<7} {files:>5}  {what:<40} {:>10.1} {:>10.1} {:>10.1} {:>10.1} {:>10.1} {:>4}",
        at(0.5),
        at(0.0),
        at(0.25),
        at(0.75),
        at(1.0),
        all.len()
    );
    println!("RAW {raw}");
}

/// One Git for all changes, with the switches that ask for the same text. How long until the change of the first file is
/// whole, and until everything is there. Not Savrion: the least that one call can take.
fn plain(git: &Path, chat: &Chat, bytes: &mut usize) -> (f64, f64) {
    let began = Instant::now();
    let mut child = program(git)
        .env("GIT_DIR", &chat.store)
        .env("GIT_NO_LAZY_FETCH", "1")
        .args(["-c", "core.quotePath=false", "-c", "core.longpaths=true", "diff-tree", "-r", "-z", "-M", "--raw", "-p"])
        .args(["--no-color", "--no-ext-diff", "--no-textconv", &chat.was, &chat.now])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut out = BufReader::with_capacity(1 << 16, child.stdout.take().unwrap());
    let (mut line, mut heads, mut first) = (vec![], 0, None);
    *bytes = 0;
    loop {
        line.clear();
        let n = out.read_until(b'\n', &mut line).unwrap();
        *bytes += n;
        // The list comes before the first change, without a new line in between.
        let head = line.starts_with(b"diff --git ") || (heads == 0 && line.windows(12).any(|w| w == b"\0diff --git "));
        heads += head as usize;
        if first.is_none() && (heads == 2 || n == 0) {
            first = Some(ms(began));
        }
        if n == 0 {
            break;
        }
    }
    assert!(child.wait().unwrap().success());
    assert_eq!(heads, chat.files.len() + chat.odd.iter().len());
    (first.unwrap(), ms(began))
}

type How = fn(&World, &Desk, [&Chat; 2], &Path, usize);

/// Makes a project and two chats with this many changed files, and measures.
fn measure(files: usize, how: How) {
    let mut w = World::empty();
    sh(&w.user, &["init", "-q", "-b", "main"]);
    sh(&w.user, &["config", "core.autocrlf", "false"]);
    for i in 0..ALL {
        write(&w.user, &name(i), text(i).join("\n") + "\n");
    }
    commit_all(&w.user, "many");
    w.project.base = w.git.look(&w.user).unwrap().base;
    let task = TASK.to_string();

    let odd = (files > ODD).then(|| name(ODD));
    let usual = |list: Vec<protocol::FileChange>| -> Vec<String> {
        list.into_iter().map(|f| f.path).filter(|p| Some(p) != odd.as_ref()).collect()
    };

    // A chat with a copy.
    let copy = w.copy(TASK);
    change(&copy.folder, files);
    let (list, state) = w.git.files(&task, &copy.start).unwrap();
    let raw = w.dir.path().join("data").join("snaps").join(TASK).join("raw.git");
    let said = sh(&raw, &["log", "-1", "--format=%s", &copy.start]);
    let was = said.strip_prefix("clean ").expect("the state of the start").to_string();
    let (g, from, id, s) = (&w.git, copy.start.clone(), task.clone(), state.clone());
    let copies = Chat {
        kind: "copy",
        files: usual(list),
        odd: odd.clone(),
        ask: Box::new(move |f| g.diff_in(&id, &from, &s, f).unwrap()),
        store: raw,
        was,
        now: state,
    };

    // A chat in the user's own folder.
    let desk = Desk { key: "p".into(), top: w.user.clone() };
    let id = "0192f0c1-7b1e-7cc3-98c4-0f6a5d3b2a11".to_string();
    w.git.sit(&desk, &id).unwrap();
    w.git.desk_look(&desk, Some(&id)).unwrap();
    w.git.desk_ready(&desk, &mut |_, _| true).unwrap();
    w.git.desk_begin(&desk, &id, "c", &[]).unwrap();
    change(&w.user, files);
    w.git.desk_end(&desk, &id, "c", &[]).unwrap();
    w.git.desk_look(&desk, None).unwrap();
    let did = w.git.desk_did(&desk, &id, None).unwrap();
    let (was, now) = did.state.split_at(40);
    let (was, now) = (was.to_string(), now.to_string());
    let store = w.dir.path().join("data").join("desks").join("p").join("store.git");
    let (state, d) = (did.state.clone(), desk.clone());
    let own = Chat {
        kind: "folder",
        files: usual(did.files),
        odd: odd.clone(),
        ask: Box::new(move |f| g.desk_diff(&d, &state, f).unwrap()),
        store,
        was,
        now,
    };

    // The one that Savrion starts too: on Windows the one on the PATH only starts this one.
    let exe = Path::new(&sh(&w.user, &["--exec-path"])).join(if cfg!(windows) { "git.exe" } else { "git" });
    let exe = if exe.is_file() { exe } else { PathBuf::from("git") };
    let chats = [&copies, &own];
    for c in chats {
        assert_eq!(c.files.len(), files, "{}", c.kind);
        let mut bytes = 0;
        plain(&exe, c, &mut bytes);
        println!("# {} with {files} changed files: {bytes} bytes of changes", c.kind);
        // Not measured: the first call after everything was written.
        assert!(!(c.ask)(&c.files[0]).is_empty());
    }
    how(&w, &desk, chats, &exe, files);
}

/// All files, [`AT_ONCE`] at a time: until the first answer, and until all are there.
fn together(c: &Chat) -> (f64, f64) {
    let (next, begun) = (AtomicUsize::new(0), Mutex::new(None));
    let t = Instant::now();
    std::thread::scope(|s| {
        for _ in 0..AT_ONCE {
            s.spawn(|| {
                while let Some(f) = c.files.get(next.fetch_add(1, Ordering::Relaxed)) {
                    (c.ask)(f);
                    begun.lock().unwrap().get_or_insert_with(|| ms(t));
                }
            });
        }
    });
    (begun.into_inner().unwrap().unwrap(), ms(t))
}

fn one_by_one(c: &Chat) -> f64 {
    let t = Instant::now();
    c.files.iter().for_each(|f| assert!(!(c.ask)(f).is_empty(), "{f}"));
    ms(t)
}

fn now(w: &World, _: &Desk, chats: [&Chat; 2], exe: &Path, files: usize) {
    w.git.all_at_once(false);
    let (firsts, passes) = if files <= 10 {
        (25, 15)
    } else if files <= 100 {
        (25, 7)
    } else {
        (25, 3)
    };
    let mut all: [[Vec<f64>; 6]; 2] = Default::default();
    for round in 0..firsts {
        for k in [round % 2, 1 - round % 2] {
            let c = chats[k];
            let t = Instant::now();
            (c.ask)(&c.files[0]);
            all[k][0].push(ms(t));
            let (a, b) = plain(exe, c, &mut 0);
            all[k][4].push(a);
            all[k][5].push(b);
        }
    }
    for round in 0..passes {
        for k in [round % 2, 1 - round % 2] {
            all[k][1].push(one_by_one(chats[k]));
            let (a, b) = together(chats[k]);
            all[k][2].push(a);
            all[k][3].push(b);
        }
    }
    let names = [
        "now: first file",
        "now: all files, one by one",
        "now: first of 8 at once",
        "now: all files, 8 at once",
        "one plain git: first file",
        "one plain git: all files",
    ];
    for (c, all) in chats.iter().zip(&all) {
        names.iter().zip(all).for_each(|(name, all)| show(c.kind, files, name, all));
    }
}

/// Old and new in turns: old, new, new, old. The new way starts with nothing kept each time.
fn old_and_new(w: &World, desk: &Desk, chats: [&Chat; 2], _: &Path, files: usize) {
    let (firsts, passes) = if files <= 10 {
        (40, 14)
    } else if files <= 100 {
        (40, 6)
    } else {
        (24, 2)
    };
    let names = [
        "first file",
        "last file of the list, asked first",
        "all files, one by one",
        "first of 8 at once",
        "all files, 8 at once",
        "an edit right after the first file",
        "a file as before, asked first",
        "a file as before, right after the first",
    ];
    let mut all: [[[Vec<f64>; 8]; 2]; 2] = Default::default();
    let turn = |round: usize| if round.is_multiple_of(2) { [0, 1] } else { [1, 0] };
    let set = |new: usize| w.git.all_at_once(new == 1);
    // The new way goes on behind the scenes. That may not count for what comes next.
    let rest = |c: &Chat, new: usize| {
        if new == 1 {
            c.files.iter().for_each(|f| drop((c.ask)(f)));
        }
    };
    for round in 0..firsts {
        for (k, c) in chats.iter().enumerate() {
            for new in turn(round) {
                for (what, f) in [(0, &c.files[0]), (1, &c.files[files - 1])] {
                    set(new);
                    let t = Instant::now();
                    (c.ask)(f);
                    all[k][new][what].push(ms(t));
                    rest(c, new);
                }
                for (what, before) in [(6, false), (7, true)] {
                    let Some(odd) = &c.odd else { continue };
                    set(new);
                    if before {
                        (c.ask)(&c.files[0]);
                    }
                    let t = Instant::now();
                    (c.ask)(odd);
                    all[k][new][what].push(ms(t));
                    rest(c, new);
                }
                if c.kind == "folder" {
                    set(new);
                    (c.ask)(&c.files[0]);
                    let t = Instant::now();
                    w.git.desk_before(desk, &c.files[..1]).unwrap();
                    all[k][new][5].push(ms(t));
                    rest(c, new);
                }
            }
        }
    }
    for round in 0..passes {
        for (k, c) in chats.iter().enumerate() {
            for new in turn(round) {
                set(new);
                all[k][new][2].push(one_by_one(c));
                set(new);
                let (a, b) = together(c);
                all[k][new][3].push(a);
                all[k][new][4].push(b);
            }
        }
    }
    println!("# came from one git and from a git of its own: {:?}", w.git.came());
    for (c, all) in chats.iter().zip(&all) {
        for (n, name) in names.iter().enumerate().filter(|(n, _)| !all[0][*n].is_empty()) {
            show(c.kind, files, &format!("old: {name}"), &all[0][n]);
            show(c.kind, files, &format!("new: {name}"), &all[1][n]);
        }
    }
}

fn run(how: How) {
    let said = std::env::var("GITONCE_FILES").unwrap_or_else(|_| "1,10,100,500".into());
    println!(
        "{:<7} {:>5}  {:<40} {:>10} {:>10} {:>10} {:>10} {:>10} {:>4}",
        "where", "files", "what (milliseconds)", "middle", "least", "25%", "75%", "most", "runs"
    );
    for files in said.split(',') {
        measure(files.trim().parse().unwrap(), how);
    }
}

#[test]
#[ignore = "measures"]
fn how_long_the_changes_take_now() {
    run(now);
}

#[test]
#[ignore = "measures"]
fn how_long_the_changes_take_old_and_new() {
    run(old_and_new);
}
