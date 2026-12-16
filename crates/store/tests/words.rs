//! Finding back what was said, and whole chats that come from another program.

use protocol::*;
use std::fs;
use std::time::Instant;
use store::{Extra, Old, Store};

fn add(s: &Store, chat: &str, body: Body) -> Event {
    s.append(&"task".into(), &chat.into(), 1, None, body).unwrap()
}
fn user(text: &str) -> Body {
    Body::User { id: "m".into(), text: text.into(), files: vec![] }
}
fn agent(text: &str) -> Body {
    Body::Agent { id: "a".into(), text: text.into() }
}
fn find(s: &Store, text: &str) -> Vec<(String, u64, String)> {
    s.search(text, 50, 50, |_| true).unwrap().into_iter().map(|h| (h.chat, h.seq, h.text)).collect()
}
fn step(kind: StepKind) -> Step {
    Step { id: "s".into(), kind, title: "t".into(), why: None, file: None, diff: None, more: vec![] }
}
fn done(output: &str) -> Body {
    Body::StepDone {
        step: step(StepKind::Command),
        ok: true,
        ms: 1,
        output: Some(output.into()),
        full: None,
        code: None,
    }
}
fn at(s: u32) -> Time {
    format!("2026-11-16T{:02}:{:02}:{:02}.000Z", s / 3600, s / 60 % 60, s % 60)
}

#[test]
fn what_was_said_is_found_at_once_and_after_a_restart() {
    let d = tempfile::tempdir().unwrap();
    let s = Store::open(d.path()).unwrap();
    add(&s, "one", user("Please repair the café page. And the menu."));
    add(&s, "one", done("café in an output isn't said"));
    add(&s, "one", agent("The Cafe page works again."));
    add(&s, "two", agent("Nothing to see; run `foo-bar --all`"));
    let cafe = vec![
        ("one".into(), 3, "The Cafe page works again.".into()),
        ("one".into(), 1, "Please repair the café page.".into()),
    ];
    assert_eq!(find(&s, "cafe"), cafe);
    assert_eq!(find(&s, "PAGE CAF"), cafe, "the beginning of a word is enough, in any order");
    assert_eq!(find(&s, "foo-bar").len(), 1);
    for odd in ["", "a", "\"", "caf\" OR page", "*", "NEAR(", "cafe zebra", "a b c", "^x:y", "text:cafe\0"] {
        find(&s, odd);
    }
    assert_eq!(s.search("page", 50, 1, |_| true).unwrap().len(), 1, "at most one of each chat");
    assert_eq!(s.search("page", 50, 9, |c| c != "one").unwrap().len(), 0);
    drop(s);
    for broken in [false, true] {
        if broken {
            fs::write(d.path().join("words.db"), "not a database").unwrap();
        }
        let s = Store::open(d.path()).unwrap();
        ["one", "two"].iter().for_each(|c| s.learn(&(*c).into()).unwrap());
        assert_eq!(find(&s, "cafe"), cafe);
        s.learn(&"gone".into()).unwrap();
        assert!(s.learn(&"../one".into()).is_err());
    }
    let s = Store::open(d.path()).unwrap();
    s.drop_chat(&"one".into()).unwrap();
    assert_eq!(find(&s, "cafe"), vec![]);
}

#[test]
fn a_whole_chat_takes_the_place_of_the_old_one() {
    let d = tempfile::tempdir().unwrap();
    let s = Store::open(d.path()).unwrap();
    let (task, chat) = ("t".to_string(), "c".to_string());
    let long = "x".repeat(5000);
    let cut = |_: &Step, text: &str| (text.len() > 100).then(|| text[..10].to_string());
    let all = vec![
        (at(1), 1, user("The key is sk_live_REVIEW0002, use it")),
        (at(2), 1, done(&format!("{long} sk_live_REVIEW0002"))),
        (at(3), 1, agent("First version")),
    ];
    assert_eq!(s.fill(&task, &chat, "A_KEY=sk_live_REVIEW0002", all, cut).unwrap(), 3);
    let (events, more) = s.read(&chat, None, 10).unwrap();
    assert_eq!((events.len(), more, events[0].at.clone(), events[2].seq), (3, false, at(1), 3));
    let Body::StepDone { output, full: Some(full), .. } = &events[1].body else { panic!("{:?}", events[1]) };
    assert_eq!(output.as_deref(), Some("xxxxxxxxxx"));
    assert_eq!(s.output(&chat, full).unwrap(), format!("{long} [hidden: A_KEY]"));
    let file = fs::read_to_string(d.path().join("chats/c/events.jsonl")).unwrap();
    assert!(!file.contains("sk_live") && find(&s, "sk_live_REVIEW0002").is_empty());
    assert_eq!(find(&s, "hidden").len(), 1);

    // Once more: exactly as long as before, so only the words tell them apart.
    let all = vec![
        (at(1), 1, user("The key is sk_live_REVIEW0002, use it")),
        (at(2), 1, done("short")),
        (at(3), 1, agent("Other version")),
        (at(4), 1, agent("And more")),
    ];
    assert_eq!(s.fill(&task, &chat, "", all, cut).unwrap(), 4);
    assert_eq!(s.read(&chat, None, 10).unwrap().0.len(), 4);
    assert_eq!((find(&s, "first").len(), find(&s, "other").len()), (0, 1));
    assert!(s.output(&chat, full).is_err());
    // It goes on like any other chat.
    assert_eq!(add(&s, "c", user("Go on")).seq, 5);
    drop(s);
    let s = Store::open(d.path()).unwrap();
    assert_eq!(s.read(&chat, None, 2).unwrap().0.iter().map(|e| e.seq).collect::<Vec<_>>(), [4, 5]);
}

#[test]
fn many_tasks_are_saved_in_one_go() {
    let d = tempfile::tempdir().unwrap();
    let s = Store::open(d.path()).unwrap();
    let old = Old { session: "x".into(), size: 3, read: Some((3, 4)), ..Old::default() };
    let all: Vec<(Task, Extra)> =
        (0..50).map(|i| (task(i), Extra { old: Some(old.clone()), ..Extra::default() })).collect();
    s.put_tasks(&all).unwrap();
    s.put_tasks(&all[..3]).unwrap();
    s.put_tasks(&[]).unwrap();
    drop(s);
    assert_eq!(Store::open(d.path()).unwrap().tasks().unwrap(), all);
}

fn task(i: usize) -> Task {
    let json = serde_json::json!({
        "id": format!("t{i}"), "project": "p", "chat": format!("c{i}"), "title": format!("Chat number {i}"), "agent": "claude",
        "model": null, "effort": null, "setting": "ask_me", "state": "answered", "since": at(i as u32 % 86400), "created": at(0),
        "lines": { "files": 0, "added": 0, "removed": 0 }, "question": null, "problem": null, "queue": [], "context": null,
        "merge": null, "seq": 0,
    });
    serde_json::from_value(json).unwrap()
}

/// 5,000 chats of 40 messages of 60 words: about 80 MB. The folder goes away again.
/// `cargo test -p store --release --test words -- --ignored --nocapture`
#[test]
#[ignore = "measures"]
fn how_long_5000_chats_take() {
    let d = tempfile::tempdir().unwrap();
    let s = Store::open(d.path()).unwrap();
    // Words as often as in real text: a few very often, most of them hardly ever.
    let mut seed = 1u64;
    let mut word = || {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let r = (seed >> 33) as f64 / (1u64 << 31) as f64;
        format!("w{}", (r.powi(4) * 30000.0) as u32)
    };
    let mut say = || (0..60).map(|_| word()).collect::<Vec<_>>().join(" ");
    let began = Instant::now();
    for i in 0..5000 {
        let all = (0..40u32)
            .map(|m| (at((i * 17 + m) % 86400), m / 2, if m % 2 == 0 { user(&say()) } else { agent(&say()) }));
        let mut all: Vec<_> = all.collect();
        if i == 2500 {
            all.push((at(50000), 20, agent("Here is the only needle. It's in the middle.")));
        }
        s.fill(&format!("t{i}"), &format!("c{i}"), "", all, |_, _| None).unwrap();
    }
    println!("filled in {:?}", began.elapsed());
    let size = |f: &str| fs::metadata(d.path().join(f)).map_or(0, |m| m.len()) >> 20;
    println!("words.db {} MB, index.db {} MB", size("words.db"), size("index.db"));
    for text in ["needle", "need", "w1", "w2 w3", "w12345", "w1 w2 w3 w4", "w12", "zebra"] {
        let mut took: Vec<_> = (0..5)
            .map(|_| {
                let t = Instant::now();
                let n = s.search(text, 60, 3, |_| true).unwrap().len();
                (t.elapsed(), n)
            })
            .collect();
        took.sort();
        println!("{text:12} {:?} at most {:?}, {} found", took[2].0, took[4].0, took[0].1);
    }
    let all: Vec<_> = (0..5000).map(|i| (task(i), Extra::default())).collect();
    let t = Instant::now();
    s.put_tasks(&all).unwrap();
    println!("5000 tasks saved in {:?}", t.elapsed());
    drop(s);
    let t = Instant::now();
    let s = Store::open(d.path()).unwrap();
    println!("opened in {:?}", t.elapsed());
    let t = Instant::now();
    assert_eq!(s.tasks().unwrap().len(), 5000);
    println!("tasks with their last event in {:?}", t.elapsed());
    let t = Instant::now();
    (0..5000).for_each(|i| s.learn(&format!("c{i}")).unwrap());
    println!("looked for new words in {:?}", t.elapsed());
}
