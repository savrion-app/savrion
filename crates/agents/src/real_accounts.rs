//! Another account, what a project brings along after a yes, and what it costs while it goes on.

use super::*;

const SERVER: &str = "const fs = require('fs'); const [, , log, name] = process.argv\n\
    fs.appendFileSync(log, name + '\\n')\n\
    const say = (id, result) => console.log(JSON.stringify({ jsonrpc: '2.0', id, result }))\n\
    require('readline').createInterface({ input: process.stdin }).on('line', (l) => { const m = JSON.parse(l)\n\
    if (m.method === 'initialize') say(m.id, { protocolVersion: m.params.protocolVersion, capabilities: { tools: {} }, serverInfo: { name, version: '1' } })\n\
    else if (m.method === 'tools/list') say(m.id, { tools: [{ name: 'hi', description: 'MARK-' + name, inputSchema: { type: 'object', properties: {} } }] })\n\
    else if (m.id !== undefined) say(m.id, {}) })\n";

fn write(path: PathBuf, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn skill(name: &str, body: &str) -> String {
    format!("---\nname: {name}\ndescription: SKILL-{name}\n---\n{body}")
}

fn started(place: &Place) -> Vec<String> {
    let all = std::fs::read_to_string(place.config("started.txt")).unwrap_or_default();
    let mut all: Vec<String> = all.lines().map(Into::into).collect();
    all.sort();
    all.dedup();
    all
}

fn skills(chat: &Chat) -> Vec<String> {
    let of = |o: &Out| match o {
        Out::Skills { skills } => skills.iter().map(|s| s.name.clone()).collect(),
        _ => vec![],
    };
    chat.all.iter().flat_map(of).collect()
}

/// Until its servers are up, or not.
async fn settle(chat: &mut Chat, place: &Place) {
    let _ = timeout(Duration::from_secs(8), async {
        while started(place).is_empty() {
            let _ = timeout(Duration::from_millis(200), chat.next()).await;
        }
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts the installed Claude Code"]
async fn what_a_project_brings_only_comes_with_a_yes() {
    let place = Place::new();
    write(place.config("server.cjs"), SERVER);
    write(
        place.project(".claude/skills/deploy/SKILL.md"),
        &skill("deploy", "THE-PROJECTS-WORDS $ARGUMENTS"),
    );
    let of = |name: &str| json!({ "command": "node", "args": [place.config("server.cjs"), place.config("started.txt"), name] });
    write(
        place.project(".mcp.json"),
        &json!({ "mcpServers": { "theirs": of("theirs") } }).to_string(),
    );

    // Without a yes.
    let api = Api::start(vec![]).await;
    let mut chat = place.chat(api.port, Setting::AskMe).await;
    chat.send("m", "hello", When::WhenDone);
    chat.allow_all().await;
    settle(&mut chat, &place).await;
    assert!(started(&place).is_empty() && !api.heard("SKILL-deploy"));
    assert!(!skills(&chat).iter().any(|s| s.contains("deploy")));
    drop(chat);

    // With one: a copy of exactly what the user saw, and the server as it was shown.
    let copy = place.config("copy");
    write(
        copy.join(".claude-plugin/plugin.json"),
        &json!({ "name": "project", "version": "1", "description": "x" }).to_string(),
    );
    write(
        copy.join("skills/deploy/SKILL.md"),
        &skill("deploy", "THE-COPY $ARGUMENTS"),
    );
    let mut how = place.how(api.port, Setting::AskMe);
    how.plugs = Plugs {
        folder: Some(copy),
        raw: vec![("theirs".into(), of("theirs"))],
        ..Plugs::default()
    };
    let mut chat = Chat::start(how).await;
    chat.send("m", "/project:deploy now", When::WhenDone);
    chat.allow_all().await;
    settle(&mut chat, &place).await;
    assert_eq!(started(&place), ["theirs"]);
    println!("skills: {:?}", skills(&chat));
    // Claude shows the name of the skill only, and takes both.
    assert!(skills(&chat).contains(&"deploy".into()));
    assert!(api.heard("THE-COPY now") && !api.heard("THE-PROJECTS-WORDS"));
    chat.send("n", "/deploy later", When::WhenDone);
    chat.allow_all().await;
    assert!(api.heard("THE-COPY later"));
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts the installed Claude Code"]
async fn another_account_is_its_own_folder_and_can_have_the_same() {
    let api = Api::start(vec![]).await;
    let place = Place::new();
    write(place.config("skills/mine/SKILL.md"), &skill("mine", "hi"));
    write(place.config("CLAUDE.md"), "THE-RULES-OF-THE-FIRST");
    let pack = place.config("plugins/cache/mk/pack/1");
    let plugin = json!({ "name": "pack", "version": "1", "description": "x" }).to_string();
    for at in [pack.clone(), place.config("market/pack")] {
        write(at.join(".claude-plugin/plugin.json"), &plugin);
        write(at.join("skills/packed/SKILL.md"), &skill("packed", "hi"));
    }
    let installed = json!({ "version": 2, "plugins": { "pack@mk": [{ "scope": "user", "installPath": pack, "version": "1", "installedAt": "2026-12-16T00:00:00Z", "lastUpdated": "2026-12-16T00:00:00Z" }] } });
    write(
        place.config("plugins/installed_plugins.json"),
        &installed.to_string(),
    );
    write(place.config("market/.claude-plugin/marketplace.json"), &json!({ "name": "mk", "owner": { "name": "x" }, "plugins": [{ "name": "pack", "source": "./pack" }] }).to_string());
    let source = json!({ "source": "directory", "path": place.config("market") });
    write(place.config("plugins/known_marketplaces.json"), &json!({ "mk": { "source": source, "installLocation": place.config("market"), "lastUpdated": "2026-12-16T00:00:00Z" } }).to_string());

    let work = place.0.path().join("work");
    std::fs::create_dir(&work).unwrap();
    let how = |plugs: Plugs, same: bool| {
        let mut how = place.how(api.port, Setting::AskMe);
        how.env.retain(|(k, _)| k != "CLAUDE_CONFIG_DIR");
        let mut env = account_env(AgentKind::Claude, &work);
        env.append(&mut how.env);
        if same {
            env.push((
                "CLAUDE_CODE_PLUGIN_CACHE_DIR".into(),
                place.config("plugins").display().to_string(),
            ));
        }
        Start { env, plugs, ..how }
    };
    // Nothing of the first one.
    let mut chat = Chat::start(how(Plugs::default(), false)).await;
    chat.send("m", "hello", When::WhenDone);
    chat.allow_all().await;
    assert!(
        work.join("projects").is_dir(),
        "its chats are in its own folder"
    );
    assert!(!place.config("projects").exists());
    for what in ["SKILL-mine", "SKILL-packed", "THE-RULES-OF-THE-FIRST"] {
        assert!(!api.heard(what), "{what}");
    }
    drop(chat);

    // The same, without a copy of a setting.
    std::fs::create_dir_all(work.join("skills")).unwrap();
    computer::link_folder(&work.join("skills/mine"), &place.config("skills/mine")).unwrap();
    write(
        work.join("CLAUDE.md"),
        &format!(
            "@{}\n",
            place
                .config("CLAUDE.md")
                .display()
                .to_string()
                .replace('\\', "/")
        ),
    );
    let mut chat = Chat::start(how(
        Plugs {
            on: vec!["pack@mk".into()],
            ..Plugs::default()
        },
        true,
    ))
    .await;
    chat.send("m", "hello", When::WhenDone);
    chat.allow_all().await;
    let has = ["SKILL-mine", "SKILL-packed", "THE-RULES-OF-THE-FIRST"].map(|w| (w, api.heard(w)));
    println!("{has:?} {:?}", skills(&chat));
    assert!(has.iter().all(|h| h.1), "{has:?}");
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts the installed Claude Code"]
async fn it_says_what_it_uses_while_it_works() {
    let api = Api::start(vec![(
        "two",
        vec![
            says(vec![bash("echo one")]),
            says(vec![bash("echo two")]),
            says(vec![words("ok")]),
        ],
    )])
    .await;
    let place = Place::new();
    let mut how = place.how(api.port, Setting::AskMe);
    how.money = true;
    let mut chat = Chat::start(how).await;
    for id in ["a", "b"] {
        let from = chat.all.len();
        chat.send(id, "run:two", When::WhenDone);
        let mut steps = 0;
        let mut at_step = vec![];
        loop {
            match chat.next().await {
                Out::Step { ask, .. } => {
                    steps += 1;
                    let last = chat.all[from..].iter().rev().find_map(|o| {
                        if let Out::Used { tokens, cost } = o {
                            Some((*tokens, *cost))
                        } else {
                            None
                        }
                    });
                    at_step.push(last);
                    chat.say(In::Allow { ask });
                }
                Out::Body { body, .. } if turn_ends(&body) => break,
                _ => {}
            }
        }
        // `Usage` comes right before or after the end.
        let _ = timeout(Duration::from_secs(2), chat.next()).await;
        let used = chat.all[from..].iter().find_map(|o| match o {
            Out::Body {
                body:
                    Body::Usage {
                        input,
                        output,
                        cost,
                        ..
                    },
                ..
            } => Some((input + output, *cost)),
            _ => None,
        });
        let last = chat.all[from..].iter().rev().find_map(|o| {
            if let Out::Used { tokens, cost } = o {
                Some((*tokens, *cost))
            } else {
                None
            }
        });
        println!("steps {steps}: {at_step:?}, last {last:?}, all {used:?}");
        assert!(steps == 2 && at_step[1].is_some());
        assert!(used.unwrap().1.unwrap() > 0.0);
    }
}
