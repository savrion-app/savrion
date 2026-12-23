//! An agent that the user added, which speaks ACP: the pretend one of `crates/agents/examples/pretend-acp.rs`, as a real
//! program. The safety of the folder has to hold for it too, also for what it does without asking.

use crate::folder::{read, undo};
use crate::window::*;
use protocol::*;

async fn agents(w: &mut Window, call: Call) -> Vec<AgentInfo> {
    match w.ask(call).await {
        Ok(Reply::Agents { agents }) => agents,
        other => panic!("{other:?}"),
    }
}

fn pretend() -> String {
    let me = std::env::current_exe().unwrap();
    let exe = me
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("examples")
        .join(format!("pretend-acp{}", std::env::consts::EXE_SUFFIX));
    assert!(
        exe.is_file(),
        "first: cargo build -p agents --example pretend-acp"
    );
    format!("\"{}\"", exe.display())
}

#[cfg(windows)]
#[tokio::test]
async fn five_preset_commands_reach_the_pretend_agent_for_check_and_chat() {
    let p = Place::new();
    // Keep the copied fixtures outside the project. Every launch uses a quoted
    // absolute path, so no provider executable is looked up on PATH.
    let programs = p.data().with_file_name("pretend agents");
    std::fs::create_dir(&programs).unwrap();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    // The list that the window shows, with the same commands. Whether each is found depends on this computer.
    let Ok(Reply::Known { agents: known }) = w.ask(Call::AgentsKnown {}).await else {
        panic!("no list of known agents")
    };
    for (name, preset, id, asks) in [
        ("Copilot CLI", "copilot --acp --stdio", "copilot", true),
        ("Antigravity", "agy acp", "antigravity", true),
        ("Kiro CLI", "kiro-cli acp", "kiro", true),
        ("Grok Build", "grok agent stdio", "grok", false),
        ("Gemini CLI", "gemini --acp", "gemini", true),
    ] {
        assert!(
            known.iter().any(|k| k.id == id && k.command == preset),
            "{id}"
        );
        let (program, args) = preset.split_once(' ').unwrap();
        let exe = programs.join(format!("{program}.exe"));
        assert!(exe.is_absolute());
        std::fs::copy(pretend().trim_matches('"'), &exe).unwrap();
        let command = format!("\"{}\" {args}", exe.display());
        let all = agents(
            &mut w,
            Call::AgentAdd {
                name: name.into(),
                command: command.clone(),
            },
        )
        .await;
        let info = all
            .iter()
            .find(|a| a.acp.as_ref().is_some_and(|acp| acp.name == name))
            .unwrap();
        let acp = info.acp.as_ref().unwrap();
        assert!(matches!(info.kind, AgentKind::Acp(_)));
        assert_eq!(acp.command.as_ref(), Some(&command));
        // Known by its program and words, for its logo, and whether Ask me can hold its steps.
        assert_eq!(acp.preset.as_deref(), Some(id), "{name}");
        assert_eq!(acp.asks_first, asks, "{name}");
        assert!(
            info.found && acp.on && acp.trouble.is_none(),
            "{name}: {acp:?}"
        );
        assert_eq!(info.signed_in, None, "{name}");
        // The fixture reports a preset version only for an exact executable and argv match.
        assert_eq!(info.version, Some(format!("0.3.0-{program}")), "{name}");
        assert!(info.models.iter().any(|m| m.default && m.id == "small"));
        assert!(info.models.iter().any(|m| !m.default && m.id == "large"));

        let mut request = call(
            &project,
            info.kind,
            "preset",
            Setting::AskMe,
            WorksIn::Folder,
        );
        let Call::TaskStart { model, .. } = &mut request else {
            unreachable!()
        };
        *model = Some("large".into());
        let task = start(&mut w, request).await;
        w.until("preset reply", |w| {
            // TaskStart can reply before the first task change reaches this window.
            w.tasks
                .get(&task)
                .is_some_and(|t| matches!(t.state, TaskState::Answered | TaskState::Failed))
        })
        .await;
        assert_eq!(
            w.task(&task).state,
            TaskState::Answered,
            "{name}: {:?}",
            w.task(&task).problem
        );
        assert_eq!(w.task(&task).agent, info.kind);
        let expected = format!("{program} large");
        assert!(
            w.chat(&task).await.iter().any(|event| matches!(&event.body,
                Body::Agent { text, .. } if text == &expected
            )),
            "{name}: expected {expected}"
        );
    }
}

#[tokio::test]
async fn overlapping_checks_keep_the_sign_in_request() {
    use tokio::io::AsyncWriteExt;

    let p = Place::new();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let added = agents(
        &mut w,
        Call::AgentAdd {
            name: "Pretend".into(),
            command: format!("{} --login", pretend()),
        },
    )
    .await;
    let signed_out = |agents: &[AgentInfo]| {
        let a = agents
            .iter()
            .find(|a| matches!(a.kind, AgentKind::Acp(_)))
            .unwrap();
        assert_eq!(a.version.as_deref(), Some("0.3.0"));
        assert_eq!(a.signed_in, Some(false));
    };
    signed_out(&added);

    // Both checks arrive together. A successful initialize alone is not a successful session/new.
    let ids = [8001, 8002];
    let mut batch = Vec::new();
    for id in ids {
        let call = Call::AgentsCheck {};
        let json = serde_json::to_vec(&Request { id, call }).unwrap();
        crate::frame::write(&mut batch, &json).await.unwrap();
    }
    w.write.write_all(&batch).await.unwrap();
    w.until("both agent checks", |w| {
        ids.iter().all(|id| w.replies.contains_key(id))
    })
    .await;
    for id in ids {
        let Ok(Reply::Agents { agents }) = &w.replies[&id] else {
            panic!("expected an agent list for check {id}");
        };
        signed_out(agents);
    }
    signed_out(&w.agents);
}

async fn add(w: &mut Window) -> AgentKind {
    let command = pretend();
    let all = agents(
        w,
        Call::AgentAdd {
            name: "Pretend".into(),
            command,
        },
    )
    .await;
    let one = all
        .iter()
        .find(|a| matches!(a.kind, AgentKind::Acp(_)))
        .unwrap();
    assert_eq!(one.version.as_deref(), Some("0.3.0"));
    assert_eq!(
        (one.models.len(), one.acp.as_ref().unwrap().trouble.as_ref()),
        (2, None)
    );
    one.kind
}

fn call(project: &Project, agent: AgentKind, text: &str, setting: Setting, works: WorksIn) -> Call {
    match start_call(project, text, setting) {
        Call::TaskStart {
            project,
            text,
            files,
            model,
            effort,
            setting,
            after_plan,
            ..
        } => {
            let works = Some(works);
            Call::TaskStart {
                subagent_model: None,
                project,
                text,
                files,
                agent,
                model,
                effort,
                setting,
                works,
                after_plan,
                account: None,
                send: None,
                from: None,
            }
        }
        _ => unreachable!(),
    }
}

async fn start(w: &mut Window, call: Call) -> Id {
    match w.ask(call).await {
        Ok(Reply::Task { task }) => task.id,
        other => panic!("{other:?}"),
    }
}

async fn decision(w: &mut Window, call: Call, trust: bool) -> Call {
    let problem = w.ask(call).await.unwrap_err();
    assert_eq!(problem.kind, ProblemKind::FolderPrograms, "{problem:?}");
    let details: serde_json::Value =
        serde_json::from_str(problem.detail.as_deref().unwrap()).unwrap();
    assert!(!details["programs"].as_array().unwrap().is_empty());
    Call::ProjectTrust {
        folder: details["folder"].as_str().unwrap().into(),
        stamp: details["stamp"].as_str().unwrap().into(),
        trust,
    }
}

#[tokio::test]
async fn a_folder_decision_survives_restart_and_reaches_the_agents_git() {
    for trust in [false, true] {
        let p = Place::new();
        let top = p.project();
        p.git(&["config", "core.hooksPath", ".git/checks"]);
        std::fs::create_dir(top.join(".git/checks")).unwrap();
        let hook = top.join(".git/checks/pre-commit");
        std::fs::write(&hook, "#!/bin/sh\necho ran > hook.txt\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o700)).unwrap();
        }
        let engine = p.start("50");
        let mut w = p.window().await;
        let ask = Call::ProjectAdd {
            folder: top.to_string_lossy().into(),
        };
        let answer = decision(&mut w, ask, trust).await;
        assert!(matches!(w.ask(answer).await.unwrap(), Reply::Done));
        let project = w.add_project(&top).await;
        drop(w);
        drop(engine);

        let _engine = p.start("50");
        let mut w = p.window().await;
        assert_eq!(w.add_project(&top).await.id, project.id);
        assert!(!top.join("hook.txt").exists());
        let agent = add(&mut w).await;
        // Ask Git to run the test hook without making a commit.
        let text = if cfg!(windows) {
            "run git config --get core.hooksPath | Set-Content -Encoding ascii guard.txt\n\
             run git hook run --ignore-missing pre-commit; $LASTEXITCODE | Set-Content -Encoding ascii exit.txt"
        } else {
            "run git config --get core.hooksPath > guard.txt\n\
             run git hook run --ignore-missing pre-commit; echo $? > exit.txt"
        };
        let task = start(
            &mut w,
            call(&project, agent, text, Setting::OnItsOwn, WorksIn::Folder),
        )
        .await;
        w.state(&task, TaskState::Done).await;
        let path = if trust { ".git/checks" } else { "/dev/null" };
        assert_eq!(read(&top, "guard.txt").trim(), path);
        assert_eq!(read(&top, "exit.txt").trim(), "0");
        assert_eq!(top.join("hook.txt").exists(), trust);
        assert_eq!(
            p.git(&["config", "--local", "core.hooksPath"]),
            ".git/checks"
        );
    }
}

#[tokio::test]
async fn approval_only_applies_to_the_folder_and_programs_shown() {
    let p = Place::new();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let ask = || Call::ProjectAdd {
        folder: p.project().to_string_lossy().into(),
    };
    p.git(&["config", "core.hooksPath", "before"]);
    let stale = decision(&mut w, ask(), true).await;
    p.git(&["config", "core.hooksPath", "after"]);
    assert_eq!(
        w.ask(stale).await.unwrap_err().kind,
        ProblemKind::FolderBusy
    );
    let yes = decision(&mut w, ask(), true).await;
    w.ask(yes).await.unwrap();
    let project = w.add_project(&p.project()).await;

    // Same settings in a different folder need a separate decision.
    let other = Place::new();
    other.git(&["config", "core.hooksPath", "after"]);
    let move_to = || Call::ProjectMove {
        project: project.id.clone(),
        folder: other.project().to_string_lossy().into(),
    };
    let no = decision(&mut w, move_to(), false).await;
    w.ask(no).await.unwrap();
    let Reply::Project { project: moved } = w.ask(move_to()).await.unwrap() else {
        panic!("the project did not move")
    };
    assert_eq!(moved.id, project.id);
    assert_eq!(w.add_project(&other.project()).await.id, project.id);
}

#[tokio::test]
async fn what_it_does_without_asking_can_be_undone() {
    let p = Place::new();
    let top = p.project();
    std::fs::write(top.join("notes.txt"), "my notes\n").unwrap();
    std::fs::write(top.join("letter.txt"), "my letter\n").unwrap();
    let cart = read(&top, "src/cart.js");
    let _engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&top).await;
    let agent = add(&mut w).await;

    // Full access: nothing waits. One file without asking, one that it deletes, one that it changes after a yes.
    let text = "sneak notes.txt\ndelete letter.txt\nedit src/cart.js broken\nwrite new.txt hi";
    let task = start(
        &mut w,
        call(&project, agent, text, Setting::OnItsOwn, WorksIn::Folder),
    )
    .await;
    w.state(&task, TaskState::Done).await;
    assert_eq!(read(&top, "notes.txt"), "sneaked\n");
    assert!(!top.join("letter.txt").exists());
    assert_eq!(
        (read(&top, "src/cart.js"), read(&top, "new.txt")),
        ("broken\n".into(), "hi\n".into())
    );

    let mut back = undo(&mut w, &task, None, None, true).await.back;
    back.sort();
    assert_eq!(back, ["letter.txt", "new.txt", "notes.txt", "src/cart.js"]);
    undo(&mut w, &task, None, None, false).await;
    assert_eq!(read(&top, "notes.txt"), "my notes\n");
    assert_eq!(read(&top, "letter.txt"), "my letter\n");
    assert_eq!(read(&top, "src/cart.js"), cart);
    assert!(!top.join("new.txt").exists());

    // Also in the next message of the same chat.
    w.ask(send_call(&task, "sneak notes.txt", When::AfterStep))
        .await
        .unwrap();
    w.until("the second turn", |w| {
        read(&top, "notes.txt") == "sneaked\n" && w.task(&task).state == TaskState::Done
    })
    .await;
    undo(&mut w, &task, None, None, false).await;
    assert_eq!(read(&top, "notes.txt"), "my notes\n");
}

#[tokio::test]
async fn switching_off_an_idle_connected_agent_keeps_the_next_message_private() {
    let p = Place::new();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let agent = add(&mut w).await;
    let task = start(
        &mut w,
        call(
            &project,
            agent,
            "say ready",
            Setting::AskMe,
            WorksIn::Folder,
        ),
    )
    .await;
    // A normal reply leaves the agent connected, unlike a crash or Stop.
    w.state(&task, TaskState::Answered).await;
    agents(&mut w, Call::AgentSwitch { agent, on: false }).await;
    let message = "sneak after-off.txt";
    w.ask(send_call(&task, message, When::AfterStep))
        .await
        .unwrap();
    w.until("refusal or unexpected edit", |w| {
        matches!(w.task(&task).state, TaskState::Failed | TaskState::Done)
            || p.project().join("after-off.txt").exists()
    })
    .await;
    assert!(!p.project().join("after-off.txt").exists());
    assert!(
        w.task(&task)
            .problem
            .as_ref()
            .is_some_and(|p| p.text.contains("Pretend is switched off"))
    );
    assert!(w.events.iter().any(|e| {
        e.task == task && matches!(&e.body, Body::Unsent { text, .. } if text == message)
    }));
    assert!(w.task(&task).queue.is_empty());
}

#[tokio::test]
async fn it_asks_in_its_own_copy_and_stays_off_when_the_user_says_so() {
    let p = Place::new();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let off = w
        .ask(call(
            &project,
            AgentKind::OpenCode,
            "hi",
            Setting::AskMe,
            WorksIn::Copy,
        ))
        .await
        .unwrap_err();
    assert!(
        off.text.contains("OpenCode is switched off"),
        "{}",
        off.text
    );

    let agent = add(&mut w).await;
    let task = start(
        &mut w,
        call(
            &project,
            agent,
            "write new.txt hi\nrun echo hi",
            Setting::AskMe,
            WorksIn::Copy,
        ),
    )
    .await;
    let asked = w.allow_all(&task, TaskState::Ready).await;
    let kinds: Vec<StepKind> = asked
        .iter()
        .filter_map(|q| Some(q.step.as_ref()?.kind))
        .collect();
    assert_eq!(kinds, [StepKind::Edit, StepKind::Command]);
    assert!(!p.project().join("new.txt").exists());

    // It dies in the middle, and the user hears that with its name.
    w.ask(send_call(&task, "die", When::AfterStep))
        .await
        .unwrap();
    w.state(&task, TaskState::Failed).await;
    assert!(
        w.task(&task)
            .problem
            .as_ref()
            .unwrap()
            .text
            .contains("Pretend stopped unexpectedly")
    );

    agents(&mut w, Call::AgentSwitch { agent, on: false }).await;
    w.ask(send_call(&task, "say hi", When::AfterStep))
        .await
        .unwrap();
    w.until("the refusal", |w| {
        w.task(&task)
            .problem
            .as_ref()
            .is_some_and(|p| p.text.contains("Pretend is switched off"))
    })
    .await;
    let all = agents(&mut w, Call::AgentRemove { agent }).await;
    assert!(all.iter().all(|a| a.kind != agent));
    assert!(
        w.ask(call(&project, agent, "hi", Setting::AskMe, WorksIn::Copy))
            .await
            .is_err()
    );
}

fn pictures(chat: &[Event]) -> Vec<String> {
    let files = |e: &Event| match &e.body {
        Body::Pictures { files, .. } => files.clone(),
        _ => vec![],
    };
    chat.iter().flat_map(files).collect()
}

/// From the agent to the file, in the order that it told, and gone when no chat has it anymore.
#[tokio::test]
async fn pictures_of_an_agent_stay_as_long_as_a_chat_that_shows_them() {
    let p = Place::new();
    let engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let agent = add(&mut w).await;
    // One dot, whole. It's said to be SVG, and that doesn't count.
    let png = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";
    let good = serde_json::json!({ "type": "image", "data": png, "mimeType": "image/svg+xml" });
    let bad = serde_json::json!({ "type": "image", "data": "PHN2Zy8+", "mimeType": "image/png" });
    let text = format!("picture {good}\nlook {good}\nlook {bad}");
    let task = start(
        &mut w,
        call(&project, agent, &text, Setting::OnItsOwn, WorksIn::Folder),
    )
    .await;
    w.until("the answer", |w| {
        w.tasks
            .get(&task)
            .is_some_and(|t| t.state == TaskState::Answered)
    })
    .await;
    let chat = w.chat(&task).await;
    let short = |e: &Event| match &e.body {
        Body::Agent { text, .. } => Some(text.clone()),
        Body::Pictures { step, files, why } => Some(format!(
            "{} {} {}",
            step.is_some(),
            files.len(),
            why.is_some()
        )),
        Body::StepDone { output, .. } => output.as_ref().map(|o| o.trim().into()),
        _ => None,
    };
    let told: Vec<String> = chat.iter().filter_map(short).collect();
    assert_eq!(
        told,
        [
            "Before.",
            "false 1 false",
            "After.",
            "true 1 false",
            "Took it.",
            "true 0 true",
            "Took it."
        ]
    );
    let files = pictures(&chat);
    let there = |files: &[String]| files.iter().all(|f| std::path::Path::new(f).is_file());
    assert!(files.len() == 2 && there(&files));
    assert!(files.iter().all(|f| f.ends_with("picture.png")));

    let Ok(Reply::Task { task: branch }) = w
        .ask(Call::TaskBranch {
            task: task.clone(),
            upto: None,
        })
        .await
    else {
        panic!("no branch")
    };
    // The reply goes out at once, and the task itself with the next changes.
    w.until("the branch", |w| w.tasks.contains_key(&branch.id))
        .await;
    assert_eq!(pictures(&w.chat(&branch.id).await), files);
    // One that nothing else shows.
    let alone = start(
        &mut w,
        call(
            &project,
            agent,
            &format!("look {good}"),
            Setting::OnItsOwn,
            WorksIn::Folder,
        ),
    )
    .await;
    w.until("the answer", |w| {
        w.tasks
            .get(&alone)
            .is_some_and(|t| t.state == TaskState::Answered)
    })
    .await;
    let own = pictures(&w.chat(&alone).await);
    assert!(own.len() == 1 && there(&own));

    // A delete can still be taken back, so nothing goes yet.
    for task in [&task, &alone] {
        w.ask(Call::TaskDelete { task: task.clone() })
            .await
            .unwrap();
        w.until("the delete", |w| w.task(task).deleted.is_some())
            .await;
    }
    assert!(there(&files) && there(&own));
    // Deleted so long ago that the next start removes them for good.
    drop((w, engine));
    {
        let store = store::Store::open(&p.data()).unwrap();
        for (mut old, extra) in store.tasks().unwrap() {
            if old.deleted.is_some() {
                old.deleted = Some("2020-01-01T00:00:00Z".into());
                store.put_task(&old, &extra).unwrap();
            }
        }
    }
    let _engine = p.start("50");
    let mut w = p.window().await;
    let began = std::time::Instant::now();
    while w.tasks.contains_key(&task) || w.tasks.contains_key(&alone) {
        assert!(
            began.elapsed().as_secs() < 60,
            "the tasks are never removed"
        );
        // As the start does. On Windows a file can be held for a moment by something of the engine that was killed.
        for task in [&task, &alone] {
            let _ = w.try_ask(Call::TaskDelete { task: task.clone() }).await;
        }
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    }
    assert!(there(&files), "the branch shows them too");
    assert_eq!(pictures(&w.chat(&branch.id).await), files);
    assert!(!std::path::Path::new(&own[0]).exists());
}

/// The shell of the user is only asked when somebody needs a program, so a message can be sent before it answered. That
/// message waits for it, also when its settings are slow. Bash reads each file only in its own way of starting.
#[cfg(target_os = "linux")]
#[tokio::test]
async fn a_message_sent_at_once_waits_for_the_shell_of_the_user() {
    for file in [".bashrc", ".bash_profile"] {
        let p = Place::new();
        let home = p.data().with_file_name("home");
        std::fs::create_dir_all(home.join("mine")).unwrap();
        std::fs::copy(pretend().trim_matches('"'), home.join("mine/my-agent")).unwrap();
        let slow = "sleep 1\nexport PATH=\"$HOME/mine:$PATH\"\n";
        std::fs::write(home.join(file), slow).unwrap();
        let start_it = || {
            let mut c = p.command("50", &["--fake"]);
            c.env("HOME", &home).env("SHELL", "/bin/bash");
            Engine(c.spawn().unwrap())
        };
        let engine = start_it();
        let mut w = p.window_without_picture().await;
        let project = w.add_project(&p.project()).await;
        let add = Call::AgentAdd {
            name: "Mine".into(),
            command: "my-agent".into(),
        };
        let all = agents(&mut w, add).await;
        let mine = all.iter().find(|a| matches!(a.kind, AgentKind::Acp(_)));
        let kind = mine.filter(|a| a.found).expect(file).kind;
        drop((w, engine));

        // Now it's known, and the message is the first thing that this engine hears.
        let _engine = start_it();
        let mut w = p.window_without_picture().await;
        let first = call(&project, kind, "hi", Setting::AskMe, WorksIn::Folder);
        let task = start(&mut w, first).await;
        w.until("the answer", |w| {
            let state = w.tasks.get(&task).map(|t| t.state);
            matches!(state, Some(TaskState::Answered | TaskState::Failed))
        })
        .await;
        assert_eq!(w.task(&task).problem, None, "{file}");
        assert_eq!(w.task(&task).state, TaskState::Answered, "{file}");
    }
}

/// Savrion can begin in the tray, or its page can never come. The agents are looked for then too.
#[tokio::test]
async fn agents_are_there_without_a_picture_too() {
    let p = Place::new();
    let _engine = p.start("50");
    let mut w = p.window_without_picture().await;
    w.until("the agents", |w| !w.agents.is_empty()).await;
}

#[cfg(target_os = "linux")]
fn with_shell(p: &Place, settings: &str) -> (std::path::PathBuf, Engine) {
    let home = p.data().with_file_name("home");
    std::fs::create_dir_all(home.join("mine")).unwrap();
    // Both: bash is asked in two ways at once, and each reads only one of these. One answer is enough.
    for file in [".bashrc", ".bash_profile"] {
        std::fs::write(home.join(file), settings).unwrap();
    }
    // Without --fake: the pretend engine never asks the shell for Claude Code.
    let mut c = p.command("50", &[]);
    c.env("HOME", &home)
        .env("SHELL", "/bin/bash")
        .env("PATH", "/usr/bin:/bin");
    (home, Engine(c.spawn().unwrap()))
}

#[cfg(target_os = "linux")]
fn claude(all: &[AgentInfo]) -> Option<bool> {
    all.iter()
        .find(|a| a.kind == AgentKind::Claude)
        .map(|a| a.found)
}

/// Slower than anybody waits: it's never called missing, and it's there once the shell answered.
#[cfg(target_os = "linux")]
#[tokio::test]
async fn a_slow_shell_never_makes_claude_code_missing() {
    use std::os::unix::fs::PermissionsExt;
    let p = Place::new();
    let (home, _engine) = with_shell(&p, "sleep 8\nexport PATH=\"$HOME/mine:$PATH\"\n");
    let exe = home.join("mine/claude");
    std::fs::write(&exe, "#!/bin/sh\necho '2.1.355 (Claude Code)'\n").unwrap();
    std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
    let mut w = p.window().await;
    let began = std::time::Instant::now();
    while claude(&w.agents) != Some(true) {
        assert_ne!(claude(&w.agents), Some(false), "called missing too soon");
        assert!(began.elapsed().as_secs() < 60 && w.hear().await);
    }
}

/// A shell that never answers. The agent is missing in the end, also after a second look while the shell is asked again.
#[cfg(target_os = "linux")]
#[tokio::test]
async fn a_shell_that_never_answers_leaves_nobody_waiting() {
    let p = Place::new();
    let (home, _engine) = with_shell(&p, "sleep 100\n");
    let mut w = p.window().await;
    w.until("Claude Code is missing", |w| {
        claude(&w.agents) == Some(false)
    })
    .await;
    // As an installer does.
    std::fs::write(home.join(".bashrc"), "sleep 101\n").unwrap();
    let all = agents(&mut w, Call::AgentsCheck {}).await;
    assert_eq!(claude(&all), None, "it's asked again, so nobody knows yet");
    w.until("missing again", |w| claude(&w.agents) == Some(false))
        .await;
}
