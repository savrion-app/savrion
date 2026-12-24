use protocol::*;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use store::{Extra, Store};

fn id(s: &str) -> Id {
    s.to_string()
}

#[test]
fn scheduled_first_message_is_not_a_legacy_sendable_queue_entry() {
    let d = tempfile::tempdir().unwrap();
    let mut t = task("later");
    t.state = TaskState::Answered;
    t.queue.push(
        serde_json::from_value(serde_json::json!({
            "id":"pending","text":"Review later","files":[],"when":"after_step",
            "schedule":{"at":1900000000000u64,"review":true,"revision":"draft"}
        }))
        .unwrap(),
    );
    let s = Store::open(d.path()).unwrap();
    s.put_task(&t, &Extra::default()).unwrap();
    drop(s);
    let list = fs::read_to_string(d.path().join("list.jsonl")).unwrap();
    let row: serde_json::Value = serde_json::from_str(list.lines().last().unwrap()).unwrap();
    assert_eq!(row["task"]["task"]["queue"], serde_json::json!([]));
    let saved = Store::open(d.path()).unwrap().tasks().unwrap().remove(0).0;
    assert_eq!(saved.queue, t.queue);
    assert_eq!(serde_json::to_value(&saved.queue[0]).unwrap()["schedule"]["revision"], "draft");
}

#[test]
fn the_send_id_of_a_task_is_kept_and_old_rows_have_none() {
    let d = tempfile::tempdir().unwrap();
    let s = Store::open(d.path()).unwrap();
    let mut sent = task("sent");
    sent.send = Some("send-1".into());
    s.put_task(&sent, &Extra::default()).unwrap();
    // A task from format 1, or one without an ID, writes no field: its row looks like before.
    s.put_task(&task("old"), &Extra::default()).unwrap();
    sent.title = "Renamed".into();
    s.put_task(&sent, &Extra::default()).unwrap();
    drop(s);
    let list = fs::read_to_string(d.path().join("list.jsonl")).unwrap();
    let rows: Vec<serde_json::Value> = list.lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    let row = |id: &str| rows.iter().rev().find(|r| r["task"]["task"]["id"] == id).unwrap()["task"]["task"].clone();
    assert_eq!(row("sent")["send"], "send-1");
    assert!(row("old").get("send").is_none());
    let tasks = Store::open(d.path()).unwrap().tasks().unwrap();
    let get = |id: &str| tasks.iter().find(|t| t.0.id == id).unwrap().0.clone();
    assert_eq!((get("sent").send.as_deref(), get("sent").title.as_str()), (Some("send-1"), "Renamed"));
    assert_eq!(get("old").send, None);
}

/// The rows of the list, and of each the kind and the number of its task.
fn rows(dir: &Path) -> Vec<(String, String)> {
    let list = fs::read_to_string(dir.join("list.jsonl")).unwrap();
    let kind = |line: &str| {
        let row: serde_json::Map<String, serde_json::Value> = serde_json::from_str(line).unwrap();
        let (kind, item) = row.into_iter().find(|(k, _)| k != "v").unwrap();
        let id = item["task"]["id"].as_str().or(item.as_str()).unwrap_or_default().to_string();
        (kind, id)
    };
    list.lines().map(kind).collect()
}

fn is(all: &[(&str, &str)]) -> Vec<(String, String)> {
    all.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
}

fn at(name: &str, branch: &str) -> Task {
    Task { from: Some(branch.into()), ..task(name) }
}

/// Savrion 0.1.1 would forget the branch or the computer of such a task, so those get a row that it leaves alone.
#[test]
fn a_task_from_another_branch_or_computer_has_its_own_kind_of_row() {
    let d = tempfile::tempdir().unwrap();
    let s = Store::open(d.path()).unwrap();
    let spot = Spot { on: id("c"), kind: SpotKind::Ssh, name: "Studio".into(), folder: "/srv/shop".into() };
    let far = Task { spot: Some(spot), ..task("far") };
    let all = [at("other", "-f 🚀/שלום"), task("old"), far];
    for t in &all {
        s.put_task(t, &Extra::default()).unwrap();
    }
    drop(s);
    assert_eq!(rows(d.path()), is(&[("placed", "other"), ("task", "old"), ("placed", "far")]));
    let list = fs::read_to_string(d.path().join("list.jsonl")).unwrap();
    // One without them is written exactly as before.
    let old = serde_json::json!({ "v": 1, "task": { "task": all[1], "extra": Extra::default() } });
    let line = list.lines().nth(1).unwrap();
    let row: serde_json::Value = serde_json::from_str(line).unwrap();
    assert_eq!(row, old);
    let task = row["task"]["task"].as_object().unwrap();
    assert!(!task.contains_key("from") && !task.contains_key("spot"));
    let s = Store::open(d.path()).unwrap();
    assert_eq!(s.tasks().unwrap().into_iter().map(|t| t.0).collect::<Vec<_>>(), all);
}

/// Back and forth between the two kinds, and gone. The old row of the other kind always ends.
#[test]
fn a_task_that_changes_between_the_two_kinds_of_row() {
    let d = tempfile::tempdir().unwrap();
    let now = || {
        let tasks = Store::open(d.path()).unwrap().tasks().unwrap();
        tasks.into_iter().map(|t| (t.0.id, t.0.from)).collect::<Vec<_>>()
    };
    let put = |t: &Task| Store::open(d.path()).unwrap().put_task(t, &Extra::default()).unwrap();
    put(&task("t"));
    put(&at("t", "release"));
    assert_eq!(now(), [(id("t"), Some(id("release")))]);
    put(&task("t"));
    assert_eq!(now(), [(id("t"), None)]);
    let all = [("task", "t"), ("placed", "t"), ("drop_task", "t"), ("task", "t"), ("drop_placed", "t")];
    assert_eq!(rows(d.path()), is(&all));
    put(&at("t", "release"));
    Store::open(d.path()).unwrap().drop_task(&id("t")).unwrap();
    assert_eq!(now(), []);
    assert_eq!(rows(d.path()).last().unwrap(), &(id("drop_placed"), id("t")));
    put(&task("t"));
    Store::open(d.path()).unwrap().drop_task(&id("t")).unwrap();
    assert_eq!((now(), rows(d.path()).last().unwrap().0.as_str()), (vec![], "drop_task"));
}

/// Test versions before this wrote an ordinary row for such a task. It gets its own row at the first start.
#[test]
fn an_ordinary_row_with_a_branch_gets_its_own_kind() {
    let d = tempfile::tempdir().unwrap();
    let row =
        |t: Task| format!("{}\n", serde_json::json!({ "v": 1, "task": { "task": t, "extra": Extra::default() } }));
    let gone = "{\"v\":1,\"drop_task\":\"gone\"}\n";
    let all = [at("t", "release"), task("old")];
    let list = [row(all[0].clone()), row(at("gone", "release")), gone.into(), row(all[1].clone())].concat();
    fs::write(d.path().join("list.jsonl"), list).unwrap();
    let s = Store::open(d.path()).unwrap();
    let tasks: Vec<Task> = s.tasks().unwrap().into_iter().map(|t| t.0).collect();
    assert_eq!(tasks, all);
    drop(s);
    assert_eq!(rows(d.path()), is(&[("placed", "t"), ("task", "old")]));
}

fn said(text: &str) -> Body {
    Body::Agent { id: id("m"), text: text.into() }
}

fn step(text: &str) -> Body {
    let step = Step {
        id: id("s"),
        kind: StepKind::Command,
        title: text.into(),
        why: None,
        file: None,
        diff: None,
        more: vec![],
    };
    Body::StepStarted { step }
}

fn add(s: &Store, body: Body) -> Event {
    s.append(&id("task"), &id("chat"), 1, None, body).unwrap()
}

fn all(s: &Store) -> Vec<Event> {
    s.read(&id("chat"), None, u32::MAX).unwrap().0
}

fn task(name: &str) -> Task {
    Task {
        id: id(name),
        project: id("p"),
        chat: format!("chat-{name}"),
        title: "Title".into(),
        agent: AgentKind::Fake,
        model: None,
        effort: None,
        setting: Setting::AskMe,
        state: TaskState::Working,
        since: store::now(),
        created: store::now(),
        lines: Lines::default(),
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
        works: WorksIn::Copy,
        folder: None,
        also: vec![],
        no_undo: vec![],
        beside: vec![],
        subagents: 0,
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

fn file(dir: &Path) -> std::path::PathBuf {
    dir.join("chats/chat/events.jsonl")
}

#[test]
fn pages_go_back_to_the_first_event() {
    let d = tempfile::tempdir().unwrap();
    let s = Store::open(d.path()).unwrap();
    assert_eq!(s.read(&id("chat"), None, 10).unwrap(), (vec![], false));
    assert!(!d.path().join("chats/chat").exists(), "reading makes nothing");
    let saved: Vec<Event> = (0..25).map(|i| add(&s, said(&format!("é {i}\nline")))).collect();
    assert_eq!(saved.iter().map(|e| e.seq).collect::<Vec<_>>(), (1..=25).collect::<Vec<_>>());
    assert_eq!(s.read(&id("chat"), None, 10).unwrap(), (saved[15..].to_vec(), true));
    assert_eq!(s.read(&id("chat"), Some(16), 10).unwrap(), (saved[5..15].to_vec(), true));
    assert_eq!(s.read(&id("chat"), Some(6), 10).unwrap(), (saved[..5].to_vec(), false));
    assert_eq!(s.read(&id("chat"), Some(6), 5).unwrap(), (saved[..5].to_vec(), false));
    assert_eq!(s.read(&id("chat"), Some(1), 5).unwrap(), (vec![], false));
    assert_eq!(s.read(&id("chat"), None, 0).unwrap(), (vec![], true));
    drop(s);
    let s = Store::open(d.path()).unwrap();
    assert_eq!(all(&s), saved);
    assert_eq!(add(&s, said("next")).seq, 26);
}

#[test]
fn a_cut_off_line_is_repaired_at_every_byte() {
    let d = tempfile::tempdir().unwrap();
    let s = Store::open(d.path()).unwrap();
    let saved: Vec<Event> = (0..3).map(|i| add(&s, said(&format!("ü{i}")))).collect();
    drop(s);
    let whole = fs::read(file(d.path())).unwrap();
    let two = whole[..whole.len() - 1].iter().rposition(|b| *b == b'\n').unwrap() + 1;
    for cut in two..whole.len() {
        fs::write(file(d.path()), &whole[..cut]).unwrap();
        let s = Store::open(d.path()).unwrap();
        // Only the line end was missing: then the event is still there.
        let keep = if cut == whole.len() - 1 { 3 } else { 2 };
        assert_eq!(all(&s), saved[..keep], "cut at {cut}");
        assert_eq!(add(&s, said("after")).seq, keep as u64 + 1);
        assert_eq!(all(&s).len(), keep + 1);
    }
    // After a power cut the end of a file can be zeros.
    let mut zeros = whole[..two].to_vec();
    zeros.extend([0; 5000]);
    fs::write(file(d.path()), zeros).unwrap();
    assert_eq!(all(&Store::open(d.path()).unwrap()), saved[..2]);
    assert_eq!(fs::read(file(d.path())).unwrap(), whole[..two]);
}

#[test]
fn the_index_can_be_thrown_away_or_broken() {
    let d = tempfile::tempdir().unwrap();
    let s = Store::open(d.path()).unwrap();
    let mut saved: Vec<Event> = (0..50).map(|i| add(&s, said(&format!("{i}")))).collect();
    s.put_project(&Project {
        id: id("p"),
        name: "P".into(),
        folder: "C:/p".into(),
        base: None,
        tasks: 0,
        used: store::now(),
        works: None,
    })
    .unwrap();
    s.put_task(&task("a"), &Extra::default()).unwrap();
    let (projects, tasks) = (s.projects().unwrap(), s.tasks().unwrap());
    drop(s);
    let db = d.path().join("index.db");
    let good = fs::read(&db).unwrap();
    let breaks: [&dyn Fn(); 4] = [
        &|| fs::remove_file(&db).unwrap(),
        &|| fs::write(&db, "this is no database, but it is longer than a header of one").unwrap(),
        &|| {
            let mut b = good.clone();
            b[4096..].fill(0x5a);
            fs::write(&db, b).unwrap();
        },
        &|| {
            // An index of another file: the same number of events, other places.
            let text = fs::read_to_string(file(d.path())).unwrap().replace("message.agent", "message.agent2");
            fs::write(file(d.path()), text.replace("message.agent2", "message.agent")).unwrap();
            let c = rusqlite::Connection::open(&db).unwrap();
            c.execute("UPDATE lines SET pos = pos + 7 WHERE seq > 10", []).unwrap();
        },
    ];
    for b in breaks {
        b();
        let s = Store::open(d.path()).unwrap();
        assert!(all(&s) == saved);
        saved.push(add(&s, said("more")));
        assert!(all(&s) == saved);
        assert_eq!((s.projects().unwrap(), s.tasks().unwrap()), (projects.clone(), tasks.clone()));
    }
}

#[test]
fn strange_lines_do_not_stop_a_chat() {
    let d = tempfile::tempdir().unwrap();
    let s = Store::open(d.path()).unwrap();
    add(&s, said("one"));
    drop(s);
    let mut f = fs::OpenOptions::new().append(true).open(file(d.path())).unwrap();
    f.write_all(b"\xff\x00 broken\n{\"v\":9,\"seq\":3,\"at\":\"x\",\"task\":\"task\",\"chat\":\"chat\",\"turn\":2,\"type\":\"from.the.future\",\"data\":{\"a\":1}}\n").unwrap();
    drop(f);
    let before = fs::read(file(d.path())).unwrap();
    let s = Store::open(d.path()).unwrap();
    add(&s, said("four"));
    let events = all(&s);
    assert_eq!(events.iter().map(|e| e.seq).collect::<Vec<_>>(), [1, 2, 3, 4]);
    assert!(matches!(&events[1].body, Body::Unknown { .. }));
    assert!(matches!(&events[2].body, Body::Unknown { raw } if raw["data"]["a"] == 1));
    assert_eq!(events[2].turn, 2);
    assert!(fs::read(file(d.path())).unwrap().starts_with(&before), "old lines stay as they are");
}

#[test]
fn the_list_survives_and_shrinks() {
    let d = tempfile::tempdir().unwrap();
    let s = Store::open(d.path()).unwrap();
    let x = Extra {
        session: Some("n".into()),
        copy: "C:/copies/a".into(),
        start: "abc".into(),
        turn: 4,
        removing: vec!["waiting".into()],
        interrupted_chat: Some("chat".into()),
        handover: None,
        pending_handoff: None,
        merged: true,
        before_plan: None,
        old: None,
        programs: vec![],
        cut: None,
        at: None,
        kept: vec![],
        going: None,
        said: Some(7),
        gone: vec!["m1".into()],
    };
    for n in ["a", "b", "c"] {
        s.put_task(&task(n), &x).unwrap();
    }
    s.drop_task(&id("b")).unwrap();
    let mut a = task("a");
    for i in 0..3000 {
        a.title = format!("{i} {}", "long ".repeat(80));
        s.put_task(&a, &x).unwrap();
    }
    let list = d.path().join("list.jsonl");
    let size = fs::metadata(&list).unwrap().len();
    a.seq = 7;
    s.put_task(&a, &x).unwrap();
    assert_eq!(fs::metadata(&list).unwrap().len(), size, "only seq changed: nothing to write");
    drop(s);
    fs::OpenOptions::new()
        .append(true)
        .open(&list)
        .unwrap()
        .write_all(b"{\"v\":2,\"new\":1}\n{\"v\":1,\"task")
        .unwrap();
    for _ in 0..2 {
        let s = Store::open(d.path()).unwrap();
        let tasks = s.tasks().unwrap();
        assert_eq!(tasks.iter().map(|t| t.0.id.as_str()).collect::<Vec<_>>(), ["a", "c"]);
        assert_eq!((&tasks[0].0.title, &tasks[0].1), (&a.title, &x));
        assert!(fs::metadata(&list).unwrap().len() < 10_000);
        assert!(fs::read_to_string(&list).unwrap().contains("{\"v\":2,\"new\":1}"), "lines of a newer version stay");
    }
}

#[test]
fn seq_of_a_task_comes_from_its_chat() {
    let d = tempfile::tempdir().unwrap();
    let s = Store::open(d.path()).unwrap();
    s.put_task(&task("a"), &Extra::default()).unwrap();
    for _ in 0..3 {
        s.append(&id("a"), &id("chat-a"), 1, None, said("x")).unwrap();
    }
    assert_eq!(s.tasks().unwrap()[0].0.seq, 3);
    drop(s);
    assert_eq!(Store::open(d.path()).unwrap().tasks().unwrap()[0].0.seq, 3);
    fs::remove_file(d.path().join("index.db")).unwrap();
    assert_eq!(Store::open(d.path()).unwrap().tasks().unwrap()[0].0.seq, 3);
}

#[test]
fn output_is_compressed_and_names_cannot_escape() {
    let d = tempfile::tempdir().unwrap();
    let s = Store::open(d.path()).unwrap();
    let text = "a line of output — ünicode\r\n".repeat(50_000);
    let (a, b) = (s.put_output(&id("chat"), &text).unwrap(), s.put_output(&id("chat"), "two").unwrap());
    assert_ne!(a, b);
    assert_eq!(s.output(&id("chat"), &a).unwrap(), text);
    assert_eq!(s.output(&id("chat"), &b).unwrap(), "two");
    assert!(fs::metadata(d.path().join("chats/chat/out").join(&a)).unwrap().len() < 5000);
    for bad in ["../events.jsonl", "..", "", "x/../y.zst", "C:\\x.zst", "nope.zst", "a.b.zst"] {
        assert!(s.output(&id("chat"), bad).is_err(), "{bad}");
    }
    for bad in ["..", "", "a/b", "a\\b", "C:", "a.b", "a:b"] {
        assert!(s.append(&id("t"), &id(bad), 1, None, said("x")).is_err(), "{bad}");
        assert!(s.read(&id(bad), None, 1).is_err(), "{bad}");
    }
}

#[test]
fn env_values_are_hidden_everywhere() {
    let d = tempfile::tempdir().unwrap();
    let s = Store::open(d.path()).unwrap();
    let env = "# c=commented-out-value\r\nexport API_KEY=sk_live_123456 # note\r\nPORT=3000\nMODE=development\nDB_PASS='p#w d'\n\
               JSON=\"a\\\"quoted\\\"b\"\nPEM=\"-----BEGIN KEY-----\nMIIEvQIBADANBgkqhkiG9w0\nMIIEvQIBADANBgkqhkiG9w1\n-----END KEY-----\"\n\
               LONG=sk_live_123456_and_more\nEMPTY=\nUNCLOSED=\"abcdefghij1\n";
    s.hide(&id("chat"), env).unwrap();
    let text = "key sk_live_123456, longer sk_live_123456_and_more, pass p#w d, a\"quoted\"b, commented-out-value\n\
                x MIIEvQIBADANBgkqhkiG9w1 port 3000 development abcdefghij1";
    let want = "key [hidden: API_KEY], longer [hidden: LONG], pass [hidden: DB_PASS], [hidden: JSON], commented-out-value\n\
                x [hidden: PEM] port 3000 development [hidden: UNCLOSED]";
    let e = add(&s, said(text));
    assert_eq!(e.body, said(want));
    let Body::StepStarted { step: st } = step("echo sk_live_123456") else { unreachable!() };
    let q = Question {
        id: id("sk_live_123456"),
        kind: QuestionKind::Permission,
        asked: store::now(),
        parts: vec![],
        step: Some(st),
        steps: vec![],
        plan: None,
    };
    let e = add(&s, Body::Asked { question: q });
    let Body::Asked { question } = e.body else { unreachable!() };
    assert_eq!(question.id, "sk_live_123456", "ids are ours and stay");
    assert_eq!(question.step.unwrap().title, "echo [hidden: API_KEY]");
    let raw = serde_json::json!({"id": "sk_live_123456", "deep": [{"kind": "sk_live_123456"}]});
    add(&s, Body::Unknown { raw });
    let name = s.put_output(&id("chat"), text).unwrap();
    assert_eq!(s.output(&id("chat"), &name).unwrap(), want);
    let mut t = task("a");
    t.chat = id("chat");
    t.title = "Use sk_live_123456".into();
    s.put_task(&t, &Extra::default()).unwrap();
    assert_eq!(s.tasks().unwrap()[0].0.title, "Use [hidden: API_KEY]");
    let saved = fs::read_to_string(file(d.path())).unwrap();
    assert_eq!(saved.matches("sk_live").count(), 1, "only the id that we made");
}

/// Found in a review: `DB_PASSWORD=user` made `message.user` unreadable, and then everything was saved as it was.
#[test]
fn a_value_that_is_a_word_of_ours_does_not_switch_hiding_off() {
    let key = "sk_live_REVIEW0002";
    let st = |t: &str| Step {
        id: id("step"),
        kind: StepKind::Command,
        title: t.into(),
        why: None,
        file: None,
        diff: None,
        more: vec![],
    };
    let text = format!("it is {key}");
    let given = Given { answers: vec![id("permission")], text: Some(text.clone()) };
    let question = |t: &str| Question {
        id: id("permission"),
        kind: QuestionKind::Permission,
        asked: store::now(),
        parts: vec![],
        step: Some(st(t)),
        steps: vec![],
        plan: None,
    };
    let bodies = [
        Body::User { id: id("user"), text: text.clone(), files: vec![] },
        said(&text),
        Body::StepDone {
            step: st(&text),
            ok: true,
            ms: 1,
            output: Some(text.clone()),
            full: Some("command".into()),
            code: Some(0),
        },
        Body::Asked { question: question(&text) },
        Body::Answered { question: id("permission"), given: vec![given], by: "permission".into() },
        Body::TurnFailed {
            problem: Problem { kind: ProblemKind::AgentCrashed, text: text.clone(), detail: Some(text.clone()) },
        },
        Body::Unknown { raw: serde_json::json!({ "type": "user", "deep": [text.clone()] }) },
    ];
    // Words in types, kinds and ids. Long ones too, because those are hidden everywhere in texts.
    let words = [
        "user",
        "agent",
        "done",
        "command",
        "permission",
        "message.user",
        "message.agent",
        "question.asked",
        "agent_crashed",
        "2026-12-14",
    ];
    for word in words {
        let d = tempfile::tempdir().unwrap();
        let s = Store::open(d.path()).unwrap();
        s.hide(&id("chat"), &format!("DB_PASSWORD={word}\nSTRIPE_SECRET_KEY={key}\n")).unwrap();
        for body in &bodies {
            add(&s, body.clone());
        }
        let saved = fs::read_to_string(file(d.path())).unwrap();
        assert!(!saved.contains(key), "{word}: {saved}");
        for (old, new) in bodies.iter().zip(all(&s)) {
            let (old, new) = (serde_json::to_value(old).unwrap(), serde_json::to_value(&new.body).unwrap());
            assert_eq!(old["type"], new["type"], "{word}");
            let places =
                ["/data/id", "/data/question", "/data/question/id", "/data/question/kind", "/data/question/asked"];
            let more = [
                "/data/step/id",
                "/data/step/kind",
                "/data/full",
                "/data/by",
                "/data/given/0/answers",
                "/data/problem/kind",
            ];
            for place in places.iter().chain(&more) {
                if old.pointer(place).is_some_and(|v| !v.is_object() && !place.ends_with("asked")) {
                    assert_eq!(old.pointer(place), new.pointer(place), "{word} {place}");
                }
            }
        }
    }
}

#[test]
fn short_and_common_values_do_not_ruin_a_chat() {
    let d = tempfile::tempdir().unwrap();
    let s = Store::open(d.path()).unwrap();
    let env = "DEBUG=true\nN=1\nPORT=3000\nDB_USER=postgres\nDB_PASSWORD=user\nADMIN_PASS=secret\nPIN_SECRET=1\nJWT_SECRET=changeme\n\
               QUEUE=messages\nURL=http://localhost:5173/app\nDAY=20261214\nROOT_PASS=hunter2\nDATABASE_URL=postgres://a:b@db/x\n";
    s.hide(&id("chat"), env).unwrap();
    let plain = "1 user says it's true that messages go to postgres on port 3000, see http://localhost:5173/app. Secret: changeme 20261214";
    assert_eq!(add(&s, said(plain)).body, said(plain));
    // Next to its own name even such a value is hidden. This is how `.env` files end up in a chat.
    assert_eq!(
        add(
            &s,
            said("DB_PASSWORD=user, ADMIN_PASS=\"secret\" \"JWT_SECRET\": \"changeme\" hunter2 postgres://a:b@db/x")
        )
        .body,
        said(
            "DB_PASSWORD=[hidden: DB_PASSWORD], ADMIN_PASS=\"[hidden: ADMIN_PASS]\" \"JWT_SECRET\": \"[hidden: JWT_SECRET]\" [hidden: ROOT_PASS] [hidden: DATABASE_URL]"
        )
    );
}

/// Found in a review: the message of the user stayed readable in `list.jsonl`.
#[test]
fn messages_in_the_queue_leave_no_secrets_behind() {
    let d = tempfile::tempdir().unwrap();
    let list = d.path().join("list.jsonl");
    let secret = || fs::read_to_string(&list).unwrap().contains("sk_live_REVIEW0004");
    let env = "STRIPE_SECRET_KEY=sk_live_REVIEW0004";
    let queued = |n: &str, t: &str| Queued {
        id: id(n),
        text: t.into(),
        files: vec![],
        when: When::WhenDone,
        until: None,
        schedule: None,
        limit: None,
        offline: None,
    };
    let mut t = task("a");
    t.title = "use sk_live_REVIEW0004".into();
    t.queue = vec![queued("1", "use sk_live_REVIEW0004 please"), queued("2", "and sk_live_REVIEW0004")];
    let s = Store::open(d.path()).unwrap();
    s.put_task(&task("other"), &Extra::default()).unwrap();
    // Older versions saved the first message before reading the `.env` files.
    assert!(!s.masks_ready(&t.chat));
    s.put_task(&t, &Extra::default()).unwrap();
    s.hide(&t.chat, env).unwrap();
    assert!(s.masks_ready(&t.chat));
    assert!(!secret(), "also what was saved before");
    s.put_task(&t, &Extra::default()).unwrap();
    assert!(!secret());
    drop(s);

    let s = Store::open(d.path()).unwrap();
    let saved = s.tasks().unwrap();
    assert!(!s.masks_ready(&t.chat));
    assert_eq!(saved.iter().map(|t| t.0.id.as_str()).collect::<Vec<_>>(), ["other", "a"]);
    assert_eq!(saved[1].0.queue[0].text, "use [hidden: STRIPE_SECRET_KEY] please");
    // And without any `.env` file: a message that was read is gone from the list.
    t.queue[0].text = "my own words".into();
    s.put_task(&t, &Extra::default()).unwrap();
    assert!(secret() && fs::read_to_string(&list).unwrap().contains("my own words"));
    t.title = "Title".into();
    t.queue.clear();
    s.put_task(&t, &Extra::default()).unwrap();
    assert!(!secret() && !fs::read_to_string(&list).unwrap().contains("my own words"));
    drop(s);
    assert_eq!(Store::open(d.path()).unwrap().tasks().unwrap()[1].0, t);
}

/// The worker of a task saves it while another thread gives the values.
#[test]
fn hiding_and_saving_at_the_same_time() {
    let d = tempfile::tempdir().unwrap();
    let s = Store::open(d.path()).unwrap();
    let mut t = task("a");
    for i in 0..50 {
        let key = format!("sk_live_REVIEW{i:04}");
        t.title = format!("{i}");
        t.queue = vec![Queued {
            id: id("1"),
            text: format!("use {key}"),
            files: vec![],
            when: When::Now,
            until: None,
            schedule: None,
            limit: None,
            offline: None,
        }];
        std::thread::scope(|x| {
            x.spawn(|| s.put_task(&t, &Extra::default()).unwrap());
            x.spawn(|| s.hide(&t.chat, &format!("API_KEY={key}")).unwrap());
        });
        assert!(!fs::read_to_string(d.path().join("list.jsonl")).unwrap().contains(&key), "{i}");
    }
}

#[test]
fn only_one_engine_at_a_time_and_many_threads() {
    let d = tempfile::tempdir().unwrap();
    let s = Store::open(d.path()).unwrap();
    assert!(Store::open(d.path()).is_err());
    std::thread::scope(|scope| {
        for t in 0..8 {
            let s = &s;
            scope.spawn(move || {
                for i in 0..100 {
                    let chat = format!("c{}", (t + i) % 4);
                    s.append(&id("t"), &chat, 1, None, step("x")).unwrap();
                    s.read(&chat, None, 5).unwrap();
                }
            });
        }
    });
    for c in 0..4 {
        let (events, _) = s.read(&format!("c{c}"), None, 1000).unwrap();
        assert_eq!(events.iter().map(|e| e.seq).collect::<Vec<_>>(), (1..=200).collect::<Vec<_>>());
    }
}

#[test]
fn time_is_right() {
    let now = store::now();
    assert_eq!(now.len(), 24);
    let d = tempfile::tempdir().unwrap();
    let db = rusqlite::Connection::open(d.path().join("x")).unwrap();
    let theirs: f64 = db.query_row("SELECT (julianday('now') - julianday(?)) * 86400", [&now], |r| r.get(0)).unwrap();
    assert!(theirs.abs() < 2.0, "{now} is {theirs} s off");
}

/// Runs this test file again as another process, which only does the test `name`, with `dir` as its folder.
fn child(name: &str, dir: &Path) -> Command {
    let mut c = Command::new(std::env::current_exe().unwrap());
    c.args(["--exact", name, "--nocapture", "--ignored"]).env("STORE_TEST_DIR", dir);
    c.stdout(Stdio::piped()).stderr(Stdio::null());
    // Without this every child opens a window on the screen of the user.
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut c, 0x0800_0000);
    c
}

#[test]
fn only_one_place_starts_programs() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let files = ["src", "tests"].iter().flat_map(|d| fs::read_dir(root.join(d)).unwrap());
    let texts = files.map(|f| fs::read_to_string(f.unwrap().path()).unwrap());
    let found: usize = texts.map(|t| t.matches(concat!("Command", "::new(")).count()).sum();
    assert_eq!(found, 1, "start programs with `child`, or they open a window");
}

#[test]
#[ignore = "only runs as a child of killed_while_saving"]
fn child_saves_until_killed() {
    let dir = std::env::var("STORE_TEST_DIR").unwrap();
    let s = Store::open(Path::new(&dir)).unwrap();
    let mut still = task("still");
    if !s.tasks().unwrap().iter().any(|(t, _)| t.id == still.id) {
        // Big, so that writing the list again takes long enough to be killed in it.
        still.title = "y".repeat(1_500_000);
        s.put_task(&still, &Extra::default()).unwrap();
    }
    let mut out = std::io::stdout();
    for i in 0.. {
        // Small and very large lines, flushed and not.
        let text = format!("{i}:{}", "x".repeat(if i % 3 == 0 { 3_000_000 } else { 50 * (i % 40) }));
        let e = add(&s, if i % 2 == 0 { said(&text) } else { step(&text) });
        let mut t = task("a");
        t.chat = id("chat");
        t.title = format!("saved {}", e.seq);
        // Every save takes a message out of the queue, so the whole list is written again each time.
        t.queue = vec![Queued {
            id: format!("{i}"),
            text: id("q"),
            files: vec![],
            when: When::Now,
            until: None,
            schedule: None,
            limit: None,
            offline: None,
        }];
        s.put_task(&t, &Extra::default()).unwrap();
        writeln!(out, "saved {}", e.seq).unwrap();
        out.flush().unwrap();
    }
}

#[test]
fn killed_while_saving() {
    let d = tempfile::tempdir().unwrap();
    let mut told = 0;
    let (mut cut, mut half, mut busy) = (0, 0, 0);
    for round in 0..40u64 {
        let mut c = child("child_saves_until_killed", d.path()).spawn().unwrap();
        let mut out = BufReader::new(c.stdout.take().unwrap()).lines().map_while(Result::ok);
        // The time counts from the first saved line, or on a busy computer the kill comes before anything happens.
        let saved = |l: String| l.strip_prefix("saved ")?.parse::<u64>().ok();
        let first = out.by_ref().find_map(saved);
        let killer = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(round * 17));
            c.kill().unwrap();
            c.wait().unwrap();
        });
        let last = out.filter_map(saved).last().or(first);
        killer.join().unwrap();
        busy += u32::from(last.is_some());
        told = last.unwrap_or(told);
        cut += u32::from(fs::read(file(d.path())).is_ok_and(|b| b.last() != Some(&b'\n')));
        half += u32::from(d.path().join("list.new").exists());

        let s = Store::open(d.path()).unwrap();
        let events = all(&s);
        assert!(events.len() as u64 >= told, "round {round}: told {told}, found {}", events.len());
        for (i, e) in events.iter().enumerate() {
            assert_eq!(e.seq, i as u64 + 1);
            let (Body::Agent { text, .. } | Body::StepStarted { step: Step { title: text, .. } }) = &e.body else {
                panic!("a broken line at {i}")
            };
            let (n, x) = text.split_once(':').unwrap();
            let n: usize = n.parse().unwrap();
            assert_eq!(x.len(), if n.is_multiple_of(3) { 3_000_000 } else { 50 * (n % 40) });
        }
        if told > 0 {
            let tasks = s.tasks().unwrap();
            let (t, _) = tasks.iter().find(|(t, _)| t.id == "a").unwrap();
            let still = tasks.iter().find(|(t, _)| t.id == "still");
            assert!(still.is_some_and(|(t, _)| t.title.len() == 1_500_000), "a task that nobody touched");
            let saved: u64 = t.title.strip_prefix("saved ").unwrap().parse().unwrap();
            assert!(saved >= told && t.seq == events.len() as u64);
        }
        // Keep the file small enough to read it 40 times.
        if events.len() > 60 {
            drop(s);
            fs::remove_dir_all(d.path().join("chats")).unwrap();
            fs::remove_file(d.path().join("list.jsonl")).unwrap();
            told = 0;
        }
    }
    assert!(busy >= 20, "only {busy} of the kills came while it was saving");
    println!(
        "40 times killed, {busy} of them while it was saving, {cut} times in the middle of a line, {half} while the list was written again"
    );
}

#[test]
#[ignore = "measures, run with --release --ignored --nocapture measure"]
fn measure() {
    let d = tempfile::tempdir().unwrap();
    let s = Store::open(d.path()).unwrap();
    let time = |what: &str, n: u32, f: &mut dyn FnMut()| {
        let mut all: Vec<f64> = (0..n)
            .map(|_| {
                let t = Instant::now();
                f();
                t.elapsed().as_secs_f64() * 1000.0
            })
            .collect();
        all.sort_by(f64::total_cmp);
        println!("{what}: median {:.3} ms, worst {:.1} ms, {n} runs", all[all.len() / 2], all[all.len() - 1]);
    };
    let text = "Some ordinary text of an agent. ".repeat(10);
    time("append a step", 100_000, &mut || drop(add(&s, step(&text))));
    time("append a message, flushed", 500, &mut || drop(add(&s, said(&text))));
    time("newest 100 of 100,500", 200, &mut || drop(s.read(&id("chat"), None, 100).unwrap()));
    time("100 from the middle", 200, &mut || drop(s.read(&id("chat"), Some(50_000), 100).unwrap()));
    let mut t = task("a");
    let mut i = 0;
    time("put_task", 500, &mut || {
        i += 1;
        t.title = format!("{i}");
        s.put_task(&t, &Extra::default()).unwrap();
    });
    for n in 0..1000 {
        let mut t = task(&format!("t{n}"));
        t.title = "A title of a normal length".into();
        s.put_task(&t, &Extra::default()).unwrap();
        s.append(&t.id, &t.chat, 1, None, step("x")).unwrap();
    }
    time("a message leaves the queue, 1,001 tasks", 200, &mut || {
        i += 1;
        t.queue = vec![Queued {
            id: format!("{i}"),
            text: text.clone(),
            files: vec![],
            when: When::Now,
            until: None,
            schedule: None,
            limit: None,
            offline: None,
        }];
        s.put_task(&t, &Extra::default()).unwrap();
    });
    println!(
        "chat file {} MB, index {} MB",
        fs::metadata(file(d.path())).unwrap().len() >> 20,
        fs::metadata(d.path().join("index.db")).unwrap().len() >> 20
    );
    drop(s);
    time("open, 1,001 tasks and their last event", 10, &mut || drop(Store::open(d.path()).unwrap().tasks().unwrap()));
    time("open and newest 100", 10, &mut || drop(Store::open(d.path()).unwrap().read(&id("chat"), None, 100).unwrap()));
    time("the same without an index", 5, &mut || {
        fs::remove_file(d.path().join("index.db")).unwrap();
        Store::open(d.path()).unwrap().read(&id("chat"), None, 100).unwrap();
    });
}

#[test]
fn a_branch_has_the_first_part_and_the_old_chat_stays_whole() {
    let d = tempfile::tempdir().unwrap();
    let s = Store::open(d.path()).unwrap();
    s.hide(&id("chat"), "KEY=a-secret-of-the-user").unwrap();
    for i in 0..10 {
        let full = s.put_output(&id("chat"), &format!("long output {i}")).unwrap();
        assert_eq!(add(&s, said(&full)).seq, i + 1);
    }
    let before = fs::read(file(d.path())).unwrap();
    assert_eq!(s.branch(&id("chat"), &id("new"), 4).unwrap(), 4);
    let (there, more) = s.read(&id("new"), None, 100).unwrap();
    assert!(!more && there.len() == 4 && there.iter().all(|e| e.chat == "new"), "{there:?}");
    // It goes on by itself, with the same secrets left out, and the old one hears nothing of it.
    let next = s.append(&id("a"), &id("new"), 1, None, said("a-secret-of-the-user")).unwrap();
    assert_eq!(next.seq, 5);
    assert!(!format!("{next:?}").contains("a-secret-of-the-user"));
    assert_eq!(fs::read(file(d.path())).unwrap(), before);
    assert_eq!(fs::read_dir(d.path().join("chats/new/out")).unwrap().count(), 4);
    // Its output is still there when the old chat goes.
    s.drop_chat(&id("chat")).unwrap();
    assert_eq!(s.output(&id("new"), "1-0.zst").unwrap(), "long output 0");
    // From nothing, and from a chat that isn't there.
    assert_eq!(s.branch(&id("new"), &id("none"), 0).unwrap(), 0);
    assert_eq!(s.branch(&id("gone"), &id("none"), 9).unwrap(), 0);
    assert_eq!(s.read(&id("none"), None, 9).unwrap(), (vec![], false));
    drop(s);
    let s = Store::open(d.path()).unwrap();
    assert_eq!(s.read(&id("new"), None, 100).unwrap().0.len(), 5);
}

#[cfg(windows)]
#[test]
fn listing_old_chats_needs_only_read_access_to_complete_events() {
    use std::os::windows::fs::OpenOptionsExt;
    let d = tempfile::tempdir().unwrap();
    let t = task("archived");
    let s = Store::open(d.path()).unwrap();
    s.put_task(&t, &Extra::default()).unwrap();
    s.append(&t.id, &t.chat, 1, None, said("hello")).unwrap();
    drop(s);
    fs::remove_file(d.path().join("index.db")).unwrap();
    let path = d.path().join("chats").join(&t.chat).join("events.jsonl");
    let reader = fs::OpenOptions::new().read(true).share_mode(1).open(&path).unwrap();
    let s = Store::open(d.path()).unwrap();
    assert_eq!(s.tasks().unwrap()[0].0.seq, 1);
    drop(reader);
    // Listing a dormant task should leave no open handle behind.
    drop(fs::OpenOptions::new().read(true).share_mode(0).open(&path).unwrap());
    assert_eq!(s.append(&t.id, &t.chat, 2, None, said("again")).unwrap().seq, 2);
}

#[test]
#[ignore = "manual timing on a private scratch folder"]
fn rebuild_many_finished_chats() {
    let d = tempfile::tempdir().unwrap();
    let s = Store::open(d.path()).unwrap();
    let rows: Vec<_> = (0..500).map(|i| (task(&format!("old{i}")), Extra::default())).collect();
    s.put_tasks(&rows).unwrap();
    for (t, _) in &rows {
        let dir = d.path().join("chats").join(&t.chat);
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join("events.jsonl"), b"{\"seq\":1}\n{\"seq\":2}\n").unwrap();
    }
    drop(s);
    for pass in ["rebuild", "indexed"] {
        let start = Instant::now();
        let tasks = Store::open(d.path()).unwrap().tasks().unwrap();
        println!("{pass} 500 chats {:?}", start.elapsed());
        assert_eq!(tasks.len(), 500);
        assert!(tasks.iter().all(|(t, _)| t.seq == 2));
    }
}

#[test]
fn listing_after_an_interrupted_write_repairs_only_the_incomplete_tail() {
    for missing in [1, 4] {
        let d = tempfile::tempdir().unwrap();
        let t = task("recover");
        let s = Store::open(d.path()).unwrap();
        s.put_task(&t, &Extra::default()).unwrap();
        for n in 1..=2 {
            s.append(&t.id, &t.chat, n, None, said("hello")).unwrap();
        }
        drop(s);
        let path = d.path().join("chats").join(&t.chat).join("events.jsonl");
        let original = fs::read(&path).unwrap();
        fs::write(&path, &original[..original.len() - missing]).unwrap();
        let s = Store::open(d.path()).unwrap();
        let retained = if missing == 1 { 2 } else { 1 };
        assert_eq!(s.tasks().unwrap()[0].0.seq, retained);
        let repaired = fs::read(&path).unwrap();
        assert_eq!(repaired.last(), Some(&b'\n'));
        assert!(original.starts_with(&repaired));
        assert_eq!(s.append(&t.id, &t.chat, 3, None, said("continued")).unwrap().seq, retained + 1);
        assert_eq!(s.read(&t.chat, None, 10).unwrap().0.len(), retained as usize + 1);
    }
}

#[test]
fn rebuilding_a_missing_index_groups_small_chats() {
    let d = tempfile::tempdir().unwrap();
    let rows: Vec<_> = (0..256).map(|i| (task(&format!("old{i}")), Extra::default())).collect();
    let s = Store::open(d.path()).unwrap();
    s.put_tasks(&rows).unwrap();
    drop(s);
    for (t, _) in &rows {
        let dir = d.path().join("chats").join(&t.chat);
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join("events.jsonl"), b"{\"seq\":1}\n{\"seq\":2}\n").unwrap();
    }
    let s = Store::open(d.path()).unwrap();
    let tasks = s.tasks().unwrap();
    assert_eq!(tasks.len(), rows.len());
    assert!(tasks.iter().all(|(t, _)| t.seq == 2));
    // A transaction per chat would write the same index pages hundreds of times.
    let bytes = fs::metadata(d.path().join("index.db-wal")).unwrap().len();
    assert!(bytes < 1024 * 1024, "{bytes} bytes for 512 short events");
}

#[test]
fn rebuilding_a_batch_keeps_good_missing_and_interrupted_chats_separate() {
    let d = tempfile::tempdir().unwrap();
    let rows = ["complete", "missing", "partial"].map(|name| (task(name), Extra::default()));
    let s = Store::open(d.path()).unwrap();
    s.put_tasks(&rows).unwrap();
    drop(s);
    for (i, body) in [(0, "{\"seq\":3}\n"), (2, "{\"seq\":5}\n{\"seq\":")] {
        let dir = d.path().join("chats").join(&rows[i].0.chat);
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join("events.jsonl"), body).unwrap();
    }
    let s = Store::open(d.path()).unwrap();
    for (t, _) in s.tasks().unwrap() {
        let seq = match t.id.as_str() {
            "complete" => 3,
            "missing" => 0,
            "partial" => 5,
            _ => panic!("unexpected task"),
        };
        assert_eq!(t.seq, seq);
        assert_eq!(s.append(&t.id, &t.chat, 1, None, said("again")).unwrap().seq, seq + 1);
    }
    drop(s);
    let s = Store::open(d.path()).unwrap();
    let mut seq: Vec<_> = s.tasks().unwrap().iter().map(|(t, _)| t.seq).collect();
    seq.sort();
    assert_eq!(seq, [1, 4, 6]);
}

#[test]
fn a_failed_batch_releases_readers_and_retries_other_chats() {
    let d = tempfile::tempdir().unwrap();
    let rows: Vec<_> = (0..256).map(|i| (task(&format!("batch{i}")), Extra::default())).collect();
    let s = Store::open(d.path()).unwrap();
    s.put_tasks(&rows).unwrap();
    drop(s);
    for (t, _) in &rows {
        let dir = d.path().join("chats").join(&t.chat);
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join("events.jsonl"), b"{\"seq\":3}\n").unwrap();
    }
    let db = rusqlite::Connection::open(d.path().join("index.db")).unwrap();
    db.execute_batch(
        "CREATE TRIGGER stop_batch BEFORE INSERT ON chats
        WHEN NEW.chat = 'chat-batch0' BEGIN SELECT RAISE(FAIL, 'test failure'); END;",
    )
    .unwrap();
    drop(db);
    let s = Store::open(d.path()).unwrap();
    let tasks = s.tasks().unwrap();
    assert_eq!(tasks.len(), rows.len());
    assert!(tasks.iter().all(|(t, _)| t.seq == 3));
}

#[test]
fn replay_preserves_updated_and_recreated_task_order() {
    let d = tempfile::tempdir().unwrap();
    let s = Store::open(d.path()).unwrap();
    let rows: Vec<_> = (0..256).map(|i| (task(&format!("row{i}")), Extra::default())).collect();
    s.put_tasks(&rows).unwrap();
    for i in [3, 0, 3, 100, 255] {
        s.drop_task(&rows[i].0.id).unwrap();
    }
    let mut again = rows[3].clone();
    again.0.title = "Recreated".into();
    again.1.turn = 72;
    let mut changed = rows[254].clone();
    changed.0.title = "Updated".into();
    changed.1.turn = 11;
    s.put_tasks(&[again, changed, rows[0].clone()]).unwrap();
    let live = s.tasks().unwrap();
    assert_eq!(live.len(), 254);
    assert_eq!(live[251].0.title, "Updated");
    assert_eq!(live[252].0.title, "Recreated");
    assert_eq!(live[253].0.id, "row0");
    drop(s);
    let reopened = Store::open(d.path()).unwrap().tasks().unwrap();
    assert_eq!(reopened, live);
}

#[test]
fn parallel_rebuild_keeps_sequence_numbers_across_missing_and_torn_files() {
    let dir = tempfile::tempdir().unwrap();
    // Uneven groups, with a different gap in every worker's input.
    let rows: Vec<_> = (0..1031).map(|i| (task(&format!("parallel{i}")), Extra::default())).collect();
    let s = Store::open(dir.path()).unwrap();
    s.put_tasks(&rows).unwrap();
    drop(s);
    for (i, (task, _)) in rows.iter().enumerate() {
        if i % 127 == 0 {
            continue;
        }
        let folder = dir.path().join("chats").join(&task.chat);
        fs::create_dir(&folder).unwrap();
        let tail = if i % 113 == 0 { "{\"seq\":" } else { "" };
        fs::write(folder.join("events.jsonl"), format!("{{\"seq\":{}}}\n{tail}", i + 1)).unwrap();
    }
    for _ in 0..2 {
        let s = Store::open(dir.path()).unwrap();
        let restored = s.tasks().unwrap();
        assert_eq!(restored.len(), rows.len());
        for (i, (task, _)) in restored.iter().enumerate() {
            assert_eq!(task.id, rows[i].0.id);
            assert_eq!(task.seq, if i % 127 == 0 { 0 } else { i as u64 + 1 });
        }
    }
}

#[test]
fn listing_at_the_start_takes_numbers_from_the_index_or_the_list_until_checked() {
    let d = tempfile::tempdir().unwrap();
    let (a, b) = (task("a"), task("b"));
    let s = Store::open(d.path()).unwrap();
    s.put_tasks(&[(a.clone(), Extra::default()), (b.clone(), Extra::default())]).unwrap();
    for _ in 0..3 {
        s.append(&a.id, &a.chat, 1, None, said("x")).unwrap();
    }
    s.append(&b.id, &b.chat, 1, None, said("x")).unwrap();
    // The list keeps the number it had when the task was saved.
    let mut saved = b.clone();
    (saved.seq, saved.title) = (1, "Saved".into());
    s.put_task(&saved, &Extra::default()).unwrap();
    drop(s);
    // Lines the engine wrote just before it stopped, before the index heard of them.
    let grow = |t: &Task, seqs: std::ops::RangeInclusive<u64>| {
        let mut f = fs::OpenOptions::new().append(true).open(d.path().join("chats").join(&t.chat).join("events.jsonl"));
        for seq in seqs {
            writeln!(f.as_mut().unwrap(), "{{\"seq\":{seq}}}").unwrap();
        }
    };
    grow(&a, 4..=5);

    let s = Store::open(d.path()).unwrap();
    let now = s.tasks_now().unwrap();
    assert_eq!(now.iter().map(|(t, _)| t.seq).collect::<Vec<_>>(), [3, 1]);
    let mut found = vec![];
    assert!(s.check(&a.chat, |seq| found.push(seq)).unwrap());
    assert!(!s.check(&a.chat, |seq| found.push(seq)).unwrap(), "only once");
    assert_eq!(found, [5]);
    assert_eq!(s.append(&a.id, &a.chat, 2, None, said("on")).unwrap().seq, 6);
    drop(s);

    // Without an index only the list is left, and it can be behind.
    grow(&b, 2..=4);
    for name in ["index.db", "index.db-wal", "index.db-shm"] {
        let _ = fs::remove_file(d.path().join(name));
    }
    let s = Store::open(d.path()).unwrap();
    assert_eq!(s.tasks_now().unwrap().iter().map(|(t, _)| t.seq).collect::<Vec<_>>(), [0, 1]);
    assert_eq!(s.unchecked(), 2);
    // Reading a chat doesn't need the check, and the check after it still finds the end.
    assert_eq!(s.read(&b.chat, None, 10).unwrap().0.len(), 4);
    let found = Mutex::new(vec![]);
    let threads = Mutex::new(0);
    let chats = [b.chat.clone(), a.chat.clone(), id("chat-gone")];
    s.check_all(&chats, |chat, seq| found.lock().unwrap().push((chat.clone(), seq)), || *threads.lock().unwrap() += 1);
    assert_eq!(*threads.lock().unwrap(), 1, "one thread for a few chats");
    assert_eq!(*found.lock().unwrap(), [(b.chat.clone(), 4), (a.chat.clone(), 6)]);
    assert_eq!(s.unchecked(), 0);
    assert_eq!(s.append(&b.id, &b.chat, 2, None, said("on")).unwrap().seq, 5);
}

#[test]
fn a_chat_written_again_after_the_start_is_checked_from_its_file() {
    let d = tempfile::tempdir().unwrap();
    let t = task("a");
    let at = "2026-12-20T10:00:00.000Z".to_string();
    let events = |texts: &[&str]| texts.iter().map(|x| (at.clone(), 1, said(x))).collect::<Vec<_>>();
    let len = || fs::metadata(d.path().join("chats").join(&t.chat).join("events.jsonl")).unwrap().len();
    let s = Store::open(d.path()).unwrap();
    s.put_tasks(&[(t.clone(), Extra::default())]).unwrap();
    assert_eq!(s.fill(&t.id, &t.chat, "", events(&["x", "x"]), |_, _| None).unwrap(), 2);
    let two = len();
    assert_eq!(s.fill(&t.id, &t.chat, "", events(&["x", "x", "x"]), |_, _| None).unwrap(), 3);
    let three = len();
    drop(s);

    // The index knows 3 events and this length.
    let s = Store::open(d.path()).unwrap();
    assert_eq!(s.tasks_now().unwrap()[0].0.seq, 3);
    // Two events of the same length together take the place of the three, before the check.
    let long = "x".repeat(1 + (three - two) as usize);
    assert_eq!(s.fill(&t.id, &t.chat, "", events(&[&long, "x"]), |_, _| None).unwrap(), 2);
    assert_eq!(len(), three);
    let mut found = vec![];
    assert!(s.check(&t.chat, |seq| found.push(seq)).unwrap());
    assert_eq!(found, [2], "not what the index said at the start");
}

#[test]
fn a_check_that_finds_the_chat_checked_comes_after_the_number_is_given_out() {
    use std::sync::atomic::{AtomicU64, Ordering::SeqCst};
    use std::sync::mpsc;
    let d = tempfile::tempdir().unwrap();
    let t = task("a");
    let s = Store::open(d.path()).unwrap();
    s.put_tasks(&[(t.clone(), Extra::default())]).unwrap();
    for _ in 0..3 {
        s.append(&t.id, &t.chat, 1, None, said("x")).unwrap();
    }
    drop(s);
    let s = Store::open(d.path()).unwrap();
    s.tasks_now().unwrap();
    // What `found` gives out, as the engine does with `Hub::set_seq`.
    let given = AtomicU64::new(0);
    let (s, t, given) = (&s, &t, &given);
    let (inside, entered) = mpsc::channel();
    let (release, wait) = mpsc::channel::<()>();
    std::thread::scope(|scope| {
        scope.spawn(move || {
            let found = |seq| {
                inside.send(()).unwrap();
                let _ = wait.recv();
                given.store(seq, SeqCst);
            };
            assert!(s.check(&t.chat, found).unwrap());
        });
        entered.recv().unwrap();
        // A worker that starts now checks the same chat, and then takes the number.
        let (done, returned) = mpsc::channel();
        scope.spawn(move || {
            let checked = s.check(&t.chat, |_| unreachable!("checked once")).unwrap();
            done.send((checked, given.load(SeqCst))).unwrap();
        });
        // It may not come back while `found` still runs. Let that go on after a while either way.
        let early = returned.recv_timeout(Duration::from_millis(100)).ok();
        release.send(()).unwrap();
        let (checked, seen) = early.unwrap_or_else(|| returned.recv().unwrap());
        assert!(!checked);
        assert_eq!(seen, 3, "the number of the first check was given out");
    });
}

#[test]
fn checking_many_chats_matches_a_full_rebuild_while_chats_are_written() {
    let dir = tempfile::tempdir().unwrap();
    let rows: Vec<_> = (0..1031).map(|i| (task(&format!("checked{i}")), Extra::default())).collect();
    let s = Store::open(dir.path()).unwrap();
    s.put_tasks(&rows).unwrap();
    drop(s);
    for (i, (task, _)) in rows.iter().enumerate() {
        if i % 127 == 0 {
            continue;
        }
        let folder = dir.path().join("chats").join(&task.chat);
        fs::create_dir(&folder).unwrap();
        let tail = if i % 113 == 0 { "{\"seq\":" } else { "" };
        let lines: String = (1..=i % 7 + 1).map(|n| format!("{{\"seq\":{n}}}\n")).collect();
        fs::write(folder.join("events.jsonl"), format!("{lines}{tail}")).unwrap();
    }
    let s = Store::open(dir.path()).unwrap();
    assert!(s.tasks_now().unwrap().iter().all(|(t, _)| t.seq == 0));
    let chats: Vec<Id> = rows.iter().map(|(t, _)| t.chat.clone()).collect();
    let found = Mutex::new(std::collections::HashMap::new());
    std::thread::scope(|scope| {
        // The engine goes on meanwhile: a chat gets new events, others are read.
        scope.spawn(|| {
            for (i, (t, _)) in rows.iter().enumerate().step_by(10) {
                if i % 127 != 0 {
                    s.append(&t.id, &t.chat, 1, None, said("new")).unwrap();
                    assert!(!s.read(&t.chat, None, 100).unwrap().0.is_empty());
                }
            }
        });
        s.check_all(&chats, |chat, seq| assert!(found.lock().unwrap().insert(chat.clone(), seq).is_none()), || {});
    });
    let found = found.into_inner().unwrap();
    // Chats that were written to first were checked then, and the others now. Each number is the end of its file.
    drop(s);
    let truth = Store::open(dir.path()).unwrap().tasks().unwrap();
    let s = Store::open(dir.path()).unwrap();
    for (i, (t, _)) in truth.iter().enumerate() {
        if let Some(seq) = found.get(&t.chat) {
            let written = i % 10 == 0 && i % 127 != 0;
            assert!(*seq == t.seq || (written && *seq + 1 == t.seq), "{i}: {seq} {}", t.seq);
        }
        // A torn last line is left out, as before.
        let expected = if i % 127 == 0 { 0 } else { (i % 7 + 1) as u64 + u64::from(i % 10 == 0) };
        assert_eq!(t.seq, expected, "task {i}");
        assert_eq!(s.read(&t.chat, None, 100).unwrap().0.len() as u64, expected, "task {i}");
    }
}

#[test]
fn only_a_bounded_number_of_chat_files_stay_open() {
    let d = tempfile::tempdir().unwrap();
    let s = Store::open(d.path()).unwrap();
    let chats: Vec<Id> = (0..store::OPEN_CHATS * 3).map(|n| format!("chat-{n}")).collect();
    for (n, chat) in chats.iter().enumerate() {
        s.append(&id("task"), chat, 1, None, said(&format!("first {n}"))).unwrap();
        assert!(s.open_chats() <= store::OPEN_CHATS, "{} open after {} chats", s.open_chats(), n + 1);
    }
    for chat in &chats {
        s.read(chat, None, 10).unwrap();
    }
    assert!(s.open_chats() <= store::OPEN_CHATS);
    // A chat whose file was closed goes on where it was, in order, and its file only has whole lines.
    for (n, chat) in chats.iter().enumerate() {
        s.append(&id("task"), chat, 1, None, step(&format!("then {n}"))).unwrap();
        s.append(&id("task"), chat, 1, None, said(&format!("last {n}"))).unwrap();
    }
    assert!(s.open_chats() <= store::OPEN_CHATS);
    drop(s);
    let s = Store::open(d.path()).unwrap();
    for (n, chat) in chats.iter().enumerate() {
        let events = s.read(chat, None, 10).unwrap().0;
        assert_eq!(events.iter().map(|e| e.seq).collect::<Vec<_>>(), [1, 2, 3], "{chat}");
        assert!(matches!(&events[2].body, Body::Agent { text, .. } if *text == format!("last {n}")));
    }
}

#[test]
fn a_closed_chat_lets_go_of_its_file_and_opens_again_when_used() {
    let d = tempfile::tempdir().unwrap();
    let s = Store::open(d.path()).unwrap();
    add(&s, said("one"));
    assert_eq!(s.open_chats(), 1);
    s.close(&id("chat"));
    assert_eq!(s.open_chats(), 0);
    assert_eq!(add(&s, said("two")).seq, 2);
    assert_eq!(all(&s).iter().map(|e| e.seq).collect::<Vec<_>>(), [1, 2]);
    assert_eq!(s.open_chats(), 1);
}
