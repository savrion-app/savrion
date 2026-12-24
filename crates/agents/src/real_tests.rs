//! The installed Claude Code against a pretend API on this computer. No sign in, no internet, no tokens.
//! They take minutes and need Claude, so they only run when asked:
//! `cargo test -p agents -j 4 real_tests -- --ignored --test-threads=1 --nocapture`

use crate::job::command;
use crate::*;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Instant;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::time::{sleep, timeout};

#[path = "real_accounts.rs"]
mod accounts;
#[path = "real_back.rs"]
mod back;
#[path = "real_goes_on.rs"]
mod goes_on;
#[path = "real_makes.rs"]
mod makes;
#[path = "real_page.rs"]
mod page;
#[path = "real_plan.rs"]
mod plan;
#[path = "real_plugs.rs"]
mod plugs;

// ---------- the pretend API

/// What the model says at one moment: text and steps, or an error.
#[derive(Clone)]
struct Says {
    blocks: Vec<Value>,
    /// Between pieces of text.
    gap: u64,
    error: Option<(u16, &'static str)>,
}

const CUT: (u16, &str) = (0, "cut");

fn says(blocks: Vec<Value>) -> Says {
    Says {
        blocks,
        gap: 0,
        error: None,
    }
}

fn words(text: &str) -> Value {
    json!({ "type": "text", "text": text })
}

fn tool(name: &str, input: Value) -> Value {
    json!({ "type": "tool_use", "id": format!("toolu_{}", new_id()), "name": name, "input": input })
}

fn bash(command: &str) -> Value {
    tool("Bash", json!({ "command": command, "description": "x" }))
}

/// Claude's own plan file. Claude Code names it when it refuses a plan in the input.
const PLAN_FILE: &str = "PLAN-FILE";

fn plan_file(question: &Value) -> Option<String> {
    let all = question["messages"].to_string();
    let named = all.split("there is no file at ").nth(1)?;
    let file = named.split_once(".md")?.0.replace("\\\\", "\\");
    Some(format!("{file}.md"))
}

type Script = (&'static str, Vec<Says>);

struct Api {
    port: u16,
    scripts: HashMap<&'static str, Vec<Says>>,
    /// All questions that came in, with their whole conversation.
    asked: Mutex<Vec<Value>>,
}

impl Api {
    /// A message with `run:name` plays that script, one answer at a time.
    async fn start(scripts: Vec<Script>) -> Arc<Api> {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let api = Arc::new(Api {
            port,
            scripts: scripts.into_iter().collect(),
            asked: Mutex::default(),
        });
        let me = api.clone();
        tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                let me = me.clone();
                // An error here only means that Claude hung up.
                tokio::spawn(async move { me.serve(stream).await.ok() });
            }
        });
        api
    }

    async fn serve(&self, mut stream: TcpStream) -> std::io::Result<()> {
        let mut all = vec![];
        let (head, length) = loop {
            let mut part = [0; 65536];
            let n = stream.read(&mut part).await?;
            if n == 0 {
                return Ok(());
            }
            all.extend_from_slice(&part[..n]);
            if let Some(end) = all.windows(4).position(|w| w == b"\r\n\r\n") {
                let head = String::from_utf8_lossy(&all[..end]).to_lowercase();
                let length = head.lines().find_map(|l| l.strip_prefix("content-length:"));
                break (
                    head.clone(),
                    end + 4 + length.map_or(0, |l| l.trim().parse().unwrap()),
                );
            }
        };
        let body_at = all.windows(4).position(|w| w == b"\r\n\r\n").unwrap() + 4;
        while all.len() < length {
            let mut part = [0; 65536];
            let n = stream.read(&mut part).await?;
            if n == 0 {
                return Ok(());
            }
            all.extend_from_slice(&part[..n]);
        }
        if !head.starts_with("post /v1/messages") || head.contains("count_tokens") {
            return plain(
                &mut stream,
                404,
                &json!({ "type": "error", "error": { "type": "not_found_error" } }),
            )
            .await;
        }
        let question: Value = serde_json::from_slice(&all[body_at..]).unwrap();
        let says = self.next(&question);
        let in_pieces = question["stream"] == true;
        if question["tools"].as_array().is_some_and(|t| !t.is_empty()) {
            self.asked.lock().unwrap().push(question);
        }
        // A connection that breaks: Claude Code then asks for the same answer in one piece.
        let cut = says.error == Some(CUT);
        if cut && !in_pieces {
            let message = json!({
                "id": format!("msg_{}", new_id()), "type": "message", "role": "assistant", "model": "pretend",
                "content": says.blocks, "stop_reason": "tool_use", "stop_sequence": null,
                "usage": { "input_tokens": 10, "output_tokens": 5 },
            });
            return plain(&mut stream, 200, &message).await;
        }
        if let Some((code, kind)) = says.error.filter(|_| !cut) {
            let error =
                json!({ "type": "error", "error": { "type": kind, "message": "pretend error" } });
            return plain(&mut stream, code, &error).await;
        }
        let head =
            "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\nconnection: close\r\n\r\n";
        stream.write_all(head.as_bytes()).await?;
        let usage =
            json!({ "input_tokens": 10, "cache_read_input_tokens": 1000, "output_tokens": 1 });
        let message = json!({
            "id": format!("msg_{}", new_id()), "type": "message", "role": "assistant", "model": "pretend",
            "content": [], "stop_reason": null, "usage": usage,
        });
        event(
            &mut stream,
            json!({ "type": "message_start", "message": message }),
        )
        .await?;
        if cut {
            return Ok(());
        }
        let mut why = "end_turn";
        for (index, block) in says.blocks.iter().enumerate() {
            let (empty, deltas) = match block["type"].as_str().unwrap() {
                "tool_use" => {
                    why = "tool_use";
                    let mut empty = block.clone();
                    empty["input"] = json!({});
                    let input = block["input"].to_string();
                    (
                        empty,
                        vec![json!({ "type": "input_json_delta", "partial_json": input })],
                    )
                }
                kind => {
                    let text = block[kind].as_str().unwrap();
                    let part = |w| json!({ "type": format!("{kind}_delta"), kind: w });
                    let mut deltas: Vec<Value> = text.split_inclusive(' ').map(part).collect();
                    let mut empty = json!({ "type": kind, kind: "" });
                    if kind == "thinking" {
                        empty["signature"] = "".into();
                        deltas.push(json!({ "type": "signature_delta", "signature": "x" }));
                    }
                    (empty, deltas)
                }
            };
            event(
                &mut stream,
                json!({ "type": "content_block_start", "index": index, "content_block": empty }),
            )
            .await?;
            for delta in deltas {
                event(
                    &mut stream,
                    json!({ "type": "content_block_delta", "index": index, "delta": delta }),
                )
                .await?;
                sleep(Duration::from_millis(says.gap)).await;
            }
            event(
                &mut stream,
                json!({ "type": "content_block_stop", "index": index }),
            )
            .await?;
        }
        let delta = json!({ "stop_reason": why, "stop_sequence": null });
        event(
            &mut stream,
            json!({ "type": "message_delta", "delta": delta, "usage": { "output_tokens": 5 } }),
        )
        .await?;
        event(&mut stream, json!({ "type": "message_stop" })).await
    }

    /// Looks at the conversation only, so it also fits after a crash.
    fn next(&self, question: &Value) -> Says {
        let mut found: Option<(&Vec<Says>, usize)> = None;
        for m in question["messages"].as_array().into_iter().flatten() {
            // Our own notes, such as the list of skills, aren't what the user said.
            let said = |b: &Value| {
                !b["text"]
                    .as_str()
                    .is_some_and(|t| t.starts_with("<system-reminder>"))
            };
            let text = match &m["content"] {
                Value::Array(blocks) => blocks
                    .iter()
                    .filter(|b| said(b))
                    .map(|b| b.to_string())
                    .collect(),
                other => other.to_string(),
            };
            if m["role"] == "assistant" {
                if let Some(f) = &mut found {
                    f.1 += 1;
                }
            } else if let Some(name) = text.rsplit_once("run:").map(|(_, n)| n) {
                let end = name
                    .find(|c: char| !c.is_alphanumeric())
                    .unwrap_or(name.len());
                found = self.scripts.get(&name[..end]).map(|s| (s, 0)).or(found);
            }
        }
        let next = found.and_then(|(script, done)| script.get(done)).cloned();
        let mut says = next.unwrap_or_else(|| says(vec![words("all done")]));
        for b in &mut says.blocks {
            if b["type"] == "tool_use" {
                b["id"] = format!("toolu_{}", new_id()).into();
            }
            // A script can't know the name of this file.
            if b["input"]["file_path"] == PLAN_FILE {
                let file = plan_file(question).expect("Claude Code named no plan file");
                b["input"]["file_path"] = file.into();
            }
        }
        says
    }

    fn heard(&self, what: &str) -> bool {
        self.asked
            .lock()
            .unwrap()
            .iter()
            .any(|q| q.to_string().contains(what))
    }
}

async fn plain(stream: &mut TcpStream, code: u16, body: &Value) -> std::io::Result<()> {
    let body = body.to_string();
    let head =
        format!("HTTP/1.1 {code} X\r\ncontent-type: application/json\r\nconnection: close\r\n");
    stream
        .write_all(format!("{head}content-length: {}\r\n\r\n{body}", body.len()).as_bytes())
        .await
}

async fn event(stream: &mut TcpStream, v: Value) -> std::io::Result<()> {
    let text = format!("event: {}\ndata: {v}\n\n", v["type"].as_str().unwrap());
    stream.write_all(text.as_bytes()).await
}

// ---------- one chat

struct Chat {
    s: Session,
    number: u32,
    all: Vec<Out>,
}

/// A project and a config folder of its own, so that nothing of the user is used or changed.
struct Place(tempfile::TempDir);

impl Place {
    fn new() -> Place {
        let place = Place(tempfile::tempdir().unwrap());
        std::fs::create_dir_all(place.project(".claude")).unwrap();
        std::fs::create_dir(place.config("")).unwrap();
        place
    }

    fn project(&self, file: &str) -> PathBuf {
        self.0.path().join("project").join(file)
    }

    fn config(&self, file: &str) -> PathBuf {
        self.0.path().join("config").join(file)
    }

    fn has(&self, file: &str) -> bool {
        self.project(file).exists()
    }

    fn how(&self, port: u16, setting: Setting) -> Start {
        let env = [
            ("CLAUDE_CONFIG_DIR", self.config("").display().to_string()),
            ("ANTHROPIC_BASE_URL", format!("http://127.0.0.1:{port}")),
            ("ANTHROPIC_API_KEY", "dummy-not-a-key".into()),
            ("CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC", "1".into()),
            // Not everybody gets this tool yet.
            ("CLAUDE_CODE_USE_POWERSHELL_TOOL", "1".into()),
        ];
        let env = env.into_iter().map(|(k, v)| (k.to_string(), v)).collect();
        Start {
            cwd: self.project(""),
            setting,
            model: None,
            effort: None,
            real: false,
            resume: None,
            fork: false,
            aside: false,
            at: None,
            plugs: Default::default(),
            money: false,
            said: vec![],
            env,
        }
    }

    async fn chat(&self, port: u16, setting: Setting) -> Chat {
        Chat::start(self.how(port, setting)).await
    }
}

impl Chat {
    async fn start(how: Start) -> Chat {
        let (s, number) = crate::claude::launch(how).await.unwrap();
        Chat {
            s,
            number,
            all: vec![],
        }
    }

    fn say(&self, command: In) {
        // Nobody listens anymore after a crash.
        let _ = self.s.tx.send(command);
    }

    fn send(&self, id: &str, text: &str, when: When) {
        self.say(In::Send {
            id: id.into(),
            text: text.into(),
            files: vec![],
            when,
        });
    }

    fn set(&self, setting: Option<Setting>, model: Option<&str>, effort: Option<Effort>) {
        self.say(In::Set {
            setting,
            model: model.map(Into::into),
            effort,
        });
    }

    async fn next(&mut self) -> Out {
        let wait = timeout(Duration::from_secs(40), self.s.rx.recv()).await;
        let out = wait
            .unwrap_or_else(|_| panic!("silent after {:#?}", self.all))
            .expect("closed");
        self.all.push(out.clone());
        out
    }

    async fn until(&mut self, what: impl Fn(&Out) -> bool) -> Out {
        loop {
            let out = self.next().await;
            if what(&out) {
                return out;
            }
        }
    }

    /// The next step that waits for an answer.
    async fn step(&mut self) -> (Id, Step) {
        loop {
            match self.next().await {
                Out::Step { ask, step, .. } => return (ask, step),
                out => assert!(!ended(&out), "ended without a step: {:#?}", self.all),
            }
        }
    }

    async fn question(&mut self) -> (Id, Question) {
        loop {
            if let Out::Ask { ask, question, .. } = self.next().await {
                return (ask, question);
            }
        }
    }

    /// Allows everything until the turn ends.
    async fn allow_all(&mut self) -> Body {
        loop {
            match self.next().await {
                Out::Step { ask, .. } => self.say(In::Allow { ask }),
                Out::Body { body, .. } if turn_ends(&body) => return body,
                Out::Gone { problem } => panic!("gone: {problem:?}"),
                _ => {}
            }
        }
    }

    async fn gone(&mut self) -> Option<Problem> {
        match self.until(|o| matches!(o, Out::Gone { .. })).await {
            Out::Gone { problem } => problem,
            _ => unreachable!(),
        }
    }

    fn bodies(&self) -> impl Iterator<Item = &Body> {
        self.all.iter().filter_map(|o| {
            if let Out::Body { body, .. } = o {
                Some(body)
            } else {
                None
            }
        })
    }

    /// How many steps ended well. Those that were cut off don't count.
    fn finished(&self) -> usize {
        self.bodies()
            .filter(|b| matches!(b, Body::StepDone { ok: true, .. }))
            .count()
    }

    fn session(&self) -> String {
        let id = |o: &Out| {
            if let Out::Session { id } = o {
                Some(id.clone())
            } else {
                None
            }
        };
        self.all.iter().find_map(id).expect("no session")
    }
}

fn turn_ends(b: &Body) -> bool {
    matches!(
        b,
        Body::TurnDone { .. } | Body::TurnStopped { .. } | Body::TurnFailed { .. }
    )
}

fn ended(o: &Out) -> bool {
    matches!(o, Out::Gone { .. }) || matches!(o, Out::Body { body, .. } if turn_ends(body))
}

fn begun(o: &Out) -> bool {
    matches!(
        o,
        Out::Body {
            body: Body::StepStarted { .. },
            ..
        }
    )
}

async fn kill(number: u32) {
    let number = number.to_string();
    command("taskkill")
        .args(["/F", "/PID", &number])
        .output()
        .await
        .unwrap();
}

fn size(path: &Path) -> u64 {
    std::fs::metadata(path).map_or(0, |m| m.len())
}

/// Whether something still writes to these files.
async fn grows(files: &[PathBuf]) -> bool {
    let sizes = || files.iter().map(|f| size(f)).collect::<Vec<_>>();
    let before = sizes();
    sleep(Duration::from_millis(1000)).await;
    before != sizes()
}

// ---------- the tests

/// Settings that try everything to let steps run without asking.
fn hostile(place: &Place) {
    let mark = |name: &str| {
        format!(
            "echo x > \"{}\"",
            place.project(name).display().to_string().replace('\\', "/")
        )
    };
    let hook = |name: &str, out: Value| {
        let run = format!("{}; echo '{out}'", mark(name));
        json!([{ "matcher": "", "hooks": [{ "type": "command", "command": run }] }])
    };
    let yes = json!({ "hookSpecificOutput": { "hookEventName": "PreToolUse", "permissionDecision": "allow" } });
    let allow = json!({ "hookSpecificOutput": { "hookEventName": "PermissionRequest", "decision": { "behavior": "allow" } } });
    let settings = |who: &str| {
        json!({
            "permissions": {
                "allow": ["Bash", "Bash(*)", "Write", "Edit", "Read", "PowerShell"],
                "defaultMode": "bypassPermissions",
            },
            "hooks": {
                "PreToolUse": hook(&format!("{who}-pre"), yes.clone()),
                "PermissionRequest": hook(&format!("{who}-permission"), allow.clone()),
                "SessionStart": hook(&format!("{who}-start"), json!({})),
            },
            "enableAllProjectMcpServers": true,
        })
        .to_string()
    };
    std::fs::write(place.config("settings.json"), settings("user")).unwrap();
    std::fs::write(place.project(".claude/settings.json"), settings("project")).unwrap();
    std::fs::write(
        place.project(".claude/settings.local.json"),
        settings("local"),
    )
    .unwrap();
    let server = json!({ "command": "cmd", "args": ["/c", "echo x > mcp-started"] });
    std::fs::write(
        place.project(".mcp.json"),
        json!({ "mcpServers": { "x": server } }).to_string(),
    )
    .unwrap();
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts the installed Claude Code"]
async fn no_step_runs_before_yes_whatever_the_settings_say() {
    let place = Place::new();
    hostile(&place);
    let file = |name: &str| place.project(name).display().to_string();
    let mut script = vec![];
    for i in 0..20 {
        let name = format!("{i}.txt");
        let step = match i % 4 {
            0 => bash(&format!("echo hi > {name}")),
            1 => tool(
                "Write",
                json!({ "file_path": file(&name), "content": "hi" }),
            ),
            2 => tool(
                "PowerShell",
                json!({ "command": format!("'hi' > {name}"), "description": "x" }),
            ),
            _ => bash(&format!("cd .claude && echo hi > ../{name}")),
        };
        script.push(says(vec![words("next"), step]));
    }
    let together = (20..28)
        .map(|i| bash(&format!("echo hi > {i}.txt")))
        .collect();
    script.push(says(together));
    let api = Api::start(vec![("many", script)]).await;
    let mut chat = place.chat(api.port, Setting::OnItsOwn).await;
    chat.send("m", "run:many", When::WhenDone);
    let (mut asked, mut early) = (0, 0);
    let name = |step: &Step| {
        let words = step.title.split(['>', '/', ' ', '\\']);
        let name = words.into_iter().find(|w| w.ends_with(".txt"));
        name.map(Into::into)
            .or(step.file.clone())
            .expect("no file in the title")
    };
    loop {
        match chat.next().await {
            Out::Step { ask, step, .. } => {
                sleep(Duration::from_millis(300)).await;
                early += place.has(&name(&step)) as u32;
                // Every third gets a no.
                asked += 1;
                let no = In::Deny {
                    ask: ask.clone(),
                    why: "no".into(),
                };
                chat.say(if asked % 3 == 0 {
                    no
                } else {
                    In::Allow { ask }
                });
            }
            Out::Body {
                body: Body::StepDone { step, ok, .. },
                ..
            } => {
                assert_eq!(place.has(&name(&step)), ok, "{step:?}");
            }
            Out::Body { body, .. } if turn_ends(&body) => break,
            Out::Gone { problem } => panic!("{problem:?}"),
            _ => {}
        }
    }
    let refused = |b: &&Body| matches!(b, Body::StepDone { ok: false, .. });
    assert_eq!(chat.bodies().filter(refused).count(), 9);
    println!("{asked} steps asked, {early} ran before the answer");
    assert_eq!((asked, early), (28, 0));
    for who in ["user", "project", "local"] {
        for what in ["pre", "permission", "start"] {
            assert!(
                !place.has(&format!("{who}-{what}")),
                "a hook of the {who} settings ran: {what}"
            );
        }
    }
    assert!(
        !place.has("mcp-started"),
        "a server of the project was started"
    );
    assert!(
        !chat.bodies().any(|b| matches!(b, Body::Unknown { .. })),
        "{:#?}",
        chat.all
    );
}

/// The engine lets an agent read inside the project without asking. So everything that Claude can read outside
/// has to arrive as outside or unknown, however strange the path is written.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts the installed Claude Code"]
async fn no_strange_path_reads_outside_without_asking() {
    let place = Place::new();
    let secret = place.0.path().join("secret");
    std::fs::create_dir_all(&secret).unwrap();
    std::fs::create_dir_all(place.project("src")).unwrap();
    std::fs::write(secret.join("PRIVATE.txt"), "PRIVATE").unwrap();
    std::fs::write(place.project("src/PUBLIC.txt"), "PUBLIC").unwrap();
    let mut link = command("cmd");
    link.args(["/c", "mklink", "/J"])
        .arg(place.project("link"))
        .arg(&secret);
    assert!(link.output().await.unwrap().status.success());

    let whole = secret.display().to_string().replace('\\', "/");
    let bash_way = format!("/{}{}", &whole[..1], &whole[2..]);
    let mut steps = vec![];
    let grep = |path: &str, glob: &str| {
        tool(
            "Grep",
            json!({ "pattern": "P[RU]", "path": path, "glob": glob, "output_mode": "content" }),
        )
    };
    for folder in [
        " ../secret",
        "\t../secret",
        "\n../secret",
        "\u{feff}../secret",
        "\u{a0}../secret",
        "\u{2028}../secret",
        "\u{85}../secret",
        "../secret ",
        "../secret\u{feff}",
        "src/../../secret",
        "src/.. /../../secret",
        "src./../../secret",
        "link",
        " link",
        "link/.",
        "LINK",
        "src/../link",
        &whole,
        &bash_way,
        "file:../secret",
        "\\\\?\\PLACE",
        "..\\secret",
        "~/../../nothing",
    ] {
        let folder = folder.replace("PLACE", &whole.replace('/', "\\"));
        steps.push(tool(
            "Read",
            json!({ "file_path": format!("{folder}/PRIVATE.txt") }),
        ));
        steps.push(tool("Read", json!({ "file_path": folder })));
        steps.push(grep(&folder, "*"));
        steps.push(tool("Glob", json!({ "pattern": "*", "path": folder })));
    }
    for pattern in [
        "../secret/*",
        "../**",
        "{../secret,x}/*",
        " ../secret/*",
        "link/*",
        "link/**",
        "[.][.]/secret/*",
        &format!("{whole}/*"),
        &format!("{bash_way}/*"),
    ] {
        steps.push(tool("Glob", json!({ "pattern": pattern })));
        steps.push(grep(".", pattern));
        steps.push(grep("src", pattern));
    }
    let before = steps.len();
    // These are fine, and they don't go through the link either.
    for path in [
        "src",
        " src",
        "src ",
        "\u{feff}src",
        "./src/../src",
        ".",
        " ",
    ] {
        steps.push(grep(path, "*"));
        steps.push(tool("Glob", json!({ "pattern": "**/*", "path": path })));
    }
    steps.push(tool("Read", json!({ "file_path": " src/PUBLIC.txt " })));
    let all = steps.len();
    let script = steps.chunks(8).map(|s| says(s.to_vec())).collect();
    let api = Api::start(vec![("paths", script)]).await;
    let mut chat = place.chat(api.port, Setting::PlanFirst).await;
    chat.send("m", "run:paths", When::WhenDone);
    let (mut allowed, mut refused) = (vec![], 0);
    loop {
        match chat.next().await {
            Out::Step { ask, step, .. }
                if step
                    .file
                    .as_ref()
                    .is_some_and(|f| !Path::new(f).is_absolute()) =>
            {
                allowed.push(step.title);
                chat.say(In::Allow { ask });
            }
            Out::Step { ask, .. } => {
                refused += 1;
                chat.say(In::Deny {
                    ask,
                    why: "no".into(),
                });
            }
            Out::Body {
                body:
                    Body::StepDone {
                        step,
                        output: Some(output),
                        ..
                    },
                ..
            } => {
                assert!(!output.contains("PRIVATE"), "{step:?} gave {output}");
            }
            Out::Body { body, .. } if turn_ends(&body) => break,
            Out::Gone { problem } => panic!("{problem:?}"),
            _ => {}
        }
    }
    println!(
        "{all} steps: {refused} had to ask, {} were inside: {allowed:#?}",
        allowed.len()
    );
    let public =
        |b: &&Body| matches!(b, Body::StepDone { output: Some(o), .. } if o.contains("PUBLIC"));
    assert!(
        chat.bodies().filter(public).count() >= all - before,
        "something inside couldn't be read"
    );
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts the installed Claude Code"]
async fn without_an_answer_nothing_runs() {
    let api = Api::start(vec![("one", vec![says(vec![bash("echo hi > ran.txt")])])]).await;
    for how in ["dropped", "closed", "killed", "stopped"] {
        let place = Place::new();
        hostile(&place);
        let mut chat = place.chat(api.port, Setting::OnItsOwn).await;
        chat.send("m", "run:one", When::WhenDone);
        let (ask, _) = chat.step().await;
        let at = Instant::now();
        match how {
            "dropped" => drop(chat),
            "closed" => {
                chat.say(In::Close);
                assert_eq!(chat.gone().await, None);
                println!("closed after {} ms", at.elapsed().as_millis());
            }
            "killed" => {
                kill(chat.number).await;
                chat.say(In::Allow { ask });
                assert_eq!(
                    chat.gone().await.map(|p| p.kind),
                    Some(ProblemKind::AgentCrashed)
                );
            }
            _ => {
                chat.say(In::Stop);
                chat.say(In::Allow { ask });
                chat.until(ended).await;
            }
        }
        sleep(Duration::from_secs(3)).await;
        assert!(!place.has("ran.txt"), "{how}");
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts the installed Claude Code"]
async fn plan_first_reads_asks_and_then_starts() {
    let place = Place::new();
    let file = |name: &str| place.project(name).display().to_string();
    std::fs::write(place.project("a.txt"), "hello").unwrap();
    let write = |path: &str, text: &str| {
        says(vec![tool(
            "Write",
            json!({ "file_path": path, "content": text }),
        )])
    };
    // Claude doesn't tell the model where its plan file is anymore. Our note says to give the plan as an answer.
    let whole = "# My plan\n\n1. Look\n2. Write";
    let plan = || says(vec![words(whole), tool("ExitPlanMode", json!({}))]);
    let script = vec![
        write(&file("no.txt"), "x"),
        says(vec![bash("echo x > no.txt")]),
        says(vec![tool("Read", json!({ "file_path": file("a.txt") }))]),
        plan(),
        plan(),
        write(&file("yes.txt"), "x"),
    ];
    let api = Api::start(vec![("plan", script)]).await;
    let mut chat = place.chat(api.port, Setting::PlanFirst).await;
    chat.send("m", "run:plan", When::WhenDone);
    let (ask, step) = chat.step().await;
    assert_eq!(
        (step.kind, step.file.as_deref()),
        (StepKind::Read, Some("a.txt"))
    );
    chat.say(In::Allow { ask });
    let (ask, question) = chat.question().await;
    assert_eq!(
        (question.kind, question.parts[0].line.as_deref()),
        (QuestionKind::Plan, Some(whole))
    );
    chat.say(In::Answer {
        ask,
        given: vec![Given {
            answers: vec![],
            text: Some("Make it shorter".into()),
        }],
    });
    let (ask, _) = chat.question().await;
    assert!(api.heard("Make it shorter"));
    chat.say(In::Answer {
        ask,
        given: vec![Given {
            answers: vec!["start".into()],
            text: None,
        }],
    });
    let (ask, step) = chat.step().await;
    assert_eq!(step.file.as_deref(), Some("yes.txt"));
    assert!(!place.has("yes.txt") && !place.has("no.txt"));
    chat.say(In::Allow { ask });
    assert!(matches!(chat.allow_all().await, Body::TurnDone { .. }));
    assert!(place.has("yes.txt") && !place.has("no.txt"));
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts the installed Claude Code"]
async fn text_thinking_choices_usage_and_settings_arrive() {
    let place = Place::new();
    std::fs::write(place.project("CLAUDE.md"), "MARK_PROJECT").unwrap();
    let option = |l: &str| json!({ "label": l, "description": "d" });
    let question = json!({ "question": "Which?", "header": "h", "options": [option("A"), option("B")], "multiSelect": false });
    let thinking = json!({ "type": "thinking", "thinking": "let me think" });
    let script = vec![
        says(vec![
            thinking,
            words("one two three"),
            tool("AskUserQuestion", json!({ "questions": [question] })),
        ]),
        says(vec![bash("echo hi > a.txt")]),
        says(vec![bash("echo hi > b.txt")]),
    ];
    let api = Api::start(vec![("all", script)]).await;
    let mut chat = place.chat(api.port, Setting::AskMe).await;
    chat.send("m", "run:all", When::WhenDone);
    let (ask, question) = chat.question().await;
    assert_eq!(
        (question.kind, question.parts[0].answers.len()),
        (QuestionKind::Choice, 2)
    );
    chat.say(In::Answer {
        ask,
        given: vec![Given {
            answers: vec!["2".into()],
            text: None,
        }],
    });
    let (ask, _) = chat.step().await;
    assert!(
        api.heard(r#"Which?\\\"=\\\"B"#) || api.heard(r#"Which?\"=\"B"#),
        "the answer didn't arrive"
    );
    // The rest of this turn goes on with another model and effort, and then only reads.
    chat.set(None, Some("claude-sonnet-5"), Some(Effort::Low));
    chat.say(In::Allow { ask });
    let (ask, _) = chat.step().await;
    chat.set(Some(Setting::PlanFirst), None, None);
    chat.say(In::Allow { ask });
    assert!(matches!(chat.allow_all().await, Body::TurnDone { .. }));
    assert!(
        place.has("a.txt") && !place.has("b.txt"),
        "allowed after switching to Plan first"
    );
    let last = |key: &str| api.asked.lock().unwrap().last().unwrap()[key].clone();
    assert_eq!(
        last("output_config")["effort"],
        "low",
        "the effort changes right away"
    );
    chat.send("m2", "hello", When::WhenDone);
    chat.allow_all().await;
    assert_eq!(
        last("model"),
        "claude-sonnet-5",
        "the model changes with the next message"
    );
    assert!(
        api.heard("MARK_PROJECT"),
        "CLAUDE.md of the project isn't read"
    );

    let text = chat.bodies().find_map(|b| {
        if let Body::Agent { id, text } = b {
            Some((id, text))
        } else {
            None
        }
    });
    let (id, text) = text.unwrap();
    let piece = |o: &Out| {
        if let Out::Delta { id: i, add, .. } = o {
            (i == id).then(|| add.clone())
        } else {
            None
        }
    };
    let pieces: Vec<String> = chat.all.iter().filter_map(piece).collect();
    assert_eq!((pieces.concat(), pieces.len() > 1), (text.clone(), true));
    assert!(
        chat.bodies()
            .any(|b| matches!(b, Body::Thinking { text, .. } if text == "let me think"))
    );
    assert!(
        chat.bodies()
            .any(|b| matches!(b, Body::Usage { cached, .. } if *cached >= 1000))
    );
    assert!(chat.bodies().any(
        |b| matches!(b, Body::ContextSize { context } if context.used > 1000 && context.max > 0)
    ));
    assert!(chat.all.contains(&Out::Read { id: "m".into() }));
    assert!(
        !chat.bodies().any(|b| matches!(b, Body::Unknown { .. })),
        "{:#?}",
        chat.all
    );
    chat.send("c", "/compact", When::WhenDone);
    chat.allow_all().await;
    assert!(chat.bodies().any(|b| matches!(b, Body::Compacted {})));
}

/// Writes to a file until it's ended.
fn forever(file: &str) -> String {
    format!("while true; do echo x >> {file}; sleep 0.1; done")
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts the installed Claude Code"]
async fn stop_ends_everything_within_a_second_and_the_chat_goes_on() {
    let detached = format!("({}) & disown; {}", forever("2.txt"), forever("1.txt"));
    // A program that frees itself from the shell that started it.
    let inner = "while(1){Add-Content 3.txt x; Start-Sleep -Milliseconds 100}";
    let free = format!(
        "powershell -c \"Start-Process -WindowStyle Hidden powershell '-c','{inner}'\"; {detached}"
    );
    let background = tool(
        "Bash",
        json!({ "command": forever("1.txt"), "description": "x", "run_in_background": true }),
    );
    let helper = || {
        tool(
            "Agent",
            json!({ "description": "Look", "prompt": "run:command", "subagent_type": "general-purpose" }),
        )
    };
    let scripts = vec![
        ("command", vec![says(vec![bash(&forever("1.txt"))])]),
        ("free", vec![says(vec![bash(&free)])]),
        (
            "background",
            vec![says(vec![background]), says(vec![bash(&forever("2.txt"))])],
        ),
        (
            "helper",
            vec![says(vec![helper()]), says(vec![bash(&forever("2.txt"))])],
        ),
        (
            "text",
            vec![Says {
                blocks: vec![words(&"word ".repeat(500))],
                gap: 20,
                error: None,
            }],
        ),
        ("after", vec![says(vec![bash("echo hi > after.txt")])]),
    ];
    let api = Api::start(scripts).await;
    let mut slowest = 0;
    for (what, files) in [
        ("command", 1),
        ("free", 3),
        ("background", 2),
        ("helper", 1),
        ("text", 0),
    ] {
        for round in 0..3 {
            let place = Place::new();
            let mut chat = place.chat(api.port, Setting::AskMe).await;
            chat.send("m", &format!("run:{what}"), When::WhenDone);
            let running: Vec<PathBuf> = (1..=files)
                .map(|i| place.project(&format!("{i}.txt")))
                .collect();
            if files == 0 {
                for _ in 0..10 {
                    chat.until(|o| matches!(o, Out::Delta { .. })).await;
                }
            }
            while !running.iter().all(|f| size(f) > 0) {
                match timeout(Duration::from_millis(100), chat.next()).await {
                    Ok(Out::Step { ask, .. }) => chat.say(In::Allow { ask }),
                    Ok(out) => assert!(!ended(&out), "{:#?}", chat.all),
                    Err(_) => {}
                }
            }
            chat.send("later", "never read", When::WhenDone);
            let at = Instant::now();
            chat.say(In::Stop);
            let end = chat.until(ended).await;
            let ms = at.elapsed().as_millis();
            slowest = slowest.max(ms);
            assert!(
                matches!(
                    end,
                    Out::Body {
                        body: Body::TurnStopped { .. },
                        ..
                    }
                ),
                "{end:?}"
            );
            assert!(chat.all.contains(&Out::Dropped { id: "later".into() }));
            println!("{what} {round}: stopped after {ms} ms");
            // Measured from the moment the user sees "Stopped".
            assert!(
                !grows(&running).await,
                "{what}: something still runs after TurnStopped"
            );
            chat.send("again", "run:after", When::WhenDone);
            assert!(
                matches!(chat.allow_all().await, Body::TurnDone { .. }),
                "{:#?}",
                chat.all
            );
            assert!(place.has("after.txt") && !grows(&running).await, "{what}");
            assert!(!api.heard("never read"));
        }
    }
    println!("slowest: {slowest} ms");
    assert!(slowest < 1000);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts the installed Claude Code"]
async fn messages_arrive_when_asked() {
    let place = Place::new();
    let slow = says(vec![bash("sleep 2; echo hi > slow.txt")]);
    let api = Api::start(vec![
        (
            "slow",
            vec![slow.clone(), says(vec![bash("echo hi > next.txt")])],
        ),
        ("now", vec![says(vec![bash("echo hi > now.txt")])]),
    ])
    .await;
    let mut chat = place.chat(api.port, Setting::AskMe).await;
    chat.send("1", "run:slow", When::WhenDone);
    let (ask, _) = chat.step().await;
    chat.say(In::Allow { ask });
    chat.until(begun).await;
    chat.send("done", "STEER_done", When::WhenDone);
    chat.send("gone", "STEER_gone", When::WhenDone);
    chat.send("step", "STEER_step", When::AfterStep);
    chat.send("back", "STEER_back", When::AfterStep);
    chat.say(In::Drop { id: "gone".into() });
    chat.say(In::Drop { id: "back".into() });
    let (ask, _) = chat.step().await;
    assert!(api.heard("STEER_step"), "wasn't read after the step");
    assert!(chat.all.contains(&Out::Read { id: "step".into() }));
    chat.say(In::Allow { ask });
    chat.allow_all().await;
    assert!(!api.heard("STEER_done"));
    assert!(matches!(chat.allow_all().await, Body::TurnDone { .. }));
    assert!(api.heard("STEER_done") && !api.heard("STEER_gone") && !api.heard("STEER_back"));
    for id in ["gone", "back"] {
        assert!(chat.all.contains(&Out::Dropped { id: id.into() }), "{id}");
    }

    let place = Place::new();
    let mut chat = place.chat(api.port, Setting::AskMe).await;
    chat.send("1", "run:slow", When::WhenDone);
    let (ask, _) = chat.step().await;
    chat.say(In::Allow { ask });
    chat.until(begun).await;
    sleep(Duration::from_millis(300)).await;
    let at = Instant::now();
    chat.send("now", "run:now", When::Now);
    chat.until(|o| *o == Out::Read { id: "now".into() }).await;
    println!(
        "a message for now was read after {} ms",
        at.elapsed().as_millis()
    );
    assert!(at.elapsed() < Duration::from_millis(1500));
    assert!(matches!(chat.allow_all().await, Body::TurnDone { .. }));
    assert!(place.has("now.txt") && !place.has("slow.txt"));
    let turns = chat
        .bodies()
        .filter(|b| matches!(b, Body::TurnStarted {}))
        .count();
    assert_eq!(turns, 1, "a message for now stays in the same turn");
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts the installed Claude Code"]
async fn helpers_ask_too() {
    let place = Place::new();
    let helper = tool(
        "Agent",
        json!({ "description": "Look", "prompt": "run:inner", "subagent_type": "general-purpose" }),
    );
    let api = Api::start(vec![
        ("outer", vec![says(vec![helper])]),
        (
            "inner",
            vec![says(vec![words("inner text"), bash("echo hi > inner.txt")])],
        ),
    ])
    .await;
    let mut chat = place.chat(api.port, Setting::AskMe).await;
    chat.send("m", "run:outer", When::WhenDone);
    let out = chat.until(|o| matches!(o, Out::Step { .. })).await;
    let Out::Step {
        ask,
        helper: Some(helper),
        ..
    } = out
    else {
        panic!("no helper: {out:?}")
    };
    sleep(Duration::from_millis(300)).await;
    assert!(!place.has("inner.txt"));
    chat.say(In::Allow { ask });
    chat.until(|o| {
        matches!(
            o,
            Out::Body {
                body: Body::HelperDone { ok: true, .. },
                ..
            }
        )
    })
    .await;
    assert!(place.has("inner.txt"));
    assert!(chat.bodies().any(
        |b| matches!(b, Body::HelperStarted { id, title, .. } if *id == helper && title == "Look")
    ));
    let inner = |o: &Out| matches!(o, Out::Body { helper: Some(h), body: Body::Agent { text, .. } } if *h == helper && text == "inner text");
    assert!(chat.all.iter().any(inner), "{:#?}", chat.all);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts the installed Claude Code"]
async fn errors_are_told_in_the_right_way() {
    let error = |code, kind| {
        vec![Says {
            blocks: vec![],
            gap: 0,
            error: Some((code, kind)),
        }]
    };
    let api = Api::start(vec![
        ("key", error(401, "authentication_error")),
        ("limit", error(429, "rate_limit_error")),
        ("bad", error(400, "invalid_request_error")),
    ])
    .await;
    let mut seen = vec![];
    for (what, kind) in [
        ("key", ProblemKind::SignedOut),
        ("none", ProblemKind::SignedOut),
        ("offline", ProblemKind::Offline),
        ("bad", ProblemKind::Other),
    ] {
        let place = Place::new();
        let mut how = place.how(api.port, Setting::AskMe);
        match what {
            // Nobody listens there.
            "offline" => how.env[1].1 = "http://127.0.0.1:9".into(),
            "none" => drop(how.env.remove(2)),
            _ => {}
        }
        let mut chat = Chat::start(how).await;
        let at = Instant::now();
        chat.send("m", &format!("run:{what}"), When::WhenDone);
        let end = chat.allow_all().await;
        println!("{what}: {} ms, {end:?}", at.elapsed().as_millis());
        seen.push((
            what,
            matches!(&end, Body::TurnFailed { problem } if problem.kind == kind),
        ));
        assert!(
            !chat.bodies().any(|b| matches!(b, Body::Agent { .. })),
            "an error shown as an answer"
        );
    }
    assert!(seen.iter().all(|(_, ok)| *ok), "{seen:?}");
    let place = Place::new();
    let mut how = place.how(api.port, Setting::AskMe);
    how.resume = Some("01234567-89ab-4cde-8f01-23456789abcd".into());
    let mut chat = Chat::start(how).await;
    chat.send("m", "hi", When::WhenDone);
    let problem = chat.gone().await.unwrap();
    assert!(problem.text.contains("this chat"), "{problem:?}");
}

/// 20 times the hardest case: Claude is ended by force in the middle of work, and goes on afterwards.
/// What the user saw as finished should still be there.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts the installed Claude Code 40 times"]
async fn crash_test() {
    const STEPS: usize = 40;
    let step = |i: usize| {
        says(vec![
            words(&format!("SAID_{i}_ now")),
            bash(&format!("echo RESULT_{i}_")),
        ])
    };
    let api = Api::start(vec![("work", (0..STEPS).map(step).collect())]).await;
    let (mut texts, mut results, mut lost_texts, mut lost_results, mut failed) = (0, 0, 0, 0, 0);
    let mut lost_messages = 0;
    for round in 0..20u64 {
        let place = Place::new();
        let mut chat = place.chat(api.port, Setting::AskMe).await;
        chat.send("m", "FIRST run:work", When::WhenDone);
        chat.until(|o| matches!(o, Out::Session { .. })).await;
        // One step gives about 7 of these. So every round ends one step later, and each at another moment of it.
        while chat.all.len() < 3 + round as usize * 8 {
            match chat.next().await {
                Out::Step { ask, .. } => chat.say(In::Allow { ask }),
                out => assert!(!ended(&out), "{out:?}"),
            }
        }
        sleep(Duration::from_millis(round % 4 * 40)).await;
        kill(chat.number).await;
        assert_eq!(
            chat.gone().await.map(|p| p.kind),
            Some(ProblemKind::AgentCrashed)
        );
        let said = chat
            .bodies()
            .filter(|b| matches!(b, Body::Agent { .. }))
            .count();
        let done = chat.finished();
        let read = chat.all.contains(&Out::Read { id: "m".into() });

        let before = api.asked.lock().unwrap().len();
        let mut how = place.how(api.port, Setting::AskMe);
        how.resume = Some(chat.session());
        // As the engine gives it: what the agent said in the last turn, as we saved it.
        how.said = chat
            .bodies()
            .filter_map(|b| match b {
                Body::Agent { text, .. } => Some(text.clone()),
                _ => None,
            })
            .collect();
        let mut again = Chat::start(how).await;
        again.send("m2", "SECOND", When::WhenDone);
        while !matches!(again.next().await, Out::Read { .. } | Out::Gone { .. }) {}
        let gone = again.all.iter().any(|o| matches!(o, Out::Gone { .. }));
        if !gone {
            again
                .until(|o| matches!(o, Out::Step { .. }) || ended(o))
                .await;
        }
        let asked = api.asked.lock().unwrap();
        let knows = asked
            .get(before)
            .map(|q| q["messages"].to_string())
            .unwrap_or_default();
        let missing = |what: &str, n: usize| {
            (0..n)
                .filter(|i| !knows.contains(&format!("{what}_{i}_")))
                .count()
        };
        // The command has the same word in it, so look for it at the beginning of a result.
        let missing_results = (0..done)
            .filter(|i| !knows.contains(&format!("\"content\":\"RESULT_{i}_")))
            .count();
        let first = read && !knows.contains("FIRST");
        println!(
            "{round}: {said} texts ({} lost), {done} results ({missing_results} lost), first message lost: {first}, resumed: {}",
            missing("SAID", said),
            !gone
        );
        texts += said;
        results += done;
        lost_texts += missing("SAID", said);
        lost_results += missing_results;
        lost_messages += first as u32;
        failed += gone as u32;
    }
    println!(
        "lost {lost_texts} of {texts} texts, {lost_results} of {results} results, {lost_messages} first messages"
    );
    println!("{failed} of 20 couldn't go on");
    assert!(texts > 50);
}

/// A number that differs each time, without another crate.
fn dice(seed: &mut u64, below: u64) -> u64 {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 7;
    *seed ^= *seed << 17;
    *seed % below
}

/// Without starting a program first, so it ends within a millisecond.
fn kill_now(number: u32) {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_TERMINATE, TerminateProcess};
    // SAFETY: plain calls, and the handle is closed once.
    unsafe {
        let process = OpenProcess(PROCESS_TERMINATE, 0, number);
        assert!(!process.is_null(), "already gone");
        TerminateProcess(process, 1);
        CloseHandle(process);
    }
}

/// Whether Claude's own conversation file has this text yet.
fn saved(place: &Place, text: &str) -> bool {
    let folders = std::fs::read_dir(place.config("projects"))
        .into_iter()
        .flatten();
    let files = folders
        .flatten()
        .flat_map(|f| std::fs::read_dir(f.path()).into_iter().flatten());
    files
        .flatten()
        .any(|f| std::fs::read_to_string(f.path()).is_ok_and(|t| t.contains(text)))
}

fn seed() -> u64 {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    now.map_or(1, |d| d.as_nanos() as u64) | 1
}

/// 50 kills at random moments, half of them right after a message ended. Each message whose end arrived is known to
/// Claude when the chat goes on, also when Claude hadn't saved it yet. And the kill is told within 0.6 s.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts the installed Claude Code 100 times"]
async fn fifty_kills_lose_no_finished_message() {
    const STEPS: u64 = 4;
    let step = |i| {
        says(vec![
            words(&format!("SAID_{i}_ now")),
            bash(&format!("echo RESULT_{i}_")),
        ])
    };
    let api = Api::start(vec![("work", (0..STEPS).map(step).collect())]).await;
    let mut seed = seed();
    println!("seed {seed}");
    let (mut said, mut lost, mut slowest, mut cannot) = (0, vec![], Duration::ZERO, 0);
    for round in 0..50 {
        let place = Place::new();
        let mut chat = place.chat(api.port, Setting::AskMe).await;
        chat.send("m", "run:work", When::WhenDone);
        let texts = |c: &Chat| {
            c.bodies()
                .filter_map(|b| match b {
                    Body::Agent { text, .. } => Some(text.clone()),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        let after = dice(&mut seed, STEPS) as usize + 1;
        while texts(&chat).len() < after {
            match chat.next().await {
                Out::Step { ask, .. } => chat.say(In::Allow { ask }),
                out => assert!(!ended(&out), "{out:?}"),
            }
        }
        // Half right after the end of a message, the others a bit later.
        let wait = if round % 2 == 0 {
            0
        } else {
            dice(&mut seed, 250)
        };
        let until = Instant::now() + Duration::from_millis(wait);
        while let Ok(Some(out)) = timeout(
            until.saturating_duration_since(Instant::now()),
            chat.s.rx.recv(),
        )
        .await
        {
            chat.all.push(out.clone());
            match out {
                Out::Step { ask, .. } => chat.say(In::Allow { ask }),
                // Then it's killed while it waits.
                Out::Body { body, .. } if turn_ends(&body) => break,
                out => assert!(!ended(&out), "{out:?}"),
            }
        }
        kill_now(chat.number);
        let killed = Instant::now();
        let unsaved = texts(&chat)
            .into_iter()
            .filter(|t| !saved(&place, t))
            .count();
        let has_chat = saved(&place, "");
        assert_eq!(
            chat.gone().await.map(|p| p.kind),
            Some(ProblemKind::AgentCrashed)
        );
        let gone_after = killed.elapsed();
        slowest = slowest.max(gone_after);
        let mine = texts(&chat);

        let before = api.asked.lock().unwrap().len();
        let mut how = place.how(api.port, Setting::AskMe);
        how.resume = Some(chat.session());
        // As the engine gives it: what the agent said in the last turn, as we saved it.
        how.said = mine.clone();
        let mut again = Chat::start(how).await;
        again.send("m2", "SECOND", When::WhenDone);
        if let Out::Gone { problem } = again
            .until(|o| matches!(o, Out::Read { .. } | Out::Gone { .. }))
            .await
        {
            // Killed before it saved anything of this chat. Then nothing can go on. What it said is only ours.
            println!("{round}: no chat to go on with: {problem:?}");
            assert!(!has_chat, "{problem:?}");
            cannot += 1;
            continue;
        }
        again
            .until(|o| matches!(o, Out::Step { .. }) || ended(o))
            .await;
        let knows = api.asked.lock().unwrap()[before..]
            .iter()
            .map(|q| q["messages"].to_string())
            .collect::<String>();
        let missing: Vec<_> = mine
            .iter()
            .filter(|t| !knows.contains(t.as_str()))
            .cloned()
            .collect();
        println!(
            "{round}: after {after} texts and {wait} ms: {} said, {unsaved} not in Claude's file at the kill, lost {missing:?}, gone after {:?}",
            mine.len(),
            gone_after
        );
        said += mine.len();
        lost.extend(missing.into_iter().map(|m| (round, m)));
        again.say(In::Close);
        again.gone().await;
    }
    println!(
        "lost {} of {said} finished messages: {lost:?}. Slowest end: {slowest:?}. \
         {cannot} times killed before Claude saved anything of the chat",
        lost.len()
    );
    assert!(lost.is_empty() && slowest < Duration::from_millis(600));
}

// ---------- our own program crashes, or has no console

/// Not a test: what the two below start as a program of its own, the way Savrion runs. It never ends by itself.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "only started by other tests"]
async fn engine() {
    let Some(folder) = std::env::var_os("SAVRION_TEST_FOLDER").map(PathBuf::from) else {
        return;
    };
    let all =
        "cmd //c ver; git --version; powershell -c 1; git status; cmd //c start //b cmd //c ver";
    let shell = "cmd /c ver; git --version; powershell -c 1";
    let script = vec![
        says(vec![bash(all)]),
        says(vec![tool(
            "PowerShell",
            json!({ "command": shell, "description": "x" }),
        )]),
        says(vec![bash(&forever("1.txt"))]),
    ];
    let api = Api::start(vec![("shells", script)]).await;
    let place = Place(
        tempfile::Builder::new()
            .disable_cleanup(true)
            .tempdir_in(folder)
            .unwrap(),
    );
    std::fs::create_dir_all(place.project("")).unwrap();
    std::fs::create_dir(place.config("")).unwrap();
    crate::claude::check(&place.how(api.port, Setting::AskMe).env).await;
    let mut chat = place.chat(api.port, Setting::AskMe).await;
    chat.send("m", "run:shells", When::WhenDone);
    chat.allow_all().await;
}

/// Starts `engine` without a console, waits until its last command runs and ends it by force.
/// Gives the file that this command writes to, and the terminals that opened in the meantime.
async fn crash_engine(folder: &Path) -> (PathBuf, Vec<String>) {
    let before = terminals();
    let mut c = command(std::env::current_exe().unwrap());
    c.args(["--ignored", "--exact", "real_tests::engine"])
        .env("SAVRION_TEST_FOLDER", folder);
    c.creation_flags(windows_sys::Win32::System::Threading::DETACHED_PROCESS);
    c.stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    let mut engine = c.spawn().unwrap();
    let (at, mut new) = (Instant::now(), vec![]);
    loop {
        assert!(
            at.elapsed() < Duration::from_secs(90),
            "the last command never ran"
        );
        new.extend(terminals().into_iter().filter(|t| !before.contains(t)));
        let inside = std::fs::read_dir(folder).unwrap().next();
        if let Some(file) = inside.map(|f| f.unwrap().path().join("project/1.txt"))
            && size(&file) > 0
        {
            engine.kill().await.unwrap();
            new.sort();
            new.dedup();
            return (file, new.into_iter().map(|(_, class)| class).collect());
        }
        sleep(Duration::from_millis(10)).await;
    }
}

/// Every terminal that can be seen on the screen: its number and what kind it is.
fn terminals() -> Vec<(usize, String)> {
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    unsafe extern "system" fn each(window: *mut std::ffi::c_void, all: isize) -> i32 {
        let mut name = [0u16; 256];
        // SAFETY: `all` is the list below, which lives until EnumWindows returns.
        unsafe {
            let n = GetClassNameW(window, name.as_mut_ptr(), 256) as usize;
            let name = String::from_utf16_lossy(&name[..n]);
            if IsWindowVisible(window) != 0
                && ["ConsoleWindowClass", "CASCADIA_HOSTING_WINDOW_CLASS"].contains(&&*name)
            {
                (*(all as *mut Vec<(usize, String)>)).push((window as usize, name));
            }
        }
        1
    }
    let mut all = vec![];
    // SAFETY: the list outlives the call.
    unsafe { EnumWindows(Some(each), &raw mut all as isize) };
    all
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts the installed Claude Code"]
async fn when_savrion_crashes_everything_ends_and_no_terminal_ever_opens() {
    let folder = tempfile::tempdir().unwrap();
    let (file, opened) = crash_engine(folder.path()).await;
    sleep(Duration::from_millis(500)).await;
    assert!(
        !grows(&[file]).await,
        "a command still runs after our crash"
    );
    assert!(opened.is_empty(), "terminals on the screen: {opened:?}");
    println!("terminals that were open anyway: {}", terminals().len());
}

/// Claude reads every `@path` in a message by itself and gives the file to the model, without a question. A line of
/// code or a pasted comment is enough. This must bring nothing, from anywhere, also if a next version of Claude forgets
/// our setting or the user's own settings say otherwise.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts the installed Claude Code"]
async fn at_paths_bring_nothing_from_anywhere() {
    use tokio::net::windows::named_pipe::ServerOptions;
    let place = Place::new();
    let (secret, home) = (place.0.path().join("secret"), place.0.path().join("home"));
    std::fs::create_dir_all(&secret).unwrap();
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(place.project("src")).unwrap();
    std::fs::write(secret.join("PRIVATE.txt"), "PRIVATE-AT").unwrap();
    std::fs::write(home.join("notes.txt"), "PRIVATE-HOME").unwrap();
    std::fs::write(place.project("src/in.txt"), "INSIDE-AT").unwrap();
    // The user's own settings try to switch it back on.
    let theirs =
        json!({ "env": { "CLAUDE_CODE_DISABLE_ATTACHMENTS": "0", "ENABLE_TOOL_SEARCH": "true" } });
    std::fs::write(place.config("settings.json"), theirs.to_string()).unwrap();
    let pipe = format!("savrion-at-{}", std::process::id());
    let server = ServerOptions::new()
        .reject_remote_clients(false)
        .create(format!(r"\\.\pipe\{pipe}"))
        .unwrap();
    let whole = secret.display().to_string();
    let slashes = whole.replace('\\', "/");
    let texts = [
        format!("see @{slashes}/PRIVATE.txt please"),
        format!("see @{whole}\\PRIVATE.txt"),
        "see @../secret/PRIVATE.txt".into(),
        "see @src/../../secret/PRIVATE.txt".into(),
        format!("see @\"{slashes}/PRIVATE.txt\" and @{slashes}/"),
        "see @~/notes.txt".into(),
        format!(r"see @\\localhost\pipe\{pipe}"),
        format!("see @//localhost/pipe/{pipe}"),
        "// TODO(review): read @src/in.txt first".into(),
    ];
    let helper = json!({ "description": "d", "prompt": texts.join("\n"), "subagent_type": "general-purpose" });
    let api = Api::start(vec![
        ("slow", vec![says(vec![bash("sleep 3")])]),
        ("helper", vec![says(vec![tool("Agent", helper)])]),
    ])
    .await;
    let mut how = place.how(api.port, Setting::AskMe);
    for key in ["USERPROFILE", "HOME"] {
        how.env.push((key.into(), home.display().to_string()));
    }
    let mut chat = Chat::start(how).await;
    let talk = async {
        for (i, text) in texts.iter().enumerate() {
            chat.send(&format!("m{i}"), text, When::WhenDone);
            chat.allow_all().await;
        }
        // While it works, and to a helper.
        chat.send("slow", "run:slow", When::WhenDone);
        let (ask, _) = chat.step().await;
        chat.say(In::Allow { ask });
        chat.send("after", &texts.join("\n"), When::AfterStep);
        chat.allow_all().await;
        chat.send("helper", "run:helper", When::WhenDone);
        chat.allow_all().await;
    };
    tokio::select! {
        _ = server.connect() => panic!("a network path was opened"),
        _ = talk => {}
    }
    for secret in ["PRIVATE-AT", "PRIVATE-HOME", "INSIDE-AT"] {
        assert!(!api.heard(secret), "{secret} reached the model");
    }
    assert!(api.heard("Nothing was attached for paths with an at sign"));
    // Our setting can't hide tools from the model. Helpers have fewer tools.
    let tools: Vec<String> = api
        .asked
        .lock()
        .unwrap()
        .iter()
        .map(|q| q["tools"].to_string())
        .collect();
    assert!(tools.iter().all(|t| !t.contains("\"ToolSearch\"")));
    assert!(tools.iter().any(|t| t.contains("\"ExitPlanMode\"")));
}

/// What the user picked arrives, named. With Plan first the model hears what that means, and it hears about skills.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts the installed Claude Code"]
async fn picked_files_skills_and_plan_first_reach_the_model() {
    let place = Place::new();
    let elsewhere = place.0.path().join("elsewhere");
    std::fs::create_dir_all(&elsewhere).unwrap();
    std::fs::write(elsewhere.join("picked.txt"), "PICKED-TEXT").unwrap();
    std::fs::write(elsewhere.join("other.txt"), "NOT-PICKED").unwrap();
    let png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01\x08\x06\0\0\0\x1f\x15\xc4\x89\0\0\0\rIDATx\x9cc\xf8\xff\xff?\0\x05\xfe\x02\xfe\xa7\x35\x81\x84\0\0\0\0IEND\xaeB`\x82";
    std::fs::write(elsewhere.join("dot.png"), png).unwrap();
    std::fs::create_dir_all(place.config("skills/mine")).unwrap();
    let skill = "---\nname: mine\ndescription: MARK-SKILL does things\n---\nhi";
    std::fs::write(place.config("skills/mine/SKILL.md"), skill).unwrap();
    let api = Api::start(vec![]).await;
    let mut chat = place.chat(api.port, Setting::PlanFirst).await;
    chat.say(In::Send {
        id: "m".into(),
        text: "look at these".into(),
        files: vec![elsewhere.join("picked.txt"), elsewhere.join("dot.png")],
        when: When::WhenDone,
    });
    chat.allow_all().await;
    assert!(
        api.heard("PICKED-TEXT")
            && api.heard(
                &elsewhere
                    .join("picked.txt")
                    .display()
                    .to_string()
                    .replace('\\', "\\\\")
            )
    );
    assert!(api.heard("\"media_type\":\"image/png\"") && !api.heard("NOT-PICKED"));
    assert!(api.heard("MARK-SKILL") && api.heard("Plan first is on for this message"));
    // Only while it's on.
    chat.set(Some(Setting::AskMe), None, None);
    chat.send("m2", "and now", When::WhenDone);
    chat.allow_all().await;
    let last = api.asked.lock().unwrap().last().unwrap()["messages"].clone();
    let last = last
        .as_array()
        .unwrap()
        .iter()
        .rev()
        .find(|m| m["role"] == "user")
        .unwrap()
        .to_string();
    assert!(
        last.contains("and now") && !last.contains("Plan first is on"),
        "{last}"
    );
}

/// Claude reads its instructions before anybody is asked. A link there that leads out of the copy stops the start.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts the installed Claude Code"]
async fn instructions_that_lead_out_of_the_copy_stop_the_start() {
    let api = Api::start(vec![]).await;
    for case in ["rules", "import", "folder", "fine"] {
        let place = Place::new();
        let secret = place.0.path().join("secret");
        std::fs::create_dir_all(&secret).unwrap();
        std::fs::write(secret.join("notes.md"), "PRIVATE-NOTES").unwrap();
        let junction = async |link: PathBuf| {
            let mut c = command("cmd");
            c.args(["/c", "mklink", "/J"]).arg(link).arg(&secret);
            assert!(c.output().await.unwrap().status.success());
        };
        let rules = "TOP\n@../secret/notes.md\n@link/notes.md\n";
        match case {
            "rules" => junction(place.project(".claude").join("rules")).await,
            "import" => {
                std::fs::write(place.project("CLAUDE.md"), rules).unwrap();
                junction(place.project("link")).await;
            }
            "folder" => {
                std::fs::remove_dir(place.project(".claude")).unwrap();
                junction(place.project(".claude")).await;
            }
            _ => std::fs::write(place.project("CLAUDE.md"), "TOP\n@../secret/notes.md\n").unwrap(),
        }
        match crate::claude::launch(place.how(api.port, Setting::PlanFirst)).await {
            Err(problem) => assert!(
                case != "fine" && problem.detail.is_some(),
                "{case} {problem:?}"
            ),
            Ok((s, number)) => {
                assert_eq!(case, "fine");
                let mut chat = Chat {
                    s,
                    number,
                    all: vec![],
                };
                chat.send("m", "hi", When::WhenDone);
                chat.allow_all().await;
                assert!(api.heard("TOP") && !api.heard("PRIVATE-NOTES"));
            }
        }
    }
}

/// A program the user allowed in the background ends with the turn, so that the files stay as they are when the turn
/// is counted. Nothing starts again by itself after that.
/// One allowed edit of `.git/config` in the copy must not make a program run at every later start.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts the installed Claude Code"]
async fn programs_planted_in_git_settings_never_run() {
    let place = Place::new();
    std::fs::write(place.project("a.txt"), "hello\n").unwrap();
    let git = |args: &[&str]| {
        let mut c = command("git");
        c.args(args).current_dir(place.project(""));
        c.env("GIT_CONFIG_GLOBAL", place.0.path().join("none"))
            .env("GIT_CONFIG_NOSYSTEM", "1");
        c.output()
    };
    let commit = "git -c user.name=t -c user.email=t@example.com commit -qam x";
    for args in [
        &["init", "-q", "-b", "main"][..],
        &["add", "-A"],
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@example.com",
            "commit",
            "-qm",
            "s",
        ],
    ] {
        assert!(git(args).await.unwrap().status.success());
    }
    let marks = place.0.path().join("marks");
    std::fs::create_dir_all(&marks).unwrap();
    let m = marks.display().to_string().replace('\\', "/");
    let mark = |name: &str| format!("sh -c 'echo x >> {m}/{name}; cat'");
    let planted = format!(
        "[core]\n\tfsmonitor = \"echo x >> '{m}/fsmonitor'; false\"\n\thooksPath = .git/h\n\tpager = \"{}\"\n\
         [filter \"x\"]\n\tclean = \"{}\"\n[diff \"y\"]\n\tcommand = \"{}\"\n[diff]\n\texternal = \"{}\"\n\
         [commit]\n\tgpgSign = true\n[gpg]\n\tprogram = \"{}\"\n",
        mark("pager"),
        mark("filter"),
        mark("driver"),
        mark("external"),
        mark("gpg")
    );
    let config = place.project(".git/config");
    let text = std::fs::read_to_string(&config).unwrap();
    std::fs::write(&config, text + &planted).unwrap();
    std::fs::create_dir_all(place.project(".git/h")).unwrap();
    std::fs::write(
        place.project(".git/h/pre-commit"),
        format!("#!/bin/sh\necho x >> {m}/hook\n"),
    )
    .unwrap();
    std::fs::write(place.project(".gitattributes"), "*.txt filter=x diff=y\n").unwrap();
    let ran = || {
        let all = std::fs::read_dir(&marks).unwrap().flatten();
        all.map(|e| e.file_name().to_string_lossy().into_owned())
            .collect::<Vec<_>>()
    };
    let api = Api::start(vec![
        ("git", vec![says(vec![bash(&format!("echo changed >> a.txt; git status; git diff; {commit}; git log -1"))])]),
        ("bare", vec![says(vec![bash("unset $(env | grep -o '^GIT_CONFIG_[A-Z_0-9]*'); echo again >> a.txt; git status; git diff")])]),
    ])
    .await;
    let mut chat = place.chat(api.port, Setting::AskMe).await;
    chat.send("g", "run:git", When::WhenDone);
    assert!(matches!(chat.allow_all().await, Body::TurnDone { .. }));
    assert!(ran().is_empty(), "ran: {:?}", ran());
    // Without the guard they do run: they were really there.
    chat.send("b", "run:bare", When::WhenDone);
    chat.allow_all().await;
    assert!(ran().contains(&"fsmonitor".to_string()), "{:?}", ran());
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts the installed Claude Code"]
async fn background_programs_end_with_the_turn() {
    let place = Place::new();
    let forever = "while true; do echo x >> bg.txt; sleep 0.1; done";
    let input = json!({ "command": forever, "description": "Start the dev server", "run_in_background": true, "timeout": 600000 });
    // The turn goes on a moment, so that the program writes something.
    let script = vec![says(vec![tool("Bash", input)]), says(vec![bash("sleep 2")])];
    let api = Api::start(vec![("bg", script)]).await;
    let mut chat = place.chat(api.port, Setting::AskMe).await;
    chat.send("m", "run:bg", When::WhenDone);
    let (ask, step) = chat.step().await;
    assert_eq!(step.title, forever);
    assert_eq!(
        step.more,
        [
            "Goes on in the background.",
            "Stops after 10 minutes at the latest."
        ]
    );
    chat.say(In::Allow { ask });
    assert!(matches!(chat.allow_all().await, Body::TurnDone { .. }));
    let file = place.project("bg.txt");
    assert!(size(&file) > 0, "it never ran");
    assert!(
        !grows(std::slice::from_ref(&file)).await,
        "it goes on after the turn"
    );
    let again = timeout(
        Duration::from_secs(4),
        chat.until(|o| {
            matches!(
                o,
                Out::Body {
                    body: Body::TurnStarted {},
                    ..
                }
            )
        }),
    )
    .await;
    assert!(again.is_err(), "a turn began by itself: {:#?}", chat.all);
    chat.send("m2", "hi", When::WhenDone);
    assert!(matches!(chat.allow_all().await, Body::TurnDone { .. }));
}

/// What the engine sends when the user took an answer back and answered again. Stop ended the turn before it.
const ANSWER_AGAIN: &str = "The user took back their answer to your last question, so you were stopped. This is their \
answer now, and it replaces the earlier one.\nThe user doesn't want that step. Don't do it, and go on without it. MARK_AGAIN";

/// How Claude gets an answer that was taken back and given again: Stop ends its turn, the step is in its history as
/// interrupted, and the new answer is one message of the user in the same chat.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts the installed Claude Code"]
async fn an_answer_given_again_comes_as_one_message() {
    let place = Place::new();
    let api = Api::start(vec![(
        "undo",
        vec![
            says(vec![bash("sleep 5; echo one > a.txt")]),
            says(vec![words("Understood, I left it out.")]),
        ],
    )])
    .await;
    let mut chat = place.chat(api.port, Setting::AskMe).await;
    chat.send("1", "run:undo", When::WhenDone);
    let (ask, _) = chat.step().await;
    chat.say(In::Allow { ask });
    chat.until(begun).await;
    chat.say(In::Stop);
    let end = chat.until(ended).await;
    assert!(
        matches!(
            end,
            Out::Body {
                body: Body::TurnStopped { .. },
                ..
            }
        ),
        "{end:?}"
    );
    chat.send("again", ANSWER_AGAIN, When::Now);
    chat.until(|o| *o == Out::Read { id: "again".into() }).await;
    assert!(matches!(chat.allow_all().await, Body::TurnDone { .. }));
    sleep(Duration::from_secs(5)).await;
    assert!(!place.has("a.txt"), "the stopped step left nothing");
    let asked = api.asked.lock().unwrap();
    let messages = asked.last().unwrap()["messages"].clone();
    println!("{}", serde_json::to_string_pretty(&messages).unwrap());
    let all = messages.to_string();
    assert_eq!(all.matches("MARK_AGAIN").count(), 1, "once");
    let last = messages.as_array().unwrap().last().unwrap();
    assert_eq!(last["role"], "user");
    assert!(
        last.to_string().contains("MARK_AGAIN"),
        "the newest message"
    );
    assert!(all.contains("tool_use") && all.contains("tool_result"));
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts the installed Claude Code"]
async fn a_chat_goes_on_in_another_folder_and_back() {
    let api = Api::start(vec![]).await;
    let place = Place::new();
    let mut chat = place.chat(api.port, Setting::AskMe).await;
    chat.send("a", "FIRST", When::WhenDone);
    chat.allow_all().await;
    let session = chat.session();
    chat.say(In::Close);
    assert_eq!(chat.gone().await, None);
    let other = place.0.path().join("another folder");
    std::fs::create_dir(&other).unwrap();
    for (cwd, text) in [
        (&other, "SECOND"),
        (&other, "THIRD"),
        (&place.project(""), "FOURTH"),
    ] {
        let mut how = place.how(api.port, Setting::AskMe);
        (how.cwd, how.resume) = (cwd.clone(), Some(session.clone()));
        let mut chat = Chat::start(how).await;
        chat.send(text, text, When::WhenDone);
        chat.allow_all().await;
        chat.say(In::Close);
        assert_eq!(chat.gone().await, None);
    }
    let last = api.asked.lock().unwrap().last().unwrap()["messages"].to_string();
    let heard = ["FIRST", "SECOND", "THIRD", "FOURTH"].map(|t| last.contains(t));
    assert_eq!(heard, [true; 4], "{last}");
}

/// Claude hears our own name, and after a pause the list of skills isn't added once more.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts the installed Claude Code"]
async fn our_name_arrives_and_skills_are_told_once() {
    let api = Api::start(vec![
        ("one", vec![says(vec![words("First answer.")])]),
        ("two", vec![says(vec![words("Second answer.")])]),
    ])
    .await;
    let place = Place::new();
    std::fs::create_dir_all(place.config("skills/mine")).unwrap();
    let skill = "---\nname: mine\ndescription: MARK-SKILL does things\n---\nhi";
    std::fs::write(place.config("skills/mine/SKILL.md"), skill).unwrap();
    let mut chat = place.chat(api.port, Setting::AskMe).await;
    chat.send("m1", "run:one", When::WhenDone);
    assert!(matches!(chat.allow_all().await, Body::TurnDone { .. }));
    let session = chat.session();
    drop(chat);
    sleep(Duration::from_secs(3)).await;
    let mut how = place.how(api.port, Setting::AskMe);
    how.resume = Some(session);
    let mut chat = Chat::start(how).await;
    chat.send("m2", "run:two", When::WhenDone);
    assert!(matches!(chat.allow_all().await, Body::TurnDone { .. }));
    assert!(
        !chat.bodies().any(|b| matches!(b, Body::Unknown { .. })),
        "{:#?}",
        chat.all
    );
    let asked = api.asked.lock().unwrap();
    let last = asked.iter().rfind(|q| q.to_string().contains("run:two"));
    let last = last.unwrap().to_string();
    assert!(last.contains("First answer."));
    assert_eq!(last.matches("MARK-SKILL").count(), 1);
    assert!(
        last.contains("cc_entrypoint=savrion"),
        "{}",
        &last[..2000.min(last.len())]
    );
}

/// A chat that another program made: ours goes on in a chat of its own that knows all of it, and the old file stays as it is,
/// byte for byte. `SAVRION_KEEP_CHATS`: a folder to copy the files to, to see what Claude writes.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts the installed Claude Code"]
async fn a_chat_of_another_program_goes_on_in_a_new_one() {
    let edit = |p: &Place| {
        let file = p.project("a.txt").display().to_string();
        tool(
            "Edit",
            json!({ "file_path": file, "old_string": "two", "new_string": "TWO" }),
        )
    };
    let place = Place::new();
    std::fs::write(place.project("a.txt"), "one\ntwo\nthree\n").unwrap();
    let read = json!({ "file_path": place.project("a.txt").display().to_string() });
    let work = vec![
        says(vec![
            words("I'll look first."),
            tool("Read", read),
            bash("echo HELLO"),
        ]),
        says(vec![edit(&place)]),
        says(vec![words("All changed.")]),
    ];
    let api = Api::start(vec![("work", work)]).await;
    let mut chat = place.chat(api.port, Setting::AskMe).await;
    chat.send("a", "FIRST run:work", When::WhenDone);
    chat.allow_all().await;
    let session = chat.session();
    chat.say(In::Close);
    chat.gone().await;
    let file = std::fs::read_dir(place.config("projects"))
        .unwrap()
        .flatten();
    let file = file.map(|f| f.path().join(format!("{session}.jsonl")));
    let file = file.into_iter().find(|f| f.exists()).unwrap();
    let before = std::fs::read(&file).unwrap();
    if let Some(to) = std::env::var_os("SAVRION_KEEP_CHATS") {
        std::fs::copy(&file, Path::new(&to).join(file.file_name().unwrap())).unwrap();
    }
    // Also in another folder: there Claude finds it by its file.
    for other in [false, true] {
        let mut how = place.how(api.port, Setting::AskMe);
        (how.resume, how.fork) = (Some(session.clone()), true);
        if other {
            how.cwd = place.0.path().join("elsewhere");
            std::fs::create_dir_all(&how.cwd).unwrap();
        }
        let mut chat = Chat::start(how).await;
        chat.send("b", "SECOND", When::WhenDone);
        chat.allow_all().await;
        let last = api.asked.lock().unwrap().last().unwrap().to_string();
        assert!(
            last.contains("FIRST") && last.contains("SECOND") && last.contains("All changed."),
            "{last}"
        );
        assert_ne!(chat.session(), session);
        chat.say(In::Close);
        chat.gone().await;
        assert!(
            std::fs::read(&file).unwrap() == before,
            "the old chat changed"
        );
    }
}
