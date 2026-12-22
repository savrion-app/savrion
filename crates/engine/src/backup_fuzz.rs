//! Fuzz-style tests of the change of the data format from 1 (Savrion 0.1.0) to 2, with the backup before it.
//!
//! Each case makes a data folder of the first beta with the store itself, plus the other files the engine keeps, damages
//! it in a few random ways, and runs what `main.rs` runs at a start: the version check, the backup, `Engine::open` and
//! `format::keep`. It checks:
//! - nothing panics, and damaged data never stops the change, except a damaged `format.json` (then nothing is written);
//! - the backup holds the bytes of every file it should, as they were before the start;
//! - what the store could read before, it reads after the change too, and no file that couldn't be read is written over;
//! - renaming the backup back, as the guide says, gives the original bytes, and 0.1.0 opens them;
//! - a crash at any step that writes (`crash::step`), and a start after it, gives the same.
//!
//! The same seeds every run. `SAVRION_FUZZ_SEED` and `SAVRION_FUZZ_CASES` choose others, for a longer run by hand.

use super::*;
use crate::format::{self, FORMAT};
use protocol::{AgentKind, Body, Project, Setting, Task, TaskState, WorksIn};
use std::collections::BTreeMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use store::{Extra, Store};

/// Where `backup.rs` and this test stop, as a crash there would.
pub mod crash {
    use std::cell::Cell;

    thread_local! {
        static STEPS: Cell<u64> = const { Cell::new(0) };
        static AT: Cell<u64> = const { Cell::new(0) };
        static NAMED: Cell<Option<&'static str>> = const { Cell::new(None) };
    }

    /// What a crash panics with.
    pub struct Crash(pub String);

    /// From now on on this thread, stop at the `at`th step. 0: never, only count.
    pub fn arm(at: u64) {
        STEPS.set(0);
        AT.set(at);
        NAMED.set(None);
    }

    /// No more stops. The count stays.
    pub fn disarm() {
        AT.set(0);
        NAMED.set(None);
    }

    /// Stop at the first step with this name.
    pub fn arm_at(name: &'static str) {
        arm(0);
        NAMED.set(Some(name));
    }

    pub fn steps() -> u64 {
        STEPS.get()
    }

    pub fn next_stops() -> bool {
        AT.get() == STEPS.get() + 1
    }

    pub fn step(what: &str) {
        let n = STEPS.get() + 1;
        STEPS.set(n);
        if AT.get() == n || NAMED.get() == Some(what) {
            std::panic::panic_any(Crash(format!("step {n}: {what}")));
        }
    }
}

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: usize) -> usize {
        if n == 0 {
            0
        } else {
            (self.next() % n as u64) as usize
        }
    }
    fn chance(&mut self, percent: u64) -> bool {
        self.next() % 100 < percent
    }
    fn pick<'a, T>(&mut self, of: &'a [T]) -> &'a T {
        &of[self.below(of.len())]
    }
}

const WEIRD: &[&str] = &[
    "é",
    "👩‍👩‍👧‍👦",
    "\u{202E}",
    "\u{0}",
    "\u{FEFF}",
    "𝔘𝔫𝔦",
    "\r\n",
    "\\",
    "\"",
    "日本語",
    "\u{10FFFF}",
    "fix ",
    "the ",
];

fn text(r: &mut Rng, most: usize) -> String {
    (0..r.below(most + 1)).map(|_| *r.pick(WEIRD)).collect()
}

fn task(r: &mut Rng, n: usize) -> Task {
    let t = serde_json::json!({
        "id": format!("t{n}"), "project": "p0", "chat": format!("c{n}"), "title": text(r, 5),
        "agent": "fake", "model": null, "effort": null, "setting": "ask_me",
        "state": r.pick(&["stopped", "question", "failed", "working"]), "since": store::now(), "created": store::now(),
        "lines": {"files": 0, "added": 0, "removed": 0}, "question": null, "problem": null, "queue": [], "context": null,
        "merge": null, "seq": 0, "works": "alone",
    });
    let mut t: Task = serde_json::from_value(t).unwrap();
    // Not in the folder of a project that isn't there: Engine::open would look for it.
    t.works = WorksIn::Alone;
    t.setting = Setting::AskMe;
    t.agent = AgentKind::Fake;
    if t.state == TaskState::Failed {
        t.problem = Some(protocol::Problem {
            kind: protocol::ProblemKind::Other,
            text: text(r, 3),
            detail: None,
        });
    }
    t
}

/// The files of the engine besides the store, as 0.1.0 could have them: some readable, some not.
const SIDE: [&str; 14] = [
    "accounts.json",
    "allowed.json",
    "rules.json",
    "caps.json",
    "agents.json",
    "plugins.json",
    "skills.json",
    "awake.json",
    "again.json",
    "turns.json",
    "clashes.json",
    "agent-key.json",
    "windows.json",
    "auto/list.json",
];

fn side_bytes(r: &mut Rng) -> Vec<u8> {
    match r.below(9) {
        0 => b"{}".to_vec(),
        1 => b"[]".to_vec(),
        2 => vec![],
        3 => vec![0; 1 + r.below(4096)],
        4 => b"{\"own\":[{\"id\":5}], \"unknown\": true".to_vec(),
        5 => [&b"{\"text\":\""[..], &[0xC3u8, 0x28, 0xFF][..], &b"\"}"[..]].concat(),
        6 => b"\xEF\xBB\xBF{}".to_vec(),
        7 => format!("{{\"big\":\"{}\"}}", "x".repeat(3 << 20)).into_bytes(),
        _ => b"null".to_vec(),
    }
}

/// A data folder `Savrion` of the first beta in a new temporary folder.
fn first_beta(r: &mut Rng, damage: bool) -> (tempfile::TempDir, PathBuf, Vec<String>) {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("Savrion");
    let mut did = vec![];
    {
        let s = Store::open(&data).unwrap();
        s.put_project(&Project {
            id: "p0".into(),
            name: text(r, 3),
            folder: "C:\\nowhere".into(),
            base: None,
            tasks: 1,
            used: store::now(),
            works: None,
        })
        .unwrap();
        for n in 0..1 + r.below(4) {
            let t = task(r, n);
            for _ in 0..r.below(6) {
                let body = Body::Agent {
                    id: "m".into(),
                    text: text(r, 8),
                };
                s.append(&t.id, &t.chat, 1, None, body).unwrap();
            }
            if r.chance(20) {
                s.put_output(&t.chat, &text(r, 50)).unwrap();
            }
            s.put_task(&t, &Extra::default()).unwrap();
        }
    }
    // The store makes these at every start: they are in real data too.
    let _ = fs::remove_file(data.join("lock"));
    if r.chance(90) {
        // As 0.1.0 wrote it: without the copy of `format::keep`.
        fs::write(data.join("format.json"), r#"{"by":"0.1.0","format":1}"#).unwrap();
    } else {
        did.push("no format.json, as the earliest builds".into());
    }
    for name in SIDE {
        if r.chance(40) {
            let file = data.join(name);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            let bytes = if damage {
                side_bytes(r)
            } else {
                b"{}".to_vec()
            };
            fs::write(file, bytes).unwrap();
        }
    }
    // Left out of the backup, and moved back by hand.
    for (folder, file) in [
        // Of a task that is gone: a copy of a task that is there but doesn't work in one is cleaned up at the start.
        ("copies/t-gone", "big.bin"),
        ("accounts/claude-work", ".credentials.json"),
        ("mirrors/p0.git", "pack"),
        ("webview", "cache"),
    ] {
        if r.chance(50) {
            fs::create_dir_all(data.join(folder)).unwrap();
            fs::write(data.join(folder).join(file), "pretend").unwrap();
        }
    }
    fs::write(data.join("engine.log"), "old log\n").unwrap();
    if damage {
        for _ in 0..r.below(4) {
            did.push(damage_one(r, &data));
        }
    }
    (dir, data, did)
}

fn damage_one(r: &mut Rng, data: &Path) -> String {
    let list = data.join("list.jsonl");
    let chat = data
        .join("chats")
        .join(format!("c{}", r.below(4)))
        .join("events.jsonl");
    let file = if r.chance(50) { list } else { chat };
    let bytes = fs::read(&file).unwrap_or_default();
    let name = file.strip_prefix(data).unwrap().display().to_string();
    match r.below(10) {
        0 => {
            let at = r.below(bytes.len() + 1);
            let _ = fs::write(&file, &bytes[..at]);
            format!("{name} cut off at {at}")
        }
        1 => {
            let _ = fs::write(
                &file,
                [bytes, b"\xff\x00garbage\n{\"v\":1,\"ta".to_vec()].concat(),
            );
            format!("garbage after {name}")
        }
        2 => {
            let _ = fs::write(&file, [bytes, vec![0; 3000]].concat());
            format!("zeros after {name}")
        }
        3 => {
            let _ = fs::write(&file, b"");
            format!("{name} empty")
        }
        4 => {
            let _ = fs::remove_file(&file);
            format!("{name} missing")
        }
        5 => {
            let dup = bytes
                .split_inclusive(|b| *b == b'\n')
                .next()
                .unwrap_or_default()
                .to_vec();
            let _ = fs::write(&file, [bytes, dup].concat());
            format!("first line of {name} again")
        }
        6 => {
            // What a crash of the old version's `save` could leave next to its files.
            fs::write(data.join("list.new"), b"{\"v\":1,\"pro").unwrap();
            fs::write(data.join("format.json.new"), b"").unwrap();
            "leftover .new files".into()
        }
        7 => {
            // Someone else's folder with the name of a backup, and one of a crash of another data folder.
            let parent = data.parent().unwrap();
            fs::create_dir_all(parent.join("Savrion-backup-2026-12-01-000000")).unwrap();
            fs::write(
                parent.join("Savrion-backup-2026-12-01-000000/mine.txt"),
                "theirs",
            )
            .unwrap();
            fs::create_dir_all(parent.join("Savrion-backup-2026-12-01-000001.partial")).unwrap();
            "folders named as backups".into()
        }
        8 if r.chance(50) => {
            let _ = fs::write(data.join("index.db"), b"not a database");
            let _ = fs::write(data.join("words.db"), vec![0; 4096]);
            "broken index and words".into()
        }
        8 => {
            // A row of a busy task whose chat id can't be a folder name.
            let mut t = task(r, 7);
            (t.chat, t.state) = ("../outside".into(), TaskState::Working);
            let row = serde_json::json!({"v": 1, "task": {"task": t, "extra": Extra::default()}});
            let mut list = fs::read(data.join("list.jsonl")).unwrap_or_default();
            list.extend(format!("{row}\n").bytes());
            fs::write(data.join("list.jsonl"), list).unwrap();
            "a task with a chat id that can't be a folder".into()
        }
        _ => {
            // An enormous chat line.
            let line = format!(
                "{{\"v\":1,\"seq\":99,\"type\":\"message.agent\",\"data\":{{\"id\":\"m\",\"text\":\"{}\"}}}}\n",
                "y".repeat(4 << 20)
            );
            let _ = fs::write(&file, [bytes, line.into_bytes()].concat());
            format!("an enormous line in {name}")
        }
    }
}

// ---------- looking at folders

/// Every file under `dir` by its path with `/`, with its bytes.
fn files(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut all = BTreeMap::new();
    let mut todo = vec![dir.to_path_buf()];
    while let Some(d) = todo.pop() {
        for e in fs::read_dir(&d).into_iter().flatten().flatten() {
            let path = e.path();
            if path.is_dir() {
                todo.push(path);
            } else {
                let rel = path
                    .strip_prefix(dir)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/");
                all.insert(rel, fs::read(&path).unwrap_or_default());
            }
        }
    }
    all
}

/// What the backup should hold of these files: all but what is left out.
fn kept(all: &BTreeMap<String, Vec<u8>>) -> BTreeMap<String, Vec<u8>> {
    let out = |rel: &str| LEFT_OUT.contains(&rel.split('/').next().unwrap());
    all.iter()
        .filter(|(rel, _)| !out(rel))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect()
}

fn copy_tree(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for e in fs::read_dir(from).unwrap().flatten() {
        let (a, b) = (e.path(), to.join(e.file_name()));
        if a.is_dir() {
            copy_tree(&a, &b);
        } else {
            fs::copy(&a, &b).unwrap();
        }
    }
}

/// Complete backups of this data folder, oldest first, and leftovers of cut-off ones.
fn made(data: &Path) -> (Vec<PathBuf>, Vec<PathBuf>) {
    let id = fs::read_to_string(data.join(ID)).unwrap_or_default();
    backups(
        data.parent().unwrap(),
        "Savrion-backup-",
        id.trim(),
        &me().unwrap(),
    )
}

/// A complete backup holds exactly the files it should, as they were. Gives the backups that hold `original`.
fn complete(data: &Path, original: &BTreeMap<String, Vec<u8>>, about: &str) -> Vec<PathBuf> {
    let want = kept(original);
    let mut same = vec![];
    for b in made(data).0 {
        let mut got = files(&b);
        got.remove(ABOUT);
        // Made before the copy, so it's in there too.
        let id = got.remove(ID);
        assert!(id.is_some(), "{about}: {} has the id", b.display());
        if got == want {
            same.push(b);
        }
    }
    same
}

fn plenty(_: &Path) -> Option<u64> {
    Some(u64::MAX)
}

/// What `main.rs` does at a start, without the engine lock and the window's pipe.
fn start(data: &Path, now: &str) -> Result<(), String> {
    if let Some(why) = format::newer(data, FORMAT, "candidate") {
        return Err(why);
    }
    // As in main.rs, after the lock.
    format::repair(data, FORMAT, "candidate")?;
    guard(data, FORMAT, "candidate", now, plenty, None)?;
    crash::step("before Engine::open");
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let e = crate::engine::Engine::open(data, true)
            .map_err(|p| format!("{} {:?}", p.text, p.detail))?;
        drop(e);
        Ok::<_, String>(())
    })?;
    drop(runtime);
    crash::step("before format::keep");
    // `computer::save`: a crash inside it leaves at most a half new file next to the marker.
    if crash::next_stops() {
        fs::write(data.join("format.json.new"), b"{\"for").unwrap();
    }
    crash::step("in format::keep");
    format::keep(data, FORMAT, "candidate").map_err(|e| e.to_string())?;
    crash::step("after format::keep");
    Ok(())
}

/// A start that may stop as a crash at step `at`. Some(where) when it did.
fn start_or_crash(data: &Path, now: &str, at: u64) -> (Option<String>, Result<(), String>) {
    crash::arm(at);
    run(data, now)
}

fn run(data: &Path, now: &str) -> (Option<String>, Result<(), String>) {
    quiet();
    let ran = catch_unwind(AssertUnwindSafe(|| start(data, now)));
    crash::disarm();
    match ran {
        Ok(done) => (None, done),
        Err(e) => match e.downcast::<crash::Crash>() {
            Ok(c) => (Some(c.0), Ok(())),
            Err(e) => std::panic::resume_unwind(e),
        },
    }
}

/// No message for the panics that stand for crashes.
fn quiet() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let old = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            if info.payload().downcast_ref::<crash::Crash>().is_none() {
                old(info);
            }
        }));
    });
}

/// All that the store reads: the projects, the tasks and the events of each chat.
type Seen = (
    Vec<String>,
    Vec<String>,
    BTreeMap<String, Vec<serde_json::Value>>,
);

fn seen(data: &Path) -> Seen {
    let s = Store::open(data).unwrap();
    let projects = s.projects().unwrap().into_iter().map(|p| p.id).collect();
    let tasks = s.tasks().unwrap();
    let mut chats = BTreeMap::new();
    for (t, _) in &tasks {
        if let Ok((events, _)) = s.read(&t.chat, None, u32::MAX) {
            chats.insert(
                t.chat.clone(),
                events
                    .iter()
                    .map(|e| serde_json::to_value(e).unwrap())
                    .collect(),
            );
        }
    }
    (projects, tasks.into_iter().map(|t| t.0.id).collect(), chats)
}

/// What the store reads of a copy, so that the folder itself stays as it is.
fn seen_in_copy(data: &Path) -> Seen {
    let dir = tempfile::tempdir().unwrap();
    let copy = dir.path().join("Savrion");
    copy_tree(data, &copy);
    seen(&copy)
}

/// After a start that finished: the new format, a backup of the original bytes, all that could be read, and a way back.
fn finished(data: &Path, original: &BTreeMap<String, Vec<u8>>, before: &Seen, about: &str) {
    assert_eq!(format::older(data, FORMAT), None, "{about}: changed");
    assert!(
        format::newer(data, 1, "0.1.0").is_some(),
        "{about}: 0.1.0 refuses it now"
    );
    let backups = complete(data, original, about);
    assert!(
        !backups.is_empty(),
        "{about}: a backup holds the original bytes"
    );
    assert!(made(data).1.is_empty(), "{about}: no leftovers");
    // Nothing that was there is gone: a file that couldn't be read is put aside, never written over.
    let now = files(data);
    for (rel, bytes) in kept(original) {
        let aside = |(name, b): (&String, &Vec<u8>)| {
            let stem = rel.rsplit_once('.').map_or(rel.as_str(), |(s, _)| s);
            name.starts_with(&format!("{stem} broken ")) && b == &bytes
        };
        let store = ["list.jsonl", "format.json", "index.db", "words.db"]
            .iter()
            .any(|f| rel.starts_with(f))
            || rel.starts_with("chats/");
        let stale = rel.ends_with(".new");
        assert!(
            store || stale || now.get(&rel) == Some(&bytes) || now.iter().any(aside),
            "{about}: {rel} was written over"
        );
    }
    // What the store read before, it reads now. Tasks may have another state.
    let after = seen(data);
    assert_eq!(
        (&after.0, &after.1),
        (&before.0, &before.1),
        "{about}: projects and tasks"
    );
    for (chat, events) in &before.2 {
        let now = after
            .2
            .get(chat)
            .unwrap_or_else(|| panic!("{about}: chat {chat} can't be read"));
        assert!(now.starts_with(events), "{about}: chat {chat}");
    }
    restore(data, &backups[backups.len() - 1], original, about);
}

/// The guide: rename the data folder, give the backup its name, move the big folders back.
fn restore(data: &Path, backup: &Path, original: &BTreeMap<String, Vec<u8>>, about: &str) {
    let parent = data.parent().unwrap();
    let newer = parent.join("Savrion-0.1.1");
    let _ = fs::remove_dir_all(&newer);
    // A virus scanner can hold a file that was just written for a moment.
    computer::rename(data, &newer).unwrap_or_else(|e| panic!("{about}: {e}"));
    copy_tree(backup, data);
    for folder in ["copies", "snaps", "mirrors", "aside", "webview", "browser"] {
        if newer.join(folder).exists() {
            copy_tree(&newer.join(folder), &data.join(folder));
        }
    }
    let mut back = files(data);
    back.remove(ABOUT);
    back.remove(ID);
    let gone_on_purpose = |rel: &str| {
        ["accounts", "engine.log", "ready", "trash", "update"]
            .contains(&rel.split('/').next().unwrap())
    };
    let want: BTreeMap<_, _> = original
        .iter()
        .filter(|(rel, _)| !gone_on_purpose(rel))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    assert_eq!(
        back.keys().collect::<Vec<_>>(),
        want.keys().collect::<Vec<_>>(),
        "{about}: restored files"
    );
    assert!(back == want, "{about}: restored bytes");
    assert_eq!(
        format::newer(data, 1, "0.1.0"),
        None,
        "{about}: 0.1.0 opens the restored data"
    );
    // Back as it was, for the next check.
    fs::remove_dir_all(data).unwrap();
    computer::rename(&newer, data).unwrap();
}

fn seeds(cases: u64) -> (u64, u64) {
    let get = |name: &str| std::env::var(name).ok().and_then(|v| v.parse().ok());
    (
        get("SAVRION_FUZZ_SEED").unwrap_or(0xF0_2026),
        get("SAVRION_FUZZ_CASES").unwrap_or(cases),
    )
}

fn each_case(cases: u64, check: impl Fn(&mut Rng, u64)) {
    let (seed, cases) = seeds(cases);
    let only: Option<u64> = std::env::var("SAVRION_FUZZ_ONLY")
        .ok()
        .and_then(|v| v.parse().ok());
    for case in (0..cases).filter(|c| only.is_none_or(|o| o == *c)) {
        let mut r = Rng(seed.wrapping_add(case.wrapping_mul(0x1000_0001)));
        if let Err(e) = catch_unwind(AssertUnwindSafe(|| check(&mut r, case))) {
            eprintln!("Failed: SAVRION_FUZZ_SEED={seed} SAVRION_FUZZ_ONLY={case}");
            std::panic::resume_unwind(e);
        }
    }
}

const AT: &str = "2026-12-21T10:00:00.000Z";

#[test]
fn damaged_data_of_the_first_beta_changes_format_without_losing_anything() {
    each_case(12, |r, case| {
        let (_dir, data, did) = first_beta(r, true);
        let about = format!("case {case} after {did:?}");
        let original = files(&data);
        let before = seen_in_copy(&data);
        let (_, done) = start_or_crash(&data, AT, 0);
        done.unwrap_or_else(|e| panic!("{about}: {e}"));
        finished(&data, &original, &before, &about);
        // A second start changes nothing more and makes no second backup.
        let backups = made(&data).0;
        start_or_crash(&data, "2026-12-21T11:00:00.000Z", 0)
            .1
            .unwrap();
        assert_eq!(made(&data).0, backups, "{about}");
    });
}

/// One row with a chat id that can't be a folder name, as a damaged disk can leave it, of a task that was busy: the
/// start goes on, and the other tasks are there.
#[test]
fn a_task_with_a_damaged_chat_id_does_not_stop_the_start() {
    let mut r = Rng(7);
    let (_dir, data, _) = first_beta(&mut r, false);
    let mut t = task(&mut r, 9);
    (t.chat, t.state) = ("c\u{0}/../x".into(), TaskState::Working);
    let row = serde_json::json!({"v": 1, "task": {"task": t, "extra": Extra::default()}});
    let mut list = fs::read(data.join("list.jsonl")).unwrap();
    list.extend(format!("{row}\n").bytes());
    fs::write(data.join("list.jsonl"), list).unwrap();
    let original = files(&data);
    let before = seen_in_copy(&data);
    assert!(before.1.contains(&"t9".to_string()));
    let (_, done) = start_or_crash(&data, AT, 0);
    done.unwrap();
    finished(&data, &original, &before, "a damaged chat id");
}

/// Damaged, but the data says which format it has: the marker is written again, and the start goes on.
#[test]
fn a_marker_damaged_by_a_power_cut_is_written_again_from_the_data() {
    let markers: [&[u8]; 4] = [b"", &[0; 64], b"{\"form", b"\xEF\xBB\xBF{\"format\":1}"];
    for marker in markers {
        let mut r = Rng(1);
        let (_dir, data, _) = first_beta(&mut r, false);
        fs::write(data.join("format.json"), marker).unwrap();
        let before = seen_in_copy(&data);
        let (_, done) = start_or_crash(&data, AT, 0);
        assert!(done.is_ok(), "{marker:?}: {done:?}");
        assert_eq!(format::older(&data, FORMAT), None, "{marker:?}: changed");
        // Format 1 first, so the backup is one that 0.1.0 opens, with all that was there.
        let backups = made(&data).0;
        assert_eq!(backups.len(), 1, "{marker:?}");
        assert_eq!(format::newer(&backups[0], 1, "0.1.0"), None, "{marker:?}");
        assert_eq!(seen_in_copy(&backups[0]), before, "{marker:?}");
    }
}

/// Data that format 2 kept, after a power cut damaged the marker: no backup is needed, and 0.1.0 still keeps out.
#[test]
fn a_damaged_marker_of_format_2_data_needs_no_backup() {
    let mut r = Rng(2);
    let (_dir, data, _) = first_beta(&mut r, false);
    {
        let s = Store::open(&data).unwrap();
        let mut t = task(&mut r, 9);
        t.state = TaskState::Stopped;
        t.send = Some("send-1".into());
        s.put_task(&t, &Extra::default()).unwrap();
    }
    let _ = fs::remove_file(data.join("lock"));
    fs::write(data.join("format.json"), [0u8; 32]).unwrap();
    let (_, done) = start_or_crash(&data, AT, 0);
    assert!(done.is_ok(), "{done:?}");
    assert!(made(&data).0.is_empty(), "no backup");
    assert!(format::newer(&data, 1, "0.1.0").is_some());
}

/// Damaged in a way the data can't make up for: the start stops and writes nothing.
#[test]
fn a_damaged_format_marker_stops_the_start_and_changes_nothing() {
    let markers: [(&[u8], Option<&[u8]>); 4] = [
        (b"{\"format\":\"1\"}", None),
        (b"{\"format\":1.0}", None),
        // Both markers damaged.
        (b"", Some(&[0; 16])),
        // The copy says 1, the list holds what only 2 writes: see `format.rs`.
        (b"", Some(b"{\"format\":1}")),
    ];
    for (marker, copy) in markers {
        let mut r = Rng(1);
        let (_dir, data, _) = first_beta(&mut r, false);
        if copy == Some(b"{\"format\":1}") {
            let s = Store::open(&data).unwrap();
            let mut t = task(&mut r, 9);
            t.state = TaskState::Stopped;
            t.send = Some("send-1".into());
            s.put_task(&t, &Extra::default()).unwrap();
            drop(s);
            let _ = fs::remove_file(data.join("lock"));
        }
        fs::write(data.join("format.json"), marker).unwrap();
        if let Some(copy) = copy {
            fs::write(data.join("format-copy.json"), copy).unwrap();
        }
        let original = files(&data);
        let (_, done) = start_or_crash(&data, AT, 0);
        let why = done.expect_err(&format!("{marker:?}"));
        assert!(format::is_damaged(&why), "{why}");
        assert_eq!(files(&data), original, "{marker:?}: nothing written");
        assert!(made(&data).0.is_empty());
    }
}

#[test]
fn a_crash_at_any_step_of_the_change_leaves_old_or_new_data_and_a_way_back() {
    each_case(2, |r, case| {
        let damaged = r.chance(50);
        let (dir, data, did) = first_beta(r, damaged);
        let original = files(&data);
        let before = seen_in_copy(&data);
        // How many steps a start without a crash has.
        let all = {
            let spare = dir.path().join("count");
            copy_tree(&data, &spare.join("Savrion"));
            let (crashed, done) = start_or_crash(&spare.join("Savrion"), AT, 0);
            assert!(crashed.is_none() && done.is_ok(), "case {case}: {done:?}");
            crash::steps()
        };
        assert!(all > 10, "{all}");
        let source = data;
        for at in 1..=all {
            let dir = tempfile::tempdir().unwrap();
            let data = dir.path().join("Savrion");
            copy_tree(&source, &data);
            let (crashed, done) = start_or_crash(&data, AT, at);
            let crashed =
                crashed.unwrap_or_else(|| panic!("case {case}: step {at} of {all} came: {done:?}"));
            let about = format!("case {case} after {did:?}, crash at {crashed}");
            after_crash(&data, &original, &about);
            // The next start finishes the change.
            let (again, done) = start_or_crash(&data, "2026-12-21T10:05:00.000Z", 0);
            assert!(again.is_none() && done.is_ok(), "{about}: {done:?}");
            finished(&data, &original, &before, &about);
        }
    });
}

/// The same crash three times in a row, as when something in `Engine::open` stops every start, and then a start that
/// finishes: the backup with the original bytes is still there.
#[test]
fn crashes_at_every_start_keep_the_original_backup() {
    each_case(4, |r, case| {
        let (_dir, data, did) = first_beta(r, true);
        let original = files(&data);
        let before = seen_in_copy(&data);
        let about = format!("case {case} after {did:?}");
        for (n, now) in [
            "2026-12-21T10:00:00.000Z",
            "2026-12-21T10:01:00.000Z",
            "2026-12-21T10:02:00.000Z",
        ]
        .iter()
        .enumerate()
        {
            crash::arm_at("before format::keep");
            let (crashed, done) = run(&data, now);
            assert!(crashed.is_some(), "{about}: {done:?}");
            after_crash(&data, &original, &format!("{about}, crash {n}"));
            // Or the user went back to the older version in between, which went on with the old data.
            if r.chance(50) {
                let s = Store::open(&data).unwrap();
                s.drop_task(&"no-such-task".into()).unwrap();
            }
        }
        let (crashed, done) = start_or_crash(&data, "2026-12-21T10:03:00.000Z", 0);
        assert!(crashed.is_none() && done.is_ok(), "{about}: {done:?}");
        finished(&data, &original, &before, &about);
    });
}

/// Right after a crash: either the old data as it was, or the new format with a complete backup. Never a backup that
/// isn't complete under its final name.
fn after_crash(data: &Path, original: &BTreeMap<String, Vec<u8>>, about: &str) {
    for b in made(data).0 {
        let about_it: serde_json::Value =
            serde_json::from_slice(&fs::read(b.join(ABOUT)).unwrap()).unwrap();
        let count = files(&b).len() as u64 - 1;
        assert!(
            about_it.get("partial").is_none() && about_it["files"] == count,
            "{about}: {} is complete",
            b.display()
        );
    }
    let backups = complete(data, original, about);
    match format::older(data, FORMAT) {
        // Still the old format: 0.1.0 opens it, and it is as it was, or there is a backup of how it was.
        Some(1) => {
            assert_eq!(format::newer(data, 1, "0.1.0"), None, "{about}");
            let now = kept(&files(data));
            let mut was = kept(original);
            // Added by the backup, and only for itself.
            let mut now_ = now.clone();
            for extra in [ID, format::BUSY, "format.json.new"] {
                now_.remove(extra);
                was.remove(extra);
            }
            assert!(
                now_ == was || !backups.is_empty(),
                "{about}: changed without a backup"
            );
        }
        None => assert!(
            !backups.is_empty(),
            "{about}: the new format without a backup"
        ),
        other => panic!("{about}: format {other:?}"),
    }
}
