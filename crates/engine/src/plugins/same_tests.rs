use super::super::tests::Place;
use super::super::*;
use std::fs;

fn start(p: &Place, agent: AgentKind, other: &Other) -> (Plugs, Vec<(String, String)>) {
    let mut env = vec![];
    let plugs = p
        .plugins()
        .for_start(agent, &"p".into(), &p.at("nowhere"), Some(other), &mut env)
        .unwrap();
    (plugs, env)
}

#[test]
fn another_claude_gets_the_same_without_a_secret() {
    let p = Place::new();
    p.write("claude/CLAUDE.md", "Be kind");
    let list = fs::read_to_string(p.at("claude/.claude.json")).unwrap();
    let open =
        r#""open": { "command": "node", "args": ["./x.js"], "env": { "K": "${K}" } }, "Web""#;
    p.write("claude/.claude.json", &list.replace("\"Web\"", open));
    let usual = fs::read(p.at("claude/skills/notes/SKILL.md")).unwrap();
    let mut other = Other {
        folder: p.at("accounts/work"),
        same: false,
    };
    fs::create_dir_all(&other.folder).unwrap();
    // Nothing without a yes.
    assert_eq!(
        start(&p, AgentKind::Claude, &other),
        (Plugs::default(), vec![])
    );
    assert_eq!(
        p.plugins().has(AgentKind::Claude, &other),
        AccountHas::default()
    );
    assert_eq!(fs::read_dir(&other.folder).unwrap().count(), 0);

    other.same = true;
    let (plugs, env) = start(&p, AgentKind::Claude, &other);
    assert_eq!(
        fs::read(other.folder.join("skills/notes/SKILL.md")).unwrap(),
        usual
    );
    assert!(other.folder.join("commands/sub/deep.md").is_file());
    let rules = fs::read_to_string(other.folder.join("CLAUDE.md")).unwrap();
    assert!(
        rules.contains(&format!(
            "@{}/CLAUDE.md",
            p.at("claude").to_string_lossy().replace('\\', "/")
        )) && !rules.contains("Be kind"),
        "{rules}"
    );
    assert_eq!(
        plugs.raw.iter().map(|r| r.0.as_str()).collect::<Vec<_>>(),
        ["open"]
    );
    assert_eq!(plugs.on, ["pack@mk"]);
    assert_eq!(
        env,
        [(
            "CLAUDE_CODE_PLUGIN_CACHE_DIR".to_string(),
            p.at("claude")
                .join("plugins")
                .to_string_lossy()
                .into_owned()
        )]
    );
    let has = p.plugins().has(AgentKind::Claude, &other);
    assert_eq!(
        (
            has.skills,
            has.plugins,
            has.servers,
            has.rules,
            has.lacks.len()
        ),
        (3, 1, 1, true, 1),
        "{has:?}"
    );
    assert!(
        has.lacks[0].contains("Web")
            && has.lacks[0].contains("files")
            && !has.lacks[0].contains("SECRET")
    );

    // A skill of its own stays, and one that the usual account lost goes.
    p.skill("accounts/work/skills/mine", "mine", "x");
    fs::remove_dir_all(p.at("claude/skills/asleep")).unwrap();
    start(&p, AgentKind::Claude, &other);
    assert!(
        !other.folder.join("skills/asleep").exists() && other.folder.join("skills/notes").exists()
    );
    // Not anymore: only what Savrion made goes, and nothing of the usual account.
    other.same = false;
    start(&p, AgentKind::Claude, &other);
    assert!(
        other.folder.join("skills/mine/SKILL.md").is_file()
            && !other.folder.join("skills/notes").exists()
    );
    assert!(!other.folder.join("CLAUDE.md").exists() && !other.folder.join("commands").exists());
    assert_eq!(
        fs::read(p.at("claude/skills/notes/SKILL.md")).unwrap(),
        usual
    );
    assert!(p.at("claude/commands/sub/deep.md").is_file());
}

#[test]
fn rules_of_its_own_are_never_written_over_and_codex_gets_a_copy() {
    let p = Place::new();
    p.write("codex/AGENTS.md", "Be kind");
    let other = Other {
        folder: p.at("work"),
        same: true,
    };
    p.write("work/AGENTS.md", "Mine");
    start(&p, AgentKind::Codex, &other);
    assert_eq!(fs::read(p.at("work/AGENTS.md")).unwrap(), b"Mine");
    fs::remove_file(p.at("work/AGENTS.md")).unwrap();
    let (plugs, env) = start(&p, AgentKind::Codex, &other);
    assert!(
        fs::read_to_string(p.at("work/AGENTS.md"))
            .unwrap()
            .ends_with("\nBe kind")
    );
    p.write("codex/AGENTS.md", "Be kinder");
    start(&p, AgentKind::Codex, &other);
    assert!(
        fs::read_to_string(p.at("work/AGENTS.md"))
            .unwrap()
            .ends_with("\nBe kinder")
    );
    // Skills that Codex brings itself aren't linked, and the name of a variable is no secret.
    assert!(
        p.at("work/skills/deeper/notes/SKILL.md").is_file()
            && !p.at("work/skills/.system").exists()
    );
    assert_eq!(
        plugs.raw.iter().map(|r| r.0.as_str()).collect::<Vec<_>>(),
        ["web"]
    );
    assert!(env.is_empty() && plugs.on.is_empty());
    // Deleting the folder never goes through a link.
    fs::remove_dir_all(p.at("work")).unwrap();
    assert!(p.at("codex/skills/deeper/notes/SKILL.md").is_file());
}
