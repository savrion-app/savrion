//! Updating an agent. The command is a harmless line of the test, and the Claude of a pretend Savrion is old until that ran.

use crate::window::*;
use protocol::*;
use std::time::Duration;
use tokio::time::sleep;

const SLOW: &str = if cfg!(windows) {
    "ping -n 4 127.0.0.1 >nul & echo Installed it & echo 9.9.9>updated"
} else {
    "sleep 3; echo Installed it; echo 9.9.9>updated"
};

fn start(p: &Place, line: &str) -> Engine {
    let mut c = p.command("50", &["--fake"]);
    Engine(c.env("SAVRION_FAKE_OLD", line).spawn().unwrap())
}

fn update(command: &str) -> Call {
    Call::AgentUpdate {
        agent: AgentKind::Claude,
        command: command.into(),
    }
}

async fn claude(w: &mut Window) -> AgentInfo {
    match w.ask(Call::AgentsCheck {}).await {
        Ok(Reply::Agents { agents }) => {
            let mut all = agents.into_iter();
            all.find(|a| a.kind == AgentKind::Claude).unwrap()
        }
        other => panic!("{other:?}"),
    }
}

async fn begin(w: &mut Window, project: &Project, setting: Setting) -> Id {
    let mut call = start_call(project, "fix it", setting);
    if let Call::TaskStart { agent, .. } = &mut call {
        *agent = AgentKind::Claude;
    }
    match w.ask(call).await {
        Ok(Reply::Task { task }) => task.id,
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
async fn an_agent_is_updated_after_a_click_and_never_while_it_works() {
    let p = Place::new();
    let _engine = start(&p, SLOW);
    let (mut w, mut other) = (p.window().await, p.window().await);
    let project = w.add_project(&p.project()).await;
    let new = p.data().join("updated");
    assert_eq!(claude(&mut w).await.old.as_deref(), Some(SLOW));

    // Only the command that the engine knows.
    assert!(w.ask(update("echo something else")).await.is_err());

    // It waits for an answer, so it works.
    let task = begin(&mut w, &project, Setting::AskMe).await;
    w.state(&task, TaskState::Question).await;
    let no = w.ask(update(SLOW)).await.unwrap_err();
    assert!(no.text.contains("still works on"), "{no:?}");
    assert!(!new.exists());
    w.allow_all(&task, TaskState::Ready).await;

    // Its program of that chat closes, a second update is refused, and a message that comes meanwhile waits.
    let (done, ()) = tokio::join!(other.ask(update(SLOW)), async {
        sleep(Duration::from_millis(1200)).await;
        assert!(w.ask(update(SLOW)).await.is_err());
        let second = begin(&mut w, &project, Setting::OnItsOwn).await;
        w.state(&second, TaskState::Working).await;
        assert!(new.exists(), "it started before the update was done");
        w.state(&second, TaskState::Ready).await;
    });
    let Ok(Reply::AgentUpdated {
        before,
        after,
        ended,
        said,
        agents,
    }) = done
    else {
        panic!("{done:?}")
    };
    assert_eq!(before.as_deref(), Some("pretend"));
    assert_eq!(after.as_deref(), Some("9.9.9"));
    assert_eq!((ended, said.trim()), (None, "Installed it"));
    let now = agents.iter().find(|a| a.kind == AgentKind::Claude).unwrap();
    assert_eq!(now.old, None);

    // The chat of before goes on.
    w.ask(send_call(&task, "fix it", When::Now)).await.unwrap();
    w.state(&task, TaskState::Working).await;
    w.allow_all(&task, TaskState::Ready).await;
}

#[tokio::test]
async fn one_that_fails_or_is_stopped_says_so() {
    let p = Place::new();
    let line = "echo No rights here& exit 3";
    let line = if cfg!(windows) {
        line
    } else {
        "echo No rights here; exit 3"
    };
    let _engine = start(&p, line);
    let mut w = p.window().await;
    let done = w.ask(update(line)).await;
    assert!(
        matches!(&done, Ok(Reply::AgentUpdated { ended: Some(why), said, before, after, .. })
            if why == "It ended with code 3." && said == "No rights here" && before == after),
        "{done:?}"
    );
    drop(w);

    let p = Place::new();
    let line = if cfg!(windows) {
        "ping -n 60 127.0.0.1 >nul"
    } else {
        "sleep 60"
    };
    let _engine = start(&p, line);
    let (mut w, mut other) = (p.window().await, p.window().await);
    let (done, ()) = tokio::join!(w.ask(update(line)), async {
        sleep(Duration::from_millis(1500)).await;
        other.ask(Call::AgentUpdateStop {}).await.unwrap();
    });
    assert!(
        matches!(&done, Ok(Reply::AgentUpdated { ended: Some(why), .. }) if why == "You stopped it."),
        "{done:?}"
    );
}
