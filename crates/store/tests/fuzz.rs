//! Fuzz-style tests of the store against damaged data of the first beta (data format 1, Savrion 0.1.0).
//!
//! Each case makes a data folder with the store itself, with only what 0.1.0 wrote too, damages it in a few random ways
//! (cut off, garbage, missing and empty files, duplicate ids, enormous lines, invalid UTF-8, wrong types, CRLF, a BOM,
//! a broken index), then opens it, reads everything, opens it again and writes to it. It checks:
//! - nothing panics;
//! - what is still whole on disk is read, and exactly that: every line that the store wrote and that is still intact
//!   counts, in its order (an independent replay of the list, and the events of each chat in order);
//! - what the first open could read, every later open reads the same, also after the list was written again in a
//!   shorter form and after new lines were added.
//!
//! The same seeds every run: `SAVRION_FUZZ_SEED` and `SAVRION_FUZZ_CASES` choose others, for a longer run by hand:
//! `SAVRION_FUZZ_CASES=2000 cargo test -p store --test fuzz --release`.

use protocol::*;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use store::{Extra, Store};

// ---------- a small seeded generator, so a failing case can be made again

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        // SplitMix64.
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: usize) -> usize {
        if n == 0 { 0 } else { (self.next() % n as u64) as usize }
    }
    fn chance(&mut self, percent: u64) -> bool {
        self.next() % 100 < percent
    }
    fn pick<'a, T>(&mut self, of: &'a [T]) -> &'a T {
        &of[self.below(of.len())]
    }
    fn bytes(&mut self, n: usize) -> Vec<u8> {
        (0..n).map(|_| self.next() as u8).collect()
    }
}

const WEIRD: &[&str] = &[
    "é",
    "👩‍👩‍👧‍👦",
    "\u{202E}",
    "\u{0}",
    "\u{FEFF}",
    "\u{FFFD}",
    "𝔘𝔫𝔦",
    "\r\n",
    "\\",
    "\"",
    "ǅ",
    "ﷺ",
    "🇳🇱",
    "a\u{0301}",
    "\t",
    "日本語",
    "\u{2028}",
    "\u{10FFFF}",
    "%s%n",
    "{\"v\":1}",
    "\n",
    "C:\\Users\\Ünïcødé\\project",
];

fn text(r: &mut Rng, most: usize) -> String {
    let mut s = String::new();
    for _ in 0..r.below(most + 1) {
        if r.chance(25) {
            s.push_str(r.pick(WEIRD));
        } else {
            s.push_str(r.pick(&["word ", "the ", "café ", "fix ", "bug", ". ", "Hello", "naïve ", "x", "42 "]));
        }
    }
    s
}

fn ident(prefix: &str, r: &mut Rng) -> Id {
    format!("{prefix}{:x}", r.next() % 0xFFFF_FFFF)
}

// ---------- realistic data of the first beta

fn project(r: &mut Rng, n: usize) -> Project {
    Project {
        id: format!("p{n}"),
        name: text(r, 4),
        folder: format!("C:\\Users\\me\\{}", text(r, 2).replace(['\0', '\n'], "")),
        base: r.chance(70).then(|| r.pick(&["main", "master", "dev/ünï"]).to_string()),
        tasks: r.below(20) as u64,
        used: store::now(),
        works: None,
    }
}

fn task(r: &mut Rng, id: Id, chat: Id, projects: usize) -> Task {
    Task {
        id,
        project: format!("p{}", r.below(projects.max(1))),
        chat,
        title: text(r, 6),
        agent: *r.pick(&[AgentKind::Claude, AgentKind::Codex, AgentKind::Fake]),
        model: r.chance(50).then(|| "opus".to_string()),
        effort: r.chance(30).then_some(Effort::High),
        setting: *r.pick(&[Setting::AskMe, Setting::PlanFirst, Setting::Automatic, Setting::OnItsOwn]),
        state: *r.pick(&[TaskState::Working, TaskState::Stopped, TaskState::Question, TaskState::Starting]),
        since: store::now(),
        created: store::now(),
        lines: Lines { files: r.below(9) as u32, added: r.below(999) as u32, removed: r.below(99) as u32 },
        question: None,
        problem: None,
        queue: vec![],
        context: None,
        merge: None,
        seq: 0,
        now: None,
        deleted: None,
        checks: vec![],
        moving: None,
        running_checks: None,
        keeping: None,
        github: None,
        setup: None,
        works: *r.pick(&[WorksIn::Copy, WorksIn::Folder, WorksIn::Alone]),
        folder: None,
        also: vec![],
        no_undo: vec![],
        beside: vec![],
        subagents: 0,
        // Format 2 only: never in data of the first beta.
        subagent_model: None,
        asked_by: None,
        put: Put::default(),
        solve: None,
        programs: vec![],
        account: String::new(),
        capped: None,
        kept: vec![],
        goes_on: None,
        head: None,
        behind: None,
        send: None,
        spot: None,
        from: None,
    }
}

fn queued(r: &mut Rng) -> Queued {
    Queued {
        schedule: None,
        id: ident("q", r),
        text: text(r, 8),
        files: (0..r.below(3)).map(|_| text(r, 2)).collect(),
        when: *r.pick(&[When::Now, When::AfterStep, When::WhenDone]),
        until: None,
        limit: None,
        offline: r.chance(20).then(|| r.chance(50)),
    }
}

fn body(r: &mut Rng) -> Body {
    let step = |r: &mut Rng| Step {
        id: ident("s", r),
        kind: *r.pick(&[StepKind::Command, StepKind::Edit, StepKind::Read]),
        title: text(r, 4),
        why: r.chance(30).then(|| text(r, 4)),
        file: None,
        diff: None,
        more: vec![],
    };
    match r.below(7) {
        0 => Body::User { id: ident("m", r), text: text(r, 20), files: vec![] },
        1 | 2 => Body::Agent { id: ident("m", r), text: text(r, 30) },
        3 => Body::StepStarted { step: step(r) },
        4 => Body::StepDone {
            step: step(r),
            ok: r.chance(80),
            ms: r.below(5000) as u64,
            output: Some(text(r, 10)),
            full: None,
            code: None,
        },
        5 => Body::TurnStarted {},
        _ => Body::TurnDone { ms: r.below(99_999) as u64, lines: Lines::default() },
    }
}

/// A data folder of the first beta, with what each line of its files means.
struct Made {
    _dir: tempfile::TempDir,
    data: PathBuf,
    /// A line of the list without its line end → that row.
    rows: HashMap<Vec<u8>, Value>,
    /// A line of a chat without its line end → that event.
    events: HashMap<Vec<u8>, Value>,
    chats: Vec<Id>,
    outputs: Vec<(Id, String, String)>,
}

fn make(r: &mut Rng) -> Made {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("Savrion");
    let s = Store::open(&data).unwrap();
    let projects = r.below(4);
    for n in 0..projects {
        s.put_project(&project(r, n)).unwrap();
    }
    let mut tasks = vec![];
    let mut chats: Vec<Id> = vec![];
    for n in 0..r.below(10) {
        // Now and then two tasks share a chat, as after a mistake or a branch.
        let chat = match chats.last() {
            Some(last) if r.chance(10) => last.clone(),
            _ => format!("c{n}-{}", ident("", r)),
        };
        if !chats.contains(&chat) {
            chats.push(chat.clone());
        }
        let t = task(r, format!("t{n}"), chat, projects);
        s.put_task(&t, &Extra::default()).unwrap();
        tasks.push(t);
    }
    // Many changes of the same tasks: an old list that the store makes shorter when it opens it.
    let stale = r.chance(10) && !tasks.is_empty();
    if stale {
        for _ in 0..9 {
            let batch: Vec<(Task, Extra)> = (0..100)
                .map(|_| {
                    let mut t = r.pick(&tasks).clone();
                    t.title = format!("{} {}", text(r, 3), "long ".repeat(300));
                    (t, Extra::default())
                })
                .collect();
            s.put_tasks(&batch).unwrap();
        }
    }
    for _ in 0..r.below(12) {
        if tasks.is_empty() {
            break;
        }
        let i = r.below(tasks.len());
        let t = &mut tasks[i];
        t.title = text(r, 6);
        if r.chance(30) {
            t.queue.push(queued(r));
        } else if r.chance(20) {
            t.queue.clear();
        }
        let x = Extra {
            session: r.chance(50).then(|| ident("session-", r)),
            copy: PathBuf::from(format!("C:/copies/{}", t.id)),
            start: "0123456789abcdef".into(),
            turn: r.below(9) as u32,
            ..Extra::default()
        };
        s.put_task(t, &x).unwrap();
    }
    let mut outputs = vec![];
    for chat in &chats {
        let owner = tasks.iter().find(|t| &t.chat == chat).unwrap().id.clone();
        let count = if r.chance(3) { 3000 } else { r.below(40) };
        let big = r.chance(4);
        if count > 8 {
            // As an import writes a whole chat: one flush, so that the test stays quick.
            let all = (0..count).map(|_| (store::now(), r.below(5) as u32, body(r))).collect();
            s.fill(&owner, chat, "", all, |_, _| None).unwrap();
        }
        for _ in 0..count.min(8) {
            let b = body(r);
            s.append(&owner, chat, r.below(5) as u32, r.chance(5).then(|| "h1".to_string()), b).unwrap();
        }
        if big {
            let b = Body::Agent { id: ident("m", r), text: "enormous line ".repeat(200_000) };
            s.append(&owner, chat, 1, None, b).unwrap();
        }
        if r.chance(20) {
            let long = text(r, 400);
            let name = s.put_output(chat, &long).unwrap();
            outputs.push((chat.clone(), name, long));
        }
    }
    for _ in 0..r.below(3) {
        if !tasks.is_empty() {
            let gone = tasks.remove(r.below(tasks.len()));
            s.drop_task(&gone.id).unwrap();
        }
    }
    if projects > 0 && r.chance(20) {
        s.drop_project(&format!("p{}", r.below(projects))).unwrap();
    }
    drop(s);

    let mut made = Made { _dir: dir, data, rows: HashMap::new(), events: HashMap::new(), chats, outputs };
    for line in lines_of(&fs::read(made.data.join("list.jsonl")).unwrap()) {
        made.rows.insert(line.to_vec(), serde_json::from_slice(line).unwrap());
    }
    for chat in &made.chats {
        for line in lines_of(&fs::read(events_file(&made.data, chat)).unwrap_or_default()) {
            made.events.insert(line.to_vec(), serde_json::from_slice(line).unwrap());
        }
    }
    made
}

fn events_file(data: &Path, chat: &str) -> PathBuf {
    data.join("chats").join(chat).join("events.jsonl")
}

/// Whole lines, without their line ends.
fn lines_of(bytes: &[u8]) -> Vec<&[u8]> {
    let mut lines: Vec<&[u8]> = bytes.split(|b| *b == b'\n').collect();
    lines.pop();
    lines
}

// ---------- damage

/// Lines of a file, each with its line end, and the bytes after the last line end.
fn split(bytes: &[u8]) -> Vec<Vec<u8>> {
    bytes.split_inclusive(|b| *b == b'\n').map(<[u8]>::to_vec).collect()
}

fn garbage(r: &mut Rng) -> Vec<u8> {
    let n = 1 + r.below(200);
    let mut g = r.bytes(n);
    g.retain(|b| *b != b'\n');
    // Never valid JSON: a byte that is no UTF-8 at all.
    g.insert(r.below(g.len() + 1), 0xFF);
    g
}

/// Damages one file of lines. Gives back what it did, for the message of a failure.
fn damage_lines(r: &mut Rng, path: &Path, rows: &mut HashMap<Vec<u8>, Value>, chat: Option<&str>) -> String {
    let Ok(bytes) = fs::read(path) else { return "nothing".into() };
    let mut lines = split(&bytes);
    let what = r.below(16);
    let done = match what {
        0 => {
            let at = r.below(bytes.len() + 1);
            fs::write(path, &bytes[..at]).unwrap();
            return format!("cut off at {at} of {}", bytes.len());
        }
        1 if !lines.is_empty() => {
            // A line that a crash cut off, after the last whole one.
            let l = r.pick(&lines).clone();
            lines.push(l[..r.below(l.len())].to_vec());
            "a cut-off line at the end"
        }
        2 => {
            let at = r.below(lines.len() + 1);
            let mut g = garbage(r);
            g.push(b'\n');
            lines.insert(at, g);
            "garbage between lines"
        }
        3 if !lines.is_empty() => {
            let i = r.below(lines.len());
            let n = lines[i].len();
            lines[i] = [vec![0; n - 1], vec![b'\n']].concat();
            "zeros in place of a line"
        }
        4 => {
            // What a power cut can leave at the end on NTFS.
            lines.push(vec![0; 1 + r.below(5000)]);
            "zeros at the end"
        }
        5 => {
            fs::write(path, b"").unwrap();
            return "empty".into();
        }
        6 => {
            fs::remove_file(path).unwrap();
            return "missing".into();
        }
        7 if !lines.is_empty() => {
            // Duplicate ids: an old line again, later.
            let i = r.below(lines.len());
            let at = i + 1 + r.below(lines.len() - i);
            let l = lines[i].clone();
            lines.insert(at, l);
            "a line twice"
        }
        8 if !lines.is_empty() => {
            // Invalid UTF-8 in a string of an otherwise good line.
            let i = r.below(lines.len());
            let at = r.below(lines[i].len().saturating_sub(1));
            lines[i].splice(at..at, [0xC3, 0x28]);
            "invalid UTF-8 in a line"
        }
        9 => {
            for l in &mut lines {
                if l.ends_with(b"\n") {
                    l.pop();
                    l.extend_from_slice(b"\r\n");
                }
            }
            "CRLF line ends"
        }
        10 => {
            lines.insert(0, b"\xEF\xBB\xBF".to_vec());
            "a byte order mark"
        }
        11 => {
            let at = r.below(lines.len() + 1);
            let mut g = vec![b'x'; 3 << 20];
            g.push(b'\n');
            lines.insert(at, g);
            "an enormous broken line"
        }
        12 => {
            // Valid JSON of the wrong shape and wrong types: never a row or an event.
            let at = r.below(lines.len() + 1);
            let wrong = r.pick(&[
                r#"{"v":1,"task":{"task":{"id":5,"seq":"x"},"extra":[]}}"#,
                r#"{"v":1,"project":{"id":null}}"#,
                r#"{"v":"1","drop_task":17}"#,
                r#"{"v":1,"seq":"seven","type":"message.user","text":3}"#,
                r#"{}"#,
                r#"[]"#,
                r#"null"#,
                r#""text""#,
                r#"{"v":1,"task":{"task":{"id":"t0"}}}"#,
            ]);
            // In the list none of them is a row. In a chat each is kept and shown as an unknown line.
            lines.insert(at, [wrong.as_bytes(), b"\n"].concat());
            "valid JSON of the wrong shape"
        }
        13 if chat.is_none() => {
            // Valid rows that a mistake could have written: an id twice, a chat that would lead out of the folder.
            let at = r.below(lines.len() + 1);
            let mut t = task(r, "t0".into(), "../../outside".into(), 1);
            t.title = "duplicate".into();
            let rows_now = [
                json!({"v":1,"task":{"task":t,"extra":Extra::default()}}),
                json!({"v":1,"project":project(r, 0)}),
                json!({"v":1,"drop_task":"no-such-task"}),
                json!({"v":1,"drop_project":"p0"}),
            ];
            let row = r.pick(&rows_now).clone();
            let line = serde_json::to_vec(&row).unwrap();
            rows.insert(line.clone(), row);
            lines.insert(at, [line, vec![b'\n']].concat());
            "a valid row with a duplicate or odd id"
        }
        13 => {
            // Events that are valid but odd: an old number, an enormous one, a time that is no time.
            let at = r.below(lines.len() + 1);
            let seq = *r.pick(&[1u64, 0, 1 << 60, u64::MAX]);
            let mut e = json!({"v":1,"seq": seq, "at": text(r, 2), "task":"t0", "chat": chat.unwrap(), "turn": 1,
                "helper": null, "type": "message.agent", "data": {"id": "m", "text": text(r, 5)}});
            if r.chance(30) {
                // The fields of the event where they are not.
                e["id"] = json!("m");
                e.as_object_mut().unwrap().remove("data");
            }
            let line = serde_json::to_vec(&e).unwrap();
            rows.insert(line.clone(), e);
            lines.insert(at, [line, vec![b'\n']].concat());
            "a valid event with an odd number"
        }
        14 => {
            let at = r.below(lines.len() + 1);
            let e = json!({"v":3,"seq":1,"at":"x","task":"t0","chat":chat.unwrap_or("c"),"turn":1,
                "type":"from.the.future","data": "y".repeat(2 << 20)});
            let line = serde_json::to_vec(&e).unwrap();
            if chat.is_some() {
                rows.insert(line.clone(), e);
            }
            lines.insert(at, [line, vec![b'\n']].concat());
            "an enormous line of a newer version"
        }
        _ if !lines.is_empty() => {
            // The last line without its line end, as a crash right before it leaves it.
            let last = lines.last_mut().unwrap();
            if last.ends_with(b"\n") {
                last.pop();
            }
            "no line end after the last line"
        }
        _ => "nothing",
    };
    fs::write(path, lines.concat()).unwrap();
    format!("{done} ({what})")
}

/// The damage, and if the checks of what is intact apply: not after an index that says impossible things.
fn damage(r: &mut Rng, m: &mut Made) -> (Vec<String>, bool) {
    let (mut did, mut strict) = (vec![], true);
    for _ in 0..1 + r.below(4) {
        let d = &m.data;
        let chat = (!m.chats.is_empty()).then(|| r.pick(&m.chats).clone());
        let what = r.below(10);
        let text = match what {
            0..=2 => format!("list: {}", damage_lines(r, &d.join("list.jsonl"), &mut m.rows, None)),
            3..=5 if chat.is_some() => {
                let chat = chat.unwrap();
                format!("chat {chat}: {}", damage_lines(r, &events_file(d, &chat), &mut m.events, Some(&chat)))
            }
            6 => {
                let name = r.pick(&["index.db", "words.db"]);
                match r.below(4) {
                    0 => drop(fs::remove_file(d.join(name))),
                    1 => fs::write(d.join(name), garbage(r)).unwrap(),
                    2 => {
                        let b = fs::read(d.join(name)).unwrap_or_default();
                        fs::write(d.join(name), &b[..r.below(b.len() + 1)]).unwrap();
                    }
                    _ => fs::write(d.join(name), b"").unwrap(),
                }
                format!("{name} broken")
            }
            7 => {
                // An index that is a real database and says wrong things.
                let db = rusqlite::Connection::open(d.join("index.db")).unwrap();
                // The first ones can happen: an index of another version, of a longer file, or without some chats.
                // The rest can't, as the index changes in transactions, and only has to cause no panic.
                let how = r.pick(&[
                    "PRAGMA user_version = 99",
                    "UPDATE chats SET len = len + 1000000",
                    "DELETE FROM chats WHERE n % 2 = 0",
                    "UPDATE lines SET seq = seq * 3",
                    "UPDATE lines SET pos = end + 7",
                    "UPDATE lines SET end = pos",
                    "UPDATE chats SET seq = 0",
                    "DELETE FROM lines WHERE seq % 2 = 0",
                    "UPDATE lines SET pos = 0",
                    "UPDATE lines SET end = end + 999999",
                ]);
                strict &= !how.contains("seq") && !how.contains("lines");
                let _ = db.execute_batch(how);
                format!("index: {how}")
            }
            8 if !m.outputs.is_empty() => {
                let (chat, name, _) = r.pick(&m.outputs).clone();
                let file = d.join("chats").join(&chat).join("out").join(&name);
                let b = fs::read(&file).unwrap_or_default();
                // Its chat may be gone already.
                let cut = b[..r.below(b.len() + 1)].to_vec();
                let _ = fs::write(&file, if r.chance(50) { cut } else { garbage(r) });
                format!("output {name} of {chat} broken")
            }
            9 if chat.is_some() => {
                let chat = chat.unwrap();
                let _ = fs::remove_dir_all(d.join("chats").join(&chat));
                if r.chance(30) {
                    // Even a folder where the file should be.
                    fs::create_dir_all(events_file(d, &chat)).unwrap();
                }
                format!("chat {chat} gone")
            }
            _ => "nothing".into(),
        };
        did.push(text);
    }
    (did, strict)
}

// ---------- what should be read

/// The list as the lines that are still intact say, replayed in order: the last line about a thing counts.
fn replay(m: &Made) -> (Vec<Value>, Vec<(String, Value, Value)>) {
    let bytes = fs::read(m.data.join("list.jsonl")).unwrap_or_default();
    let mut lines: Vec<&[u8]> = bytes.split_inclusive(|b| *b == b'\n').collect();
    // Without a line end only a whole row counts: the store adds the line end to it.
    if lines.last().is_some_and(|l| !l.ends_with(b"\n"))
        && !serde_json::from_slice::<Value>(lines.last().unwrap()).is_ok_and(|v| v.is_object())
    {
        lines.pop();
    }
    let (mut projects, mut tasks): (Vec<Value>, Vec<(String, Value, Value)>) = (vec![], vec![]);
    for line in lines {
        let line = trimmed(line);
        let Some(row) = m.rows.get(line) else { continue };
        if let Some(p) = row.get("project") {
            match projects.iter_mut().find(|o| o["id"] == p["id"]) {
                Some(o) => *o = p.clone(),
                None => projects.push(p.clone()),
            }
        } else if let Some(t) = row.get("task") {
            let mut task: Task = serde_json::from_value(t["task"].clone()).unwrap();
            let scheduled: Vec<Queued> = serde_json::from_value(t["scheduled"].clone()).unwrap_or_default();
            task.queue.splice(..0, scheduled);
            let one = (task.id.clone(), serde_json::to_value(&task).unwrap(), t["extra"].clone());
            match tasks.iter_mut().find(|o| o.0 == task.id) {
                Some(o) => *o = one,
                None => tasks.push(one),
            }
        } else if let Some(id) = row.get("drop_project") {
            projects.retain(|p| p["id"] != *id);
        } else if let Some(id) = row.get("drop_task") {
            tasks.retain(|t| t.0 != *id);
        }
    }
    (projects, tasks)
}

/// A line without its line end, and without the white space after it that JSON allows, as `\r` of CRLF line ends.
fn trimmed(line: &[u8]) -> &[u8] {
    let end = line.iter().rposition(|b| !b" \t\r\n".contains(b)).map_or(0, |i| i + 1);
    &line[..end]
}

/// The events that the lines of a chat that are still intact hold, in order.
fn intact_events(m: &Made, chat: &str) -> Vec<Value> {
    let bytes = match fs::read(events_file(&m.data, chat)) {
        Ok(b) => b,
        Err(_) => return vec![],
    };
    let mut lines: Vec<&[u8]> = bytes.split_inclusive(|b| *b == b'\n').collect();
    if lines.last().is_some_and(|l| !l.ends_with(b"\n"))
        && !serde_json::from_slice::<Value>(lines.last().unwrap()).is_ok_and(|v| v.is_object())
    {
        lines.pop();
    }
    lines
        .into_iter()
        .filter_map(|line| {
            let line = trimmed(line);
            m.events.get(line).map(shown)
        })
        .collect()
}

/// An event without its number, which the store gives it by its place in the file.
fn content(e: &Value) -> Value {
    let mut e = e.clone();
    if let Some(o) = e.as_object_mut() {
        o.remove("seq");
        o.remove("chat");
    }
    e
}

/// How the store shows the event of this line: as itself, or as an unknown line.
fn shown(v: &Value) -> Value {
    match serde_json::from_value::<Event>(v.clone()) {
        Ok(e) => content(&serde_json::to_value(e).unwrap()),
        Err(_) => content(&json!({
            "v": v["v"].as_u64().unwrap_or(0), "at": v["at"].as_str().unwrap_or(""), "task": v["task"].as_str().unwrap_or(""),
            "turn": v["turn"].as_u64().unwrap_or(0), "helper": v["helper"].as_str(), "type": "unknown", "data": {"raw": v},
        })),
    }
}

/// All that a store reads of this data.
#[derive(Debug, PartialEq, Clone)]
struct Read {
    projects: Vec<Value>,
    tasks: Vec<(Value, Value)>,
    chats: BTreeMap<Id, Vec<Value>>,
    outputs: Vec<Option<String>>,
}

/// `strict`: also check that what it read fits together. Not after an index that says impossible things.
fn read_all(s: &Store, m: &Made, strict: bool) -> Read {
    let projects = s.projects().unwrap().iter().map(|p| serde_json::to_value(p).unwrap()).collect();
    let listed = s.tasks().unwrap();
    let mut chats: Vec<Id> = m.chats.clone();
    chats.extend(listed.iter().map(|t| t.0.chat.clone()));
    chats.sort();
    chats.dedup();
    let mut read = BTreeMap::new();
    for chat in chats {
        // A chat that can't be read is an error, never a panic.
        if let Ok((events, more)) = s.read(&chat, None, u32::MAX)
            && strict
        {
            assert!(!more);
            let seqs: Vec<u64> = events.iter().map(|e| e.seq).collect();
            assert!(seqs.windows(2).all(|w| w[0] < w[1]), "numbers go up in {chat}: {seqs:?}");
            // Pages give the same as all at once.
            if events.len() > 3 {
                let (last, more) = s.read(&chat, None, 2).unwrap();
                assert_eq!((last.as_slice(), more), (&events[events.len() - 2..], true));
            }
            read.insert(chat, events.iter().map(|e| serde_json::to_value(e).unwrap()).collect());
        }
    }
    for (t, _) in &listed {
        let last = read.get(&t.chat).and_then(|e: &Vec<Value>| e.last()).map_or(0, |e| e["seq"].as_u64().unwrap());
        if strict && read.contains_key(&t.chat) {
            assert_eq!(t.seq, last, "the number of task {} is that of its chat", t.id);
        }
    }
    let tasks = listed
        .iter()
        .map(|(t, x)| (serde_json::to_value(Task { seq: 0, ..t.clone() }).unwrap(), serde_json::to_value(x).unwrap()))
        .collect();
    let outputs = m.outputs.iter().map(|(chat, name, _)| s.output(chat, name).ok()).collect();
    for q in ["word", "café", "\"", "a* OR b", "NEAR(x y)", "日本", "-x ^y", "👩‍👩‍👧‍👦 fix", "\u{0}\u{0}"]
    {
        let _ = s.search(q, 20, 3, |_| true);
    }
    Read { projects, tasks, chats: read, outputs }
}

fn check(r: &mut Rng, case: u64) {
    let mut m = make(r);
    let (did, strict) = damage(r, &mut m);
    let about = format!("case {case} after {did:?}");
    let list_is_file = !m.data.join("list.jsonl").exists() || m.data.join("list.jsonl").is_file();

    // What is still intact on disk, before the store touches it.
    let (projects, tasks) = replay(&m);
    let events: BTreeMap<Id, Vec<Value>> = m.chats.iter().map(|c| (c.clone(), intact_events(&m, c))).collect();

    let s = match Store::open(&m.data) {
        Ok(s) => s,
        Err(e) => {
            assert!(!list_is_file, "{about}: the store didn't open: {e:#}");
            return;
        }
    };
    let first = read_all(&s, &m, strict);
    if !strict {
        drop(s);
        read_all(&Store::open(&m.data).unwrap(), &m, false);
        return;
    }
    let names = |v: &[Value]| v.iter().map(|p| p["id"].clone()).collect::<Vec<_>>();
    assert_eq!(first.projects, projects, "{about}: projects {:?} {:?}", names(&first.projects), names(&projects));
    let ids = |t: &[(Value, Value)]| t.iter().map(|t| t.0["id"].clone()).collect::<Vec<_>>();
    let want: Vec<(Value, Value)> = tasks
        .iter()
        .map(|(_, t, x)| {
            let mut t: Task = serde_json::from_value(t.clone()).unwrap();
            t.seq = 0;
            let x: Extra = serde_json::from_value(x.clone()).unwrap();
            (serde_json::to_value(t).unwrap(), serde_json::to_value(x).unwrap())
        })
        .collect();
    assert_eq!(ids(&first.tasks), ids(&want), "{about}: which tasks");
    assert_eq!(first.tasks, want, "{about}: tasks");
    for (chat, intact) in &events {
        let got = first.chats.get(chat).cloned().unwrap_or_default();
        // Every intact event is there, in its order. What else is there is shown as unknown.
        let mut it = got.iter();
        for e in intact {
            assert!(
                it.any(|g| content(g) == *e),
                "{about}: chat {chat} lost {}",
                e.to_string().chars().take(200).collect::<String>()
            );
        }
        let ours = got.iter().filter(|g| intact.contains(&content(g))).count();
        let unknown = got.iter().filter(|g| g["type"] == "unknown").count();
        assert!(ours + unknown >= got.len(), "{about}: chat {chat} has events from nowhere");
    }
    for ((_, _, text), got) in m.outputs.iter().zip(&first.outputs) {
        if let Some(got) = got {
            assert_eq!(got, text, "{about}: an output that opens is whole");
        }
    }
    drop(s);

    // Again: the same, also when the first open repaired or shortened files.
    let s = Store::open(&m.data).unwrap();
    let again = read_all(&s, &m, true);
    assert_eq!(again, first, "{about}: the second open reads the same");

    // New work on top of it loses nothing of what was there.
    let mut added = BTreeMap::new();
    for chat in first.chats.keys() {
        let owner = first
            .tasks
            .iter()
            .find(|t| t.0["chat"] == *chat)
            .map_or("t0".into(), |t| t.0["id"].as_str().unwrap().to_string());
        if let Ok(e) = s.append(&owner, chat, 9, None, Body::Agent { id: "after".into(), text: text(r, 5) }) {
            added.insert(chat.clone(), serde_json::to_value(e).unwrap());
        }
    }
    let changed = first.tasks.first().map(|(t, x)| {
        let mut t: Task = serde_json::from_value(t.clone()).unwrap();
        t.title = format!("changed {}", text(r, 3));
        let x: Extra = serde_json::from_value(x.clone()).unwrap();
        s.put_task(&t, &x).unwrap();
        t
    });
    // Values of a `.env` file write the whole list again, with its lines that aren't rows. This value is in no text.
    if let Some(t) = changed.as_ref().filter(|_| r.chance(50))
        && let Err(e) = s.hide(&t.chat, "SAVRION_FUZZ_KEY=in-no-text-0123456789")
    {
        assert!(t.chat.contains('/'), "{about}: {e:#}");
    }
    drop(s);
    let s = Store::open(&m.data).unwrap();
    let after = read_all(&s, &m, true);
    assert_eq!(after.projects, first.projects, "{about}");
    for (i, (t, x)) in first.tasks.iter().enumerate() {
        let now = &after.tasks[i];
        if i == 0 {
            assert_eq!(now.0["title"], json!(changed.as_ref().unwrap().title), "{about}");
            assert_eq!(&now.1, x, "{about}");
        } else {
            assert_eq!((&now.0, &now.1), (t, x), "{about}: task {i} after new work");
        }
    }
    for (chat, events) in &first.chats {
        let now = after.chats.get(chat).unwrap_or_else(|| panic!("{about}: chat {chat} became unreadable"));
        assert!(now.starts_with(events), "{about}: chat {chat} after new work");
        if let Some(e) = added.get(chat) {
            assert_eq!(now.last(), Some(e), "{about}: the new line of {chat}");
        }
    }
}

fn seeds() -> (u64, u64) {
    let get = |name: &str| std::env::var(name).ok().and_then(|v| v.parse().ok());
    (get("SAVRION_FUZZ_SEED").unwrap_or(0x5A_F210), get("SAVRION_FUZZ_CASES").unwrap_or(24))
}

#[test]
fn damaged_data_of_the_first_beta_never_panics_or_loses_what_is_intact() {
    let (seed, cases) = seeds();
    let only: Option<u64> = std::env::var("SAVRION_FUZZ_ONLY").ok().and_then(|v| v.parse().ok());
    for case in (0..cases).filter(|c| only.is_none_or(|o| o == *c)) {
        let mut r = Rng(seed.wrapping_add(case.wrapping_mul(0x1000_0001)));
        let ran = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| check(&mut r, case)));
        if let Err(e) = ran {
            eprintln!("Failed: SAVRION_FUZZ_SEED={seed} case {case}");
            std::panic::resume_unwind(e);
        }
    }
}

/// Raw lines exactly as Savrion 0.1.0 wrote them, also with fields that later versions don't write the same way.
#[test]
fn rows_written_by_the_first_beta_are_read() {
    let d = tempfile::tempdir().unwrap();
    let list = concat!(
        r#"{"v":1,"project":{"id":"p1","name":"Shop","folder":"C:\\Users\\me\\shop","base":"main","tasks":1,"used":"2026-12-17T10:00:00.000Z"}}"#,
        "\n",
        r#"{"v":1,"task":{"task":{"id":"t1","project":"p1","chat":"c1","title":"Fix the cart 🛒","agent":"claude","model":null,"effort":null,"setting":"ask_me","state":"stopped","since":"2026-12-17T10:00:00.000Z","created":"2026-12-17T10:00:00.000Z","lines":{"files":1,"added":2,"removed":0},"question":null,"problem":null,"queue":[{"id":"q1","text":"and the tests","files":[],"when":"when_done","until":null,"limit":null}],"context":null,"merge":null,"seq":3,"now":null,"deleted":null,"checks":[],"moving":null,"running_checks":null,"keeping":null,"github":null,"setup":null,"works":"copy","folder":null,"also":[],"no_undo":[],"beside":[],"subagents":0,"asked_by":null,"put":{"pinned":true},"solve":null,"programs":[],"account":"","capped":null,"kept":[],"goes_on":null},"extra":{"session":"abc","copy":"C:\\copies\\t1","start":"0123","turn":1,"a_field_nobody_knows":[1]}}}"#,
        "\n",
    );
    fs::create_dir_all(d.path().join("chats/c1")).unwrap();
    fs::write(d.path().join("list.jsonl"), list).unwrap();
    let mut chat = fs::File::create(d.path().join("chats/c1/events.jsonl")).unwrap();
    for (seq, line) in [
        r#""type":"message.user","id":"m1","text":"Fix the cart","files":[]"#,
        r#""type":"turn.started""#,
        r#""type":"message.agent","id":"m2","text":"Done ✅""#,
    ]
    .iter()
    .enumerate()
    {
        writeln!(chat, r#"{{"v":1,"seq":{},"at":"2026-12-17T10:00:0{seq}.000Z","task":"t1","chat":"c1","turn":1,"helper":null,{line}}}"#, seq + 1).unwrap();
    }
    drop(chat);
    let s = Store::open(d.path()).unwrap();
    let tasks = s.tasks().unwrap();
    if tasks.is_empty() {
        // The `put` field: see what the row has. A row that doesn't parse would lose the task.
        let row: Value = serde_json::from_str(list.lines().nth(1).unwrap()).unwrap();
        let err = serde_json::from_value::<Task>(row["task"]["task"].clone()).unwrap_err();
        panic!("a task of the first beta isn't read: {err}");
    }
    assert_eq!(tasks.len(), 1);
    assert_eq!((tasks[0].0.title.as_str(), tasks[0].0.seq, tasks[0].0.queue.len()), ("Fix the cart 🛒", 3, 1));
    assert_eq!(tasks[0].1.session.as_deref(), Some("abc"));
    assert_eq!(s.projects().unwrap()[0].name, "Shop");
    assert_eq!(s.read(&"c1".into(), None, 10).unwrap().0.len(), 3);
}

/// A row whose chat id can't be a folder name, as a damaged disk can leave it: the task can still be saved, or the
/// engine couldn't start (`Engine::open` saves busy tasks after a restart).
#[test]
fn a_task_whose_chat_id_is_damaged_can_still_be_saved() {
    let d = tempfile::tempdir().unwrap();
    let mut r = Rng(3);
    let mut t = task(&mut r, "t1".into(), "../../outside".into(), 1);
    let row = json!({"v": 1, "task": {"task": t, "extra": Extra::default()}});
    fs::write(d.path().join("list.jsonl"), format!("{row}\n")).unwrap();
    let s = Store::open(d.path()).unwrap();
    t.state = TaskState::Stopped;
    s.put_task(&t, &Extra::default()).unwrap();
    assert!(s.read(&t.chat, None, 9).is_err());
    drop(s);
    let s = Store::open(d.path()).unwrap();
    assert_eq!(s.tasks().unwrap()[0].0.state, TaskState::Stopped);
}
