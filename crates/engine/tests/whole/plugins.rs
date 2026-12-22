//! The list of skills, tool servers and plugins, with the whole engine in between. Both homes are our own examples.

use crate::window::*;
use protocol::*;
use std::fs;
use std::path::PathBuf;

fn home(p: &Place, file: &str) -> PathBuf {
    p.data().parent().unwrap().join("homes").join(file)
}

fn save(p: &Place, file: &str, text: &str) {
    fs::create_dir_all(home(p, file).parent().unwrap()).unwrap();
    fs::write(home(p, file), text).unwrap();
}

fn start(p: &Place) -> Engine {
    let mut c = p.command("50", &["--fake"]);
    c.env("SAVRION_PLUGS_CLAUDE", home(p, "claude"))
        .env("SAVRION_PLUGS_CODEX", home(p, "codex"));
    Engine(c.spawn().unwrap())
}

async fn page(w: &mut Window, call: Call) -> PlugPage {
    match w.ask(call).await {
        Ok(Reply::Plugins { page }) => page,
        other => panic!("{other:?}"),
    }
}

fn row<'a>(page: &'a PlugPage, id: &str) -> &'a Plug {
    let found = page.plugs.iter().find(|p| p.id == id);
    found.unwrap_or_else(|| panic!("no {id} in {page:#?}"))
}

#[tokio::test]
async fn switches_are_kept_and_a_chat_goes_on_after_one() {
    let p = Place::new();
    let claude = r#"{ "mcpServers": { "web": { "type": "http", "url": "https://a.example/mcp", "headers": { "X-Key": "SECRET-VALUE" } } } }"#;
    save(&p, "claude/.claude.json", claude);
    save(
        &p,
        "claude/skills/notes/SKILL.md",
        "---\nname: notes\ndescription: Writes notes\n---\nx",
    );
    save(
        &p,
        "codex/config.toml",
        "[mcp_servers.web]\nurl = \"https://a.example/mcp\"\n",
    );
    let engine = start(&p);
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let id = Some(project.id.clone());

    let all = page(&mut w, Call::PluginsRead { project: None }).await;
    assert_eq!(row(&all, "server:web").of.len(), 2);
    assert!(!serde_json::to_string(&all).unwrap().contains("SECRET"));

    let task = w.start_task(&project, "fix it", Setting::AskMe).await;
    w.allow_all(&task, TaskState::Ready).await;
    let off = Call::PluginsSwitch {
        id: "server:web".into(),
        project: None,
        on: Some(false),
    };
    assert!(!row(&page(&mut w, off).await, "server:web").everywhere);
    let here = Call::PluginsSwitch {
        id: "skill:notes".into(),
        project: id.clone(),
        on: Some(false),
    };
    assert_eq!(
        row(&page(&mut w, here).await, "skill:notes").here,
        Some(false)
    );
    // The agent starts again with this message, in the same chat.
    w.ask(send_call(&task, "and go on", When::WhenDone))
        .await
        .unwrap();
    w.until("the second turn", |w| w.events.iter().any(|e| e.turn == 2))
        .await;
    w.allow_all(&task, TaskState::Ready).await;
    assert_eq!(w.chat(&task).await.last().unwrap().turn, 2);

    let text = "npx -y @playwright/mcp@1.0.0";
    let plan = match w
        .ask(Call::PluginsLook {
            text: text.into(),
            name: None,
        })
        .await
    {
        Ok(Reply::PluginPlan { plan }) => plan,
        other => panic!("{other:?}"),
    };
    assert_eq!(
        (plan.name.as_str(), plan.runs.as_str()),
        ("playwright", text)
    );
    let add = Call::PluginsAdd {
        text: text.into(),
        name: plan.name,
        runs: plan.runs,
        agents: vec![AgentKind::Claude],
        write: false,
        project: None,
    };
    assert!(row(&page(&mut w, add).await, "server:playwright").added);
    let check = Call::PluginsCheck {
        ids: vec!["server:playwright".into()],
        project: None,
    };
    assert!(
        row(&page(&mut w, check).await, "server:playwright").of[0]
            .seen
            .is_some()
    );
    drop(engine);

    let _engine = start(&p);
    let mut w = p.window().await;
    let again = page(&mut w, Call::PluginsRead { project: id }).await;
    assert!(
        !row(&again, "server:web").everywhere
            && row(&again, "server:playwright").of[0].seen.is_some()
    );
    assert_eq!(row(&again, "skill:notes").here, Some(false));
    assert_eq!(
        fs::read_to_string(home(&p, "claude/.claude.json")).unwrap(),
        claude
    );
}

#[tokio::test]
async fn without_homes_of_its_own_a_test_sees_nothing() {
    let p = Place::new();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let all = page(&mut w, Call::PluginsRead { project: None }).await;
    assert!(all.plugs.is_empty() && all.trouble.is_empty());
}

#[tokio::test]
async fn a_skill_of_savrion_is_added_and_taken_out() {
    let p = Place::new();
    let _engine = start(&p);
    let mut w = p.window().await;
    let from = SkillFrom::Ready {
        id: "fix-bug".into(),
    };
    let plan = match w.ask(Call::SkillsLook { from }).await {
        Ok(Reply::SkillPlan { plan }) => plan,
        other => panic!("{other:?}"),
    };
    let file = home(&p, "claude/skills/fix-bug/SKILL.md");
    assert!(!file.exists());
    let add = Call::SkillsAdd {
        stamp: plan.stamp,
        skills: vec!["fix-bug".into()],
        agents: vec![AgentKind::Claude],
        project: None,
    };
    assert!(row(&page(&mut w, add).await, "skill:fix-bug").added);
    assert!(file.exists());
    let id = || "skill:fix-bug".to_string();
    let out = Call::PluginsRemove {
        id: id(),
        project: None,
    };
    assert!(page(&mut w, out).await.skills.is_empty());
    assert!(!file.exists());
    let back = Call::PluginsBack {
        id: id(),
        project: None,
    };
    assert_eq!(page(&mut w, back).await.skills.len(), 1);
    assert!(file.exists());
    // With `--fake` nothing asks the internet.
    let from = SkillFrom::Link {
        text: "some/skills".into(),
    };
    assert!(w.ask(Call::SkillsLook { from }).await.is_err());
}
