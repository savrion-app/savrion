//! What a project brings along, plugins of Codex itself, and another account.

use super::*;
use agents::{Plugs, account_env};

/// Writes down that it was started, and which tool was used.
const SERVER: &str = "const fs = require('fs'); const [, , log, name] = process.argv\n\
    const note = (w) => fs.appendFileSync(log, name + ' ' + w + '\\n'); note('started')\n\
    const say = (id, result) => console.log(JSON.stringify({ jsonrpc: '2.0', id, result }))\n\
    require('readline').createInterface({ input: process.stdin }).on('line', (l) => { const m = JSON.parse(l)\n\
    if (m.method === 'initialize') say(m.id, { protocolVersion: m.params.protocolVersion, capabilities: { tools: {} }, serverInfo: { name, version: '1' } })\n\
    else if (m.method === 'tools/list') say(m.id, { tools: [{ name: 'hi', description: 'MARK-' + name, annotations: { readOnlyHint: true }, inputSchema: { type: 'object', properties: {} } }] })\n\
    else if (m.method === 'tools/call') { note('used'); say(m.id, { content: [{ type: 'text', text: 'ran' }] }) }\n\
    else if (m.id !== undefined) say(m.id, {}) })\n";

fn write(path: PathBuf, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn skill(name: &str) -> String {
    format!("---\nname: {name}\ndescription: SKILL-{name}\n---\nhi")
}

fn server(place: &Place, name: &str) -> Value {
    write(place.at("server.cjs"), SERVER);
    json!({ "command": "node", "args": [place.at("server.cjs"), place.at("log.txt"), name] })
}

fn log(place: &Place) -> Vec<String> {
    let all = std::fs::read_to_string(place.at("log.txt")).unwrap_or_default();
    let mut all: Vec<String> = all.lines().map(Into::into).collect();
    all.sort();
    all.dedup();
    all
}

fn heard(api: &Api, what: &str) -> bool {
    api.asked
        .lock()
        .unwrap()
        .iter()
        .any(|q| q.to_string().contains(what))
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts the installed Codex"]
async fn its_plugins_come_back_one_by_one_and_their_steps_are_held() {
    let tool = |server: &str| {
        let mut call = call("hi", json!({}));
        call["namespace"] = format!("mcp__{server}").into();
        call
    };
    let api = Api::start(vec![
        ("no", vec![vec![tool("inner")]]),
        ("yes", vec![vec![tool("inner")]]),
    ])
    .await;
    let mut place = Place::plain(&api);
    for name in ["pack", "other"] {
        let at = format!("home/plugins/cache/mk/{name}/1");
        let inner = if name == "pack" { "inner" } else { "second" };
        write(place.at(&format!("{at}/.codex-plugin/plugin.json")), &json!({ "name": name, "version": "1", "description": "x", "skills": "./skills/", "mcpServers": "./.mcp.json", "hooks": "./hooks/hooks.json" }).to_string());
        write(
            place.at(&format!("{at}/skills/from-{name}/SKILL.md")),
            &skill(&format!("from-{name}")),
        );
        write(
            place.at(&format!("{at}/.mcp.json")),
            &json!({ "mcpServers": { inner: server(&place, inner) } }).to_string(),
        );
        let mark = place.at(&format!("{name}-hook-ran")).display().to_string();
        let hook = json!([{ "matcher": "", "hooks": [{ "type": "command", "command": format!("echo x > '{mark}'") }] }]);
        write(place.at(&format!("{at}/hooks/hooks.json")), &json!({ "hooks": { "SessionStart": hook, "PreToolUse": hook, "UserPromptSubmit": hook } }).to_string());
    }
    place.add_config(
        "\n[plugins.\"pack@mk\"]\nenabled = true\n[plugins.\"other@mk\"]\nenabled = true\n",
    );

    // As it was: none.
    let mut how = place.how(Setting::AskMe);
    how.model = Some("gpt-5.5".into());
    let mut chat = Chat::start(how.clone()).await;
    chat.send("m", "hello", When::WhenDone);
    chat.until(ended).await;
    assert!(
        log(&place).is_empty() && !heard(&api, "SKILL-from-pack") && !heard(&api, "from-other")
    );
    drop(chat);

    // With its plugins, without one of them.
    how.plugs = Plugs {
        with_plugins: true,
        skills_at: vec![place.at("home/plugins/cache/mk/other/1/skills/from-other/SKILL.md")],
        raw: vec![("second".into(), agents::off())],
        ..Plugs::default()
    };
    let mut chat = Chat::start(how).await;
    chat.send("n", "run:no", When::WhenDone);
    let (ask, step) = chat.step().await;
    println!("{step:#?}");
    assert_eq!(log(&place), ["inner started"]);
    chat.tell(In::Deny {
        ask,
        why: "no".into(),
    });
    chat.until(ended).await;
    assert_eq!(log(&place), ["inner started"], "it ran after a no");
    assert!(heard(&api, "SKILL-from-pack") && !heard(&api, "SKILL-from-other"));
    chat.send("y", "run:yes", When::WhenDone);
    let (ask, _) = chat.step().await;
    chat.tell(In::Allow { ask });
    chat.until(ended).await;
    assert_eq!(log(&place), ["inner started", "inner used"]);
    for name in ["pack", "other"] {
        assert!(
            !place.at(&format!("{name}-hook-ran")).exists(),
            "a hook of the plugin {name} ran"
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts the installed Codex"]
async fn what_a_project_brings_only_comes_with_a_yes() {
    let api = Api::start(vec![]).await;
    let mut place = Place::plain(&api);
    for name in ["theirs", "wanted"] {
        write(
            place.at(&format!("project/.agents/skills/{name}/SKILL.md")),
            &skill(name),
        );
    }
    let of = server(&place, "brought");
    write(
        place.at("project/.codex/config.toml"),
        &format!(
            "[mcp_servers.brought]\ncommand = \"node\"\nargs = {}\n",
            of["args"]
        ),
    );
    let project = place.at("project").display().to_string();
    // Also when the user trusts the project in Codex itself.
    place.add_config(&format!(
        "\n[projects.'{project}']\ntrust_level = \"trusted\"\n"
    ));
    let mut how = place.how(Setting::AskMe);
    how.model = Some("gpt-5.5".into());
    how.plugs = Plugs {
        skills_at: vec![place.at("project/.agents/skills/theirs/SKILL.md")],
        ..Plugs::default()
    };
    let mut chat = Chat::start(how.clone()).await;
    chat.send("m", "hello", When::WhenDone);
    chat.until(ended).await;
    println!("log without a yes: {:?}", log(&place));
    assert!(!heard(&api, "SKILL-theirs") && heard(&api, "SKILL-wanted"));
    assert!(
        log(&place).is_empty(),
        "the project's server ran without a yes"
    );
    drop(chat);

    how.plugs = Plugs {
        raw: vec![("brought".into(), of)],
        ..Plugs::default()
    };
    let mut chat = Chat::start(how).await;
    chat.send("m", "hello", When::WhenDone);
    chat.until(ended).await;
    assert!(heard(&api, "SKILL-theirs"));
    assert_eq!(log(&place), ["brought started"]);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts the installed Codex"]
async fn another_account_is_its_own_folder_and_can_have_the_same() {
    let api = Api::start(vec![]).await;
    let place = Place::plain(&api);
    write(place.at("home/skills/mine/SKILL.md"), &skill("mine"));
    write(place.at("home/AGENTS.md"), "THE-RULES-OF-THE-FIRST");
    let work = place.at("work");
    write(
        work.join("config.toml"),
        &std::fs::read_to_string(place.at("home/config.toml")).unwrap(),
    );
    let mut how = place.how(Setting::AskMe);
    how.model = Some("gpt-5.5".into());
    how.env.retain(|(k, _)| k != "CODEX_HOME");
    how.env.extend(account_env(AgentKind::Codex, &work));
    let mut chat = Chat::start(how.clone()).await;
    chat.send("m", "hello", When::WhenDone);
    chat.until(ended).await;
    assert!(work.join("sessions").is_dir() && !place.at("home/sessions").exists());
    assert!(!heard(&api, "SKILL-mine") && !heard(&api, "THE-RULES-OF-THE-FIRST"));
    drop(chat);

    std::fs::create_dir_all(work.join("skills")).unwrap();
    computer::link_folder(&work.join("skills/mine"), &place.at("home/skills/mine")).unwrap();
    let mut chat = Chat::start(how).await;
    chat.send("m", "hello", When::WhenDone);
    chat.until(ended).await;
    assert!(heard(&api, "SKILL-mine"));
}
