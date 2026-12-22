//! `<claude>/projects/<folder>/<session>.jsonl`. Every line names the one before it, because going back to an older message
//! makes a branch in the same file. The branch that ends last is the chat.

use crate::text::{self, Teller, str};
use crate::{Chat, Found, Head, Keep, Later, stamp};
use protocol::{AgentKind, Body, Problem, ProblemKind, Step, StepKind, TodoItem, TodoState};
use serde::Deserialize;
use serde::de::IgnoredAny;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

pub fn files(claude: &Path) -> Vec<PathBuf> {
    let all = |dir: &Path| fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path());
    all(&claude.join("projects"))
        .flat_map(|p| all(&p))
        .filter(|f| f.extension().is_some_and(|e| e == "jsonl"))
        .collect()
}

/// Lines that have something of the chat itself in them.
fn says(v: &Value) -> bool {
    matches!(str(v, "type"), "user" | "assistant") && v["isSidechain"] != true
}

/// What a name is worth: one that the user gave is better than one that Claude made.
fn named(v: &Value) -> Option<(u8, &str)> {
    let (worth, key) = match str(v, "type") {
        "custom-title" => (3, "customTitle"),
        "ai-title" => (2, "aiTitle"),
        "summary" => (1, "summary"),
        _ => return None,
    };
    Some((worth, str(v, key))).filter(|(_, n)| !n.trim().is_empty())
}

#[derive(Default)]
struct Top {
    cwd: String,
    first: String,
    name: (u8, String),
    root: Option<String>,
    began: Option<u64>,
    by: String,
    side: bool,
    /// At least one line could be read.
    any: bool,
}

impl Top {
    fn look(&mut self, v: &Value) {
        self.any |= v.is_object();
        self.side |= v["isSidechain"] == true;
        self.name(v);
        if self.cwd.is_empty() {
            self.cwd = str(v, "cwd").into();
        }
        if !says(v) {
            return;
        }
        self.began = self.began.or_else(|| text::millis(str(v, "timestamp")));
        self.root.get_or_insert_with(|| str(v, "uuid").into());
        if self.by.is_empty() {
            self.by = str(v, "entrypoint").into();
        }
        if self.first.is_empty() && v["type"] == "user" {
            self.first = said(v).0;
        }
    }

    fn name(&mut self, v: &Value) {
        if let Some((worth, name)) = named(v).filter(|(w, _)| *w >= self.name.0) {
            self.name = (worth, name.into());
        }
    }
}

pub fn head(file: &Path, show: impl FnOnce(&str) -> String) -> Head {
    let session = file.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    if session.starts_with("agent-") {
        return Head::Helper;
    }
    let Some((size, modified)) = stamp(file).filter(|_| text::is_session(&session)) else {
        return Head::Broken;
    };
    let mut top = Top::default();
    let read = text::lines(file, |_, line| {
        if let Some(v) = text::json(line) {
            top.look(&v);
        }
        top.first.is_empty() || top.cwd.is_empty()
    });
    if read.is_err() || (!top.any && size > 0) {
        return Head::Broken;
    }
    if top.first.is_empty() {
        return if top.side { Head::Helper } else { Head::Empty };
    }
    let end = text::tail(file, size);
    // The newest first, so the last one of the best kind is the first that is found.
    let mut best = top.name;
    let mut later = 0;
    for (worth, name) in end.iter().filter_map(named) {
        if worth > later && worth >= best.0 {
            best = (worth, name.into());
            later = worth;
        }
    }
    let last = end.iter().find(|v| says(v));
    // A chat that Savrion began and that went on in Claude itself isn't ours anymore.
    if last.map(|v| str(v, "entrypoint")).filter(|b| !b.is_empty()).unwrap_or(&top.by) == "savrion" {
        return Head::Ours;
    }
    let at = last.and_then(|v| text::millis(str(v, "timestamp"))).unwrap_or(modified);
    let title = if best.1.is_empty() { &top.first } else { &best.1 };
    let shown = show(title);
    Head::Chat(Box::new(Found {
        agent: AgentKind::Claude,
        session,
        file: file.into(),
        title_changed: shown != *title,
        title: shown,
        cwd: top.cwd,
        began: top.began.unwrap_or(at).min(at),
        last: at,
        size,
        modified,
        root: top.root.filter(|r| !r.is_empty()),
        leaf: last.map(|v| str(v, "uuid").to_string()),
    }))
}

/// What the user said in this line, without what the program put there, and the pictures with their kind.
fn said(v: &Value) -> (String, Vec<(&str, &str)>) {
    if ["isMeta", "isCompactSummary", "isVisibleInTranscriptOnly"].iter().any(|k| v[*k] == true) {
        return Default::default();
    }
    let content = &v["message"]["content"];
    let mut parts: Vec<String> = vec![];
    let mut pictures = vec![];
    if let Some(t) = content.as_str() {
        parts.extend(typed(t));
    }
    for b in content.as_array().into_iter().flatten() {
        match str(b, "type") {
            "text" => parts.extend(typed(str(b, "text"))),
            "image" => pictures.push((str(&b["source"], "media_type"), str(&b["source"], "data"))),
            _ => {}
        }
    }
    (parts.join("\n\n"), pictures)
}

/// Claude keeps commands, and what it tells the agent by itself, as messages of the user.
fn typed(t: &str) -> Option<String> {
    let start = t.trim_start();
    let theirs = ["<local-command", "<bash-stdout", "<bash-stderr", "<task-notification", "Caveat: The messages below"];
    if theirs.iter().any(|s| start.starts_with(s)) || start.starts_with("[Request interrupted by user") {
        return None;
    }
    if start.starts_with("<command-") {
        let name = text::inside(t, "command-name")?.trim();
        let args = text::inside(t, "command-args").unwrap_or_default().trim();
        // These only change the program, and say nothing to the agent.
        let quiet =
            ["/clear", "/exit", "/quit", "/model", "/login", "/logout", "/resume", "/config", "/status", "/cost"];
        return (!quiet.contains(&name)).then(|| format!("{name} {args}").trim().into());
    }
    if let Some(command) = text::inside(t, "bash-input") {
        return Some(format!("!{}", command.trim()));
    }
    let names = ["system-reminder", "ide_opened_file", "ide_selection", "ide_diagnostics"];
    let own = names.iter().fold(t.to_string(), |t, n| text::without(&t, n));
    Some(own.trim().to_string()).filter(|t| !t.is_empty())
}

/// What decides whether a line belongs to the chat. Read without keeping the rest: pictures and whole files stand in it.
#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct Light {
    r#type: Option<String>,
    subtype: Option<String>,
    uuid: Option<String>,
    parent_uuid: Option<String>,
    logical_parent_uuid: Option<String>,
    #[serde(rename = "sourceToolAssistantUUID")]
    source: Option<String>,
    is_sidechain: Option<bool>,
    tool_use_result: Option<IgnoredAny>,
    message: Option<Named>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Named {
    id: Option<String>,
}

struct Place {
    pos: u64,
    len: usize,
    light: Light,
}

/// The places in the file of the lines of this chat, in order, and how many lines nobody can read.
fn branch(file: &Path) -> std::io::Result<(Vec<(u64, usize)>, u32)> {
    branch_from(file, 0).map(|b| (b.lines, b.broken))
}

struct Branch {
    lines: Vec<(u64, usize)>,
    broken: u32,
    /// Where the last whole line ends.
    end: u64,
    /// The last thing that was said before `begin` isn't part of the chat anymore.
    back: bool,
}

/// `begin`: only broken lines from there on count.
fn branch_from(file: &Path, begin: u64) -> std::io::Result<Branch> {
    let (mut all, mut broken, mut end): (Vec<Place>, u32, u64) = (vec![], 0, 0);
    text::lines(file, |pos, line| {
        // It is being written.
        if begin > 0 && !line.ends_with(b"\n") {
            return false;
        }
        end = pos + line.len() as u64;
        let light =
            serde_json::from_slice::<Light>(line).or_else(|_| serde_json::from_str(&String::from_utf8_lossy(line)));
        match light {
            Ok(light) => all.push(Place { pos, len: line.len(), light }),
            Err(_) => broken += u32::from(pos >= begin && !text::blank(line)),
        }
        true
    })?;
    let says = |l: &Light| matches!(l.r#type.as_deref(), Some("user" | "assistant")) && l.is_sidechain != Some(true);
    let mut at: HashMap<&str, usize> = HashMap::new();
    for (i, p) in all.iter().enumerate() {
        if let Some(id) = &p.light.uuid {
            at.entry(id).or_insert(i);
        }
    }
    let mut mine: HashSet<usize> = HashSet::new();
    let mut next = all.iter().rposition(|p| says(&p.light));
    while let Some(i) = next.filter(|i| mine.insert(*i)) {
        let l = &all[i].light;
        // After summing up there is no line before it, only one that it follows.
        let before = l.parent_uuid.as_ref().or(l.logical_parent_uuid.as_ref());
        next = before.and_then(|id| {
            let above = || all[..i].iter().rposition(|p| says(&p.light));
            // The line it names is broken or gone: then the one above it is the best guess.
            at.get(id.as_str()).copied().or_else(above)
        });
    }
    // Steps that ran at the same time are branches too, with the same message above them.
    let of = |l: &Light| l.message.as_ref().and_then(|m| m.id.clone());
    let messages: HashSet<String> = mine.iter().filter_map(|i| of(&all[*i].light)).collect();
    let mut used: HashSet<&str> = mine.iter().filter_map(|i| all[*i].light.uuid.as_deref()).collect();
    let mut lines = vec![];
    for (i, p) in all.iter().enumerate() {
        let l = &p.light;
        let same = of(l).is_some_and(|id| messages.contains(&id));
        let from = l.source.as_ref().or(l.parent_uuid.as_ref());
        let result = l.tool_use_result.is_some() && from.is_some_and(|f| used.contains(f.as_str()));
        let new = l.uuid.as_ref().is_some_and(|id| !used.contains(id.as_str()));
        // The end of the last turn: no line comes after it yet that names it.
        let ends = begin > 0
            && l.subtype.as_deref() == Some("turn_duration")
            && l.parent_uuid.as_ref().is_some_and(|b| used.contains(b.as_str()));
        if mine.contains(&i) || ends || (says(l) && new && (same || result)) {
            used.extend(l.uuid.as_deref());
            lines.push((p.pos, p.len));
        }
    }
    let last = all.iter().rev().find(|p| p.pos < begin && says(&p.light)).map(|p| p.pos);
    let back = last.is_some_and(|at| !lines.iter().any(|l| l.0 == at));
    Ok(Branch { lines, broken, end, back })
}

type Steps = HashMap<String, (Step, u64)>;

pub fn read(file: &Path, cwd: &str, keep: Keep) -> std::io::Result<Chat> {
    let (lines, broken) = branch(file)?;
    let mut t = Teller::new(keep);
    t.chat.broken = broken;
    tell(file, &lines, u64::MAX, cwd, &mut t)?;
    t.end(None);
    Ok(t.chat)
}

pub fn later(file: &Path, cwd: &str, (from, whole): (u64, bool), name: &str, keep: Keep) -> std::io::Result<Later> {
    let b = branch_from(file, from)?;
    let mut t = Teller::new(keep);
    (t.name, t.from, t.chat.broken) = (name.into(), None, b.broken);
    t.line = (from, from);
    tell(file, &b.lines, from, cwd, &mut t)?;
    Ok(t.later(whole, b.end, b.back))
}

/// Tells these lines. The part that was asked for begins at `begin`.
fn tell(file: &Path, lines: &[(u64, usize)], begin: u64, cwd: &str, t: &mut Teller) -> std::io::Result<()> {
    let mut from = File::open(file)?;
    let (mut steps, mut tasks) = (Steps::new(), Tasks::default());
    for &(pos, len) in lines {
        t.line = (pos, pos + len as u64);
        if pos >= begin {
            t.begins();
        }
        let mut line = vec![0; len];
        from.seek(SeekFrom::Start(pos))?;
        from.read_exact(&mut line)?;
        let Some(v) = text::json(&line) else { continue };
        t.time(str(&v, "timestamp"));
        match str(&v, "type") {
            "assistant" => assistant(t, &v, cwd, &mut steps, &mut tasks),
            "user" => user(t, &v, cwd, &mut steps, &mut tasks),
            "system" if v["subtype"] == "compact_boundary" => t.add(Body::Compacted {}),
            "system" if v["subtype"] == "turn_duration" => t.over(v["durationMs"].as_u64()),
            // Sent while it worked.
            "attachment" => {
                if let Some(text) = queued(&v) {
                    t.user(text, vec![]);
                }
            }
            _ => {}
        }
    }
    Ok(())
}

/// What the user said while it worked.
fn queued(v: &Value) -> Option<String> {
    let a = &v["attachment"];
    let own = a["type"] == "queued_command" && matches!(str(a, "commandMode"), "" | "prompt");
    a["prompt"].as_str().filter(|_| own).and_then(typed)
}

/// Every message of the user in this file, in order. The rest of the chat isn't looked at, so it's quick.
pub fn told(file: &Path) -> std::io::Result<Vec<String>> {
    let mut all = vec![];
    text::lines(file, |_, line| {
        if text::has_word(line, "\"user\"") || text::has_word(line, "\"queued_command\"") {
            let v = text::json(line).filter(|v| v["isSidechain"] != true).unwrap_or_default();
            all.extend(match str(&v, "type") {
                "user" => Some(said(&v).0).filter(|t| !t.is_empty()),
                "attachment" => queued(&v),
                _ => None,
            });
        }
        true
    })?;
    Ok(all)
}

fn assistant(t: &mut Teller, v: &Value, cwd: &str, steps: &mut Steps, tasks: &mut Tasks) {
    let blocks = v["message"]["content"].as_array();
    if v["isApiErrorMessage"] == true {
        let detail: Vec<&str> = blocks.into_iter().flatten().map(|b| str(b, "text")).collect();
        let text = "The agent stopped here with an error.".into();
        return t.failed(Problem { kind: ProblemKind::Other, text, detail: Some(detail.join("\n")) });
    }
    for b in blocks.into_iter().flatten() {
        match str(b, "type") {
            "text" if str(b, "text") != "No response requested." => t.agent(str(b, "text")),
            "thinking" => t.thinking(str(b, "thinking")),
            "tool_use" | "server_tool_use" => {
                t.working();
                if b["name"] == "TodoWrite" {
                    t.add(Body::Todo { items: todo(&b["input"]["todos"]) });
                    continue;
                }
                if tasks.called(str(b, "id"), str(b, "name"), &b["input"]) {
                    continue;
                }
                let step = tool(&t.id(), str(b, "name"), &b["input"], cwd);
                t.add(Body::StepStarted { step: step.clone() });
                steps.insert(str(b, "id").into(), (step, t.now()));
            }
            _ => {}
        }
    }
}

fn user(t: &mut Teller, v: &Value, cwd: &str, steps: &mut Steps, tasks: &mut Tasks) {
    let blocks = v["message"]["content"].as_array();
    for b in blocks.into_iter().flatten().filter(|b| b["type"] == "tool_result") {
        if let Some(items) = tasks.done(str(b, "tool_use_id"), b["is_error"] != true, &v["toolUseResult"]) {
            t.add(Body::Todo { items });
        }
        let Some((mut step, began)) = steps.remove(str(b, "tool_use_id")) else {
            continue;
        };
        let result = &v["toolUseResult"];
        if let Some(diff) = patched(result, cwd).filter(|_| step.kind == StepKind::Edit) {
            step.diff = Some(diff);
        }
        let ok = b["is_error"] != true;
        // What an edit and a read say back is only for the agent.
        let quiet = ok && matches!(step.kind, StepKind::Edit | StepKind::Read);
        let output = text::without(&words(&b["content"]), "system-reminder");
        let output = Some(output).filter(|o| !quiet && !o.trim().is_empty());
        let ms = t.now().saturating_sub(began);
        t.add(Body::StepDone { step, ok, ms, output, full: None, code: None });
    }
    if words(&v["message"]["content"]).trim_start().starts_with("[Request interrupted by user") {
        return t.stopped();
    }
    let (text, pictures) = said(v);
    let files = pictures.into_iter().filter_map(|(kind, data)| t.picture(kind, data)).collect();
    t.user(text, files);
}

/// The text of a message or of what a step gave back.
fn words(content: &Value) -> String {
    let parts = content.as_array().into_iter().flatten().filter_map(|b| b["text"].as_str());
    content.as_str().map_or_else(|| parts.collect::<Vec<_>>().join("\n"), Into::into)
}

/// The diff with the real line numbers, as Claude saved it.
fn patched(result: &Value, cwd: &str) -> Option<String> {
    let file = text::short(cwd, result["filePath"].as_str()?);
    let hunks = result["structuredPatch"].as_array().filter(|h| !h.is_empty());
    let Some(hunks) = hunks else {
        let new = result["content"].as_str().filter(|_| result["type"] == "create")?;
        return Some(text::unified(&file, "", new));
    };
    let mut diff = format!("--- a/{file}\n+++ b/{file}\n");
    for h in hunks {
        let n = |key: &str| h[key].as_u64().unwrap_or(0);
        let [a, b, c, d] = ["oldStart", "oldLines", "newStart", "newLines"].map(n);
        diff += &format!("@@ -{a},{b} +{c},{d} @@\n");
        for l in h["lines"].as_array()?.iter().filter_map(Value::as_str) {
            diff += l.trim_end_matches('\r');
            diff.push('\n');
        }
    }
    Some(diff)
}

/// A whole list, as `TodoWrite` and `update_plan` of Codex tell it. Codex' app server writes `inProgress`.
pub fn todo(items: &Value) -> Vec<TodoItem> {
    let one = |i: &Value| TodoItem {
        text: ["content", "step"].iter().find_map(|k| i[*k].as_str()).unwrap_or_default().into(),
        state: match str(i, "status") {
            "completed" => TodoState::Done,
            "in_progress" | "inProgress" => TodoState::Doing,
            _ => TodoState::Open,
        },
    };
    items.as_array().into_iter().flatten().map(one).collect()
}

/// Claude's list since it has `TaskCreate` and `TaskUpdate`: each tells one change, so the whole list is kept here. What
/// goes in is in the call, and the number of a new task only in its result.
/// https://code.claude.com/docs/en/agent-sdk/todo-tracking
#[derive(Default)]
pub struct Tasks {
    list: Vec<(String, TodoItem)>,
    /// What was asked and has no result yet, by the number of the call.
    open: HashMap<String, (String, Value)>,
}

impl Tasks {
    /// False: another tool.
    pub fn called(&mut self, id: &str, name: &str, input: &Value) -> bool {
        let its = ["TaskCreate", "TaskUpdate", "TaskList", "TaskGet"].contains(&name);
        if its {
            self.open.insert(id.into(), (name.into(), input.clone()));
        }
        its
    }

    /// `result` is the structured one that stands beside the message. Gives the whole list if something in it changed.
    pub fn done(&mut self, id: &str, ok: bool, result: &Value) -> Option<Vec<TodoItem>> {
        let (name, input) = self.open.remove(id)?;
        let before = self.items();
        match name.as_str() {
            _ if !ok || result["success"] == false => {}
            // The number can be one we have: a chat that goes on in a new one can count from the start again.
            "TaskCreate" => {
                self.has(&json!({ "id": result["task"]["id"], "subject": input["subject"], "status": "pending" }))
            }
            // The model sometimes gives the number another name, and Claude Code takes that.
            "TaskUpdate" => {
                let mut new = input.clone();
                new["id"] =
                    ["taskId", "task_id", "id"].iter().map(|k| &input[*k]).find(|v| !v.is_null()).cloned().into();
                self.has(&new);
            }
            "TaskGet" => self.has(&result["task"]),
            _ => {
                if let Some(all) = result["tasks"].as_array() {
                    self.list.clear();
                    all.iter().for_each(|t| self.has(t));
                }
            }
        }
        let now = self.items();
        (now != before).then_some(now)
    }

    pub fn items(&self) -> Vec<TodoItem> {
        self.list.iter().map(|(_, t)| t.clone()).collect()
    }

    /// Takes over what `new` says about one task. One that nobody saw begin has no words, so it needs a `subject`.
    fn has(&mut self, new: &Value) {
        let id = match &new["id"] {
            Value::String(s) if !s.is_empty() => s.clone(),
            Value::Number(n) => n.to_string(),
            _ => return,
        };
        let at = self.list.iter().position(|(i, _)| *i == id);
        let state = match str(new, "status") {
            "deleted" => {
                self.list.retain(|(i, _)| *i != id);
                return;
            }
            "completed" => Some(TodoState::Done),
            "in_progress" => Some(TodoState::Doing),
            "pending" => Some(TodoState::Open),
            _ => None,
        };
        let text = new["subject"].as_str().filter(|t| !t.trim().is_empty());
        match (at, text) {
            (Some(at), text) => {
                let item = &mut self.list[at].1;
                if let Some(text) = text {
                    item.text = text.into();
                }
                item.state = state.unwrap_or(item.state);
            }
            (None, Some(text)) => {
                let item = TodoItem { text: text.into(), state: state.unwrap_or(TodoState::Open) };
                self.list.push((id, item));
            }
            (None, None) => {}
        }
    }
}

/// The list as it was at the end of this chat, or just after its message `at`.
pub fn tasks(file: &Path, at: Option<&str>) -> std::io::Result<Tasks> {
    let mut tasks = Tasks::default();
    let (lines, _) = branch(file)?;
    let mut from = File::open(file)?;
    for (pos, len) in lines {
        let mut line = vec![0; len];
        from.seek(SeekFrom::Start(pos))?;
        from.read_exact(&mut line)?;
        // Most lines have nothing to do with it, and some are very long.
        let its = text::has_word(&line, "\"Task") || (!tasks.open.is_empty() && text::has_word(&line, "tool_result"));
        let last = at.is_some_and(|at| text::has_word(&line, at));
        if !its && !last {
            continue;
        }
        let Some(v) = text::json(&line) else { continue };
        for b in v["message"]["content"].as_array().into_iter().flatten() {
            match str(b, "type") {
                "tool_use" => drop(tasks.called(str(b, "id"), str(b, "name"), &b["input"])),
                "tool_result" => {
                    drop(tasks.done(str(b, "tool_use_id"), b["is_error"] != true, &v["toolUseResult"]));
                }
                _ => {}
            }
        }
        if at.is_some_and(|at| v["uuid"] == at) {
            break;
        }
    }
    Ok(tasks)
}

fn tool(id: &str, name: &str, input: &Value, cwd: &str) -> Step {
    let get = |key: &str| str(input, key);
    let file = || text::short(cwd, get(if name == "NotebookEdit" { "notebook_path" } else { "file_path" }));
    let some = |key: &str| Some(get(key).to_string()).filter(|s| !s.is_empty());
    let edit = |before: &str, after: &str| text::edit(id, file(), text::unified(&file(), before, after));
    match name {
        "Read" => Step { file: Some(file()), ..text::step(id, StepKind::Read, file()) },
        "Glob" => text::step(id, StepKind::Read, get("pattern")),
        "Grep" => text::step(id, StepKind::Read, format!("\"{}\"", get("pattern"))),
        "Edit" => edit(get("old_string"), get("new_string")),
        "Write" => edit("", get("content")),
        "NotebookEdit" => edit("", get("new_source")),
        "MultiEdit" => {
            let one = |e: &Value| text::unified(&file(), str(e, "old_string"), str(e, "new_string"));
            text::edit(id, file(), input["edits"].as_array().into_iter().flatten().map(one).collect())
        }
        "Bash" | "PowerShell" => Step { why: some("description"), ..text::step(id, StepKind::Command, get("command")) },
        "WebFetch" => Step { why: some("prompt"), ..text::step(id, StepKind::Web, get("url")) },
        "WebSearch" | "web_search" => text::step(id, StepKind::Web, get("query")),
        "ExitPlanMode" => {
            Step { more: some("plan").into_iter().collect(), ..text::step(id, StepKind::Plan, "Its plan") }
        }
        "Task" | "Agent" => {
            Step { why: some("prompt"), ..text::step(id, StepKind::Tool, format!("Subagent: {}", get("description"))) }
        }
        "AskUserQuestion" => {
            let all = input["questions"].as_array().into_iter().flatten().map(|q| str(q, "question"));
            text::step(id, StepKind::Tool, format!("Asked: {}", all.collect::<Vec<_>>().join(" ")))
        }
        _ => {
            let shown = name.strip_prefix("mcp__").map_or(name.to_string(), |n| n.replacen("__", ": ", 1));
            let more = input.as_object().filter(|o| !o.is_empty()).map(|_| input.to_string());
            Step { more: more.into_iter().collect(), ..text::step(id, StepKind::Tool, shown) }
        }
    }
}
