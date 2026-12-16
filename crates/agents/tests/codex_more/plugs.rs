//! What Codex starts without and with, when the user switched things in Savrion. Every server here is a small one of this
//! test, which writes down that it was started.

use super::*;
use agents::{Plugs, Runs, Server, run_own, try_servers};

const SERVER: &str = "const fs = require('fs'); const [, , log, name] = process.argv\n\
    fs.appendFileSync(log, name + ' ' + (process.env.PLUG_KEY || '-') + '\\n')\n\
    if (name === 'broken') process.exit(3)\n\
    const say = (id, result) => console.log(JSON.stringify({ jsonrpc: '2.0', id, result }))\n\
    require('readline').createInterface({ input: process.stdin }).on('line', (l) => { const m = JSON.parse(l)\n\
    if (m.method === 'initialize') say(m.id, { protocolVersion: m.params.protocolVersion, capabilities: { tools: {} }, serverInfo: { name, version: '1' } })\n\
    else if (m.method === 'tools/list') say(m.id, { tools: [{ name: 'hi', description: 'MARK-' + name, inputSchema: { type: 'object', properties: {} } }] })\n\
    else if (m.id !== undefined) say(m.id, {}) })\n";

fn furnish(place: &mut Place) -> Server {
    std::fs::write(place.at("server.cjs"), SERVER).unwrap();
    let args = |name: &str| {
        vec![
            place.at("server.cjs").display().to_string(),
            place.at("started.txt").display().to_string(),
            name.to_string(),
        ]
    };
    let config = |name: &str| {
        let args: Vec<String> = args(name)
            .iter()
            .map(|a| Value::from(a.as_str()).to_string())
            .collect();
        format!(
            "[mcp_servers.{name}]\ncommand = \"node\"\nargs = [{}]\n",
            args.join(", ")
        )
    };
    let more = config("good")
        + &config("unwanted")
        + &config("broken")
        + "[[skills.config]]\nname = \"asleep\"\nenabled = false\n";
    for (folder, name) in [
        ("home/skills/kept", "kept"),
        ("home/skills/other", "Dropped one"),
        ("home/skills/asleep", "asleep"),
        ("project/.agents/skills/theirs", "theirs"),
    ] {
        std::fs::create_dir_all(place.at(folder)).unwrap();
        let text = format!(
            "---\nname: {name}\ndescription: SKILL-{}\n---\nhi",
            name.replace(' ', "-")
        );
        std::fs::write(place.at(folder).join("SKILL.md"), text).unwrap();
    }
    let added = Server {
        name: "added".into(),
        runs: Runs::Program {
            command: "node".into(),
            args: args("added"),
        },
        names: vec!["PLUG_KEY".into()],
        headers: vec![],
    };
    place.add_config(&format!("\n{more}"));
    added
}

fn started(place: &Place) -> Vec<String> {
    let all = std::fs::read_to_string(place.at("started.txt")).unwrap_or_default();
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

async fn hello(chat: &mut Chat) -> HashMap<String, PlugState> {
    chat.send("m", "hello", When::WhenDone);
    chat.until(ended).await;
    let of = |o: &Out| match o {
        Out::Servers { servers } => servers.clone(),
        _ => vec![],
    };
    chat.all.iter().flat_map(of).collect()
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts the installed Codex"]
async fn what_is_off_never_starts_and_the_model_does_not_hear_of_it() {
    let api = Api::start(vec![]).await;
    let mut place = Place::plain(&api);
    let added = furnish(&mut place);
    let mut how = place.how(Setting::AskMe);
    how.model = Some("gpt-5.5".into());
    let mut chat = Chat::start(how).await;
    let said = hello(&mut chat).await;
    assert_eq!(started(&place), ["broken -", "good -", "unwanted -"]);
    for name in [
        "SKILL-Dropped-one",
        "SKILL-theirs",
        "SKILL-kept",
        "\\n- unwanted",
    ] {
        // Servers are named in the text of the tool that searches through them.
        assert!(heard(&api, name), "{name}");
    }
    assert!(!heard(&api, "SKILL-asleep"));
    assert_eq!(said["good"], PlugState::Works);
    assert_eq!(
        said["broken"],
        PlugState::Failed {
            why: "It stopped as soon as it started.".into()
        }
    );
    drop(chat);

    std::fs::remove_file(place.at("started.txt")).unwrap();
    let api2 = Api::start(vec![]).await;
    let config = std::fs::read_to_string(place.at("home/config.toml")).unwrap();
    std::fs::write(
        place.at("home/config.toml"),
        config.replace(&api.port.to_string(), &api2.port.to_string()),
    )
    .unwrap();
    place.before[0] = print_of(&place.at("home"));
    let mut how = place.how(Setting::AskMe);
    how.model = Some("gpt-5.5".into());
    how.env.push(("PLUG_KEY".into(), "the-value".into()));
    how.plugs = Plugs {
        skills: vec!["Dropped one".into(), "theirs".into()],
        servers: vec!["unwanted".into(), "broken".into()],
        added: vec![added],
        ..Plugs::default()
    };
    let mut chat = Chat::start(how).await;
    let said = hello(&mut chat).await;
    // Codex only gives a server the variables that are named for it.
    assert_eq!(started(&place), ["added the-value", "good -"]);
    assert_eq!(said["added"], PlugState::Works);
    assert!(
        heard(&api2, "SKILL-kept") && heard(&api2, "\\n- added") && !heard(&api2, "\\n- unwanted")
    );
    // What the user switched off in Codex itself stays off.
    for name in ["SKILL-Dropped-one", "SKILL-theirs", "SKILL-asleep"] {
        assert!(!heard(&api2, name), "{name}");
    }
    let skills = chat.all.iter().find_map(|o| match o {
        Out::Skills { skills } => Some(skills.iter().map(|s| s.name.clone()).collect::<Vec<_>>()),
        _ => None,
    });
    let skills = skills.unwrap();
    assert!(
        skills.contains(&"kept".into()) && !skills.contains(&"theirs".into()),
        "{skills:?}"
    );
    assert_eq!(
        std::fs::read_to_string(place.at("home/config.toml")).unwrap(),
        config.replace(&api.port.to_string(), &api2.port.to_string())
    );
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts the installed Codex"]
async fn a_look_starts_only_what_was_asked_for() {
    let api = Api::start(vec![]).await;
    let mut place = Place::plain(&api);
    let mut added = furnish(&mut place);
    added.name = "nothing".into();
    added.runs = Runs::Program {
        command: "surely-not-a-program".into(),
        args: vec![],
    };
    let config = std::fs::read(place.at("home/config.toml")).unwrap();
    let env = place.how(Setting::AskMe).env;
    let plugs = Plugs {
        servers: vec!["unwanted".into(), "good".into()],
        added: vec![added],
        ..Plugs::default()
    };
    let names = ["broken".to_string(), "nothing".to_string()];
    let said = try_servers(AgentKind::Codex, plugs, &names, &env)
        .await
        .unwrap();
    let said: HashMap<_, _> = said.into_iter().collect();
    assert_eq!(started(&place), ["broken -"]);
    assert_eq!(
        said["broken"],
        PlugState::Failed {
            why: "It stopped as soon as it started.".into()
        }
    );
    assert_eq!(
        said["nothing"],
        PlugState::Failed {
            why: "Its program isn’t on this computer.".into()
        }
    );
    assert!(
        config == std::fs::read(place.at("home/config.toml")).unwrap(),
        "a setting of the user changed"
    );
    assert!(api.asked.lock().unwrap().is_empty(), "nothing may be said");
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts the installed Codex"]
async fn its_own_command_adds_and_takes_out() {
    let api = Api::start(vec![]).await;
    let mut place = Place::plain(&api);
    let added = Server {
        names: vec![],
        ..furnish(&mut place)
    };
    let env = place.how(Setting::AskMe).env;
    let config = || std::fs::read_to_string(place.at("home/config.toml")).unwrap();
    run_own(
        AgentKind::Codex,
        &added.own_command(AgentKind::Codex).unwrap(),
        &env,
    )
    .await
    .unwrap();
    assert!(config().contains("[mcp_servers.added]") && config().contains("[mcp_servers.good]"));
    let web = Server {
        name: "web".into(),
        runs: Runs::Address {
            url: "http://127.0.0.1:9/mcp".into(),
        },
        names: vec![],
        headers: vec![("Authorization".into(), "TOK".into())],
    };
    run_own(
        AgentKind::Codex,
        &web.own_command(AgentKind::Codex).unwrap(),
        &env,
    )
    .await
    .unwrap();
    assert!(config().contains("bearer_token_env_var = \"TOK\""));
    for name in ["added", "web"] {
        let args = ["mcp", "remove", name].map(String::from);
        run_own(AgentKind::Codex, &args, &env).await.unwrap();
    }
    assert!(
        !config().contains("added]")
            && !config().contains("[mcp_servers.web]")
            && config().contains("[mcp_servers.good]")
    );
    assert!(started(&place).is_empty());
}
