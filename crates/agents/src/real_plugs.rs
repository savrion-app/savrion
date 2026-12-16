//! What Claude starts without and with, when the user switched things in Savrion. Every server here is a small one of this
//! test, which writes down that it was started.

use super::*;

/// The least that a tool server must say. Needs Node, which Claude's own installer brings along on most computers.
const SERVER: &str = "const fs = require('fs'); const [, , log, name] = process.argv\n\
    fs.appendFileSync(log, name + ' ' + (process.env.PLUG_KEY || '-') + '\\n')\n\
    if (name === 'broken') process.exit(3)\n\
    const say = (id, result) => console.log(JSON.stringify({ jsonrpc: '2.0', id, result }))\n\
    require('readline').createInterface({ input: process.stdin }).on('line', (l) => { const m = JSON.parse(l)\n\
    if (m.method === 'initialize') say(m.id, { protocolVersion: m.params.protocolVersion, capabilities: { tools: {} }, serverInfo: { name, version: '1' } })\n\
    else if (m.method === 'tools/list') say(m.id, { tools: [{ name: 'hi', description: 'MARK-' + name, inputSchema: { type: 'object', properties: {} } }] })\n\
    else if (m.id !== undefined) say(m.id, {}) })\n";

fn home(place: &Place) -> Value {
    std::fs::write(place.config("server.cjs"), SERVER).unwrap();
    let of = |name: &str| json!({ "command": "node", "args": [place.config("server.cjs"), place.config("started.txt"), name] });
    for (folder, name) in [
        ("skills/kept", "kept"),
        ("skills/dropped", "dropped"),
        ("plugins/cache/mk/pack/1/skills/packed", "packed"),
        ("market/pack/skills/packed", "packed"),
    ] {
        std::fs::create_dir_all(place.config(folder)).unwrap();
        let text = format!("---\nname: {name}\ndescription: SKILL-{name}\n---\nhi");
        std::fs::write(place.config(folder).join("SKILL.md"), text).unwrap();
    }
    let pack = place.config("plugins/cache/mk/pack/1");
    std::fs::create_dir_all(pack.join(".claude-plugin")).unwrap();
    let plugin = json!({ "name": "pack", "version": "1", "description": "x", "mcpServers": { "inner": of("inner") } });
    std::fs::write(pack.join(".claude-plugin/plugin.json"), plugin.to_string()).unwrap();
    // Claude only loads one that its shop still has.
    std::fs::create_dir_all(place.config("market/pack/.claude-plugin")).unwrap();
    std::fs::write(
        place.config("market/pack/.claude-plugin/plugin.json"),
        plugin.to_string(),
    )
    .unwrap();
    let installed = json!({ "version": 2, "plugins": { "pack@mk": [{ "scope": "user", "installPath": pack, "version": "1", "installedAt": "2026-12-16T00:00:00Z", "lastUpdated": "2026-12-16T00:00:00Z" }] } });
    std::fs::write(
        place.config("plugins/installed_plugins.json"),
        installed.to_string(),
    )
    .unwrap();
    std::fs::create_dir_all(place.config("market/.claude-plugin")).unwrap();
    let market = json!({ "name": "mk", "owner": { "name": "x" }, "plugins": [{ "name": "pack", "source": "./pack" }] });
    std::fs::write(
        place.config("market/.claude-plugin/marketplace.json"),
        market.to_string(),
    )
    .unwrap();
    let source = json!({ "source": "directory", "path": place.config("market") });
    let known = json!({ "mk": { "source": source, "installLocation": place.config("market"), "lastUpdated": "2026-12-16T00:00:00Z" } });
    std::fs::write(
        place.config("plugins/known_marketplaces.json"),
        known.to_string(),
    )
    .unwrap();
    std::fs::write(
        place.config("settings.json"),
        json!({ "enabledPlugins": { "pack@mk": true } }).to_string(),
    )
    .unwrap();
    let servers = json!({ "good": of("good"), "unwanted": of("unwanted"), "broken": of("broken") });
    std::fs::write(
        place.config(".claude.json"),
        json!({ "mcpServers": servers }).to_string(),
    )
    .unwrap();
    of("added")
}

fn added(v: &Value) -> Server {
    let args = v["args"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a.as_str().unwrap().to_string())
        .collect();
    Server {
        name: "added".into(),
        runs: Runs::Program {
            command: "node".into(),
            args,
        },
        names: vec!["PLUG_KEY".into()],
        headers: vec![],
    }
}

fn started(place: &Place) -> Vec<String> {
    let all = std::fs::read_to_string(place.config("started.txt")).unwrap_or_default();
    let mut all: Vec<String> = all.lines().map(Into::into).collect();
    all.sort();
    all.dedup();
    all
}

fn states(chat: &Chat) -> HashMap<String, PlugState> {
    let of = |o: &Out| match o {
        Out::Servers { servers } => servers.clone(),
        _ => vec![],
    };
    chat.all.iter().flat_map(of).collect()
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts the installed Claude Code"]
async fn what_is_off_never_starts_and_the_model_does_not_hear_of_it() {
    let api = Api::start(vec![]).await;
    // First as it is.
    let place = Place::new();
    home(&place);
    let mut chat = place.chat(api.port, Setting::AskMe).await;
    chat.send("m", "hello", When::WhenDone);
    chat.allow_all().await;
    let known = timeout(Duration::from_secs(20), async {
        while states(&chat).len() < 4 {
            chat.next().await;
        }
    });
    let _ = known.await;
    assert_eq!(
        started(&place),
        ["broken -", "good -", "inner -", "unwanted -"]
    );
    for name in ["SKILL-dropped", "SKILL-packed", "SKILL-kept"] {
        assert!(api.heard(name), "{name}");
    }
    let said = states(&chat);
    assert_eq!(said["good"], PlugState::Works, "{said:?}");
    assert!(
        matches!(said["broken"], PlugState::Failed { .. })
            && said["plugin:pack:inner"] == PlugState::Works
    );

    // And then with the switches.
    let api = Api::start(vec![]).await;
    let place = Place::new();
    let extra = home(&place);
    let before: Vec<_> = ["settings.json", "plugins/installed_plugins.json"]
        .map(|f| std::fs::read(place.config(f)).unwrap())
        .into();
    let mut how = place.how(api.port, Setting::AskMe);
    how.env.push(("PLUG_KEY".into(), "the-value".into()));
    how.plugs = Plugs {
        skills: vec!["dropped".into()],
        servers: vec!["unwanted".into(), "broken".into()],
        plugins: vec!["pack@mk".into()],
        added: vec![added(&extra)],
        ..Plugs::default()
    };
    let mut chat = Chat::start(how).await;
    chat.send("m", "hello", When::WhenDone);
    chat.allow_all().await;
    let _ = timeout(Duration::from_secs(15), async {
        while !states(&chat).contains_key("added") {
            chat.next().await;
        }
    })
    .await;
    // `good` gets the variable too: Claude gives its servers everything it has itself.
    let all = started(&place);
    assert!(
        all.len() == 2 && all.contains(&"added the-value".into()) && all[1].starts_with("good"),
        "{all:?}"
    );
    assert!(api.heard("SKILL-kept") && !api.heard("SKILL-dropped") && !api.heard("SKILL-packed"));
    let skills = chat.all.iter().find_map(|o| match o {
        Out::Skills { skills } => Some(skills.iter().map(|s| s.name.clone()).collect::<Vec<_>>()),
        _ => None,
    });
    let skills = skills.unwrap();
    assert!(
        skills.contains(&"kept".into())
            && !skills.contains(&"dropped".into())
            && !skills.contains(&"packed".into()),
        "{skills:?}"
    );
    let after: Vec<_> = ["settings.json", "plugins/installed_plugins.json"]
        .map(|f| std::fs::read(place.config(f)).unwrap())
        .into();
    assert!(before == after, "a setting of the user changed");
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts the installed Claude Code"]
async fn a_look_starts_only_what_was_asked_for() {
    let api = Api::start(vec![]).await;
    let place = Place::new();
    home(&place);
    let env = place.how(api.port, Setting::AskMe).env;
    let plugs = Plugs {
        servers: vec!["unwanted".into(), "good".into()],
        ..Plugs::default()
    };
    let names = ["broken".to_string(), "plugin:pack:inner".to_string()];
    let said = try_servers(AgentKind::Claude, plugs, &names, &env)
        .await
        .unwrap();
    let said: HashMap<_, _> = said.into_iter().collect();
    assert_eq!(started(&place), ["broken -", "inner -"]);
    assert_eq!(said["plugin:pack:inner"], PlugState::Works);
    assert_eq!(
        said["broken"],
        PlugState::Failed {
            why: "It stopped as soon as it started.".into()
        }
    );
    assert!(api.asked.lock().unwrap().is_empty(), "nothing may be said");
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts the installed Claude Code"]
async fn its_own_command_adds_and_takes_out() {
    let place = Place::new();
    let extra = added(&home(&place));
    let env = place.how(9, Setting::AskMe).env;
    let list = || {
        serde_json::from_slice::<Value>(&std::fs::read(place.config(".claude.json")).unwrap())
            .unwrap()["mcpServers"]
            .clone()
    };
    run_own(
        AgentKind::Claude,
        &extra.own_command(AgentKind::Claude).unwrap(),
        &env,
    )
    .await
    .unwrap();
    assert_eq!(list()["added"]["env"], json!({ "PLUG_KEY": "${PLUG_KEY}" }));
    let web = Server {
        name: "web".into(),
        runs: Runs::Address {
            url: "http://127.0.0.1:9/mcp".into(),
        },
        names: vec![],
        headers: vec![("Authorization".into(), "TOK".into())],
    };
    run_own(
        AgentKind::Claude,
        &web.own_command(AgentKind::Claude).unwrap(),
        &env,
    )
    .await
    .unwrap();
    assert_eq!(
        list()["web"],
        json!({ "type": "http", "url": "http://127.0.0.1:9/mcp", "headers": { "Authorization": "Bearer ${TOK}" } })
    );
    for name in ["added", "web"] {
        let args = ["mcp", "remove", "--scope", "user", name].map(String::from);
        run_own(AgentKind::Claude, &args, &env).await.unwrap();
    }
    assert!(list()["added"].is_null() && list()["web"].is_null() && list()["good"].is_object());
    assert!(started(&place).is_empty());
}
