//! `<codex>/sessions/<year>/<month>/<day>/rollout-….jsonl`, and `archived_sessions`. Each line is an event (`event_msg`) or
//! what went to the model and came back (`response_item`). Most things stand in both, and older versions have only one.

use crate::text::{self, Teller, str};
use crate::{Chat, Found, Head, Keep, Later, claude, stamp};
use protocol::{AgentKind, Body, Step, StepKind};
use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

pub fn files(codex: &Path) -> Vec<PathBuf> {
    fn all(dir: &Path, deep: u8, found: &mut Vec<PathBuf>) {
        for e in fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = e.path();
            // Never through a link: that can go round and round.
            let folder = e.file_type().is_ok_and(|t| t.is_dir());
            let name = e.file_name().to_string_lossy().into_owned();
            if folder && deep > 0 {
                all(&path, deep - 1, found);
            } else if name.starts_with("rollout-") && name.contains(".jsonl") {
                found.push(path);
            }
        }
    }
    let mut found = vec![];
    all(&codex.join("sessions"), 3, &mut found);
    all(&codex.join("archived_sessions"), 3, &mut found);
    found
}

/// The names that the user or Codex gave. The last one of a chat counts.
pub fn names(codex: &Path) -> HashMap<String, String> {
    let mut names = HashMap::new();
    let _ = text::lines(&codex.join("session_index.jsonl"), |_, line| {
        if let Some(v) = text::json(line) {
            names.insert(str(&v, "id").into(), str(&v, "thread_name").into());
        }
        true
    });
    names
}

/// What the user typed, without what Codex or an editor put around it.
fn typed(t: &str) -> String {
    let start = t.trim_start();
    let theirs = [
        "<environment_context",
        "<user_instructions",
        "# AGENTS.md instructions",
        "<INSTRUCTIONS>",
        "<turn_aborted",
        "<skill>",
        "<subagent_notification",
        "<user_shell_command",
        "<permissions",
        "<collaboration_mode",
    ];
    if theirs.iter().any(|s| start.starts_with(s)) {
        return String::new();
    }
    // Editors put what is open in front of the message.
    start.rsplit_once("## My request for Codex:").map_or(start, |(_, own)| own).trim().into()
}

/// The message of the user in this line. The second one is true for an event, which is the better one of the two.
fn message(v: &Value) -> Option<(String, bool)> {
    let p = &v["payload"];
    let (text, event) = match (str(v, "type"), str(p, "type")) {
        ("event_msg", "user_message") => (typed(str(p, "message")), true),
        ("response_item", "message") if p["role"] == "user" => {
            let own = parts(&p["content"]).into_iter().map(|t| typed(&t)).filter(|t| !t.is_empty());
            (own.collect::<Vec<_>>().join("\n\n"), false)
        }
        _ => return None,
    };
    Some((text, event)).filter(|(t, _)| !t.is_empty())
}

struct Meta {
    session: String,
    cwd: String,
    ours: bool,
    helper: bool,
    began: Option<u64>,
}

pub fn head(file: &Path, names: &HashMap<String, String>, show: impl FnOnce(&str) -> String) -> Head {
    let Some((size, modified)) = stamp(file) else {
        return Head::Broken;
    };
    let (mut meta, mut first, mut any): (Option<Meta>, _, _) = (None, String::new(), false);
    let read = text::lines(file, |_, line| {
        let Some(v) = text::json(line) else {
            return true;
        };
        any |= v.is_object();
        if meta.is_none() && v["type"] == "session_meta" {
            let p = &v["payload"];
            meta = Some(Meta {
                session: str(p, "id").into(),
                cwd: str(p, "cwd").into(),
                ours: p["originator"] == "savrion",
                helper: p["source"].get("subagent").is_some() || p["thread_source"] == "subagent",
                began: text::millis(str(p, "timestamp")).or_else(|| text::millis(str(&v, "timestamp"))),
            });
        }
        if let Some((text, _)) = message(&v) {
            first = text;
        }
        // Nothing more to know about what doesn't come along.
        first.is_empty() && !meta.as_ref().is_some_and(|m| m.ours || m.helper)
    });
    let Some(meta) = meta.filter(|m| read.is_ok() && text::is_session(&m.session)) else {
        return if size == 0 { Head::Empty } else { Head::Broken };
    };
    match meta {
        Meta { helper: true, .. } => return Head::Helper,
        Meta { ours: true, .. } => return Head::Ours,
        _ if first.is_empty() => return Head::Empty,
        _ => {}
    }
    let last = text::tail(file, size).iter().find_map(|v| text::millis(str(v, "timestamp"))).unwrap_or(modified);
    let name = names.get(&meta.session).filter(|n| !n.trim().is_empty()).unwrap_or(&first);
    let title = show(name);
    Head::Chat(Box::new(Found {
        agent: AgentKind::Codex,
        title_changed: title != *name,
        title,
        session: meta.session,
        file: file.into(),
        cwd: meta.cwd,
        began: meta.began.unwrap_or(last).min(last),
        last,
        size,
        modified,
        root: None,
        leaf: None,
    }))
}

/// All texts of a message or an output.
fn parts(content: &Value) -> Vec<String> {
    if let Some(t) = content.as_str() {
        return vec![t.into()];
    }
    content.as_array().into_iter().flatten().filter_map(|c| c["text"].as_str().map(Into::into)).collect()
}

pub fn read(file: &Path, cwd: &str, keep: Keep) -> std::io::Result<Chat> {
    let (mut r, _) = tell(file, u64::MAX, cwd, Teller::new(keep))?;
    r.t.end(None);
    Ok(r.t.chat)
}

pub fn later(file: &Path, cwd: &str, (from, whole): (u64, bool), name: &str, keep: Keep) -> std::io::Result<Later> {
    let mut t = Teller::new(keep);
    (t.name, t.from, t.line) = (name.into(), None, (from, from));
    let (r, end) = tell(file, from, cwd, t)?;
    Ok(r.t.later(whole, end, r.back))
}

/// The part that was asked for begins at `begin`. Also gives where the last whole line ends.
fn tell<'a>(file: &Path, begin: u64, cwd: &str, t: Teller<'a>) -> std::io::Result<(Reader<'a>, u64)> {
    // Which of the two this file has, so nothing is there twice.
    let (mut by_event, mut by_item) = (false, false);
    text::lines(file, |_, line| {
        let is = |word: &str, yes: &dyn Fn(&Value) -> bool| {
            text::has_word(line, word) && text::json(line).is_some_and(|v| yes(&v))
        };
        by_event = by_event || is("\"user_message\"", &|v| message(v).is_some_and(|m| m.1));
        by_item = by_item || is("\"assistant\"", &|v| v["payload"]["role"] == "assistant");
        !(by_event && by_item)
    })?;
    let mut r = Reader {
        t,
        cwd: cwd.into(),
        by_event,
        by_item,
        steps: HashMap::new(),
        pictures: vec![],
        users: vec![],
        back: false,
    };
    let piece = begin < u64::MAX;
    let (mut broken, mut end) = (0, 0);
    text::lines(file, |pos, line| {
        // It is being written.
        if piece && !line.ends_with(b"\n") {
            return false;
        }
        end = pos + line.len() as u64;
        r.t.line = (pos, end);
        if pos >= begin {
            r.t.begins();
        }
        match text::json(line) {
            Some(v) => r.line(&v),
            None => broken += u32::from((!piece || pos >= begin) && !text::blank(line)),
        }
        true
    })?;
    r.t.chat.broken = broken;
    Ok((r, end))
}

/// Codex's own file of this chat.
pub fn file_of(codex: &Path, session: &str) -> Option<PathBuf> {
    let end = format!("-{session}.jsonl");
    let its = |f: &PathBuf| f.file_name().is_some_and(|n| n.to_string_lossy().ends_with(&end));
    files(codex).into_iter().filter(its).max_by_key(|f| stamp(f).map(|s| s.1))
}

/// Every message of the user in this file, in order, without what they took back.
pub fn told(file: &Path) -> std::io::Result<Vec<String>> {
    // Most files have each message twice.
    let (mut events, mut items) = (vec![], vec![]);
    text::lines(file, |_, line| {
        if ["\"user_message\"", "\"user\"", "\"thread_rolled_back\""].iter().any(|w| text::has_word(line, w)) {
            let v = text::json(line).unwrap_or_default();
            if v["payload"]["type"] == "thread_rolled_back" {
                let n = v["payload"]["num_turns"].as_u64().unwrap_or(0) as usize;
                for all in [&mut events, &mut items] {
                    all.truncate(all.len().saturating_sub(n));
                }
            }
            match message(&v) {
                Some((text, true)) => events.push(text),
                Some((text, false)) => items.push(text),
                None => {}
            }
        }
        true
    })?;
    Ok(if events.is_empty() { items } else { events })
}

struct Reader<'a> {
    t: Teller<'a>,
    cwd: String,
    by_event: bool,
    by_item: bool,
    /// Steps that wait for what they gave back: one for each file of a patch.
    steps: HashMap<String, (Vec<Step>, u64)>,
    /// Pictures of the message that comes next.
    pictures: Vec<String>,
    /// Where each message of the user stands in the lines, to take turns back.
    users: Vec<usize>,
    /// Turns from before the part that was asked for were taken back.
    back: bool,
}

impl Reader<'_> {
    fn line(&mut self, v: &Value) {
        let p = &v["payload"];
        self.t.time(str(v, "timestamp"));
        if v["type"] == "response_item" && p["role"] == "user" {
            for url in p["content"].as_array().into_iter().flatten().filter_map(|c| c["image_url"].as_str()) {
                self.pictures.extend(self.t.data_url(url));
            }
        }
        if let Some((text, event)) = message(v) {
            if event == self.by_event {
                let files = std::mem::take(&mut self.pictures);
                // The end of the turn before it belongs to what stays.
                self.t.end(None);
                self.users.push(self.t.chat.lines.len());
                self.t.user(text, files);
            }
            return;
        }
        match (str(v, "type"), str(p, "type")) {
            ("compacted", _) => self.t.add(Body::Compacted {}),
            ("event_msg", kind) => self.event(kind, p),
            ("response_item", kind) => self.item(kind, p),
            _ => {}
        }
    }

    fn event(&mut self, kind: &str, p: &Value) {
        match kind {
            "agent_message" if !self.by_item => self.t.agent(str(p, "message")),
            "task_complete" | "turn_complete" => self.t.over(p["duration_ms"].as_u64()),
            "turn_aborted" => self.t.stopped(),
            "patch_apply_end" => {
                let Some((steps, _)) = self.steps.get_mut(str(p, "call_id")) else {
                    return;
                };
                for (path, c) in p["changes"].as_object().into_iter().flatten() {
                    let file = text::short(&self.cwd, path);
                    for s in steps.iter_mut().filter(|s| s.file.as_ref() == Some(&file)) {
                        s.diff = Some(changed(&file, c)).filter(|d| !d.is_empty());
                    }
                }
            }
            "thread_rolled_back" => {
                // The user went back to an older message: what came after it isn't part of the chat anymore.
                let n = p["num_turns"].as_u64().unwrap_or(0) as usize;
                let keep = self.users.len().saturating_sub(n);
                if let Some(&at) = self.users.get(keep) {
                    self.t.end(None);
                    self.t.chat.lines.truncate(at);
                    self.back |= self.t.goes_back(at);
                    self.users.truncate(keep);
                    self.steps.clear();
                }
            }
            _ => {}
        }
    }

    fn item(&mut self, kind: &str, p: &Value) {
        match kind {
            "message" if p["role"] == "assistant" => self.t.agent(&parts(&p["content"]).join("\n")),
            "reasoning" => self.t.thinking(&parts(&p["summary"]).join("\n\n")),
            "function_call" => {
                let input = str(p, "arguments");
                let v = serde_json::from_str(input).unwrap_or(Value::Null);
                self.call(p, str(p, "name"), &v, input);
            }
            "custom_tool_call" => self.call(p, str(p, "name"), &Value::Null, str(p, "input")),
            "local_shell_call" => self.call(p, "shell", &p["action"], ""),
            "web_search_call" => {
                self.t.working();
                let query = p["action"]["query"].as_str().unwrap_or("the web");
                let step = text::step(&self.t.id(), StepKind::Web, query);
                self.t.add(Body::StepStarted { step: step.clone() });
                self.t.add(Body::StepDone { step, ok: true, ms: 0, output: None, full: None, code: None });
            }
            "function_call_output" | "custom_tool_call_output" | "local_shell_call_output" => self.done(p),
            _ => {}
        }
    }

    fn call(&mut self, p: &Value, name: &str, v: &Value, raw: &str) {
        self.t.working();
        if name == "update_plan" {
            return self.t.add(Body::Todo { items: claude::todo(&v["plan"]) });
        }
        let id = self.t.id();
        let command = match &v["command"] {
            Value::Null => str(v, "cmd").to_string(),
            c => line_of(c),
        };
        let files = [raw, &command].into_iter().find(|t| t.contains("*** Begin Patch")).map(patch).unwrap_or_default();
        let mut steps = vec![];
        for (i, (path, hunks)) in files.into_iter().enumerate() {
            let file = text::short(&self.cwd, &path);
            steps.push(text::edit(&format!("{id}-{i}"), file.clone(), heading(&file, &hunks)));
        }
        if steps.is_empty() {
            let mut step = if !command.is_empty() {
                text::step(&id, StepKind::Command, command)
            } else if name == "view_image" {
                let file = text::short(&self.cwd, str(v, "path"));
                Step { file: Some(file.clone()), ..text::step(&id, StepKind::Picture, file) }
            } else {
                let more = Some(raw.to_string()).filter(|r| !r.is_empty() && r != "{}");
                let name = name.strip_prefix("mcp__").map_or(name.into(), |n| n.replacen("__", ": ", 1));
                Step { more: more.into_iter().collect(), ..text::step(&id, StepKind::Tool, name) }
            };
            step.why = v["justification"].as_str().map(Into::into);
            steps.push(step);
        }
        for step in &steps {
            self.t.add(Body::StepStarted { step: step.clone() });
        }
        let call = p["call_id"].as_str().or(p["id"].as_str()).unwrap_or_default();
        self.steps.insert(call.into(), (steps, self.t.now()));
    }

    fn done(&mut self, p: &Value) {
        let Some((steps, began)) = self.steps.remove(str(p, "call_id")) else {
            return;
        };
        let out = &p["output"];
        let whole = parts(out.get("content").unwrap_or(out)).join("\n");
        let (text, code, took) = outcome(&whole);
        let ok = code.unwrap_or(0) == 0 && out["success"] != false;
        let ms = took.unwrap_or_else(|| self.t.now().saturating_sub(began));
        for step in steps {
            let quiet = ok && step.kind == StepKind::Edit;
            let output = Some(text.clone()).filter(|t| !quiet && !t.trim().is_empty());
            let code = code.filter(|_| step.kind == StepKind::Command);
            self.t.add(Body::StepDone { step, ok, ms, output, full: None, code });
        }
    }
}

/// `["bash", "-lc", "ls"]` is `ls`.
fn line_of(command: &Value) -> String {
    let Some(all) = command.as_array() else {
        return command.as_str().unwrap_or_default().into();
    };
    let all: Vec<&str> = all.iter().filter_map(Value::as_str).collect();
    match &all[..] {
        [_, "-lc" | "-c" | "-Command" | "/c", line] | [_, "-NoProfile", "-Command", line] => (*line).into(),
        _ => all.join(" "),
    }
}

/// Takes what Codex writes above an output apart: the output itself, the exit code and the time it took.
fn outcome(text: &str) -> (String, Option<i32>, Option<u64>) {
    let ms = |s: f64| (s * 1000.0) as u64;
    if let Ok(v) = serde_json::from_str::<Value>(text)
        && let Some(output) = v["output"].as_str()
    {
        let m = &v["metadata"];
        let code = m["exit_code"].as_i64().and_then(|c| c.try_into().ok());
        return (output.into(), code, m["duration_seconds"].as_f64().map(ms));
    }
    let Some((above, output)) = text.split_once("Output:\n").filter(|(above, _)| above.lines().count() <= 8) else {
        return (text.into(), None, None);
    };
    let after = |name: &str| above.lines().find_map(|l| l.strip_prefix(name)).map(str::trim);
    let code = after("Exit code:").or_else(|| after("Process exited with code")).and_then(|c| c.parse().ok());
    let took = after("Wall time:").and_then(|t| t.split(' ').next()?.parse().ok());
    (output.into(), code, took.map(ms))
}

fn heading(file: &str, hunks: &str) -> String {
    if hunks.is_empty() || hunks.starts_with("--- ") {
        return hunks.into();
    }
    format!("--- a/{file}\n+++ b/{file}\n{hunks}")
}

/// What really changed, with the numbers of the lines.
fn changed(file: &str, c: &Value) -> String {
    match str(c, "type") {
        "add" => text::unified(file, "", str(c, "content")),
        "delete" => text::unified(file, str(c, "content"), ""),
        _ => heading(file, str(c, "unified_diff")),
    }
}

/// The files of a patch with their changes, as the model wrote it. It names no lines, so they count from 1.
fn patch(text: &str) -> Vec<(String, String)> {
    let mut files: Vec<(String, Vec<Vec<&str>>)> = vec![];
    let begins = ["*** Add File: ", "*** Update File: ", "*** Delete File: "];
    for line in text.lines() {
        if let Some(path) = begins.iter().find_map(|s| line.strip_prefix(s)) {
            files.push((path.trim().into(), vec![]));
        } else if line.starts_with("*** End Patch") {
            break;
        } else if let Some((_, hunks)) = files.last_mut().filter(|_| !line.starts_with("*** ")) {
            let new = line.starts_with("@@");
            if new || hunks.is_empty() {
                hunks.push(vec![]);
            }
            if let Some(h) = hunks.last_mut().filter(|_| !new) {
                h.push(if line.is_empty() { " " } else { line });
            }
        }
    }
    let show = |hunk: &Vec<&str>| {
        let without = |sign: char| hunk.iter().filter(|l| !l.starts_with(sign)).count();
        let (old, new) = (without('+'), without('-'));
        let from = |n: usize| usize::from(n > 0);
        format!("@@ -{},{old} +{},{new} @@\n{}\n", from(old), from(new), hunk.join("\n"))
    };
    files.into_iter().map(|(f, h)| (f, h.iter().filter(|h| !h.is_empty()).map(show).collect())).collect()
}
