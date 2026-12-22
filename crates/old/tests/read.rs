//! Files as Claude Code 2.1 and Codex 0.144 write them, seen from the installed programs against a pretend server, and the
//! same files broken, cut off, doubled and very long. `real_files_read_well` reads whole files that were made that way.

use old::*;
use protocol::{AgentKind, Body, StepKind};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};

const ONE: &str = "c3f343cc-8b2b-4dde-a07e-3d389aab03ba";
const TWO: &str = "01a27c6e-a48f-7222-bc76-0ddbedcdf818";

struct Home(tempfile::TempDir);

impl Home {
    fn new() -> Home {
        Home(tempfile::tempdir().unwrap())
    }
    fn places(&self) -> Places {
        Places { claude: Some(self.0.path().join("claude")), codex: Some(self.0.path().join("codex")) }
    }
    fn claude(&self, folder: &str, name: &str, lines: &[Value]) -> PathBuf {
        self.put(&format!("claude/projects/{folder}/{name}.jsonl"), &text(lines))
    }
    fn codex(&self, name: &str, lines: &[Value]) -> PathBuf {
        self.put(&format!("codex/sessions/2026/12/16/rollout-2026-12-16T02-19-15-{name}.jsonl"), &text(lines))
    }
    fn put(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let file = self.0.path().join(name);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, bytes).unwrap();
        file
    }
}

fn text(lines: &[Value]) -> Vec<u8> {
    lines.iter().map(|l| format!("{l}\n")).collect::<String>().into_bytes()
}

fn at(s: u32) -> String {
    format!("2026-12-16T01:{:02}:{:02}.000Z", s / 60, s % 60)
}

/// A line of Claude. The time is the number in the id.
fn line(kind: &str, id: u32, before: Option<u32>, content: Value) -> Value {
    json!({
        "parentUuid": before.map(|b| format!("u{b}")), "isSidechain": false, "type": kind, "uuid": format!("u{id}"),
        "message": { "role": kind, "id": format!("msg{id}"), "content": content }, "timestamp": at(id),
        "entrypoint": "cli", "cwd": r"C:\work\shop", "sessionId": ONE, "version": "2.1.206",
    })
}
fn with(mut v: Value, key: &str, value: Value) -> Value {
    v[key] = value;
    v
}
fn use_of(id: &str, name: &str, input: Value) -> Value {
    json!([{ "type": "tool_use", "id": id, "name": name, "input": input }])
}
fn result(id: &str, content: &str) -> Value {
    json!([{ "type": "tool_result", "tool_use_id": id, "content": content }])
}

fn claude_chat() -> Vec<Value> {
    let words = json!([
        { "type": "text", "text": "<ide_opened_file>a.ts</ide_opened_file>Make the button blue" },
        { "type": "text", "text": "<system-reminder>\nnothing for you\n</system-reminder>" },
        { "type": "image", "source": { "type": "base64", "media_type": "image/png", "data": "aGk=" } },
        { "type": "image", "source": { "type": "base64", "media_type": "image/tiff", "data": "aGk=" } },
    ]);
    let patch = json!([{ "oldStart": 40, "oldLines": 3, "newStart": 40, "newLines": 3, "lines": [" one", "-two", "+TWO", " three"] }]);
    let file = r"C:\work\shop\src\a.css";
    // Two steps at once: one message, and the results each hang under their own step.
    let same = |v: Value| {
        with(
            v,
            "message",
            json!({ "id": "both", "content": use_of("t2", "Bash", json!({ "command": "npm test", "description": "Tests" })) }),
        )
    };
    vec![
        json!({ "type": "queue-operation", "operation": "enqueue", "timestamp": at(0), "sessionId": ONE }),
        line("user", 1, None, words),
        with(
            line("assistant", 2, Some(1), json!([{ "type": "text", "text": "I'll look." }])),
            "message",
            json!({ "id": "both", "content": [{ "type": "text", "text": "I'll look." }] }),
        ),
        with(
            line("assistant", 3, Some(2), json!(0)),
            "message",
            json!({ "id": "both", "content": use_of("t1", "Edit", json!({ "file_path": file, "old_string": "two", "new_string": "TWO" })) }),
        ),
        same(line("assistant", 4, Some(3), json!(0))),
        with(
            line("user", 5, Some(3), result("t1", "The file was updated")),
            "toolUseResult",
            json!({ "filePath": file, "structuredPatch": patch }),
        ),
        with(line("user", 7, Some(4), result("t2", "12 passed")), "toolUseResult", json!({ "stdout": "12 passed" })),
        line("assistant", 8, Some(7), json!([{ "type": "text", "text": "Done, it's blue." }])),
        json!({ "type": "ai-title", "aiTitle": "Blue button", "sessionId": ONE }),
    ]
}

fn read_all(c: &Found) -> Chat {
    let mut n = 0;
    read(c.agent, &c.file, &c.cwd, &mut |name, _| {
        n += 1;
        Some(format!("{n}/{name}"))
    })
    .unwrap()
}

/// The chat in short words, to compare.
fn told(chat: &Chat) -> Vec<String> {
    let one = |l: &Line| {
        Some(match &l.body {
            Body::User { text, files, .. } => format!("user {text} {files:?}"),
            Body::Agent { text, .. } => format!("agent {text}"),
            Body::Thinking { text, .. } => format!("thinks {text}"),
            Body::StepDone { step, ok, output, .. } => {
                format!("{:?} {} {ok} {}", step.kind, step.title, output.as_deref().unwrap_or("-"))
            }
            Body::TurnDone { ms, .. } => format!("done {ms}"),
            Body::TurnStopped { .. } => "stopped".into(),
            Body::TurnFailed { problem } => format!("failed {}", problem.detail.as_deref().unwrap_or("")),
            Body::Compacted {} => "compacted".into(),
            Body::Todo { items } => format!("todo {}", items.len()),
            Body::TurnStarted {} | Body::StepStarted { .. } => return None,
            other => format!("{other:?}"),
        })
    };
    chat.lines.iter().filter_map(one).collect()
}

fn diffs(chat: &Chat) -> Vec<String> {
    let one = |l: &Line| match &l.body {
        Body::StepDone { step, .. } => step.diff.clone(),
        _ => None,
    };
    chat.lines.iter().filter_map(one).collect()
}

#[test]
fn a_masked_title_never_falls_back_to_a_partial_value() {
    let home = Home::new();
    let places = home.places();
    let value = "pretend  value".repeat(12);
    let first = line("user", 1, None, json!(format!("## Check {value} here")));
    let file = home.claude("shop", ONE, &[first]);
    let all = list(&places);
    let chat = &all.chats[0];
    assert!(chat.title.chars().count() <= 81);
    let titles = Titles::new(&places);
    let mask = |s: &str| s.replace(&value, "[hidden]");
    assert_eq!(titles.masked(chat, mask), "Check [hidden] here");
    fs::write(file, b"").unwrap();
    assert_eq!(titles.masked(chat, mask), "Imported chat");
}

#[test]
fn a_chat_of_claude_reads_well() {
    let home = Home::new();
    home.claude("C--work-shop", ONE, &claude_chat());
    let all = list(&home.places());
    assert_eq!((all.chats.len(), all.skipped), (1, Skipped::default()));
    let c = &all.chats[0];
    assert_eq!((c.session.as_str(), c.title.as_str(), c.cwd.as_str()), (ONE, "Blue button", r"C:\work\shop"));
    assert_eq!((c.began, c.last), (millis(&at(1)).unwrap(), millis(&at(8)).unwrap()));
    let chat = read_all(c);
    assert_eq!(
        told(&chat),
        [
            "user Make the button blue [\"1/picture.png\"]",
            "agent I'll look.",
            "Edit src/a.css true -",
            "Command npm test true 12 passed",
            "agent Done, it's blue.",
            "done 7000"
        ]
    );
    assert_eq!(diffs(&chat), ["--- a/src/a.css\n+++ b/src/a.css\n@@ -40,3 +40,3 @@\n one\n-two\n+TWO\n three\n"]);
    assert_eq!((chat.broken, chat.pictures), (0, 1), "the picture that nobody can show is counted");
    assert!(chat.lines.windows(2).all(|w| w[0].at <= w[1].at && w[0].turn <= w[1].turn));
}

#[test]
fn only_the_branch_that_ends_last_is_the_chat() {
    let home = Home::new();
    let say = |t: &str| json!([{ "type": "text", "text": t }]);
    let lines = [
        line("user", 1, None, json!("First")),
        line("assistant", 2, Some(1), say("one")),
        line("user", 3, Some(2), json!("A wrong turn")),
        line("assistant", 4, Some(3), say("two")),
        // Back to the first answer, and then summed up.
        line("user", 5, Some(2), json!("The right one")),
        line("assistant", 6, Some(5), say("three")),
        json!({ "type": "system", "subtype": "compact_boundary", "uuid": "c", "parentUuid": null, "logicalParentUuid": "u6", "timestamp": at(7) }),
        with(
            with(line("user", 8, None, json!("This session is being continued…")), "parentUuid", json!("c")),
            "isCompactSummary",
            json!(true),
        ),
        with(
            line(
                "user",
                9,
                Some(8),
                json!(
                    "<command-message>review</command-message><command-name>/review</command-name><command-args>all</command-args>"
                ),
            ),
            "isMeta",
            json!(false),
        ),
        with(line("user", 10, Some(9), json!("a hidden prompt")), "isMeta", json!(true)),
        line("user", 11, Some(10), say("[Request interrupted by user]")),
        with(line("assistant", 12, Some(11), say("helper")), "isSidechain", json!(true)),
        // The line this names isn't there.
        line("user", 14, Some(13), json!("Go on")),
        with(line("assistant", 15, Some(14), say("API Error: 500")), "isApiErrorMessage", json!(true)),
    ];
    home.claude("x", ONE, &lines);
    let chat = read_all(&list(&home.places()).chats[0]);
    assert_eq!(
        told(&chat),
        [
            "user First []",
            "agent one",
            "done 1000",
            "user The right one []",
            "agent three",
            "compacted",
            "done 2000",
            "user /review all []",
            "stopped",
            "user Go on []",
            "failed API Error: 500"
        ]
    );
}

fn codex_line(kind: &str, s: u32, payload: Value) -> Value {
    json!({ "timestamp": at(s), "type": kind, "payload": payload })
}
fn meta(session: &str) -> Value {
    codex_line(
        "session_meta",
        0,
        json!({ "id": session, "timestamp": at(0), "cwd": r"C:\work\shop", "originator": "codex_cli_rs", "source": "cli" }),
    )
}

/// `events`: as it is now. Otherwise as before patches and messages had events of their own.
fn codex_chat(events: bool) -> Vec<Value> {
    let item = |s, v| codex_line("response_item", s, v);
    let patch = "*** Begin Patch\n*** Update File: a.txt\n@@\n one\n-two\n+TWO\n*** Add File: src/new.txt\n+hello\n*** End Patch";
    let mut all = vec![
        meta(TWO),
        item(
            1,
            json!({ "type": "message", "role": "user", "content": [{ "type": "input_text", "text": "<environment_context>\n</environment_context>" }] }),
        ),
        item(
            1,
            json!({ "type": "message", "role": "user", "content": [{ "type": "input_text", "text": "Change it" }, { "type": "input_image", "image_url": "data:image/png;base64,aGk=" }] }),
        ),
        codex_line(
            "event_msg",
            1,
            json!({ "type": "user_message", "message": "# Context from my IDE setup:\n## My request for Codex:\nChange it", "images": [] }),
        ),
        item(
            2,
            json!({ "type": "reasoning", "summary": [{ "type": "summary_text", "text": "Hm" }], "encrypted_content": "x" }),
        ),
        codex_line("event_msg", 2, json!({ "type": "agent_message", "message": "Looking." })),
        item(
            2,
            json!({ "type": "message", "role": "assistant", "content": [{ "type": "output_text", "text": "Looking." }] }),
        ),
        item(
            3,
            json!({ "type": "function_call", "name": "shell_command", "arguments": "{\"command\":\"type a.txt\"}", "call_id": "c1" }),
        ),
        item(
            4,
            json!({ "type": "function_call_output", "call_id": "c1", "output": "Exit code: 1\nWall time: 0.5 seconds\nOutput:\nnot found\n" }),
        ),
        item(5, json!({ "type": "custom_tool_call", "name": "apply_patch", "call_id": "c2", "input": patch })),
        codex_line(
            "event_msg",
            6,
            json!({ "type": "patch_apply_end", "call_id": "c2", "success": true, "changes": {
            "C:\\work\\shop\\a.txt": { "type": "update", "unified_diff": "@@ -7,2 +7,2 @@\n one\n-two\n+TWO\n" },
            "C:\\work\\shop\\src\\new.txt": { "type": "add", "content": "hello\n" } } }),
        ),
        item(
            6,
            json!({ "type": "custom_tool_call_output", "call_id": "c2", "output": "{\"output\":\"Success\",\"metadata\":{\"exit_code\":0,\"duration_seconds\":0.1}}" }),
        ),
        item(
            7,
            json!({ "type": "function_call", "name": "update_plan", "arguments": "{\"plan\":[{\"step\":\"a\",\"status\":\"completed\"}]}", "call_id": "c3" }),
        ),
        item(
            8,
            json!({ "type": "message", "role": "assistant", "content": [{ "type": "output_text", "text": "Changed." }] }),
        ),
        codex_line("event_msg", 9, json!({ "type": "task_complete", "duration_ms": 7500 })),
    ];
    if !events {
        all.retain(|l| l["type"] != "event_msg");
    }
    all
}

#[test]
fn a_chat_of_codex_reads_well_in_both_versions() {
    for events in [true, false] {
        let home = Home::new();
        home.codex(TWO, &codex_chat(events));
        let c = list(&home.places()).chats.remove(0);
        assert_eq!((c.agent, c.session.as_str(), c.title.as_str()), (AgentKind::Codex, TWO, "Change it"));
        let chat = read_all(&c);
        assert_eq!(
            told(&chat),
            [
                "user Change it [\"1/picture.png\"]",
                "thinks Hm",
                "agent Looking.",
                "Command type a.txt false not found\n",
                "Edit a.txt true -",
                "Edit src/new.txt true -",
                "todo 1",
                "agent Changed.",
                if events { "done 7500" } else { "done 7000" }
            ]
        );
        let line = if events { 7 } else { 1 };
        let d = diffs(&chat);
        assert_eq!(d[0], format!("--- a/a.txt\n+++ b/a.txt\n@@ -{line},2 +{line},2 @@\n one\n-two\n+TWO\n"));
        assert!(d[1].contains("@@ -0,0 +1") && d[1].contains("+hello\n"), "{}", d[1]);
    }
}

#[test]
fn turns_that_codex_took_back_are_gone() {
    let home = Home::new();
    let user = |s, t: &str| codex_line("event_msg", s, json!({ "type": "user_message", "message": t }));
    let lines = [
        meta(TWO),
        user(1, "First"),
        user(2, "Wrong"),
        codex_line("event_msg", 3, json!({ "type": "agent_message", "message": "Bad" })),
        codex_line("event_msg", 4, json!({ "type": "thread_rolled_back", "num_turns": 1 })),
        user(5, "Right"),
        codex_line("event_msg", 6, json!({ "type": "turn_aborted", "reason": "interrupted" })),
    ];
    home.codex(TWO, &lines);
    home.put(
        "codex/session_index.jsonl",
        &text(&[json!({ "id": TWO, "thread_name": "Old name" }), json!({ "id": TWO, "thread_name": "My name" })]),
    );
    let c = list(&home.places()).chats.remove(0);
    assert_eq!(c.title, "My name");
    assert_eq!(told(&read_all(&c)), ["user First []", "done 0", "user Right []", "stopped"]);
}

/// What was said in the program's own terminal comes piece by piece, each turn once and none before it's over.
#[test]
fn what_came_later_is_read_once_and_only_when_its_turn_is_over() {
    let add = |file: &Path, lines: &[Value]| {
        let mut all = fs::read(file).unwrap();
        all.extend(text(lines));
        fs::write(file, all).unwrap();
    };
    let size = |file: &Path| fs::metadata(file).unwrap().len();
    let read = |agent, file: &Path, from, whole| {
        old::later(agent, file, r"C:\work\shop", (from, whole), "new", &mut |_, _| Some("p".into())).unwrap()
    };
    let home = Home::new();
    let words = |t: &str| json!([{ "type": "text", "text": t }]);
    let first = [line("user", 1, None, json!("First")), line("assistant", 2, Some(1), words("one"))];
    let file = home.claude("shop", ONE, &first);
    let from = size(&file);
    let kind = AgentKind::Claude;
    assert_eq!(old::file_of(kind, home.places().claude.as_deref().unwrap(), ONE).as_deref(), Some(&*file));
    assert_eq!(old::file_of(kind, home.places().claude.as_deref().unwrap(), TWO), None);
    let none = read(kind, &file, from, true);
    assert_eq!((none.chat.lines.len(), none.upto, none.back), (0, from, false));

    add(&file, &[line("user", 3, Some(2), json!("In the terminal")), line("assistant", 4, Some(3), words("two"))]);
    let open = read(kind, &file, from, false);
    assert_eq!((open.chat.lines.len(), open.upto), (0, from), "its turn goes on");
    let over =
        json!({ "type": "system", "subtype": "turn_duration", "durationMs": 900, "uuid": "x5", "parentUuid": "u4" });
    add(&file, &[over]);
    assert_eq!(told(&read(kind, &file, from, false).chat).last().unwrap(), "done 900");
    add(&file, &[with(line("user", 6, None, json!("And this")), "parentUuid", json!("x5"))]);
    let one = read(kind, &file, from, false);
    assert_eq!(told(&one.chat)[..2], ["user In the terminal []", "agent two"]);
    assert_eq!(told(&one.chat).len(), 3);
    let ids = one.chat.lines.iter().filter_map(|l| match &l.body {
        Body::User { id, .. } | Body::Agent { id, .. } => Some(id.starts_with("new")),
        _ => None,
    });
    assert_eq!(ids.collect::<Vec<_>>(), [true, true]);
    let rest = read(kind, &file, one.upto, true);
    assert_eq!(told(&rest.chat)[0], "user And this []");
    assert!(!rest.back);
    // Back to the first answer over there: what this file said just before isn't in the chat anymore.
    let from = size(&file);
    add(&file, &[line("user", 7, Some(2), json!("Other way"))]);
    let back = read(kind, &file, from, true);
    assert!(back.back);
    assert_eq!(told(&back.chat)[0], "user Other way []");
    // A line that is still being written waits.
    let from = size(&file);
    let mut half = fs::read(&file).unwrap();
    half.extend(b"{\"type\":\"us");
    fs::write(&file, half).unwrap();
    assert_eq!(read(kind, &file, from, true).upto, from);

    let file = home.codex(TWO, &codex_chat(true));
    let from = size(&file);
    let kind = AgentKind::Codex;
    assert_eq!(old::file_of(kind, home.places().codex.as_deref().unwrap(), TWO).as_deref(), Some(&*file));
    let say = |s, t: &str| codex_line("event_msg", s, json!({ "type": "user_message", "message": t }));
    let answer = |s, t: &str| {
        codex_line(
            "response_item",
            s,
            json!({ "type": "message", "role": "assistant", "content": [{ "type": "output_text", "text": t }] }),
        )
    };
    add(&file, &[say(20, "In Codex"), answer(21, "yes")]);
    assert_eq!(read(kind, &file, from, false).chat.lines.len(), 0);
    add(&file, &[codex_line("event_msg", 22, json!({ "type": "task_complete", "duration_ms": 1500 }))]);
    let one = read(kind, &file, from, false);
    assert_eq!(told(&one.chat), ["user In Codex []", "agent yes", "done 1500"]);
    assert_eq!((one.upto, one.back), (size(&file), false));
    add(
        &file,
        &[codex_line("event_msg", 23, json!({ "type": "thread_rolled_back", "num_turns": 2 })), say(24, "Again")],
    );
    let back = read(kind, &file, one.upto, true);
    assert!(back.back);
    assert_eq!(told(&back.chat)[0], "user Again []");
}

/// Only what the user said, for the question whether an agent has a message. The same as in the whole chat.
#[test]
fn what_the_user_said_is_read_by_itself() {
    let home = Home::new();
    let said = |text: &str| json!([{ "type": "text", "text": text }]);
    let mut chat = claude_chat();
    // Sent while it worked, what a helper was told, a summary, a stop, and a line that was cut off by a crash.
    let queued = json!({ "type": "queued_command", "prompt": "And the text", "commandMode": "prompt" });
    chat.push(
        json!({ "type": "attachment", "uuid": "u9", "parentUuid": "u8", "timestamp": at(9), "attachment": queued }),
    );
    chat.push(with(line("user", 10, None, said("For the helper")), "isSidechain", json!(true)));
    chat.push(with(
        line("user", 11, Some(9), said("Summary of Make the button blue")),
        "isCompactSummary",
        json!(true),
    ));
    chat.push(line("user", 12, Some(11), said("[Request interrupted by user]")));
    chat.push(line("user", 13, Some(12), json!("Now red")));
    let mut bytes = text(&chat);
    let file = home.put("claude/projects/C--work-shop/a.jsonl", &bytes);
    let all = ["Make the button blue", "And the text", "Now red"];
    assert_eq!(told_claude(&file).unwrap(), all);
    bytes.extend(&text(&[line("user", 14, Some(13), json!("Never saved"))])[..60]);
    fs::write(&file, bytes).unwrap();
    assert_eq!(told_claude(&file).unwrap(), all);
    assert_eq!(told_claude(&home.0.path().join("none.jsonl")), None);

    let codex = home.0.path().join("codex");
    assert_eq!(told_codex(&codex, TWO), None);
    for events in [true, false] {
        home.codex(TWO, &codex_chat(events));
        assert_eq!(told_codex(&codex, TWO).unwrap(), ["Change it"]);
    }
    assert_eq!(told_codex(&codex, ONE), None);
    assert_eq!(told_codex(&codex, ""), None);
    let user = |s, t: &str| codex_line("event_msg", s, json!({ "type": "user_message", "message": t }));
    let back = codex_line("event_msg", 3, json!({ "type": "thread_rolled_back", "num_turns": 1 }));
    home.codex(TWO, &[meta(TWO), user(1, "First"), user(2, "Wrong"), back, user(4, "Right")]);
    assert_eq!(told_codex(&codex, TWO).unwrap(), ["First", "Right"]);
}

#[test]
fn what_does_not_come_along_is_counted() {
    let home = Home::new();
    let id = |n: u32| format!("c3f343cc-8b2b-4dde-a07e-{n:012}");
    let hi = |v: Value| vec![v, line("assistant", 2, Some(1), json!([{ "type": "text", "text": "Hi" }]))];
    let first = || line("user", 1, None, json!("Hi"));
    home.claude("a", &id(1), &[with(first(), "entrypoint", json!("savrion"))]);
    home.claude("a", &id(2), &[json!({ "type": "summary", "summary": "x" })]);
    home.claude("a", "agent-a1b2c3d4", &hi(first()));
    home.claude("a", &id(3), &hi(with(first(), "isSidechain", json!(true))));
    home.put(&format!("claude/projects/a/{}.jsonl", id(4)), b"\x00\x01\x02 not json at all\n");
    home.put(&format!("claude/projects/a/{}.jsonl", id(5)), b"");
    home.put("claude/projects/a/--resume-me-please.jsonl", &text(&hi(first())));
    home.put("claude/projects/a/notes.txt", b"mine");
    let own = |v: Value, key: &str, to: Value| {
        let mut v = v;
        v["payload"][key] = to;
        v
    };
    home.codex("a", &[own(meta(TWO), "originator", json!("savrion"))]);
    home.codex("b", &[own(meta(TWO), "source", json!({ "subagent": "review" }))]);
    home.codex("c", &[own(meta(TWO), "id", json!("../../up"))]);
    home.codex("d", &[meta(TWO)]);
    let all = list(&home.places());
    assert!(all.chats.is_empty(), "{:?}", all.chats);
    assert_eq!(all.skipped, Skipped { ours: 2, empty: 3, helpers: 3, doubles: 0, broken: 3 });
    assert!(list(&Places::default()).chats.is_empty());
    let nowhere = Some(home.0.path().join("nowhere"));
    assert!(list(&Places { claude: nowhere.clone(), codex: nowhere }).chats.is_empty());
}

#[test]
fn the_same_chat_twice_is_one_chat() {
    let home = Home::new();
    let chat = claude_chat();
    // The folder moved, and Claude made a new one for it.
    home.claude("old", ONE, &chat[..5]);
    home.claude("new", ONE, &chat);
    // An older Claude went on in a new file that begins with a copy.
    let mut more = chat.clone();
    more.push(line("user", 20, Some(8), json!("And green?")));
    home.claude("new", "d3f343cc-8b2b-4dde-a07e-3d389aab03bb", &more);
    let all = list(&home.places());
    assert_eq!((all.chats.len(), all.skipped.doubles), (1, 2), "{:?}", all.chats);
    assert_eq!(all.chats[0].session, "d3f343cc-8b2b-4dde-a07e-3d389aab03bb");
    // Two that went on in two ways are two chats.
    let mut other = chat[..8].to_vec();
    other.push(line("user", 30, Some(8), json!("And red?")));
    home.claude("new", "e3f343cc-8b2b-4dde-a07e-3d389aab03bc", &other);
    assert_eq!(list(&home.places()).chats.len(), 2);
    // Moved to the archive.
    home.codex(TWO, &codex_chat(true));
    home.put(&format!("codex/archived_sessions/rollout-{TWO}.jsonl"), &text(&codex_chat(true)));
    assert_eq!(list(&home.places()).chats.len(), 3);
}

/// A file can be cut off at any byte, because its program writes in it at this moment.
#[test]
fn a_file_cut_off_anywhere_never_breaks_it() {
    let home = Home::new();
    for (agent, whole) in [(AgentKind::Claude, text(&claude_chat())), (AgentKind::Codex, text(&codex_chat(true)))] {
        let mut most = 0;
        for cut in (0..whole.len()).step_by(7) {
            let file = home.put(&format!("cut-{ONE}.jsonl"), &whole[..cut]);
            let mut none = |_: &str, _: &str| None;
            let chat = read(agent, &file, r"C:\work\shop", &mut none).unwrap();
            assert!(chat.lines.len() + 4 >= most, "a longer file tells at least as much");
            most = most.max(chat.lines.len());
        }
    }
}

#[test]
fn broken_lines_and_letters_cost_only_that_line() {
    let home = Home::new();
    let mut bytes = text(&claude_chat());
    let junk = [
        &b"{\"type\":\"user\",\"message\":\n"[..],
        b"[1,2,3]\n",
        b"null\n",
        b"\n",
        b"\xff\xfe\x00\n",
        b"{\"uuid\":5}\n",
    ]
    .concat();
    let middle = bytes.iter().position(|b| *b == b'\n').unwrap() + 1;
    bytes.splice(middle..middle, junk);
    // A letter that isn't UTF-8 inside a message.
    let blue = bytes.windows(9).position(|w| w == b"it's blue").unwrap();
    bytes[blue + 5] = 0xff;
    home.put(&format!("claude/projects/x/{ONE}.jsonl"), &bytes);
    let chat = read_all(&list(&home.places()).chats[0]);
    assert_eq!(told(&chat)[0], "user Make the button blue [\"1/picture.png\"]");
    assert!(told(&chat).contains(&"agent Done, it's \u{fffd}lue.".to_string()), "{:?}", told(&chat));
    assert_eq!(chat.broken, 5);
    // Two lines that name each other go round only once.
    let round =
        [line("user", 1, Some(2), json!("a")), line("assistant", 2, Some(1), json!([{ "type": "text", "text": "b" }]))];
    let file = home.claude("round", ONE, &round);
    assert_eq!(read(AgentKind::Claude, &file, "", &mut |_, _| None).unwrap().lines.len(), 4);
}

#[test]
fn a_huge_file_is_listed_at_once_and_read_whole() {
    let home = Home::new();
    let mut lines = vec![line("user", 1, None, json!("Begin"))];
    let big = "x".repeat(1 << 20);
    for i in 2..60 {
        let (kind, content) = if i % 2 == 0 {
            ("assistant", use_of(&format!("t{i}"), "Bash", json!({ "command": "x" })))
        } else {
            ("user", result(&format!("t{}", i - 1), &big))
        };
        lines.push(line(kind, i, Some(i - 1), content));
    }
    home.claude("big", ONE, &lines);
    let began = std::time::Instant::now();
    let all = list(&home.places());
    assert!(began.elapsed().as_millis() < 500, "{:?}", began.elapsed());
    let chat = read_all(&all.chats[0]);
    let long = |l: &&Line| matches!(&l.body, Body::StepDone { output: Some(o), step, .. } if o.len() == 1 << 20 && step.kind == StepKind::Command);
    assert_eq!(chat.lines.iter().filter(long).count(), 29);
}

#[test]
fn reading_changes_nothing() {
    let home = Home::new();
    let files = [home.claude("a", ONE, &claude_chat()), home.codex(TWO, &codex_chat(true))];
    let see = |f: &Path| (fs::read(f).unwrap(), fs::metadata(f).unwrap().modified().unwrap());
    let before: Vec<_> = files.iter().map(|f| see(f)).collect();
    for c in &list(&home.places()).chats {
        read_all(c);
    }
    assert!(files.iter().map(|f| see(f)).collect::<Vec<_>>() == before);
}

/// `SAVRION_READ_CHATS`: a folder with `claude` and `codex`, filled by the tests of the agents crate that start the installed
/// programs. Never the user's own.
#[test]
#[ignore = "needs files that the installed programs made"]
fn real_files_read_well() {
    let from = PathBuf::from(std::env::var_os("SAVRION_READ_CHATS").unwrap());
    for (agent, name) in [(AgentKind::Claude, "claude"), (AgentKind::Codex, "codex")] {
        for f in fs::read_dir(from.join(name)).unwrap().flatten() {
            let chat = read(agent, &f.path(), "", &mut |_, _| None).unwrap();
            let told = told(&chat);
            println!("{told:#?}\n{:#?}", diffs(&chat));
            assert_eq!(chat.broken, 0);
            assert_eq!(told[0], "user FIRST run:work []");
            assert!(told.contains(&"agent All changed.".to_string()));
            assert!(diffs(&chat)[0].contains("-two\n+TWO"), "{:?}", diffs(&chat));
        }
    }
}

/// Since Claude Code has these tools, each of them tells one change of the list.
#[test]
fn a_list_of_single_changes_is_one_list() {
    let home = Home::new();
    let made = |id: u32, of: &str, n: &str| {
        with(line("user", id, Some(id - 1), result(of, "ok")), "toolUseResult", json!({ "task": { "id": n } }))
    };
    let lines = [
        line("user", 1, None, json!("Go")),
        line("assistant", 2, Some(1), use_of("a", "TaskCreate", json!({ "subject": "Look", "description": "" }))),
        made(3, "a", "1"),
        line("assistant", 4, Some(3), use_of("b", "TaskCreate", json!({ "subject": "Build", "description": "" }))),
        made(5, "b", "2"),
        line("assistant", 6, Some(5), use_of("c", "TaskUpdate", json!({ "taskId": "1", "status": "completed" }))),
        with(line("user", 7, Some(6), result("c", "ok")), "toolUseResult", json!({ "success": true, "taskId": "1" })),
    ];
    home.claude("shop", ONE, &lines);
    let found = list(&home.places());
    assert_eq!(told(&read_all(&found.chats[0])), ["user Go []", "todo 1", "todo 2", "todo 2", "done 6000"]);
}
