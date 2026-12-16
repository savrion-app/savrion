use super::*;

fn all() -> Plugs {
    let program = Server {
        name: "files".into(),
        runs: Runs::Program {
            command: "npx".into(),
            args: vec!["-y".into(), "a \"b\"".into()],
        },
        names: vec!["SET_ONE".into(), "SURELY_NOT_SET_ONE".into()],
        headers: vec![],
    };
    let address = |name: &str, url: &str| Server {
        name: name.into(),
        runs: Runs::Address { url: url.into() },
        names: vec![],
        headers: vec![
            ("Authorization".into(), "SET_ONE".into()),
            ("X-Team".into(), "SET_ONE".into()),
        ],
    };
    Plugs {
        skills: vec!["mine".into()],
        servers: vec!["a.b c".into()],
        plugins: vec!["pack@mk".into()],
        added: vec![
            program,
            address("web", "https://a.example/mcp"),
            address("old", "https://a.example/sse"),
        ],
        ..Plugs::default()
    }
}

#[test]
fn claude_gets_names_and_never_values() {
    let env = [("SET_ONE".to_string(), "the-secret".to_string())];
    let mut s = json!({ "disableAllHooks": true });
    all().claude_settings(&mut s);
    assert_eq!(s["skillOverrides"], json!({ "mine": "off" }));
    assert_eq!(s["enabledPlugins"], json!({ "pack@mk": false }));
    assert_eq!(s["deniedMcpServers"], json!([{ "serverName": "a.b c" }]));
    assert_eq!(s["disableAllHooks"], true);
    let text = all().claude_servers(&env).unwrap();
    assert!(
        !text.contains("the-secret") && !text.contains("SURELY_NOT_SET_ONE"),
        "{text}"
    );
    let v: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(
        v["mcpServers"]["files"]["env"],
        json!({ "SET_ONE": "${SET_ONE}" })
    );
    assert_eq!(
        v["mcpServers"]["web"]["headers"]["Authorization"],
        "Bearer ${SET_ONE}"
    );
    assert_eq!(v["mcpServers"]["old"]["type"], "sse");
    let mut none = json!({});
    Plugs::default().claude_settings(&mut none);
    assert_eq!(
        (none, Plugs::default().claude_servers(&[])),
        (json!({}), None)
    );
}

#[test]
fn codex_gets_one_table_and_only_what_it_can_use() {
    let said = all().codex_settings();
    assert_eq!(
        said[0],
        "mcp_servers={\"a.b c\"={enabled=false},\"files\"={command=\"npx\",args=[\"-y\",\"a \\\"b\\\"\"],env_vars=[\"SET_ONE\",\"SURELY_NOT_SET_ONE\"]},\
         \"web\"={url=\"https://a.example/mcp\",bearer_token_env_var=\"SET_ONE\",env_http_headers={\"X-Team\"=\"SET_ONE\"}}}"
    );
    assert_eq!(said[1], "skills.config=[{name=\"mine\",enabled=false}]");
    assert!(Plugs::default().codex_settings().is_empty());
}

#[test]
fn their_own_command_never_has_a_value_in_it() {
    let Plugs { added, .. } = all();
    let claude = |i: usize| {
        line(
            AgentKind::Claude,
            &added[i].own_command(AgentKind::Claude).unwrap(),
        )
    };
    assert!(
        claude(0).starts_with("claude mcp add --scope user files -e \"SET_ONE=${SET_ONE}\" -e ")
    );
    assert!(claude(1).contains(
        "--transport http web https://a.example/mcp --header \"Authorization: Bearer ${SET_ONE}\""
    ));
    let (shown, why) = added[0].own_command(AgentKind::Codex).unwrap_err();
    assert!(shown.unwrap().contains("--env SET_ONE=…") && why.contains("yourself"));
    assert!(
        added[1].own_command(AgentKind::Codex).is_err()
            && added[2].unfit(AgentKind::Codex).is_some()
    );
    let plain = Server {
        names: vec![],
        ..added[0].clone()
    };
    assert_eq!(
        plain.own_command(AgentKind::Codex).unwrap()[..4],
        ["mcp", "add", "files", "--"]
    );
}

#[test]
fn what_they_say_of_a_server_becomes_plain() {
    let said = claude_says(&json!([
        { "name": "a", "status": "connected", "config": { "env": { "K": "v" } } },
        { "name": "b", "status": "pending" },
        { "name": "c", "status": "needs-auth" },
        { "name": "d", "status": "failed", "error": "MCP error -32000: Connection closed" },
        { "name": "e", "status": "failed", "error": "odd\nthing <b>" }, 7, { "status": "failed" },
    ]));
    let why = |why: &str| PlugState::Failed { why: why.into() };
    assert_eq!(said[0], ("a".into(), PlugState::Works));
    assert_eq!(
        said[1],
        (
            "c".into(),
            PlugState::SignIn {
                how: "claude mcp login c".into()
            }
        )
    );
    assert_eq!(said[2].1, why("It stopped as soon as it started."));
    assert_eq!(said[3].1, why("odd thing < b>"));
    assert_eq!(said.len(), 4);
    let codex = |status: &str, error: &str| {
        codex_says(&json!({ "name": "x", "status": status, "error": error })).map(|s| s.1)
    };
    assert_eq!(codex("ready", ""), Some(PlugState::Works));
    assert_eq!(codex("starting", ""), None);
    let login = PlugState::SignIn {
        how: "codex mcp login x".into(),
    };
    assert_eq!(
        codex(
            "failed",
            "The x MCP server is not logged in. Run `codex mcp login x`."
        ),
        Some(login)
    );
    assert_eq!(
        codex("failed", "program not found"),
        Some(why("Its program isn’t on this computer."))
    );
}
