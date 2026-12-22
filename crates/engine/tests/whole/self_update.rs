//! Agents that keep themselves up to date. The pretend Claude is the file `updated` with its version, and its command is a
//! harmless line of the test that also counts how often it ran.

use crate::hidden;
use crate::window::*;
use protocol::*;
use std::path::PathBuf;
use std::process::Child;
use std::time::{Duration, Instant};
use tokio::time::sleep;

/// Brings the new version after a moment.
const GOOD: &str = if cfg!(windows) {
    "echo ran>>ran& ping -n 3 127.0.0.1 >nul& echo 9.9.9>updated"
} else {
    "echo ran>>ran; sleep 2; echo 9.9.9>updated"
};
/// Leaves nothing that starts, and says why.
const BAD: &str = if cfg!(windows) {
    "echo ran>>ran& type nul>updated& echo npm error EACCES& exit 1"
} else {
    "echo ran>>ran; : >updated; echo npm error EACCES; exit 1"
};
/// Says that all went well, but what it left doesn't start.
const HOLLOW: &str = if cfg!(windows) {
    "echo ran>>ran& type nul>updated"
} else {
    "echo ran>>ran; : >updated"
};

struct Test {
    // First, so that it ended before its folder goes.
    _engine: Engine,
    p: Place,
}

impl Test {
    fn new(line: &str, more: &[(&str, &str)]) -> Test {
        Test::with(line, more, |_| {})
    }

    /// `before`: what is in the data folder when the engine starts.
    fn with(line: &str, more: &[(&str, &str)], before: impl FnOnce(&PathBuf)) -> Test {
        let p = Place::new();
        std::fs::create_dir_all(p.data()).unwrap();
        std::fs::write(p.data().join("updated"), "1.0.0").unwrap();
        before(&p.data());
        let mut c = p.command("50", &["--fake"]);
        c.env("SAVRION_FAKE_OLD", line).envs(more.iter().copied());
        c.env("SAVRION_FAKE_NEWEST", "9.9.9");
        let _engine = Engine(c.spawn().unwrap());
        Test { p, _engine }
    }

    fn version(&self) -> String {
        let text = std::fs::read_to_string(self.p.data().join("updated"));
        text.unwrap_or_default().trim().into()
    }

    fn times(&self) -> usize {
        let text = std::fs::read_to_string(self.p.data().join("ran"));
        text.unwrap_or_default().lines().count()
    }

    fn copy(&self) -> PathBuf {
        self.p.data().join("before-update/claude")
    }
}

async fn read(w: &mut Window) -> AgentsNew {
    match w.ask(Call::AgentsNewRead {}).await {
        Ok(Reply::AgentsNew { new }) => new,
        other => panic!("{other:?}"),
    }
}

async fn until(w: &mut Window, what: &str, is: impl Fn(&AgentNew) -> bool) -> AgentNew {
    let began = Instant::now();
    loop {
        let new = read(w).await;
        if let Some(a) = new.agents.iter().find(|a| is(a)) {
            return a.clone();
        }
        assert!(began.elapsed() < Duration::from_secs(40), "{what}: {new:?}");
        sleep(Duration::from_millis(100)).await;
    }
}

/// A program of the user outside Savrion, with the name that the pretend Savrion looks for.
fn outside(p: &Place) -> Child {
    let (from, to) = match cfg!(windows) {
        true => (
            PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32/PING.EXE"),
            "savrion-pretend-claude.exe",
        ),
        false => ("/bin/sleep".into(), "savrion-pretend-claude"),
    };
    let to = p.data().join(to);
    std::fs::create_dir_all(p.data()).unwrap();
    std::fs::copy(from, &to).unwrap();
    let mut c = hidden::command(to.to_str().unwrap());
    if cfg!(windows) {
        c.args(["-n", "120", "127.0.0.1"]);
    } else {
        c.arg("120");
    }
    c.stdout(std::process::Stdio::null()).spawn().unwrap()
}

#[tokio::test]
async fn a_newer_agent_comes_by_itself_once() {
    let t = Test::new(GOOD, &[]);
    let mut w = t.p.window().await;
    let new = until(&mut w, "it is new", |a| a.updated.is_some()).await;
    let moved = new.updated.unwrap();
    assert_eq!((moved.from.as_str(), moved.to.as_str()), ("1.0.0", "9.9.9"));
    assert_eq!((new.agent, new.trouble), (AgentKind::Claude, None));
    sleep(Duration::from_secs(1)).await;
    assert_eq!((t.version().as_str(), t.times()), ("9.9.9", 1));
    assert!(!t.copy().exists());
}

#[tokio::test]
async fn an_update_that_fails_keeps_the_old_version_and_says_why() {
    for (line, why) in [
        (BAD, "Your account may not change the folder"),
        (HOLLOW, "The new version didn’t start."),
    ] {
        let t = Test::new(line, &[]);
        let mut w = t.p.window().await;
        let new = until(&mut w, "it says why", |a| a.trouble.is_some()).await;
        let told = new.trouble.unwrap();
        assert!(told.contains("Claude Code stays on 1.0.0"), "{told}");
        assert!(told.contains(why) && new.updated.is_none(), "{told}");
        assert!(!t.copy().exists());
        // Not again and again.
        sleep(Duration::from_secs(1)).await;
        assert_eq!((t.version().as_str(), t.times()), ("1.0.0", 1), "{line}");
    }
}

#[tokio::test]
async fn it_waits_while_a_task_works_or_asks() {
    // Off at first, so that the task is there before it looks.
    let t = Test::with(GOOD, &[], |data| {
        std::fs::write(data.join("agents-new.json"), r#"{"off":true}"#).unwrap();
    });
    let mut w = t.p.window().await;
    let project = w.add_project(&t.p.project()).await;
    let mut call = start_call(&project, "fix it", Setting::AskMe);
    if let Call::TaskStart { agent, .. } = &mut call {
        *agent = AgentKind::Claude;
    }
    let task = match w.ask(call).await {
        Ok(Reply::Task { task }) => task.id,
        other => panic!("{other:?}"),
    };
    w.state(&task, TaskState::Question).await;
    // Off means that nothing ran.
    assert_eq!(t.times(), 0);
    w.ask(Call::AgentsNewSet { on: true }).await.unwrap();
    sleep(Duration::from_secs(2)).await;
    assert_eq!(t.times(), 0, "it waits for an answer");
    w.allow_all(&task, TaskState::Ready).await;
    until(&mut w, "it is new", |a| a.updated.is_some()).await;
    assert_eq!((t.version().as_str(), t.times()), ("9.9.9", 1));
}

#[tokio::test]
async fn an_agent_outside_savrion_is_busy_too() {
    let p = Place::new();
    let mut other = outside(&p);
    std::fs::write(p.data().join("updated"), "1.0.0").unwrap();
    let mut c = p.command("50", &["--fake"]);
    c.env("SAVRION_FAKE_OLD", GOOD)
        .env("SAVRION_FAKE_NEWEST", "9.9.9");
    let t = Test {
        _engine: Engine(c.spawn().unwrap()),
        p,
    };
    let mut w = t.p.window().await;
    sleep(Duration::from_secs(3)).await;
    let ran = t.times();
    assert!(other.try_wait().unwrap().is_none(), "it ended by itself");
    other.kill().unwrap();
    other.wait().unwrap();
    assert_eq!(ran, 0, "it ran while the user worked with it");
    until(&mut w, "it is new", |a| a.updated.is_some()).await;
}

#[tokio::test]
async fn switched_off_nothing_runs_and_the_choice_stays() {
    let t = Test::with(GOOD, &[], |data| {
        std::fs::write(data.join("agents-new.json"), r#"{"off":true}"#).unwrap();
    });
    let mut w = t.p.window().await;
    sleep(Duration::from_secs(2)).await;
    let new = read(&mut w).await;
    assert!(!new.on && new.agents.is_empty(), "{new:?}");
    assert_eq!((t.version().as_str(), t.times()), ("1.0.0", 0));
}

#[tokio::test]
async fn two_updates_never_run_at_once() {
    let t = Test::new(GOOD, &[]);
    let mut w = t.p.window().await;
    let began = Instant::now();
    while t.times() == 0 {
        assert!(began.elapsed() < Duration::from_secs(40));
        sleep(Duration::from_millis(20)).await;
    }
    let click = Call::AgentUpdate {
        agent: AgentKind::Claude,
        command: GOOD.into(),
    };
    let no = w.ask(click).await.unwrap_err();
    assert!(no.text.contains("already being updated"), "{no:?}");
    // And Savrion doesn't leave in the middle of it.
    let stop = w.ask(Call::EngineStop {}).await.unwrap_err();
    assert!(stop.text.contains("is being updated"), "{stop:?}");
    until(&mut w, "it is new", |a| a.updated.is_some()).await;
    assert_eq!(t.times(), 1);
}

#[tokio::test]
async fn one_that_was_installed_in_an_unknown_way_is_only_reported() {
    let t = Test::new(GOOD, &[("SAVRION_FAKE_INSTALL", "odd")]);
    let mut w = t.p.window().await;
    let new = until(&mut w, "it says so", |a| a.trouble.is_some()).await;
    let told = new.trouble.unwrap();
    assert!(told.contains("can’t tell how it was installed"), "{told}");
    assert_eq!((t.version().as_str(), t.times()), ("1.0.0", 0));
}

#[tokio::test]
async fn an_update_that_was_cut_off_is_put_back_at_the_next_start() {
    // As the engine leaves it when the computer goes off halfway: a whole copy, and a program that doesn't start.
    let t = Test::with(GOOD, &[], |data| {
        let copy = data.join("before-update/claude");
        std::fs::create_dir_all(&copy).unwrap();
        std::fs::write(copy.join("0"), "1.0.0").unwrap();
        let parts = serde_json::json!({ "links": [], "whole": [data.join("updated")] });
        std::fs::write(copy.join("whole.json"), parts.to_string()).unwrap();
        std::fs::write(data.join("updated"), "").unwrap();
        std::fs::write(data.join("agents-new.json"), r#"{"off":true}"#).unwrap();
    });
    let mut w = t.p.window().await;
    let new = until(&mut w, "it says so", |a| a.trouble.is_some()).await;
    assert!(new.trouble.unwrap().contains("was cut off"));
    assert_eq!((t.version().as_str(), t.times()), ("1.0.0", 0));
    assert!(!t.copy().exists());
}
