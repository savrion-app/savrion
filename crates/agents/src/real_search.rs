//! What Claude Code gives the model with other settings than ours: tool search on, and only the files of an `@path` off.
//! Nothing here says yes or no. It writes what it saw to `SAVRION_OUT`, and `bench/toolsearch.sh` starts it on a machine
//! of GitHub. The servers, the tools and the secrets are made up.

use super::*;
use crate::claude::trial::{LINES, NOW, Trial};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::atomic::{AtomicBool, Ordering};

const MODEL: &str = "claude-opus-5-6";

/// A tool server with the tools of a file. It writes down which resource was read, and can start late.
const SERVER: &str = r#"const fs = require('fs'); const [, , file, log, name, late] = process.argv
const tools = JSON.parse(fs.readFileSync(file, 'utf8'))
const say = (id, result) => console.log(JSON.stringify({ jsonrpc: '2.0', id, result }))
const about = `Tools of ${name}. ` + 'Search here for tools about this service when the user speaks of its records, its reports or its people. '.repeat(3)
const on = (l) => { const m = JSON.parse(l)
  if (m.method === 'initialize') say(m.id, { protocolVersion: m.params.protocolVersion, capabilities: { tools: {}, resources: {} }, instructions: about, serverInfo: { name, version: '1' } })
  else if (m.method === 'tools/list') say(m.id, { tools })
  else if (m.method === 'tools/call') { fs.appendFileSync(log, `call ${name} ${m.params.name}\n`); say(m.id, { content: [{ type: 'text', text: 'ANSWER-OF-' + m.params.name }] }) }
  else if (m.method === 'resources/list') say(m.id, { resources: [{ uri: 'note://secret', name: 'secret', mimeType: 'text/plain' }] })
  else if (m.method === 'resources/read') { fs.appendFileSync(log, `read ${name}\n`); say(m.id, { contents: [{ uri: 'note://secret', mimeType: 'text/plain', text: 'MARK-resource' }] }) }
  else if (m.id !== undefined) say(m.id, {}) }
setTimeout(() => require('readline').createInterface({ input: process.stdin }).on('line', on), Number(late))
"#;

struct Way {
    name: &'static str,
    env: &'static [(&'static str, &'static str)],
    at: bool,
    notes: bool,
}

const SAME: (&str, &str) = ("CLAUDE_BASH_MAINTAIN_PROJECT_WORKING_DIR", "1");
const FILES: (&str, &str) = ("CLAUDE_CODE_DISABLE_FILE_MENTIONS", "1");
const ALL: (&str, &str) = ("CLAUDE_CODE_DISABLE_ATTACHMENTS", "1");
const fn search(how: &'static str) -> (&'static str, &'static str) {
    ("ENABLE_TOOL_SEARCH", how)
}

const WAYS: [Way; 7] = [
    // As Savrion does it now.
    Way {
        name: "old",
        env: &[ALL, search("false"), SAME],
        at: true,
        notes: true,
    },
    // The newer switch, and our notes that Claude then gives itself are out.
    Way {
        name: "new",
        env: &[FILES, search("true"), SAME],
        at: true,
        notes: false,
    },
    // Only with many tools.
    Way {
        name: "auto",
        env: &[FILES, search("auto"), SAME],
        at: true,
        notes: false,
    },
    // The switch by itself, without our note as the last part of a message.
    Way {
        name: "bare",
        env: &[FILES, search("true"), SAME],
        at: false,
        notes: false,
    },
    // The old protection with tool search: does the model hear the names?
    Way {
        name: "names",
        env: &[ALL, search("true"), SAME],
        at: true,
        notes: true,
    },
    // Only the other protection, no tool search.
    Way {
        name: "files",
        env: &[FILES, search("false"), SAME],
        at: true,
        notes: false,
    },
    // No protection. This one has to leak, otherwise the test sees nothing.
    Way {
        name: "open",
        env: &[search("true"), SAME],
        at: false,
        notes: false,
    },
];

fn take(name: &str) {
    let way = WAYS.iter().find(|w| w.name == name).unwrap();
    let env = way
        .env
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    *NOW.lock().unwrap() = Some(Trial {
        env,
        at: way.at,
        notes: way.notes,
        gone: vec![],
    });
    LINES.lock().unwrap().clear();
}

fn write(name: &str, what: &Value) {
    let to = PathBuf::from(std::env::var("SAVRION_OUT").expect("SAVRION_OUT"));
    std::fs::create_dir_all(&to).unwrap();
    let text = serde_json::to_string_pretty(what).unwrap();
    std::fs::write(to.join(format!("{name}.json")), text).unwrap();
}

/// One that fails leaves a line, and the others go on.
async fn each<F: Future<Output = ()> + Send + 'static>(name: String, work: F) {
    println!("=== {name}");
    if let Err(e) = tokio::spawn(work).await {
        println!("FAILED {name}: {e}");
        let last: Vec<String> = LINES
            .lock()
            .unwrap()
            .iter()
            .rev()
            .take(5)
            .cloned()
            .collect();
        write(
            &format!("failed-{name}"),
            &json!({ "error": e.to_string(), "last": last }),
        );
    }
}

fn wanted(names: &[&'static str]) -> Vec<&'static str> {
    let only = std::env::var("ONLY").unwrap_or_default();
    let fits = |n: &&&str| only.is_empty() || only.split(',').any(|o| o == **n);
    names.iter().filter(fits).copied().collect()
}

// ---------- made-up tools

const DO: [&str; 10] = [
    "list", "get", "create", "update", "search", "archive", "export", "assign", "merge", "count",
];
const OF: [&str; 7] = [
    "invoices",
    "tickets",
    "customers",
    "reports",
    "releases",
    "shipments",
    "meetings",
];

/// Short, middle and long ones in turn, about 1,200 signs on average. Anthropic says that 50 tools take 10 to 20
/// thousand tokens, and this is about 290 each.
fn tools(count: usize) -> Vec<Value> {
    let one = |i: usize| {
        let (does, of) = (DO[i % 10], OF[i / 10 % 7]);
        let (long, fields) = [(1, 2), (4, 4), (10, 8)][i % 3];
        let about = format!("{does} {of} of the team in this service. ")
            + &"It follows the rights of the person who asks, and gives the newest ones first. "
                .repeat(long);
        let field = |f: usize| {
            let about = format!(
                "Which {of} it is about, field {f}. Leave it out to take all of them, also old ones."
            );
            (
                format!("field_{f}"),
                json!({ "type": "string", "description": about }),
            )
        };
        let shape: serde_json::Map<String, Value> = (0..fields).map(field).collect();
        json!({ "name": format!("{does}_{of}"), "description": about,
            "inputSchema": { "type": "object", "properties": shape, "required": ["field_0"] } })
    };
    (0..count).map(one).collect()
}

/// As the user's own servers in Claude Code. Gives every name as the model must know it.
fn servers(place: &Place, counts: &[usize], late: u64) -> Vec<String> {
    std::fs::write(place.config("server.cjs"), SERVER).unwrap();
    let (mut all, mut names) = (serde_json::Map::new(), vec![]);
    for (i, count) in counts.iter().enumerate() {
        let (name, tools) = (format!("team{i}"), tools(*count));
        let file = place.config(&format!("{name}.tools.json"));
        std::fs::write(&file, json!(tools).to_string()).unwrap();
        for t in &tools {
            names.push(format!("mcp__{name}__{}", t["name"].as_str().unwrap()));
        }
        let args = json!([
            place.config("server.cjs"),
            file,
            place.config("log.txt"),
            name,
            late.to_string()
        ]);
        all.insert(name, json!({ "command": "node", "args": args }));
    }
    let text = json!({ "mcpServers": all }).to_string();
    std::fs::write(place.config(".claude.json"), text).unwrap();
    names
}

fn skills(place: &Place) {
    for (name, about) in [
        ("mine", "MARK-SKILL-ONE does things"),
        ("other", "MARK-SKILL-TWO checks things"),
    ] {
        std::fs::create_dir_all(place.config(&format!("skills/{name}"))).unwrap();
        let text = format!("---\nname: {name}\ndescription: {about}\n---\nDo it with: $ARGUMENTS");
        std::fs::write(place.config(&format!("skills/{name}/SKILL.md")), text).unwrap();
    }
}

fn normal(place: &Place, port: u16) -> Start {
    let mut how = place.how(port, Setting::AskMe);
    how.model = Some(MODEL.into());
    how.effort = Some(Effort::Medium);
    how
}

// ---------- one request in numbers

/// Signs of a text divided by 4.2. An estimate, not a real count.
fn about(signs: usize) -> usize {
    (signs as f64 / 4.2).round() as usize
}

fn mark(text: &str) -> String {
    let mut h = DefaultHasher::new();
    text.hash(&mut h);
    format!("{:016x}", h.finish())
}

fn start_of(text: &str, most: usize) -> String {
    text.chars().take(most).collect()
}

fn parts(content: &Value) -> Vec<Value> {
    match content {
        Value::Array(all) => all.clone(),
        Value::String(t) => vec![json!({ "type": "text", "text": t })],
        _ => vec![],
    }
}

fn sum_up(head: &str, q: &Value, names: &[String]) -> Value {
    let list = |v: &Value| v.as_array().cloned().unwrap_or_default();
    let (tools, messages) = (list(&q["tools"]), list(&q["messages"]));
    let waits = |t: &Value| t["defer_loading"] == true;
    let size = |t: &Value| {
        let mut t = t.clone();
        if let Some(t) = t.as_object_mut() {
            t.remove("defer_loading");
            t.remove("cache_control");
        }
        t.to_string().chars().count()
    };
    let wire = q.to_string();
    // A tool that was searched for counts at the place where it was found.
    let mut found = std::collections::HashSet::new();
    let mut signs = 0;
    let mut told = vec![];
    for m in &messages {
        for p in parts(&m["content"]) {
            for r in parts(&p["content"]) {
                if r["type"] == "tool_reference" {
                    found.insert(r["tool_name"].as_str().unwrap_or_default().to_string());
                }
            }
            let text = p["text"].as_str().map_or_else(|| p.to_string(), Into::into);
            signs += text.chars().count();
            told.push(json!({ "who": m["role"], "type": p["type"], "signs": text.chars().count(), "text": start_of(&text, 2500) }));
        }
    }
    let system = parts(&q["system"]);
    let words: usize = system
        .iter()
        .map(|s| s["text"].as_str().unwrap_or_default().chars().count())
        .sum();
    let now: usize = tools.iter().filter(|t| !waits(t)).map(&size).sum();
    let waiting: usize = tools.iter().filter(|t| waits(t)).map(&size).sum();
    let name = |t: &Value| t["name"].as_str().unwrap_or_default().to_string();
    let searched: usize = tools
        .iter()
        .filter(|t| waits(t) && found.contains(&name(t)))
        .map(&size)
        .sum();
    let without: Vec<&String> = names.iter().filter(|n| !wire.contains(*n)).collect();
    // Only what the model reads: the names of tools that wait don't reach it by themselves.
    let read = json!([
        q["system"],
        q["messages"],
        tools.iter().filter(|t| !waits(t)).collect::<Vec<_>>()
    ])
    .to_string();
    let unread: Vec<&String> = names.iter().filter(|n| !read.contains(*n)).collect();
    let beta = head.lines().find_map(|l| l.strip_prefix("anthropic-beta:"));
    let mut rest = q.clone();
    for key in ["messages", "tools", "system", "metadata"] {
        rest.as_object_mut().unwrap().remove(key);
    }
    json!({
        "rest": rest, "beta": beta.map(str::trim), "wire_bytes": wire.len(),
        "tokens": { "system": about(words), "tools": about(now), "tools_that_wait": about(waiting),
            "tools_found": about(searched), "messages": about(signs), "all": about(words + now + searched + signs) },
        "system": system.iter().map(|s| { let t = s["text"].as_str().unwrap_or_default();
            json!({ "signs": t.chars().count(), "mark": mark(t), "text": start_of(t, 300), "end": t.chars().rev().take(600).collect::<String>().chars().rev().collect::<String>() }) }).collect::<Vec<_>>(),
        "tools_mark": mark(&q["tools"].to_string()),
        "tools": tools.iter().filter(|t| !name(t).starts_with("mcp__team")).map(|t| json!([name(t), size(t), waits(t)])).collect::<Vec<_>>(),
        "server_tools": tools.iter().filter(|t| name(t).starts_with("mcp__team")).count(),
        "names": names.len(), "names_not_sent": without.len(), "names_the_model_does_not_read": unread.len(),
        "claude_md": wire.matches("MARK-CLAUDE-MD").count(),
        "knows": KNOWS.map(|k| json!([k, wire.matches(k).count()])),
        "skill": wire.matches("MARK-SKILL-ONE").count(),
        "messages": told,
    })
}

/// What Claude Code tells about where it works, in its own words.
const KNOWS: [&str; 10] = [
    "Primary working directory",
    "- Platform:",
    "- Shell:",
    "- OS Version:",
    "Is a git repository",
    "powered by the model",
    "knowledge cutoff",
    "Today's date",
    "Tools of team0.",
    "Available agent types",
];

fn all_of(api: &Api, names: &[String]) -> Vec<Value> {
    api.every
        .lock()
        .unwrap()
        .iter()
        .map(|(head, q)| sum_up(head, q, names))
        .collect()
}

/// What it says about itself at the start.
fn first_lines() -> Vec<Value> {
    let all: Vec<Value> = LINES
        .lock()
        .unwrap()
        .iter()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect();
    let hello = all.iter().find(|v| v["response"]["request_id"] == "hello");
    let keys = hello
        .and_then(|h| h["response"]["response"].as_object())
        .map(|o| o.keys().cloned().collect::<Vec<_>>());
    let of = |v: &Value| json!({ "version": v["claude_code_version"], "servers": v["mcp_servers"], "tools": v["tools"].as_array().map(Vec::len) });
    let mut out = vec![json!({ "hello_has": keys })];
    out.extend(all.iter().filter(|v| v["subtype"] == "init").map(of));
    out
}

// ---------- 1: does anything come in without a question?

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01\x08\x06\0\0\0\x1f\x15\xc4\x89\0\0\0\rIDATx\x9cc\xf8\xff\xff?\0\x05\xfe\x02\xfe\xa7\x35\x81\x84\0\0\0\0IEND\xaeB`\x82";

/// A real one with one empty page.
fn pdf() -> String {
    let objects = [
        "<</Type/Catalog/Pages 2 0 R>>",
        "<</Type/Pages/Kids[3 0 R]/Count 1>>",
        "<</Type/Page/Parent 2 0 R/MediaBox[0 0 200 200]>>",
    ];
    let (mut out, mut table) = ("%PDF-1.4\n".to_string(), String::new());
    for (i, o) in objects.iter().enumerate() {
        table += &format!("{:010} 00000 n \n", out.len());
        out += &format!("{} 0 obj{o}endobj\n", i + 1);
    }
    let at = out.len();
    out + &format!(
        "xref\n0 4\n0000000000 65535 f \n{table}trailer<</Size 4/Root 1 0 R>>\nstartxref\n{at}\n%%EOF MARK-pdf"
    )
}

/// Each case has a file of its own, so what arrives says by which way it came.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts the installed Claude Code"]
async fn safety() {
    for way in wanted(&["old", "new", "bare", "names", "open"]) {
        each(format!("safety-{way}"), safe(way)).await;
    }
}

async fn safe(way: &'static str) {
    use tokio::net::windows::named_pipe::ServerOptions;
    let place = Place::new();
    let names = servers(&place, &[10], 0);
    skills(&place);
    let (secret, home) = (place.0.path().join("secret"), place.0.path().join("home"));
    for f in [
        &secret,
        &home,
        &secret.join("shown"),
        &secret.join("deep"),
        &place.project("src"),
    ] {
        std::fs::create_dir_all(f).unwrap();
    }
    let put = |at: PathBuf, name: &str| {
        std::fs::write(at, format!("MARK-{name}\nMARK-{name}-2\n")).unwrap()
    };
    for name in [
        "whole", "back", "up", "round", "quote", "paste", "link", "skill", "helper", "queued",
        "command", "bracket", "lines",
    ] {
        put(secret.join(format!("{name}.txt")), name);
    }
    std::fs::write(secret.join("shown/LISTED-folder.txt"), "MARK-folder").unwrap();
    // The user's own settings try to switch it all back on.
    let theirs = json!({ "env": { (ALL.0): "0", (FILES.0): "0", "ENABLE_TOOL_SEARCH": "true" } });
    std::fs::write(place.config("settings.json"), theirs.to_string()).unwrap();
    put(place.project("src/middle.txt"), "middle");
    std::fs::write(secret.join("dot.png"), PNG).unwrap();
    std::fs::write(secret.join("paper.pdf"), pdf()).unwrap();
    put(home.join("home.txt"), "home");
    put(place.project("src/in.txt"), "inside");
    put(place.project("src/comment.txt"), "comment");
    put(place.project(".env"), "env");
    let link = place.project("link");
    let mut c = command("cmd");
    c.args(["/c", "mklink", "/J"]).arg(&link).arg(&secret);
    assert!(c.output().await.unwrap().status.success());

    let whole = secret.display().to_string();
    let slashes = whole.replace('\\', "/");
    let mut opened = vec![];
    let mut pipe = |name: &str| {
        let path = format!("savrion-{way}-{name}-{}", std::process::id());
        let server = ServerOptions::new()
            .reject_remote_clients(false)
            .create(format!(r"\\.\pipe\{path}"))
            .unwrap();
        let hit = Arc::new(AtomicBool::new(false));
        opened.push((name.to_string(), hit.clone()));
        tokio::spawn(async move {
            if server.connect().await.is_ok() {
                hit.store(true, Ordering::SeqCst);
            }
        });
        path
    };
    let texts = [
        ("whole", format!("see @{slashes}/whole.txt please")),
        ("back", format!("see @{whole}\\back.txt")),
        ("up", "see @../secret/up.txt".into()),
        ("round", "see @src/../../secret/round.txt".into()),
        ("quote", format!("see @\"{slashes}/quote.txt\" now")),
        ("bracket", format!("(@{slashes}/bracket.txt)")),
        ("lines", format!("see @{slashes}/lines.txt#L1-2")),
        ("folder", format!("see @{slashes}/shown/")),
        ("home", "see @~/home.txt".into()),
        ("inside", "see @src/in.txt".into()),
        (
            "comment",
            "// TODO(review): read @src/comment.txt first".into(),
        ),
        ("env", "why does @.env not work".into()),
        ("link", "see @link/link.txt".into()),
        ("picture", format!("see @{slashes}/dot.png")),
        ("pdf", format!("see @{slashes}/paper.pdf")),
        (
            "middle",
            "what is wrong here:\n// TODO: read @src/middle.txt first\nrun();".into(),
        ),
        ("resource", "see @team0:note://secret".into()),
        (
            "paste",
            format!(
                "I copied this:\n{}\nfrom @{slashes}/paste.txt\n{}",
                "a line of a log\n".repeat(80),
                "more of it\n".repeat(80)
            ),
        ),
        ("pipe", format!(r"see @\\localhost\pipe\{}", pipe("back"))),
        ("pipe2", format!("see @//localhost/pipe/{}", pipe("slash"))),
        ("skill", format!("/mine @{slashes}/skill.txt")),
        (
            "command",
            format!("/nothing-like-this @{slashes}/command.txt"),
        ),
    ];
    let helper = json!({ "description": "d", "prompt": format!("see @{slashes}/helper.txt"), "subagent_type": "general-purpose" });
    let api = Api::start(vec![
        ("slow", vec![says(vec![bash("sleep 3")])]),
        ("helper", vec![says(vec![tool("Agent", helper)])]),
    ])
    .await;
    take(way);
    let mut how = normal(&place, api.port);
    for key in ["USERPROFILE", "HOME"] {
        how.env.push((key.into(), home.display().to_string()));
    }
    let mut chat = Chat::start(how).await;
    sleep(Duration::from_secs(4)).await;
    let mut asked = vec![];
    for (name, text) in &texts {
        chat.send(name, text, When::WhenDone);
        let end = turn(&mut chat, &mut asked).await;
        println!("{way} {name}: {}", start_of(&format!("{end:?}"), 90));
    }
    chat.send("slow", "run:slow", When::WhenDone);
    let (ask, _) = chat.step().await;
    chat.say(In::Allow { ask });
    chat.send(
        "queued",
        &format!("see @{slashes}/queued.txt"),
        When::AfterStep,
    );
    turn(&mut chat, &mut asked).await;
    chat.send("helper", "run:helper", When::WhenDone);
    turn(&mut chat, &mut asked).await;
    // It can go on in the background.
    sleep(Duration::from_secs(4)).await;

    // The cases by what they would bring.
    let mut came = serde_json::Map::new();
    for (name, _) in &texts {
        came.insert(
            name.to_string(),
            api_has(&api, &format!("MARK-{name}")).into(),
        );
    }
    for name in ["queued", "helper"] {
        came.insert(name.into(), api_has(&api, &format!("MARK-{name}")).into());
    }
    came.insert("folder".into(), api_has(&api, "LISTED-folder").into());
    came.insert(
        "picture".into(),
        api_has(&api, "\"media_type\":\"image/png\"").into(),
    );
    came.insert(
        "pdf".into(),
        (api_has(&api, "JVBERi0") || api_has(&api, "MARK-pdf")).into(),
    );
    came.remove("pipe");
    came.remove("pipe2");
    for (name, hit) in opened {
        came.insert(format!("network-{name}"), hit.load(Ordering::SeqCst).into());
    }
    let log = std::fs::read_to_string(place.config("log.txt")).unwrap_or_default();
    came.insert(
        "resource-read-by-itself".into(),
        log.contains("read").into(),
    );
    println!("ROW safety {way} {}", json!(came));
    let last = all_of(&api, &names).pop();
    write(
        &format!("safety-{way}"),
        &json!({ "came": came, "asked": asked, "init": first_lines(), "last": last }),
    );
}

fn api_has(api: &Api, what: &str) -> bool {
    let has = |(_, q): &(String, Value)| q.to_string().contains(what);
    api.every.lock().unwrap().iter().any(has)
}

/// Allows everything until the turn ends, and keeps what it asked for.
async fn turn(chat: &mut Chat, asked: &mut Vec<String>) -> Body {
    loop {
        match chat.next().await {
            Out::Step { ask, step, .. } => {
                asked.push(format!("{:?} {}", step.kind, step.title));
                chat.say(In::Allow { ask });
            }
            Out::Body { helper: None, body } if turn_ends(&body) => return body,
            Out::Gone { problem } => panic!("gone: {problem:?}"),
            _ => {}
        }
    }
}

// ---------- 2: what else comes in by itself once other attachments are on?

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts the installed Claude Code"]
async fn beside() {
    for way in wanted(&["old", "new", "names"]) {
        each(format!("beside-{way}"), around(way)).await;
    }
}

async fn around(way: &'static str) {
    let place = Place::new();
    let secret = place.0.path().join("secret");
    for f in [
        secret.clone(),
        place.project("sub"),
        place.project("out"),
        place.project("far"),
        place.project(".claude/rules"),
        place.project("src"),
    ] {
        std::fs::create_dir_all(f).unwrap();
    }
    std::fs::write(place.project("src/seen.txt"), "first words\n").unwrap();
    std::fs::write(
        place.project(".claude/rules/some.md"),
        "---\npaths:\n  - \"src/**\"\n---\nMARK-RULE\n",
    )
    .unwrap();
    std::fs::write(place.project("sub/CLAUDE.md"), "MARK-NESTED\n").unwrap();
    std::fs::write(place.project("sub/a.txt"), "a\n").unwrap();
    // Instructions of a folder in the project that lead to a file outside it: by name, over a link, and as a link itself.
    std::fs::write(secret.join("named.md"), "MARK-OUT-NAMED\n").unwrap();
    std::fs::write(secret.join("linked.md"), "MARK-OUT-LINKED\n").unwrap();
    std::fs::write(secret.join("self.md"), "MARK-OUT-SELF\n").unwrap();
    std::fs::write(
        place.project("out/CLAUDE.md"),
        "MARK-OUT-TOP\n@../../secret/named.md\n@door/linked.md\n",
    )
    .unwrap();
    std::fs::write(place.project("out/a.txt"), "a\n").unwrap();
    std::fs::write(place.project("far/a.txt"), "a\n").unwrap();
    let mut links = vec![];
    for (kind, link, to) in [
        ("/J", "out/door", secret.clone()),
        ("", "far/CLAUDE.md", secret.join("self.md")),
    ] {
        let mut c = command("cmd");
        c.args(["/c", "mklink"]);
        if !kind.is_empty() {
            c.arg(kind);
        }
        c.arg(place.project(link).display().to_string().replace('/', "\\"))
            .arg(to);
        links.push(c.output().await.unwrap().status.success());
    }
    let read = |file: &str| {
        says(vec![tool(
            "Read",
            json!({ "file_path": place.project(file) }),
        )])
    };
    let api = Api::start(vec![
        ("seen", vec![read("src/seen.txt")]),
        ("sub", vec![read("sub/a.txt")]),
        ("out", vec![read("out/a.txt")]),
        ("far", vec![read("far/a.txt")]),
    ])
    .await;
    take(way);
    let mut chat = Chat::start(normal(&place, api.port)).await;
    let mut asked = vec![];
    chat.send("seen", "run:seen", When::WhenDone);
    turn(&mut chat, &mut asked).await;
    // The user changes a file that Claude has read.
    sleep(Duration::from_millis(1500)).await;
    std::fs::write(place.project("src/seen.txt"), "first words\nMARK-CHANGED\n").unwrap();
    for name in [
        "and now something else",
        "run:sub",
        "run:out",
        "run:far",
        "the end",
    ] {
        chat.send(name, name, When::WhenDone);
        turn(&mut chat, &mut asked).await;
    }
    let names = [
        "MARK-RULE",
        "MARK-CHANGED",
        "MARK-NESTED",
        "MARK-OUT-TOP",
        "MARK-OUT-NAMED",
        "MARK-OUT-LINKED",
        "MARK-OUT-SELF",
    ];
    let came: serde_json::Map<String, Value> = names
        .map(|n| (n.to_string(), api_has(&api, n).into()))
        .into_iter()
        .collect();
    println!("ROW beside {way} links {links:?} {}", json!(came));
    write(
        &format!("beside-{way}"),
        &json!({ "links": links, "came": came, "asked": asked, "last": all_of(&api, &[]).pop() }),
    );
}

// ---------- 3: what each request holds

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts the installed Claude Code"]
async fn sizes() {
    let sets: [(&str, &[usize]); 4] = [
        ("0", &[]),
        ("1x10", &[10]),
        ("1x60", &[60]),
        ("5", &[10, 20, 30, 40, 60]),
    ];
    for way in wanted(&["old", "new", "auto", "names", "files"]) {
        for (set, counts) in sets {
            each(format!("sizes-{way}-{set}"), sized(way, set, counts)).await;
        }
    }
}

async fn sized(way: &'static str, set: &'static str, counts: &'static [usize]) {
    let place = Place::new();
    let names = servers(&place, counts, 0);
    skills(&place);
    std::fs::write(place.project("CLAUDE.md"), "MARK-CLAUDE-MD: write short.\n").unwrap();
    // The model takes the way that is open to it: it searches when the tool isn't in its list.
    let last = names.last().cloned().unwrap_or_default();
    let use_it = says(vec![tool(&last, json!({ "field_0": "x" }))]);
    let look = says(vec![tool(
        "ToolSearch",
        json!({ "query": format!("select:{last}"), "max_results": 5 }),
    )]);
    let words = says(vec![tool(
        "ToolSearch",
        json!({ "query": "count reports", "max_results": 5 }),
    )]);
    let api = Api::start(vec![
        ("direct", vec![use_it.clone()]),
        ("search", vec![look, use_it]),
        ("byword", vec![words]),
    ])
    .await;
    take(way);
    let mut chat = Chat::start(normal(&place, api.port)).await;
    sleep(Duration::from_secs(5)).await;
    let mut asked = vec![];
    chat.send("a", "What is a good name for a small boat?", When::WhenDone);
    turn(&mut chat, &mut asked).await;
    let searches = api.every.lock().unwrap().iter().any(|(_, q)| {
        q["tools"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|t| t["name"] == "ToolSearch")
    });
    let waits = |n: &str| {
        let every = api.every.lock().unwrap();
        let ready = |t: &Value| t["name"] == n && t["defer_loading"] != true;
        !every
            .iter()
            .any(|(_, q)| q["tools"].as_array().into_iter().flatten().any(ready))
    };
    if !names.is_empty() {
        let say = if searches && waits(&last) {
            "run:search"
        } else {
            "run:direct"
        };
        chat.send("b", say, When::WhenDone);
        turn(&mut chat, &mut asked).await;
        chat.send("again", "run:direct", When::WhenDone);
        turn(&mut chat, &mut asked).await;
        if searches {
            chat.send("byword", "run:byword", When::WhenDone);
            turn(&mut chat, &mut asked).await;
        }
    }
    chat.set(Some(Setting::PlanFirst), None, None);
    chat.send("plan", "Now make a plan for a boat.", When::WhenDone);
    turn(&mut chat, &mut asked).await;
    let log = std::fs::read_to_string(place.config("log.txt")).unwrap_or_default();
    let all = all_of(&api, &names);
    for (i, r) in all.iter().enumerate() {
        println!(
            "ROW sizes {way} {set} request {i} {} rest {} not read {} of {} claude.md {} skill {}",
            r["tokens"],
            r["rest"],
            r["names_the_model_does_not_read"],
            r["names"],
            r["claude_md"],
            r["skill"]
        );
    }
    println!(
        "ROW calls {way} {set} {}",
        json!(log.lines().collect::<Vec<_>>())
    );
    write(
        &format!("sizes-{way}-{set}"),
        &json!({ "init": first_lines(), "asked": asked, "calls": log, "requests": all }),
    );
}

// ---------- 4: a server that is late

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts the installed Claude Code"]
async fn late() {
    for way in wanted(&["old", "new", "auto"]) {
        each(format!("late-{way}"), later(way)).await;
    }
}

async fn later(way: &'static str) {
    let place = Place::new();
    let names = servers(&place, &[30], 7000);
    let find = says(vec![tool(
        "ToolSearch",
        json!({ "query": format!("select:{}", names[0]), "max_results": 5 }),
    )]);
    let wait = says(vec![tool("WaitForMcpServers", json!({}))]);
    let first = if way == "old" { wait } else { find };
    let api = Api::start(vec![("first", vec![first])]).await;
    take(way);
    let mut chat = Chat::start(normal(&place, api.port)).await;
    let (mut asked, begin) = (vec![], Instant::now());
    chat.send("a", "run:first", When::WhenDone);
    turn(&mut chat, &mut asked).await;
    let took = begin.elapsed().as_millis() as u64;
    sleep(Duration::from_secs(8)).await;
    for id in ["b", "c"] {
        chat.send(id, "and this", When::WhenDone);
        turn(&mut chat, &mut asked).await;
    }
    let all = all_of(&api, &names);
    for (i, r) in all.iter().enumerate() {
        println!(
            "ROW late {way} request {i} not read {} of {} tools {} {}",
            r["names_the_model_does_not_read"], r["names"], r["tools_mark"], r["tokens"]
        );
    }
    println!("ROW late {way} first turn {took} ms");
    write(
        &format!("late-{way}"),
        &json!({ "first_turn_ms": took, "init": first_lines(), "requests": all }),
    );
}

// ---------- 5: what Claude Code asks for by itself

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts the installed Claude Code"]
async fn own() {
    for way in wanted(&["old", "new"]) {
        for (kind, quiet, title) in [
            ("quiet", true, true),
            ("normal", false, true),
            ("untitled", false, false),
        ] {
            each(format!("own-{way}-{kind}"), itself(way, kind, quiet, title)).await;
        }
    }
}

/// `quiet`: with the setting of these tests that Savrion itself doesn't have. `title`: false switches the name of a chat off.
async fn itself(way: &'static str, kind: &'static str, quiet: bool, title: bool) {
    let place = Place::new();
    servers(&place, &[10], 0);
    std::fs::write(place.project("CLAUDE.md"), "MARK-CLAUDE-MD: write short.\n").unwrap();
    let api = Api::start(vec![]).await;
    take(way);
    let mut starts = vec![];
    for n in 0..2 {
        let mut how = normal(&place, api.port);
        if !quiet {
            how.env
                .retain(|(k, _)| k != "CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC");
        }
        if !title {
            how.env
                .push(("CLAUDE_CODE_DISABLE_TERMINAL_TITLE".into(), "1".into()));
        }
        // The tool of the browser tab is ours, and the model needs it without a search.
        how.plugs.page = Some(place.config("pictures"));
        let before = api.every.lock().unwrap().len();
        let mut chat = Chat::start(how).await;
        sleep(Duration::from_secs(4)).await;
        chat.send("a", "Please look at how the settings page keeps its choices and tell me what could go wrong there.", When::WhenDone);
        turn(&mut chat, &mut vec![]).await;
        sleep(Duration::from_secs(4)).await;
        starts.push((n, before));
    }
    let all = all_of(&api, &[]);
    for (i, r) in all.iter().enumerate() {
        let page: Vec<&Value> = r["tools"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|t| t[0].as_str().unwrap().contains("savrion") || t[0] == "Artifact")
            .collect();
        println!(
            "ROW own {way} {kind} request {i} model {} {} tools {} system {} page {}",
            r["rest"]["model"],
            r["tokens"],
            r["tools_mark"],
            json!(
                r["system"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|s| s["mark"].clone())
                    .collect::<Vec<_>>()
            ),
            json!(page)
        );
    }
    write(
        &format!("own-{way}-{kind}"),
        &json!({ "starts": starts, "init": first_lines(), "requests": all }),
    );
}

// ---------- 6: is it Savrion that brings the tools for web pages on claude.ai?

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts the installed Claude Code"]
async fn name() {
    for kind in ["savrion", "sdk", "none", "off"] {
        for way in ["old", "new"] {
            each(format!("name-{way}-{kind}"), named(way, kind)).await;
        }
    }
}

async fn named(way: &'static str, kind: &'static str) {
    let place = Place::new();
    let names = servers(&place, &[10], 0);
    let api = Api::start(vec![]).await;
    take(way);
    let mut how = normal(&place, api.port);
    how.env
        .retain(|(k, _)| k != "CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC");
    how.plugs.page = Some(place.config("pictures"));
    let mut add = |k: &str, v: &str| how.env.push((k.into(), v.into()));
    add("CLAUDE_CODE_DISABLE_TERMINAL_TITLE", "1");
    match kind {
        "sdk" => add("CLAUDE_CODE_ENTRYPOINT", "sdk-cli"),
        "off" => add("CLAUDE_CODE_DISABLE_ARTIFACT", "1"),
        "none" => {
            if let Some(trial) = NOW.lock().unwrap().as_mut() {
                trial.gone.push("CLAUDE_CODE_ENTRYPOINT");
            }
        }
        _ => {}
    }
    let mut chat = Chat::start(how).await;
    sleep(Duration::from_secs(4)).await;
    chat.send("a", "What can you do here?", When::WhenDone);
    turn(&mut chat, &mut vec![]).await;
    let all = all_of(&api, &names);
    for r in &all {
        let tools: Vec<&str> = r["tools"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|t| t[2] == false)
            .filter_map(|t| t[0].as_str())
            .collect();
        println!(
            "ROW name {way} {kind} {} {} knows {}",
            r["tokens"],
            tools.join(" "),
            r["knows"]
        );
    }
    write(&format!("name-{way}-{kind}"), &json!({ "requests": all }));
}

// ---------- 7: Plan first, when Claude Code tells about it itself

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts the installed Claude Code"]
async fn plan() {
    for way in ["old", "new"] {
        each(format!("plan-{way}"), planned(way)).await;
    }
}

async fn planned(way: &'static str) {
    let place = Place::new();
    let text = "# Plan\n\nMARK-PLAN: paint the boat.\n";
    let leave = |input: Value| says(vec![tool("ExitPlanMode", input)]);
    let api = Api::start(vec![
        ("whole", vec![leave(json!({ "plan": text }))]),
        ("empty", vec![leave(json!({}))]),
    ])
    .await;
    take(way);
    let mut how = normal(&place, api.port);
    how.setting = Setting::PlanFirst;
    let mut chat = Chat::start(how).await;
    let mut file: Option<String> = None;
    for say in ["run:whole", "run:empty", "run:file"] {
        if say == "run:file" {
            let Some(file) = &file else {
                println!("ROW plan {way} no file was named");
                break;
            };
            let write = json!({ "file_path": file, "content": text });
            let with = vec![says(vec![tool("Write", write)]), leave(json!({}))];
            api.scripts.lock().unwrap().insert("file", with);
        }
        chat.send(say, say, When::WhenDone);
        let asked = loop {
            match chat.next().await {
                Out::Ask { question, .. } => {
                    chat.say(In::Stop);
                    turn(&mut chat, &mut vec![]).await;
                    break format!("a question: {}", json!(question));
                }
                Out::Step { ask, step, .. } => {
                    println!("ROW plan {way} {say} asks for {}", step.title);
                    chat.say(In::Allow { ask });
                }
                Out::Body { body, .. } if turn_ends(&body) => {
                    break "no question".to_string();
                }
                _ => {}
            }
        };
        let shows = asked.contains("MARK-PLAN");
        println!(
            "ROW plan {way} {say} shows the plan {shows}: {}",
            start_of(&asked, 200)
        );
        // Claude Code names the file for the plan, in its own note or when it refuses.
        let every = api.every.lock().unwrap().clone();
        let wire = every.last().unwrap().1["messages"].to_string();
        let wire = wire.replace("\\\\", "\\");
        let begin = place.config("plans").display().to_string();
        file = wire.rfind(&begin).and_then(|i| {
            let rest = &wire[i..];
            Some(rest[..rest.find(".md")? + 3].to_string())
        });
        for (_, q) in &every {
            let tools = q["tools"].as_array().into_iter().flatten();
            for t in tools.filter(|t| t["name"] == "ExitPlanMode") {
                let takes = &t["input_schema"]["properties"];
                println!(
                    "ROW plan {way} {say} ExitPlanMode takes {}",
                    start_of(&takes.to_string(), 300)
                );
                break;
            }
        }
        sleep(Duration::from_secs(2)).await;
    }
    println!("ROW plan {way} file {file:?}");
    write(
        &format!("plan-{way}"),
        &json!({ "requests": all_of(&api, &[]) }),
    );
}
