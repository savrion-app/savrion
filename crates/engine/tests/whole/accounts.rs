//! More than one account of an agent. The test engine asks no real agent, so only the list and the tasks are tried here.

use crate::window::*;
use protocol::*;

fn of(w: &Window) -> Vec<Account> {
    w.agents
        .iter()
        .find(|a| a.kind == AgentKind::Claude)
        .unwrap()
        .accounts
        .clone()
}

fn add(name: &str, folder: Option<String>) -> Call {
    Call::AccountAdd {
        agent: AgentKind::Claude,
        name: name.into(),
        folder,
        same: false,
    }
}

fn to(task: &Id, account: Option<Id>) -> Call {
    Call::TaskMove {
        task: task.clone(),
        agent: AgentKind::Claude,
        model: None,
        until: None,
        limit: None,
        account,
        handover: None,
    }
}

async fn task(w: &mut Window, project: &Project, account: Option<Id>) -> Result<Task, Problem> {
    let mut call = start_call(project, "make the cart work", Setting::OnItsOwn);
    if let Call::TaskStart {
        agent, account: a, ..
    } = &mut call
    {
        (*agent, *a) = (AgentKind::Claude, account);
    }
    match w.ask(call).await? {
        Reply::Task { task } => Ok(task),
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
async fn work_stays_with_its_account_until_the_user_chooses_another() {
    let p = Place::new();
    let engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    w.until("the agents", |w| {
        w.agents.iter().any(|a| a.kind == AgentKind::Claude)
    })
    .await;
    w.ask(add("Work", None)).await.unwrap();
    w.until("the account", |w| of(w).len() == 1).await;
    let work = of(&w)[0].clone();
    assert!(
        work.ours && work.signed_in == Some(false) && std::path::Path::new(&work.folder).is_dir()
    );
    for wrong in [
        add("work", None),
        add(" ", None),
        add("Far", Some("nowhere".into())),
    ] {
        assert!(w.ask(wrong).await.is_err());
    }
    assert!(
        w.ask(Call::AccountAdd {
            agent: AgentKind::Fake,
            name: "X".into(),
            folder: None,
            same: false
        })
        .await
        .is_err()
    );

    // New work goes where the project says, unless the task says another.
    let one = task(&mut w, &project, None).await.unwrap();
    assert_eq!(one.account, "");
    w.ask(Call::AccountUse {
        project: project.id.clone(),
        agent: AgentKind::Claude,
        account: work.id.clone(),
    })
    .await
    .unwrap();
    w.until("the choice", |w| of(w)[0].projects.len() == 1)
        .await;
    let two = task(&mut w, &project, None).await.unwrap();
    assert_eq!(two.account, work.id);
    assert_eq!(
        task(&mut w, &project, Some(Id::new()))
            .await
            .unwrap()
            .account,
        ""
    );
    assert!(task(&mut w, &project, Some("other".into())).await.is_err());
    w.state(&one.id, TaskState::Ready).await;
    w.state(&two.id, TaskState::Ready).await;

    // The first one changes when the user says so, with what was said.
    let Ok(Reply::Task { task: t }) = w.ask(to(&one.id, Some(work.id.clone()))).await else {
        panic!()
    };
    assert_eq!((t.agent, &t.account), (AgentKind::Claude, &work.id));
    assert!(
        w.ask(to(&one.id, Some(work.id.clone()))).await.is_err(),
        "already there"
    );
    let moved = w
        .chat(&one.id)
        .await
        .into_iter()
        .find_map(|e| match e.body {
            Body::Moved {
                from,
                to,
                handover,
                account,
                ..
            } => Some((from, to, handover, account.unwrap())),
            _ => None,
        });
    let (from, target, handover, both) = moved.unwrap();
    assert_eq!(
        (from, target, both.from.id.as_str(), both.to.name.as_str()),
        (AgentKind::Claude, AgentKind::Claude, "", "Work")
    );
    assert!(handover.contains("make the cart work"));

    // Off the list: nothing goes to another account by itself.
    let call = |how: fn(AgentKind, Id) -> Call| how(AgentKind::Claude, work.id.clone());
    w.ask(call(|agent, account| Call::AccountRemove {
        agent,
        account,
    }))
    .await
    .unwrap();
    w.until("no account", |w| of(w).is_empty()).await;
    w.ask(send_call(&two.id, "go on", When::AfterStep))
        .await
        .unwrap();
    w.state(&two.id, TaskState::Failed).await;
    assert!(
        w.task(&two.id)
            .problem
            .as_ref()
            .unwrap()
            .text
            .contains("“Work”")
    );
    assert_eq!(task(&mut w, &project, None).await.unwrap().account, "");
    assert!(std::path::Path::new(&work.folder).is_dir());
    // Undo, and everything is as it was.
    w.ask(call(|agent, account| Call::AccountBack { agent, account }))
        .await
        .unwrap();
    w.until("the account again", |w| {
        of(w).len() == 1 && of(w)[0].projects.len() == 1
    })
    .await;
    w.ask(Call::TaskContinue {
        task: two.id.clone(),
    })
    .await
    .unwrap();
    w.state(&two.id, TaskState::Ready).await;
    drop(engine);

    let _engine = p.start("50");
    let mut w = p.window().await;
    w.until("the account after a new start", |w| {
        w.agents.iter().any(|a| a.kind == AgentKind::Claude) && of(w).len() == 1
    })
    .await;
    assert_eq!(w.task(&two.id).account, work.id);
    // Its folder only goes when it's off the list, and when the user says so.
    let wipe = || Call::AccountWipe {
        agent: AgentKind::Claude,
        account: work.id.clone(),
    };
    assert!(w.ask(wipe()).await.is_err() && std::path::Path::new(&work.folder).is_dir());
    w.ask(Call::AccountRemove {
        agent: AgentKind::Claude,
        account: work.id.clone(),
    })
    .await
    .unwrap();
    w.ask(wipe()).await.unwrap();
    assert!(!std::path::Path::new(&work.folder).exists());
    // A folder of the user is never deleted.
    let own = p.data().join("../own-account");
    std::fs::create_dir_all(&own).unwrap();
    let own = own.canonicalize().unwrap();
    w.ask(add("Own", Some(own.to_string_lossy().into_owned())))
        .await
        .unwrap();
    // The one removed above can still be in the list for a moment.
    w.until("the second", |w| of(w).len() == 1 && of(w)[0].id != work.id)
        .await;
    let id = of(&w)[0].id.clone();
    w.ask(Call::AccountRemove {
        agent: AgentKind::Claude,
        account: id.clone(),
    })
    .await
    .unwrap();
    assert!(
        w.ask(Call::AccountWipe {
            agent: AgentKind::Claude,
            account: id
        })
        .await
        .is_err()
            && own.is_dir()
    );
}

#[tokio::test]
async fn a_project_is_asked_about_what_it_brings() {
    let p = Place::new();
    let write = |file: &str, text: &str| {
        let at = p.project().join(file);
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(at, text).unwrap();
    };
    let _engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    async fn read(w: &mut Window, project: &Project) -> Brought {
        match w
            .ask(Call::BroughtRead {
                project: project.id.clone(),
            })
            .await
        {
            Ok(Reply::Brings { brought }) => brought,
            other => panic!("{other:?}"),
        }
    }
    assert!(read(&mut w, &project).await.items.is_empty());
    write(
        ".mcp.json",
        r#"{ "mcpServers": { "tool": { "command": "node", "args": ["tool.js"] } } }"#,
    );
    write(
        ".claude/skills/ship/SKILL.md",
        "---\nname: ship\ndescription: Ships it\n---\nx",
    );
    let now = read(&mut w, &project).await;
    assert!(now.items.len() == 2 && now.items.iter().all(|i| i.state == BroughtState::Asks));
    let yes = |b: &Brought| Call::BroughtAnswer {
        project: b.project.clone(),
        stamp: b.stamp.clone(),
        yes: b.items.iter().map(|i| i.id.clone()).collect(),
        no: vec![],
    };
    w.ask(yes(&now)).await.unwrap();
    assert!(
        read(&mut w, &project)
            .await
            .items
            .iter()
            .all(|i| i.state == BroughtState::Yes)
    );
    write(
        ".mcp.json",
        r#"{ "mcpServers": { "tool": { "command": "node", "args": ["other.js"] } } }"#,
    );
    // An answer about the old one says nothing about the new one.
    assert!(w.ask(yes(&now)).await.is_err());
    let states: Vec<_> = read(&mut w, &project)
        .await
        .items
        .into_iter()
        .map(|i| (i.name, i.state))
        .collect();
    assert_eq!(
        states,
        [
            ("tool".to_string(), BroughtState::Changed),
            ("ship".to_string(), BroughtState::Yes)
        ]
    );
}
