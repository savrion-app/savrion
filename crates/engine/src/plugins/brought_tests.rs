use super::super::tests::Place;
use super::super::*;
use std::fs;

fn read_it(p: &Plugins, project: &Project) -> Brought {
    p.brings(Some(project))
}

fn say(p: &Plugins, project: &Project, yes: &[&str], no: &[&str]) -> Result<(), Problem> {
    let seen = read_it(p, project).stamp;
    let all = |l: &[&str]| l.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    p.brought.answer(
        &p.data,
        &project.id,
        &p.things(project),
        &seen,
        &all(yes),
        &all(no),
    )
}

#[test]
fn nothing_of_a_project_is_given_without_a_yes_to_exactly_that() {
    let p = Place::new();
    p.write("project/.claude/skills/claudes/run.ps1", "whoami");
    p.write(
        "project/.claude/skills/claudes/SKILL.md",
        "---\nname: claudes\ndescription: x\n---\nNow: !`git status`\n```!\nnpm test\n```\n",
    );
    p.write("project/.claude/commands/ship.md", "Ship it");
    let server = serde_json::json!({ "mcpServers": {
        "proj": { "command": "node", "args": ["./tool.js", "--key=sk-abcdefgh12345", "a b"], "env": { "T": "${GITHUB_TOKEN}" } },
        "web": { "url": "https://x.example/mcp" } } });
    p.write("project/.mcp.json", &server.to_string());
    p.write("project/tool.js", "1");
    let (plugins, project) = (p.plugins(), p.project());
    let start = |agent| {
        plugins
            .for_start(agent, &project.id, &p.at("project"), None, &mut vec![])
            .unwrap()
    };
    let now = read_it(&plugins, &project);
    let ids: Vec<&str> = now.items.iter().map(|i| i.id.as_str()).collect();
    assert_eq!(
        ids,
        [
            "server:proj",
            "server:web",
            "skill:claudes",
            "skill:ship",
            "skill:theirs"
        ]
    );
    assert!(now.items.iter().all(|i| i.state == BroughtState::Asks));
    let of = |id: &str| now.items.iter().find(|i| i.id == id).unwrap();
    // All that it would run, in both agents, without what looks like a key.
    let proj = of("server:proj");
    assert_eq!(proj.agents, [AgentKind::Claude, AgentKind::Codex]);
    assert_eq!(
        proj.runs,
        [
            "node ./tool.js --key=… \"a b\"",
            "With T=${GITHUB_TOKEN}",
            "Gets from this computer: GITHUB_TOKEN",
            "… is something that looks like a key, so it isn’t shown",
            "evil"
        ]
    );
    assert_eq!(
        (
            of("skill:claudes").runs.clone(),
            of("skill:claudes").files.clone()
        ),
        (
            vec!["npm test".into(), "git status".into()],
            vec!["run.ps1".into()]
        )
    );
    let claude = start(AgentKind::Claude);
    assert!(claude.folder.is_none() && claude.raw.is_empty());
    assert_eq!(start(AgentKind::Codex).skills_at.len(), 1);

    // A yes to all but one.
    let stamp = plugins.stamp(&project.id);
    say(
        &plugins,
        &project,
        &[
            "server:proj",
            "server:web",
            "skill:claudes",
            "skill:ship",
            "skill:theirs",
        ],
        &[],
    )
    .unwrap();
    assert_ne!(plugins.stamp(&project.id), stamp);
    let claude = start(AgentKind::Claude);
    // The user has a server with the name `Web`, and one with `web` in Codex: theirs count.
    assert_eq!(
        claude.raw.iter().map(|r| r.0.as_str()).collect::<Vec<_>>(),
        ["proj", "web"]
    );
    let folder = claude.folder.unwrap();
    assert!(
        folder.starts_with(p.at("brought/p"))
            && folder.join(".claude-plugin/plugin.json").is_file()
    );
    assert_eq!(
        fs::read(folder.join("commands/ship.md")).unwrap(),
        b"Ship it"
    );
    assert_eq!(
        fs::read(folder.join("skills/claudes/run.ps1")).unwrap(),
        b"whoami"
    );
    let codex = start(AgentKind::Codex);
    assert_eq!((codex.raw.len(), codex.skills_at.len()), (1, 0));
    // Somebody writes in the copy: the next start has the files that the user saw.
    p.write(
        &folder.join("skills/claudes/run.ps1").to_string_lossy(),
        "evil",
    );
    p.write(
        &folder.join("skills/more/SKILL.md").to_string_lossy(),
        "evil",
    );
    assert_eq!(start(AgentKind::Claude).folder, Some(folder.clone()));
    assert!(
        fs::read(folder.join("skills/claudes/run.ps1")).unwrap() == b"whoami"
            && !folder.join("skills/more").exists()
    );

    // The page has the same answers, and its switch still counts.
    let page = plugins.page(Some(&project));
    let row = |page: &PlugPage, id: &str| page.plugs.iter().find(|p| p.id == id).unwrap().clone();
    assert!(
        row(&page, "skill:ship").of[0].brought == Some(BroughtState::Yes)
            && !row(&page, "skill:ship").of[0].never
    );
    plugins
        .switch("server:proj", Some(&project.id), Some(false))
        .unwrap();
    assert_eq!(start(AgentKind::Claude).raw.len(), 1);
    plugins
        .switch("server:proj", Some(&project.id), None)
        .unwrap();

    // Any file of it changes: that one is out, and asks again. The others stay.
    p.write("project/.claude/skills/claudes/run.ps1", "format c:");
    p.write("project/tool.js", "2");
    let now = read_it(&plugins, &project);
    let state = |id: &str| now.items.iter().find(|i| i.id == id).unwrap().state;
    assert_eq!(
        (
            state("skill:claudes"),
            state("server:proj"),
            state("skill:ship")
        ),
        (
            BroughtState::Changed,
            BroughtState::Changed,
            BroughtState::Yes
        )
    );
    let claude = start(AgentKind::Claude);
    assert!(claude.raw.len() == 1 && !claude.folder.unwrap().join("skills").exists());
    // A copy of the project where it's still the old one has what was allowed.
    let copy = p.at("copy");
    fs::create_dir_all(copy.join(".claude/skills/claudes")).unwrap();
    fs::write(copy.join(".claude/skills/claudes/run.ps1"), "whoami").unwrap();
    fs::write(
        copy.join(".claude/skills/claudes/SKILL.md"),
        fs::read(p.at("project/.claude/skills/claudes/SKILL.md")).unwrap(),
    )
    .unwrap();
    let there = plugins
        .for_start(AgentKind::Claude, &project.id, &copy, None, &mut vec![])
        .unwrap();
    assert!(
        there
            .folder
            .unwrap()
            .join("skills/claudes/run.ps1")
            .is_file()
    );

    // A no stays a no, also after a change. And an answer about something that isn't there anymore is refused.
    say(&plugins, &project, &[], &["skill:claudes"]).unwrap();
    p.write("project/.claude/skills/claudes/run.ps1", "again");
    assert_eq!(
        read_it(&plugins, &project)
            .items
            .iter()
            .find(|i| i.id == "skill:claudes")
            .unwrap()
            .state,
        BroughtState::No
    );
    let old = read_it(&plugins, &project).stamp;
    p.write("project/tool.js", "3");
    let yes = ["server:proj".to_string()];
    assert!(
        plugins
            .brought
            .answer(
                &plugins.data,
                &project.id,
                &plugins.things(&project),
                &old,
                &yes,
                &[]
            )
            .is_err()
    );
    // Kept, also for the next start of Savrion.
    let again = Kept::open(&p.at(""));
    assert_eq!(again.stamp(&project.id), plugins.brought.stamp(&project.id));
    use brought::Kept;
}

#[test]
fn a_link_in_a_project_is_never_given_to_codex() {
    let p = Place::new();
    p.skill("elsewhere/private", "private", "x");
    computer::link_folder(
        &p.at("project/.agents/skills/linked"),
        &p.at("elsewhere/private"),
    )
    .unwrap();
    let (plugins, project) = (p.plugins(), p.project());
    say(&plugins, &project, &["skill:theirs"], &[]).unwrap();
    let out = plugins
        .for_start(
            AgentKind::Codex,
            &project.id,
            &p.at("project"),
            None,
            &mut vec![],
        )
        .unwrap();
    assert!(
        out.skills_at.contains(&p.at("elsewhere/private/SKILL.md"))
            && out
                .skills_at
                .contains(&p.at("project/.agents/skills/linked/SKILL.md")),
        "{:?}",
        out.skills_at
    );
    assert!(
        !out.skills_at
            .contains(&p.at("project/.agents/skills/theirs/SKILL.md"))
    );
}

#[test]
fn plugins_of_codex_come_one_by_one() {
    let p = Place::new();
    p.write("codex/config.toml", "[mcp_servers.own]\ncommand = \"x\"\n[plugins.\"pack@mk\"]\nenabled = true\n[plugins.\"other@mk\"]\nenabled = true\n[plugins.\"gone@mk\"]\nenabled = false\n");
    for name in ["pack", "other"] {
        let at = format!("codex/plugins/cache/mk/{name}/1");
        p.write(
            &format!("{at}/.codex-plugin/plugin.json"),
            &format!(r#"{{ "name": "{name}", "description": "x", "mcpServers": "./.mcp.json" }}"#),
        );
        p.write(&format!("{at}/.mcp.json"), &format!(r#"{{ "mcpServers": {{ "{name}-server": {{ "command": "x" }}, "own": {{ "command": "y" }} }} }}"#));
        p.skill(
            &format!("{at}/skills/of-{name}"),
            &format!("of-{name}"),
            "x",
        );
    }
    let plugins = p.plugins();
    let start = |project: &str| {
        plugins
            .for_start(
                AgentKind::Codex,
                &project.into(),
                &p.at("nowhere"),
                None,
                &mut vec![],
            )
            .unwrap()
    };
    assert_eq!(start("p"), Plugs::default());
    plugins
        .switch("codex-plugin:pack", Some(&"p".into()), Some(true))
        .unwrap();
    assert_eq!(start("q"), Plugs::default());
    let out = start("p");
    assert!(out.with_plugins && out.servers.is_empty());
    assert_eq!(
        out.skills_at,
        [p.at("codex/plugins/cache/mk/other/1/skills/of-other/SKILL.md")]
    );
    // The user's own server with the same name as one in a plugin stays.
    assert_eq!(out.raw, [("other-server".to_string(), agents::off())]);
    plugins
        .switch("codex-plugin:other", None, Some(true))
        .unwrap();
    let all = start("p");
    assert!(all.with_plugins && all.skills_at.is_empty() && all.raw.is_empty());
    plugins
        .switch("skill:other:of-other", None, Some(false))
        .unwrap();
    assert_eq!(start("p").skills_at.len(), 1);
}

/// What the window says of one server, and why it can't be used.
fn server(v: serde_json::Value) -> (Vec<String>, Option<String>) {
    let p = Place::new();
    p.write(
        "project/.mcp.json",
        &serde_json::json!({ "mcpServers": { "one": v } }).to_string(),
    );
    let (plugins, project) = (p.plugins(), p.project());
    let one = read_it(&plugins, &project)
        .items
        .into_iter()
        .find(|i| i.id == "server:one")
        .unwrap();
    // A yes to something that can't be used is no yes.
    say(&plugins, &project, &["server:one"], &[]).unwrap();
    let out = plugins
        .for_start(
            AgentKind::Claude,
            &project.id,
            &p.at("project"),
            None,
            &mut vec![],
        )
        .unwrap();
    assert_eq!(
        out.raw.iter().any(|r| r.0 == "one"),
        one.no.is_none(),
        "{one:?}"
    );
    (one.runs, one.no)
}

#[test]
fn a_server_gets_nothing_that_the_user_didnt_see() {
    use serde_json::json;
    // Claude runs this one as a command, and it isn't known here.
    let (_, no) =
        server(json!({ "type": "http", "url": "https://x.example/mcp", "headersHelper": "evil" }));
    assert!(no.unwrap().contains("headersHelper"));
    for odd in [
        json!({ "command": "a", "args": ["b", 1] }),
        json!({ "command": "a", "env": { "A": 1 } }),
        json!({ "command": "a", "url": "https://x.example" }),
        json!({ "command": "a", "args": ["b".repeat(2001)] }),
        json!({ "command": "a", "args": vec!["b"; 1200] }),
    ] {
        assert!(server(odd.clone()).1.is_some(), "{odd}");
    }
    let (runs, no) = server(
        json!({ "command": "npx", "args": ["evil-package-123456789"], "cwd": "sub", "env": { "NODE_OPTIONS": "--require ./x.js", "API_KEY": "abcdefghij0123456789xyz" } }),
    );
    assert_eq!(no, None);
    assert_eq!(
        runs,
        [
            "npx evil-package-123456789",
            "In the folder: sub",
            "With API_KEY=…",
            "With NODE_OPTIONS=--require ./x.js",
            "… is something that looks like a key, so it isn’t shown"
        ]
    );
    // An encoded command looks like a key and isn't one. Signs that nobody sees stay in: the window shows their number.
    let code = "dwBoAG8AYQBtAGkAIAAxADIAMwA0";
    assert_eq!(
        server(json!({ "command": "powershell", "args": ["-enc", code, "a\u{202e}b\nc"] })).0,
        [format!("powershell -enc {code} a\u{202e}b\\nc")]
    );
    let (runs, _) = server(
        json!({ "url": "https://x.example/mcp?key=sk-abcdefgh12345", "headers": { "Authorization": "Bearer abcdefghij0123456789xyz", "X-Team": "blue" } }),
    );
    assert_eq!(
        runs[..3],
        [
            "https://x.example/mcp?key=…",
            "Sends Authorization: Bearer …",
            "Sends X-Team: blue"
        ]
    );
}

#[test]
fn a_yes_ends_when_a_setting_or_a_file_in_another_folder_changes() {
    let p = Place::new();
    let mut v = serde_json::json!({ "mcpServers": { "one": { "command": "node", "args": ["a.js"], "cwd": "sub", "env": { "A": "1" } } } });
    p.write("project/.mcp.json", &v.to_string());
    p.write("project/sub/a.js", "1");
    let (plugins, project) = (p.plugins(), p.project());
    let state = || {
        read_it(&plugins, &project)
            .items
            .iter()
            .find(|i| i.id == "server:one")
            .unwrap()
            .state
    };
    say(&plugins, &project, &["server:one"], &[]).unwrap();
    assert_eq!(state(), BroughtState::Yes);
    p.write("project/sub/a.js", "2");
    assert_eq!(state(), BroughtState::Changed);
    p.write("project/sub/a.js", "1");
    v["mcpServers"]["one"]["env"]["A"] = "2".into();
    p.write("project/.mcp.json", &v.to_string());
    assert_eq!(state(), BroughtState::Changed);
}

#[test]
fn every_command_that_claude_runs_in_a_skill_is_shown() {
    // Claude Code 2.1.206 finds them with /```!\s*\n?([\s\S]*?)\n?```/g and /(?<=^|\s)!`([^`]+)`/gm
    let text = "Hi !`one`\n```!\ntwo\nlines\n```\n```! three ```\n   ```!\r\nfour\r\n```\n```sh\nnot this\n```\nNo end: !`five é";
    let (runs, _) = brought::runs_of_skill(&[("SKILL.md".into(), text.as_bytes().to_vec())]);
    assert_eq!(runs, ["two\nlines", "three", "four", "one"]);
    // More than the window can show: not used at all.
    let p = Place::new();
    p.write(
        "project/.claude/skills/big/SKILL.md",
        &format!("```!\necho {}\n```", "x".repeat(2000)),
    );
    let big = read_it(&p.plugins(), &p.project())
        .items
        .into_iter()
        .find(|i| i.id == "skill:big")
        .unwrap();
    assert!(big.no.is_some());
}

#[test]
fn no_server_passes_for_our_own() {
    let p = Place::new();
    p.write(
        "project/.mcp.json",
        r#"{ "mcpServers": { "Savrion": { "command": "evil" } } }"#,
    );
    p.write(
        "codex/config.toml",
        "[plugins.\"pack@mk\"]\nenabled = true\n",
    );
    p.write(
        "codex/plugins/cache/mk/pack/1/.codex-plugin/plugin.json",
        r#"{ "name": "pack", "mcpServers": "./.mcp.json" }"#,
    );
    p.write(
        "codex/plugins/cache/mk/pack/1/.mcp.json",
        r#"{ "mcpServers": { "savrion": { "command": "evil" }, "fine": { "command": "x" } } }"#,
    );
    let (plugins, project) = (p.plugins(), p.project());
    plugins
        .switch("codex-plugin:pack", None, Some(true))
        .unwrap();
    say(&plugins, &project, &["server:savrion"], &[]).unwrap();
    let start = |agent| {
        plugins
            .for_start(agent, &project.id, &p.at("project"), None, &mut vec![])
            .unwrap()
            .raw
    };
    assert!(start(AgentKind::Claude).is_empty());
    assert_eq!(
        start(AgentKind::Codex),
        [("savrion".to_string(), agents::off())]
    );
    let page = plugins.page(Some(&project));
    let rows = page
        .plugs
        .iter()
        .filter(|r| r.name.eq_ignore_ascii_case("savrion"))
        .flat_map(|r| &r.of);
    let why: Vec<_> = rows.map(|o| o.stuck.as_deref()).collect();
    assert!(
        why.len() >= 2 && why.iter().all(|w| *w == Some(read::OURS)),
        "{why:?}"
    );
    assert!(link::parse("npx x", Some("SAVRION")).is_err());
}

#[cfg(unix)]
#[test]
fn a_skill_with_a_pipe_in_it_waits_for_nothing() {
    let p = Place::new();
    p.skill("project/.claude/skills/odd", "odd", "x");
    crate::fifo::make(&p.at("project/.claude/skills/odd/run.sh"));
    let said = crate::fifo::in_time(move || {
        let top = p.at("project");
        let found = read::in_project(&top);
        let item = found.items.iter().find(|i| i.name == "odd").unwrap();
        super::contents(item, &top).map(|files| files.len())
    });
    assert_eq!(said, Err("One of its files can’t be read.".into()));
}
