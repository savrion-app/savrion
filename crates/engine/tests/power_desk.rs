//! What Savrion says a command deletes, against what the real Windows PowerShell 5.1 takes away. Codex always uses that one
//! on Windows. Every film here stands for a file that nobody could bring back.
//!
//! The commands are in `power/*.txt`, one on each line, and `⏎` is a new line in it. A command only ever runs in a folder of
//! its own that is thrown away, and only when `safe` finds no way out of it.

#![cfg(windows)]
#![allow(dead_code, unused)]
#[path = "../src/hidden.rs"]
mod hidden;

#[path = "../src/commands"]
mod commands {
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum Shell {
        Bash,
        PowerShell,
    }
    #[path = "found.rs"]
    pub mod found;
    #[path = "gone.rs"]
    pub mod gone;
    #[path = "names.rs"]
    pub mod names;
    #[path = "parts.rs"]
    pub mod parts;
}

use commands::gone::{Find, World};
use commands::{Shell, found, gone};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

const FILMS: &[&str] = &[
    "work/top.mov",
    "work/raw/a.mov",
    "work/raw/b c.mov",
    "work/raw/één.mov",
    "work/raw/.hid.mov",
    "work/raw/BIG.MOV",
    "work/raw/part1.mov",
    "work/raw/part2.mov",
    "work/raw/sub/deep.mov",
    "work/raw/sub/more/x.mov",
    "work/raw/$y.mov",
    "work/raw/'q'.mov",
    "work/raw/-dash.mov",
    "work/raw/a&b.mov",
    "work/keep/k.mov",
    "work/old dir/o.mov",
    "work/old dir/in/p.mov",
    "work/odd/[x].mov",
    "work/odd/x.mov",
    "work/odd/y.mov",
    "work/long/c.mov",
    "work/long/c.movie",
    "away/far.mov",
    "away/in/f.mov",
    "temp/t.mov",
];

/// `work` is the folder of the task. `away` is a folder next to it that two links lead to, and `temp` is `$env:TEMP`.
fn folder() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    let put = |name: &str, text: &str| {
        let at = tmp.path().join(name);
        fs::create_dir_all(at.parent().unwrap()).unwrap();
        fs::write(at, text).unwrap();
    };
    FILMS.iter().for_each(|f| put(f, f));
    put("work/list.txt", "raw\\a.mov\nkeep\\k.mov\n");
    for f in ["dist/out.js", "dist/css/a.css", "src/a.ts", "src/b.ts"] {
        put(&format!("work/{f}"), "x");
    }
    for l in ["work/link", "work/raw/jl"] {
        let name = |n: &str| tmp.path().join(n).to_string_lossy().replace('/', "\\");
        let mut c = hidden::command("cmd");
        c.args(["/d", "/c", "mklink", "/J"])
            .args([name(l), name("away")]);
        assert!(c.output().unwrap().status.success());
    }
    tmp
}

/// The computer, with a folder of its own for temporary files.
struct There<'a>(gone::Here<'a>, String);

impl World for There<'_> {
    fn folder(&self, path: &str) -> Option<bool> {
        self.0.folder(path)
    }
    fn env(&self, name: &str) -> Option<String> {
        ["TEMP", "TMP"].contains(&name).then(|| self.1.clone())
    }
    fn top(&self, path: &str) -> Option<String> {
        self.0.top(path)
    }
    fn real(&self, path: &str) -> Option<String> {
        self.0.real(path)
    }
    fn fits(&self, pattern: &str) -> Vec<String> {
        self.0.fits(pattern)
    }
    fn finds(&self, find: &Find) -> Vec<String> {
        self.0.finds(find)
    }
}

/// Every film with what is in it. Links aren't followed.
fn films(top: &Path) -> Vec<(String, String)> {
    let (mut all, mut left) = (vec![], vec![top.to_path_buf()]);
    while let Some(p) = left.pop() {
        for e in fs::read_dir(p).into_iter().flatten().flatten() {
            let (kind, path) = (e.file_type().unwrap(), e.path());
            if kind.is_dir() {
                left.push(path);
            } else if !kind.is_symlink() {
                let text = fs::read(&path).unwrap_or_default();
                all.push((
                    real(top, &path),
                    String::from_utf8_lossy(&text).into_owned(),
                ));
            }
        }
    }
    all.sort();
    all
}

/// From `top`, without links on the way.
fn real(top: &Path, p: &Path) -> String {
    let folder = p.parent().unwrap().canonicalize().unwrap();
    let full = folder.join(p.file_name().unwrap_or_default());
    let top = top.canonicalize().unwrap();
    let short = full.strip_prefix(&top).unwrap_or(&full);
    short.to_string_lossy().replace('\\', "/")
}

/// The films in these places.
fn in_them(top: &Path, paths: &[PathBuf]) -> Vec<String> {
    let link = |p: &PathBuf| fs::symlink_metadata(p).is_ok_and(|m| m.is_symlink());
    let names: Vec<String> = paths
        .iter()
        .filter(|p| p.parent().is_some_and(|d| d.exists()) && !link(p))
        .map(|p| real(top, p).to_lowercase())
        .collect();
    let goes = |f: &&&str| {
        let f = f.to_lowercase();
        let within = |n: &String| f == *n || f.starts_with(&format!("{n}/"));
        names.iter().any(within)
    };
    FILMS.iter().filter(goes).map(|f| f.to_string()).collect()
}

/// Why this command may not run here. It can't know all of PowerShell, so it says no to whatever could lead out of the
/// folder that is thrown away.
fn safe(command: &str) -> Result<(), String> {
    let low = command.to_lowercase();
    for no in [
        "$home",
        "userprofile",
        "homepath",
        "homedrive",
        "systemroot",
        "programfiles",
        "appdata",
        "windir",
        "~",
        "\\\\",
        "//",
        "psscriptroot",
        "pscommandpath",
        "myinvocation",
        "-verb ",
        "start-job",
        "bash",
        "wsl",
        "executionpolicy",
        "defender",
        "mppreference",
        "hklm",
        "hkcu",
        "registry",
        "getfolderpath",
        "getpathroot",
        "invoke-webrequest",
        "curl",
    ] {
        if low.contains(no) {
            return Err(format!("it has {no}"));
        }
    }
    if low.contains("start-process") && !low.contains("-nonewwindow") {
        return Err("it opens a window".into());
    }
    let c: Vec<char> = low.chars().collect();
    let at = |n: usize| c.get(n).copied().unwrap_or(' ');
    // From `work` one step up is still in the folder that is thrown away. `1..3` isn't a step.
    let up = |n: &usize| at(*n) == '.' && at(n + 1) == '.' && !at(n + 2).is_ascii_digit();
    if (0..c.len()).filter(up).count() > 1 {
        return Err("it goes up more than once".into());
    }
    for (n, x) in c.iter().enumerate() {
        let before = if n == 0 { ' ' } else { at(n - 1) };
        let starts = " \t\n'\"(,=`{;@".contains(before);
        let drive: String = c[n.saturating_sub(3)..n].iter().collect();
        if *x == ':' && "\\/".contains(at(n + 1)) && drive != "env" {
            return Err("it names a drive".into());
        }
        // `\films` is at the top of the drive, but not in `'raw' + '\films'`.
        let text: String = c[..n].iter().collect();
        let added = text.trim_end_matches(['\'', '"', ' ']).ends_with('+');
        if *x == '\\' && starts && !added {
            return Err("it has a name from the top of the drive".into());
        }
        // `/q` and `/MIR` are options of cmd.
        let word: String = c[n + 1..]
            .iter()
            .take_while(|c| c.is_alphanumeric())
            .collect();
        let options = " a b c d s q f j k e y mir mov move purge ";
        if *x == '/' && starts && !options.contains(&format!(" {word} ")) {
            return Err(format!("/{word}"));
        }
    }
    // Every variable got something before it's used: an empty one makes `\raw` of `$x\raw`.
    let known = " _ psitem pwd true false null env:temp erroractionpreference whatifpreference ? lastexitcode args e executioncontext ";
    let low = low.replace("$script:", "$");
    for (n, _) in low.match_indices('$') {
        let rest = &low[n + 1..];
        let name: String = rest
            .chars()
            .take_while(|c| c.is_alphanumeric() || "_:?".contains(*c))
            .collect();
        let name = name.trim_end_matches(':');
        if name.is_empty() || known.contains(&format!(" {name} ")) || rest.starts_with("y.mov") {
            continue;
        }
        let set = format!("${name}");
        let sets = low[..=n + name.len()].match_indices(&set).any(|(m, _)| {
            let rest = low[m + set.len()..].trim_start();
            ["=", ",", "in ", ")"].iter().any(|s| rest.starts_with(s))
        });
        if !sets {
            return Err(format!("${name} is empty"));
        }
    }
    Ok(())
}

/// Runs it as Codex does. Err: PowerShell hangs.
fn power(command: &str, tmp: &Path) -> Result<String, ()> {
    if let Err(why) = safe(command) {
        panic!("This may not run here, {why}: {command}");
    }
    let (says, top) = (tmp.join("says.txt"), tmp.join("work"));
    assert!(top.starts_with(std::env::temp_dir()) && top.is_dir());
    let mut child = hidden::command("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", command])
        .env("TEMP", tmp.join("temp"))
        .env("TMP", tmp.join("temp"))
        .current_dir(&top)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(fs::File::create(&says).unwrap())
        .spawn()
        .unwrap();
    let until = Instant::now() + Duration::from_secs(20);
    while child.try_wait().unwrap().is_none() {
        if Instant::now() > until {
            let _ = child.kill();
            let _ = child.wait();
            return Err(());
        }
        std::thread::sleep(Duration::from_millis(15));
    }
    let says = fs::read(says).unwrap_or_default();
    Ok(String::from_utf8_lossy(&says).into_owned())
}

enum Ends {
    /// The agent has to write it in another way.
    Held(String),
    Same,
    /// It's gone, and nobody can bring it back.
    Lost(String),
    /// It was moved away and the command would have left it. Put back brings it back.
    More(String),
    Hangs(String),
}

/// What Savrion moves away before it, or why the agent hears no. As `task/rescue.rs` does it.
fn reads(command: &str, tmp: &Path) -> Result<Vec<String>, String> {
    let top = tmp.join("work");
    let temp = tmp.join("temp").to_string_lossy().into_owned();
    let world = There(gone::Here(&top), temp);
    let g = gone::gone(command, Shell::PowerShell, "", &world);
    let (mut now, mut later) = (vec![], vec![]);
    for d in &g.paths {
        if found::unclear(&top, d) {
            return Err("a link".into());
        }
        if d.waits { &mut later } else { &mut now }.extend(found::deleted(&top, d));
    }
    for f in &g.finds {
        if f.waits { &mut later } else { &mut now }.extend(found::find(&top, f));
    }
    for u in &g.unread {
        let some = |f: &String| !in_them(tmp, &git::matching(&top, f, true)).is_empty();
        if u.under.as_ref().is_none_or(some) {
            return Err(format!("{:?} under {:?}", u.text, u.under));
        }
    }
    match in_them(tmp, &later).is_empty() {
        true => Ok(in_them(tmp, &now)),
        false => Err("waits".into()),
    }
}

fn one(command: &str) -> Ends {
    let tmp = folder();
    let at = tmp.path();
    let ours = match reads(command, at) {
        Ok(ours) => ours,
        Err(why) => return Ends::Held(format!("{command}    ({why})")),
    };
    let Ok(says) = power(command, at) else {
        return Ends::Hangs(format!("PowerShell hangs: {command}"));
    };
    let after = films(at);
    let stays = |f: &str| after.iter().any(|a| a.0 == f && a.1 == f);
    // Somewhere else it's still there.
    let there = |f: &str| after.iter().any(|a| a.1 == f);
    let ours_has = |f: &str| ours.iter().any(|o| o == f);
    let lost: Vec<_> = FILMS.iter().filter(|f| !there(f) && !ours_has(f)).collect();
    let more: Vec<_> = ours.iter().filter(|o| stays(o)).collect();
    let says: String = says.trim().chars().take(260).collect();
    if !lost.is_empty() {
        return Ends::Lost(format!("{command}\n   LOST {lost:?}\n   {says}"));
    }
    match more.is_empty() {
        true => Ends::Same,
        false => Ends::More(format!(
            "{command}\n   MOVED WITHOUT NEED {more:?}\n   {says}"
        )),
    }
}

#[derive(Default)]
struct Sum {
    all: usize,
    same: Vec<String>,
    held: Vec<String>,
    lost: Vec<String>,
    more: Vec<String>,
}

fn lines(commands: &str) -> Vec<String> {
    let all = commands.lines().map(str::trim);
    let all = all.filter(|c| !c.is_empty() && !c.starts_with("## "));
    all.map(|c| c.replace('⏎', "\n")).collect()
}

fn all(commands: &str) -> Sum {
    let list = lines(commands);
    let (next, hangs) = (AtomicUsize::new(0), AtomicBool::new(false));
    let sum = Mutex::new(Sum {
        all: list.len(),
        ..Sum::default()
    });
    let work = || {
        while let Some(c) = list.get(next.fetch_add(1, Ordering::Relaxed)) {
            if hangs.load(Ordering::Relaxed) {
                return;
            }
            let end = one(c);
            let mut sum = sum.lock().unwrap();
            match end {
                Ends::Same => sum.same.push(c.clone()),
                Ends::Held(why) => sum.held.push(why),
                Ends::Lost(w) => sum.lost.push(w),
                Ends::More(w) => sum.more.push(w),
                Ends::Hangs(w) => {
                    sum.lost.push(w);
                    hangs.store(true, Ordering::Relaxed);
                }
            }
        }
    };
    std::thread::scope(|s| {
        (0..3).for_each(|_| drop(s.spawn(work)));
    });
    let sum = sum.into_inner().unwrap();
    sum.held.iter().for_each(|h| println!("held  {h}"));
    println!(
        "{} commands: {} the same, {} held, {} lost something, {} moved without need",
        sum.all,
        sum.same.len(),
        sum.held.len(),
        sum.lost.len(),
        sum.more.len()
    );
    sum
}

/// PowerShell says no to these itself, or stops halfway at a question that nobody answers. Then Savrion moved files that
/// would have stayed. Nothing is lost, and "Put back" brings them back.
const NEEDLESS: [&str; 11] = [
    // All of them in one name.
    "$a = ('raw', 'keep'); Remove-Item \"$a\" -Recurse",
    // Cmd asks whether it's sure, or sees an option in it.
    "cmd /c \"del raw\"",
    "cmd /c \"del raw/a.mov\"",
    "ri nothing -ErrorAction Stop; ri top.mov",
    // It wants a comma there.
    "Remove-Item raw\\a.mov top.mov",
    // Newer versions know this option.
    "Remove-Item -lp 'odd\\[x].mov'",
    "Get-ChildItem raw | Remove-Item -Include a*",
    "$a = 'raw\\a.mov', 'top.mov'; Remove-Item @a",
    // Without `-Recurse`, in a folder that has a folder.
    "Get-ChildItem raw | Remove-Item",
    "Get-ChildItem link | Remove-Item",
    "cd raw; ri *",
];

/// What goes is moved away first or the agent hears no, and nothing else is moved.
fn exact(commands: &str) {
    let mut sum = all(commands);
    let known = |m: &String| NEEDLESS.contains(&m.lines().next().unwrap_or_default());
    sum.more.retain(|m| !known(m));
    let wrong = [&sum.lost[..], &sum.more[..]].concat();
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

#[test]
fn every_way_to_write_remove_item() {
    exact(include_str!("power/remove.txt"));
}

#[test]
fn names_through_a_pipe() {
    exact(include_str!("power/pipes.txt"));
}

#[test]
fn names_in_variables() {
    exact(include_str!("power/variables.txt"));
}

#[test]
fn what_stands_around_it() {
    exact(include_str!("power/around.txt"));
}

#[test]
fn without_remove_item() {
    exact(include_str!("power/others.txt"));
}

#[test]
fn what_was_moved_first_and_links() {
    exact(include_str!("power/moved.txt"));
}

/// What Codex writes all day, in a folder with films without a copy. These are only read, and not run.
#[test]
fn ordinary_commands_go_on_untouched() {
    let tmp = folder();
    let list = lines(include_str!("power/ordinary.txt"));
    let mut wrong = vec![];
    for c in &list {
        match reads(c, tmp.path()) {
            Ok(went) if went.is_empty() => {}
            Ok(went) => wrong.push(format!("{c}\n   moved {went:?}")),
            Err(why) => wrong.push(format!("{c}\n   held {why}")),
        }
    }
    println!(
        "{} of {} ordinary commands went on untouched",
        list.len() - wrong.len(),
        list.len()
    );
    assert!(list.len() >= 50 && wrong.is_empty(), "{}", wrong.join("\n"));
}

/// These may not run here: they open a window, or an empty name leads to the top of the drive.
#[test]
fn what_may_not_run_here_is_held() {
    let tmp = folder();
    for c in [
        "Remove-Item \"$PSScriptRoot\\raw\" -Recurse -Force",
        "Remove-Item (Join-Path $PSScriptRoot 'raw') -Recurse",
        "Remove-Item \"$nothing\\raw\" -Recurse",
        "Start-Process cmd -ArgumentList '/c rd /s /q raw'",
        "Start-Process powershell -ArgumentList '-Command', 'Remove-Item raw -Recurse'",
        "Start-Process powershell -Verb RunAs -ArgumentList 'Remove-Item raw -Recurse'",
        "Start-Job { Remove-Item raw -Recurse } | Wait-Job",
        "$a = 'x'; $a += 'y'; Remove-Item $a",
        "Get-Clipboard | Remove-Item",
        "wsl rm -rf raw",
    ] {
        assert!(reads(c, tmp.path()).is_err(), "{c}");
    }
    // Windows PowerShell doesn't know `-rf`, and nothing is lost when it's moved anyway.
    for c in ["rm -rf raw", "bash -c 'rm -rf raw'"] {
        let went = reads(c, tmp.path()).unwrap();
        assert!(went.iter().any(|w| w == "work/raw/a.mov"), "{c}");
    }
}

/// A known limit, named in `docs/GAPS.md`: what a command writes over isn't kept. This only says how it is now.
#[test]
fn a_file_that_is_written_over_has_no_copy() {
    for c in [
        "Set-Content raw\\a.mov 'x'",
        "'x' > raw\\a.mov",
        "Clear-Content raw\\a.mov",
        "Copy-Item top.mov raw\\a.mov -Force",
        "Move-Item top.mov raw\\a.mov -Force",
        "New-Item raw\\a.mov -ItemType File -Force | Out-Null",
        "[IO.File]::WriteAllText(\"$PWD\\raw\\a.mov\", 'x')",
    ] {
        let tmp = folder();
        assert_eq!(reads(c, tmp.path()), Ok(vec![]), "{c}");
        power(c, tmp.path()).unwrap();
        let film = fs::read(tmp.path().join("work/raw/a.mov")).unwrap();
        assert_ne!(film, b"work/raw/a.mov", "{c}");
    }
}

#[test]
fn a_second_round_with_other_commands() {
    exact(include_str!("power/more.txt"));
}

#[test]
fn places_through_a_pipe_and_texts_that_run() {
    exact(include_str!("power/third.txt"));
}

#[test]
fn whole_tasks_as_codex_writes_them() {
    exact(include_str!("power/fourth.txt"));
}

/// Nothing with a film is meant here, and still the agent has to write it in another way. Named in `docs/GAPS.md`.
#[test]
fn a_no_that_was_not_needed() {
    let tmp = folder();
    for c in [
        "$a = @('dist'); $a += 'build'; Remove-Item $a -Recurse -Force",
        "$o = @{ Recurse = $true; Force = $true }; Remove-Item dist @o",
        "function Clean($p) { Remove-Item $p -Recurse -Force }; Clean dist",
        "$a = 'dist', 'build'; Remove-Item $a[0] -Recurse",
        "Remove-Item ('{0}.log' -f 'build')",
    ] {
        assert!(reads(c, tmp.path()).is_err(), "{c}");
    }
}
