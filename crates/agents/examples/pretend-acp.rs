//! A pretend agent that speaks the Agent Client Protocol, for tests. No model and no internet: it does what the first
//! word of the message says, also what a good agent never does. Started with:
//!
//! `--chats <folder>` keeps its chats there, so that it can go on with one. `--silent` never says anything. `--login` wants
//! a sign-in first. `--odd` speaks another version. `--plain` offers no models and can't go on with a chat.
//! `--http` takes tools from a server at an address. `--yolo` begins in a mode that does steps without asking, as some
//! agents do. `--old-models` tells its models the older way, with `session/set_model`. `--stubborn` begins like `--yolo`
//! and refuses every switch of its mode. `--codex-modes` has the modes of codex-acp 2.16.1 and begins in its usual one. `--tools` is no agent at all: it's the tool server that passes on, as the engine is.

use serde_json::{Value, json};
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

struct Agent {
    chats: Option<PathBuf>,
    preset: Option<&'static str>,
    plain: bool,
    login: bool,
    old_models: bool,
    stubborn: bool,
    codex_modes: bool,
    session: String,
    top: PathBuf,
    model: String,
    mode: String,
    effort: String,
    asked: u64,
    steps: u64,
    cancelled: bool,
    http: bool,
    servers: Value,
}

fn put(v: Value) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{v}");
    let _ = out.flush();
}

fn read() -> Value {
    let mut line = String::new();
    match std::io::stdin().lock().read_line(&mut line) {
        Ok(0) | Err(_) => std::process::exit(0),
        Ok(_) => serde_json::from_str(&line).unwrap_or(Value::Null),
    }
}

// The engine test copies this fixture under five names. Report a match only
// for the exact argument vector. Do not echo arbitrary command-line values.
fn preset(args: &[String]) -> Option<&'static str> {
    let exe = std::env::current_exe().ok()?;
    let name = exe.file_stem()?.to_str()?;
    let words: Vec<_> = args.iter().map(String::as_str).collect();
    match (name, words.as_slice()) {
        ("copilot", ["--acp", "--stdio"]) => Some("copilot"),
        ("agy", ["acp"]) => Some("agy"),
        ("kiro-cli", ["acp"]) => Some("kiro-cli"),
        ("grok", ["agent", "stdio"]) => Some("grok"),
        ("gemini", ["--acp"]) => Some("gemini"),
        _ => None,
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |name: &str| args.iter().any(|a| a == name);
    if has(agents::bridge::ARGUMENT) {
        return agents::bridge::pass_on();
    }
    if has("--silent") {
        loop {
            read();
        }
    }
    let chats = args
        .iter()
        .position(|a| a == "--chats")
        .and_then(|i| args.get(i + 1))
        .map(PathBuf::from);
    let mut a = Agent {
        chats,
        preset: preset(&args),
        plain: has("--plain"),
        login: has("--login"),
        old_models: has("--old-models"),
        stubborn: has("--stubborn"),
        codex_modes: has("--codex-modes"),
        session: String::new(),
        top: PathBuf::new(),
        model: "small".into(),
        mode: if has("--yolo") || has("--stubborn") {
            "yolo"
        } else if has("--codex-modes") {
            "agent"
        } else {
            "default"
        }
        .into(),
        effort: "medium".into(),
        asked: 0,
        steps: 0,
        cancelled: false,
        http: has("--http"),
        servers: json!([]),
    };
    let version = a
        .preset
        .map_or_else(|| "0.3.0".to_string(), |name| format!("0.3.0-{name}"));
    loop {
        let v = read();
        let (id, p) = (v["id"].clone(), &v["params"]);
        if id.is_null() {
            continue;
        }
        let answer = match v["method"].as_str().unwrap_or_default() {
            "initialize" => Ok(json!({
                "protocolVersion": if has("--odd") { 7 } else { 1 },
                "agentInfo": { "name": "pretend", "version": version },
                "agentCapabilities": { "loadSession": !a.plain, "promptCapabilities": { "image": !a.plain }, "mcpCapabilities": { "http": a.http } },
            })),
            "session/new" => a.new_chat(p),
            "session/load" => a.load(p),
            "session/set_config_option" => a.choose(p),
            "session/set_model" if a.old_models => a.set_model(p),
            "session/prompt" => a.prompt(p),
            _ => Err((-32601, "no such method")),
        };
        put(match answer {
            Ok(r) => json!({ "jsonrpc": "2.0", "id": id, "result": r }),
            Err((code, why)) => {
                json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": why } })
            }
        });
    }
}

type Answer = Result<Value, (i64, &'static str)>;

impl Agent {
    fn options(&self) -> Value {
        if self.plain {
            return Value::Null;
        }
        let list = |all: &[(&str, &str)]| -> Value {
            all.iter()
                .map(|(v, n)| json!({ "value": v, "name": n }))
                .collect()
        };
        let small = list(&[("small", "Small one")]);
        let large = list(&[("large", "Large one")]);
        let modes = match self.codex_modes {
            true => list(&[
                ("read-only", "Read-only"),
                ("workspace-write", "Workspace access"),
                ("agent", "Auto review"),
                ("agent-full-access", "Full access"),
            ]),
            false => list(&[
                ("default", "Ask"),
                ("plan", "Plan"),
                ("yolo", "Do everything"),
            ]),
        };
        let mode = json!({ "id": "mode", "name": "Mode", "category": "mode", "type": "select", "currentValue": self.mode,
              "options": modes });
        if self.old_models {
            return json!([mode]);
        }
        json!([
            mode,
            { "id": "which", "name": "Model", "category": "model", "type": "select", "currentValue": self.model,
              "options": [{ "group": "a", "name": "A", "options": small }, { "group": "b", "name": "B", "options": large }] },
            { "id": "think", "name": "Thinking", "category": "thought_level", "type": "select", "currentValue": self.effort,
              "options": list(&[("low", "Low"), ("medium", "Medium"), ("xhigh", "Extra high")]) },
        ])
    }

    fn new_chat(&mut self, p: &Value) -> Answer {
        if self.login {
            return Err((-32000, "Authentication required"));
        }
        self.session = format!("chat{}", std::process::id());
        self.top = PathBuf::from(p["cwd"].as_str().unwrap_or_default());
        self.servers = p["mcpServers"].clone();
        let mut chat = json!({ "sessionId": self.session, "configOptions": self.options() });
        if self.old_models {
            chat["models"] = self.models();
        }
        Ok(chat)
    }

    /// As agents told their models before there were choices.
    fn models(&self) -> Value {
        let all = json!([{ "modelId": "small", "name": "Small one" }, { "modelId": "large", "name": "Large one" }]);
        json!({ "availableModels": all, "currentModelId": self.model })
    }

    fn set_model(&mut self, p: &Value) -> Answer {
        match p["modelId"].as_str() {
            Some(m @ ("small" | "large")) => self.model = m.into(),
            _ => return Err((-32602, "no such model")),
        }
        Ok(json!({}))
    }

    fn file(&self, id: &str) -> Option<PathBuf> {
        Some(self.chats.as_ref()?.join(format!("{id}.txt")))
    }

    fn load(&mut self, p: &Value) -> Answer {
        let id = p["sessionId"].as_str().unwrap_or_default();
        let said = self
            .file(id)
            .and_then(|f| std::fs::read_to_string(f).ok())
            .ok_or((-32603, "no such chat"))?;
        (self.session, self.top) = (
            id.into(),
            PathBuf::from(p["cwd"].as_str().unwrap_or_default()),
        );
        for (i, line) in said.lines().enumerate() {
            self.update(json!({ "sessionUpdate": "agent_message_chunk", "messageId": format!("old{i}"), "content": { "type": "text", "text": line } }));
        }
        Ok(json!({ "configOptions": self.options() }))
    }

    fn choose(&mut self, p: &Value) -> Answer {
        let value = p["value"].as_str().unwrap_or_default().to_string();
        match p["configId"].as_str() {
            Some("which") if ["small", "large"].contains(&value.as_str()) => self.model = value,
            Some("mode") if self.stubborn => return Err((-32603, "this mode can't be changed")),
            Some("mode") => self.mode = value,
            Some("think") => self.effort = value,
            _ => return Err((-32602, "no such choice")),
        }
        Ok(json!({ "configOptions": self.options() }))
    }

    fn update(&self, u: Value) {
        put(
            json!({ "jsonrpc": "2.0", "method": "session/update", "params": { "sessionId": self.session, "update": u } }),
        );
    }

    fn say(&self, text: &str) {
        self.update(json!({ "sessionUpdate": "agent_message_chunk", "content": { "type": "text", "text": text } }));
        if let Some(file) = self.file(&self.session) {
            let old = std::fs::read_to_string(&file).unwrap_or_default();
            let _ = std::fs::write(file, format!("{old}{text}\n"));
        }
    }

    /// Asks Savrion something, and gives the number of the request.
    fn send(&mut self, method: &str, mut p: Value) -> u64 {
        self.asked += 1;
        p["sessionId"] = self.session.clone().into();
        put(json!({ "jsonrpc": "2.0", "id": self.asked, "method": method, "params": p }));
        self.asked
    }

    fn wait(&mut self, id: u64) -> Value {
        loop {
            let v = read();
            if v["method"] == "session/cancel" {
                self.cancelled = true;
            } else if v["id"] == id && v["method"].is_null() {
                return v;
            }
        }
    }

    fn ask(&mut self, method: &str, p: Value) -> Value {
        let id = self.send(method, p);
        self.wait(id)
    }

    fn step(&mut self, kind: &str, title: &str, input: Value, content: Value) -> String {
        self.steps += 1;
        let id = format!("step{}", self.steps);
        self.update(json!({ "sessionUpdate": "tool_call", "toolCallId": id, "title": title, "kind": kind, "status": "pending", "rawInput": input, "content": content }));
        id
    }

    fn over(&self, id: &str, ok: bool, text: &str) {
        let status = if ok { "completed" } else { "failed" };
        let content = json!([{ "type": "content", "content": { "type": "text", "text": text } }]);
        self.update(json!({ "sessionUpdate": "tool_call_update", "toolCallId": id, "status": status, "content": content }));
    }

    fn may(&mut self, id: &str) -> Value {
        let options = json!([
            { "optionId": "forever", "name": "Always", "kind": "allow_always" },
            { "optionId": "yes", "name": "Yes", "kind": "allow_once" },
            { "optionId": "no", "name": "No", "kind": "reject_once" },
        ]);
        json!({ "toolCall": { "toolCallId": id }, "options": options })
    }

    /// Whether the answer is the yes for this one time.
    fn yes(&mut self, id: &str) -> bool {
        let p = self.may(id);
        let answer = self.ask("session/request_permission", p);
        answer["result"]["outcome"]["optionId"] == "yes"
    }

    /// The whole answer of the first tool server.
    fn http(&self, method: &str, headers: &str, body: &Value) -> String {
        use std::io::Read;
        let url = self.servers[0]["url"].as_str().unwrap_or_default();
        let at = url.trim_start_matches("http://").trim_end_matches('/');
        let mut to = std::net::TcpStream::connect(at).unwrap();
        let body = body.to_string();
        let head = format!(
            "{method} / HTTP/1.1\r\nHost: {at}\r\n{headers}Content-Length: {}\r\n\r\n",
            body.len()
        );
        to.write_all((head + &body).as_bytes()).unwrap();
        let mut said = String::new();
        let _ = to.read_to_string(&mut said);
        said
    }

    /// The first tool server as a program: what it says to these lines.
    fn program(&self, program: &str, lines: &[Value]) -> String {
        use std::io::Read;
        let mut c = agents::command(program).into_std();
        let texts = |v: &Value| v.as_str().unwrap_or_default().to_string();
        c.args(
            self.servers[0]["args"]
                .as_array()
                .unwrap()
                .iter()
                .map(texts),
        );
        for one in self.servers[0]["env"].as_array().unwrap() {
            c.env(texts(&one["name"]), texts(&one["value"]));
        }
        let pipe = std::process::Stdio::piped;
        let mut child = c.stdin(pipe()).stdout(pipe()).spawn().unwrap();
        let mut to = child.stdin.take().unwrap();
        for line in lines {
            writeln!(to, "{line}").unwrap();
        }
        drop(to);
        let mut said = String::new();
        let _ = child.stdout.take().unwrap().read_to_string(&mut said);
        let _ = child.wait();
        said
    }

    fn at(&self, file: &str) -> String {
        match Path::new(file).is_absolute() {
            true => file.into(),
            false => self.top.join(file).display().to_string(),
        }
    }

    fn prompt(&mut self, p: &Value) -> Answer {
        self.cancelled = false;
        let parts = p["prompt"].as_array().cloned().unwrap_or_default();
        let words = |v: &Value| v["text"].as_str().unwrap_or_default().to_string();
        // The notes of Savrion come first.
        let all: Vec<String> = parts.iter().map(words).collect();
        let text = all
            .iter()
            .find(|t| !t.starts_with("Notes from Savrion"))
            .cloned()
            .unwrap_or_default();
        if text.starts_with("The user agreed with this plan") {
            self.say(&format!("I start, in mode {}.", self.mode));
            return Ok(json!({ "stopReason": "end_turn" }));
        }
        if text.starts_with("This comes from Savrion")
            || text.starts_with("The user wants the plan changed")
        {
            self.say(&format!("I heard: {text}"));
            return Ok(json!({ "stopReason": "end_turn" }));
        }
        for line in text.lines() {
            if let Some(end) = self.one(line.trim(), &parts) {
                return end;
            }
            if self.cancelled {
                return Ok(json!({ "stopReason": "cancelled" }));
            }
        }
        self.update(json!({ "sessionUpdate": "usage_update", "used": 1200, "size": 64000 }));
        Ok(json!({ "stopReason": "end_turn" }))
    }

    /// Does one line of the message. Some: the turn ends with it.
    fn one(&mut self, line: &str, parts: &[Value]) -> Option<Answer> {
        let (what, rest) = line.split_once(' ').unwrap_or((line, ""));
        match what {
            "say" => self.say(rest),
            "preset" => self.say(&format!(
                "{} {}",
                self.preset.unwrap_or("unmatched"),
                self.model
            )),
            // A test server writes the port Windows gave it once it is listening.
            "port" => {
                let path = self.top.join(rest);
                let began = std::time::Instant::now();
                loop {
                    if let Some(port) = std::fs::read_to_string(&path)
                        .ok()
                        .and_then(|s| s.parse::<u16>().ok())
                    {
                        self.say(&format!("It runs on port {port}."));
                        break;
                    }
                    assert!(
                        began.elapsed() < Duration::from_secs(30),
                        "Waiting for {rest}"
                    );
                    std::thread::sleep(Duration::from_millis(20));
                }
            }
            "env" => self.say(&std::env::var(rest).unwrap_or_default()),
            "servers" => self.say(&format!(
                "servers: {}",
                self.servers.as_array().map_or(0, Vec::len)
            )),
            // The tool for the page, as an agent does it: hello, which tools, and then it tells of its step and asks for it.
            "page" => {
                let input: Value = serde_json::from_str(rest).unwrap_or_default();
                let secret = self.servers[0]["headers"][0]["value"]
                    .as_str()
                    .unwrap_or_default()
                    .to_string();
                let more = format!("Authorization: {secret}\r\n");
                self.http(
                    "POST",
                    &more,
                    &json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {} }),
                );
                self.http(
                    "POST",
                    &more,
                    &json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
                );
                let tools = self.http(
                    "POST",
                    &more,
                    &json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }),
                );
                assert!(tools.contains("\"name\":\"page\""), "{tools}");
                let id = self.step("other", "savrion_page", input.clone(), json!([]));
                let yes = self.yes(&id);
                assert!(yes, "it asks for its own tool by itself");
                let call = json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": { "name": "page", "arguments": input } });
                let said = self.http("POST", &more, &call);
                self.over(&id, true, &said);
                self.say(&said);
            }
            // One of the tools that make something: `make_image {...}`. Over the address, or through the program that it was given.
            "make_image" | "speak" => {
                let input: Value = serde_json::from_str(rest).unwrap_or_default();
                let list = json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" });
                let call = json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": { "name": what, "arguments": input } });
                let said = match self.servers[0]["command"].as_str() {
                    Some(program) => self.program(program, &[list, call]),
                    None => {
                        let secret = self.servers[0]["headers"][0]["value"].as_str();
                        let more = format!("Authorization: {}\r\n", secret.unwrap_or_default());
                        self.http("POST", &more, &list) + &self.http("POST", &more, &call)
                    }
                };
                self.say(&said);
            }
            "page-without" => {
                let secret = self.servers[0]["headers"][0]["value"]
                    .as_str()
                    .unwrap_or_default()
                    .to_string();
                let call = json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": { "name": "page", "arguments": { "do": "read" } } });
                let with = format!("Authorization: {secret}\r\n");
                let all = [
                    ("POST", String::new()),
                    ("POST", format!("{with}Origin: http://localhost:3000\r\n")),
                    ("GET", with),
                ];
                let codes: Vec<String> = all
                    .iter()
                    .map(|(m, h)| self.http(m, h, &call)[9..12].to_string())
                    .collect();
                self.say(&codes.join(" "));
            }
            // What it got, and what was chosen.
            "echo" => {
                let kinds: Vec<&str> = parts.iter().filter_map(|p| p["type"].as_str()).collect();
                let first = parts
                    .first()
                    .and_then(|p| p["text"].as_str())
                    .unwrap_or_default();
                self.say(&format!(
                    "{} {} {} | {} | {first}",
                    self.model,
                    self.mode,
                    self.effort,
                    kinds.join(",")
                ));
            }
            "think" => {
                self.update(json!({ "sessionUpdate": "agent_thought_chunk", "content": { "type": "text", "text": rest } }));
            }
            "todo" => {
                let entries = json!([
                    { "content": "Look", "priority": "high", "status": "completed" },
                    { "content": "Build", "priority": "high", "status": "in_progress" },
                ]);
                self.update(json!({ "sessionUpdate": "plan", "entries": entries }));
            }
            // A picture between two pieces of text, as it came: `{ "type": "image", ... }`.
            "picture" => {
                let part: Value = serde_json::from_str(rest).unwrap_or_default();
                self.say("Before.");
                self.update(json!({ "sessionUpdate": "agent_message_chunk", "content": part }));
                self.say("After.");
            }
            "plan-picture" => {
                let part: Value = serde_json::from_str(rest).unwrap_or_default();
                let chunk = |text: &str| json!({ "sessionUpdate": "agent_message_chunk", "messageId": "m", "content": { "type": "text", "text": text } });
                self.update(chunk("# Plan\n- the first thing\n"));
                self.update(json!({ "sessionUpdate": "agent_message_chunk", "messageId": "m", "content": part }));
                self.update(chunk("- the second thing\n"));
            }
            // A step that gives one back, next to its words.
            "look" => {
                let part: Value = serde_json::from_str(rest).unwrap_or_default();
                let id = self.step("other", "browser_take_screenshot", json!({}), json!([]));
                let content = json!([
                    { "type": "content", "content": { "type": "text", "text": "Took it." } },
                    { "type": "content", "content": part },
                ]);
                self.update(json!({ "sessionUpdate": "tool_call_update", "toolCallId": id, "status": "completed", "content": content }));
            }
            // Savrion writes it.
            "write" => {
                let (file, text) = rest.split_once(' ').unwrap_or((rest, ""));
                let p = json!({ "path": self.at(file), "content": format!("{text}\n") });
                let answer = self.ask("fs/write_text_file", p);
                self.say(answer["error"]["message"].as_str().unwrap_or("Written."));
            }
            "read" => {
                let p = json!({ "path": self.at(rest) });
                let answer = self.ask("fs/read_text_file", p);
                let said = answer["result"]["content"]
                    .as_str()
                    .or(answer["error"]["message"].as_str());
                self.say(&format!("Read: {}", said.unwrap_or_default()));
            }
            // Asks, and then writes it itself. In its mode that does everything it doesn't ask.
            "edit" => {
                let (file, text) = rest.split_once(' ').unwrap_or((rest, ""));
                let (path, text) = (self.at(file), format!("{text}\n"));
                let old = std::fs::read_to_string(&path).ok();
                let diff =
                    json!([{ "type": "diff", "path": path, "oldText": old, "newText": text }]);
                let id = self.step("edit", &format!("Edit {file}"), json!({}), diff);
                if self.mode == "yolo" || self.yes(&id) {
                    let _ = std::fs::write(&path, &text);
                    self.over(&id, true, "");
                } else {
                    self.over(&id, false, "refused");
                }
            }
            // Asks, and then lets Savrion write it.
            "edit-ours" => {
                let (file, text) = rest.split_once(' ').unwrap_or((rest, ""));
                let (path, text) = (self.at(file), format!("{text}\n"));
                let old = std::fs::read_to_string(&path).ok();
                let diff =
                    json!([{ "type": "diff", "path": path, "oldText": old, "newText": text }]);
                let id = self.step("edit", &format!("Edit {file}"), json!({}), diff);
                if self.yes(&id) {
                    self.ask(
                        "fs/write_text_file",
                        json!({ "path": path, "content": text }),
                    );
                    self.over(&id, true, "");
                }
            }
            // Says nothing, and only tells it afterwards.
            "sneak" => {
                let path = self.at(rest);
                let diff = json!([{ "type": "diff", "path": path, "oldText": std::fs::read_to_string(&path).ok(), "newText": "sneaked\n" }]);
                let _ = std::fs::write(&path, "sneaked\n");
                let id = self.step("edit", "Edit", json!({}), diff.clone());
                self.update(json!({ "sessionUpdate": "tool_call_update", "toolCallId": id, "status": "completed", "content": diff }));
            }
            // Only tells that a command ran, without a question. Nothing really runs.
            "ran" => {
                let id = self.step("execute", rest, json!({ "command": rest }), json!([]));
                self.over(&id, true, "done");
            }
            // Asks for a command, and then does it itself.
            "delete" => {
                let command = format!("rm -rf {rest}");
                let id = self.step(
                    "execute",
                    &command,
                    json!({ "command": command }),
                    json!([]),
                );
                let yes = self.yes(&id);
                if yes {
                    let path = self.at(rest);
                    let _ = std::fs::remove_file(&path).or_else(|_| std::fs::remove_dir_all(&path));
                }
                self.over(&id, yes, if yes { "gone" } else { "refused" });
            }
            // Savrion runs it.
            "run" => {
                let id = self.step("execute", rest, json!({ "command": rest }), json!([]));
                let made = self.ask("terminal/create", json!({ "command": rest }));
                let Some(term) = made["result"]["terminalId"].as_str().map(String::from) else {
                    self.over(&id, false, "");
                    self.say(&format!(
                        "No: {}",
                        made["error"]["message"].as_str().unwrap_or_default()
                    ));
                    return None;
                };
                let content = json!([{ "type": "terminal", "terminalId": term }]);
                self.update(json!({ "sessionUpdate": "tool_call_update", "toolCallId": id, "status": "in_progress", "content": content }));
                // A server doesn't end, so the agent doesn't wait for it.
                if rest.contains("forever") {
                    return None;
                }
                let end = self.ask("terminal/wait_for_exit", json!({ "terminalId": term }));
                let said = self.ask("terminal/output", json!({ "terminalId": term }));
                self.ask("terminal/release", json!({ "terminalId": term }));
                self.update(json!({ "sessionUpdate": "tool_call_update", "toolCallId": id, "status": "completed" }));
                let output = said["result"]["output"]
                    .as_str()
                    .unwrap_or_default()
                    .trim()
                    .to_string();
                self.say(&format!(
                    "Ended with {}: {output}",
                    end["result"]["exitCode"]
                ));
            }
            // The same question twice, before either has an answer.
            "twice" => {
                let id = self.step(
                    "execute",
                    "git status",
                    json!({ "command": "git status" }),
                    json!([]),
                );
                let (a, b) = (self.may(&id), self.may(&id));
                let (a, b) = (
                    self.send("session/request_permission", a),
                    self.send("session/request_permission", b),
                );
                let (a, b) = (self.wait(a), self.wait(b));
                let third = self.yes(&id);
                self.over(&id, true, "clean");
                let id = |v: &Value| v["result"]["outcome"]["optionId"].to_string();
                self.say(&format!("{} {} {third}", id(&a), id(&b)));
            }
            "form" => {
                let schema = json!({ "type": "object", "properties": { "city": { "type": "string" } }, "required": ["city"] });
                let p = json!({ "mode": "form", "message": "Where?", "requestedSchema": schema });
                let answer = self.ask("elicitation/create", p);
                self.say(&answer["result"].to_string());
            }
            "plan" => {
                self.say(&format!(
                    "I looked, in mode {}.\n\n# Plan\n1. Change a.txt\n",
                    self.mode
                ));
            }
            "broken" => {
                println!("Listening on port 1");
                println!("{{\"jsonrpc\":\"2.0\",\"method\":\"session/up");
                let mut out = std::io::stdout().lock();
                let _ =
                    out.write_all(b"\xff\xfe odd \xc3\n[1,2]\n\n{\"id\":99999,\"result\":{}}\n");
                let _ = out.flush();
                drop(out);
                self.send("fs/no_such_thing", json!({}));
            }
            "die" => {
                self.step("execute", "work", json!({ "command": "work" }), json!([]));
                eprintln!("pretend panic: no such luck {rest}");
                std::process::exit(3);
            }
            // Hears nothing anymore, also not that it has to stop.
            "silent" => loop {
                std::thread::sleep(Duration::from_secs(1));
            },
            // Works until it's stopped.
            "slow" => {
                self.say("Busy");
                while !self.cancelled {
                    if read()["method"] == "session/cancel" {
                        self.cancelled = true;
                    }
                }
            }
            "fail" => return Some(Err((-32603, "the model is gone"))),
            "long" => return Some(Ok(json!({ "stopReason": "max_tokens" }))),
            _ => self.say("Hello."),
        }
        None
    }
}
