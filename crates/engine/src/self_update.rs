//! Claude Code and Codex keep themselves up to date, unless the user turned that off.
//!
//! Once a day Savrion asks npm which version is the newest. When there is one, the agent's own command gets it
//! (`updates::change`), as after a click on Update, but only when nothing works with that agent on this computer, also not
//! outside Savrion, and only when Savrion knows how it was installed. What can't be told is only said in Settings.
//!
//! It happens while the engine runs. That is as long as a window is open or something works, and a minute after. The system
//! gets no task for the time after that, so nothing stays behind when Savrion is uninstalled.

use crate::engine::{Engine, blocking, disk};
use crate::hub::lock;
use crate::updates::{self, Running, Updates};
use crate::{outside, time};
use agents::before::{self, Parts};
use agents::update::newer;
use protocol::*;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::Notify;
use tokio::time::sleep;

const BOTH: [AgentKind; 2] = [AgentKind::Claude, AgentKind::Codex];
const DAY: u64 = 86_400_000;
/// Not in the way of the start.
const FIRST: Duration = Duration::from_secs(120);
/// How soon one that is busy is looked at again.
const BUSY: Duration = Duration::from_secs(300);
/// Only looks at the clock: a computer that slept can be a day further.
const CALM: Duration = Duration::from_secs(3600);

#[derive(Serialize, Deserialize, Clone, Default)]
struct Kept {
    #[serde(default)]
    off: bool,
    /// When npm last answered.
    #[serde(default)]
    asked: u64,
    #[serde(default)]
    agents: Vec<One>,
}

#[derive(Serialize, Deserialize, Clone)]
struct One {
    agent: AgentKind,
    newest: Option<String>,
    /// The version that was tried last, and when. It isn't tried again for a day.
    tried: Option<(String, u64)>,
    updated: Option<AgentMoved>,
    trouble: Option<String>,
}

impl Kept {
    fn of(&mut self, agent: AgentKind) -> &mut One {
        let at = self.agents.iter().position(|a| a.agent == agent);
        let at = at.unwrap_or_else(|| {
            self.agents.push(One {
                agent,
                newest: None,
                tried: None,
                updated: None,
                trouble: None,
            });
            self.agents.len() - 1
        });
        &mut self.agents[at]
    }
}

pub struct Renews {
    file: PathBuf,
    kept: Mutex<Kept>,
    look: Notify,
}

impl Renews {
    pub fn open(data: &Path) -> Self {
        let file = data.join("agents-new.json");
        Self {
            kept: Mutex::new(computer::load(&file).unwrap_or_default()),
            file,
            look: Notify::new(),
        }
    }

    pub fn is_on(&self) -> bool {
        !lock(&self.kept).off
    }

    pub fn look_now(&self) {
        self.look.notify_one();
    }

    pub fn shown(&self) -> AgentsNew {
        let kept = lock(&self.kept);
        let says = |a: &&One| a.updated.is_some() || a.trouble.is_some();
        let agents = kept.agents.iter().filter(says).map(|a| AgentNew {
            agent: a.agent,
            updated: a.updated.clone(),
            trouble: a.trouble.clone(),
        });
        AgentsNew {
            on: !kept.off,
            agents: agents.collect(),
        }
    }

    /// Err: it couldn't be saved, and nothing changed.
    fn change(&self, how: impl FnOnce(&mut Kept)) -> Result<(), Problem> {
        let mut kept = lock(&self.kept);
        let mut new = kept.clone();
        how(&mut new);
        let bytes = serde_json::to_vec(&new).map_err(disk)?;
        computer::save(&self.file, &bytes).map_err(disk)?;
        *kept = new;
        Ok(())
    }
}

pub fn set(e: &Arc<Engine>, on: bool) -> Result<Reply, Problem> {
    e.renews.change(|k| k.off = !on)?;
    let new = e.renews.shown();
    e.hub.change(Change::AgentsNew { new: new.clone() });
    if on {
        e.renews.look_now();
    }
    Ok(Reply::AgentsNew { new })
}

/// Tells the windows, when something they show is different.
fn tell(e: &Engine, how: impl FnOnce(&mut Kept)) -> Result<(), Problem> {
    let was = e.renews.shown();
    e.renews.change(how)?;
    let new = e.renews.shown();
    if new != was {
        e.hub.change(Change::AgentsNew { new });
    }
    Ok(())
}

fn trouble(e: &Engine, agent: AgentKind, why: Option<String>) {
    if lock(&e.renews.kept).of(agent).trouble == why {
        return;
    }
    let _ = tell(e, |k| k.of(agent).trouble = why);
}

/// Before a task starts an agent. One that an update left halfway, because the computer went off, is made whole first.
pub fn start(e: &Arc<Engine>) {
    let mut left: Vec<(AgentKind, Option<Running>)> = BOTH
        .into_iter()
        .filter(|a| updates::copy_of(e, *a).exists())
        .map(|a| (a, None))
        .collect();
    // There is one at a time, so there is never more than one.
    if let Some((agent, running)) = left.first_mut() {
        *running = Updates::begin(e, *agent).ok();
    }
    let e = e.clone();
    tokio::spawn(async move {
        for (agent, running) in left {
            let back = updates::settle(&e, agent, true).await;
            drop(running);
            let why = match back {
                Ok(false) => continue,
                Ok(true) => format!(
                    "The last update of {} was cut off, so Savrion put the old version back.",
                    agents::name(agent)
                ),
                Err(why) => lost(agent, &why),
            };
            trouble(&e, agent, Some(why));
            e.check_agents().await;
        }
        run(e).await;
    });
}

/// `SAVRION_AGENTS_EVERY`, in ms: the short clock of packaging/test-agent-updates.mjs, which runs with real agents on a clean
/// computer. Only in an engine that is built for tests, as that one is: a released one keeps its own pace, whatever it's told.
fn short_clock(for_tests: bool, said: Option<String>) -> Option<Duration> {
    let ms = said?.parse().ok().filter(|ms| *ms > 0)?;
    for_tests.then(|| Duration::from_millis(ms))
}

async fn run(e: Arc<Engine>) {
    // A pretend Savrion asks nobody. A test says itself which version is the newest.
    let pretend = std::env::var("SAVRION_FAKE_NEWEST").ok();
    if e.fake && pretend.is_none() {
        return;
    }
    let quick = match e.fake {
        true => Some(Duration::from_millis(200)),
        false => short_clock(
            cfg!(debug_assertions),
            std::env::var("SAVRION_AGENTS_EVERY").ok(),
        ),
    };
    let mut pause = quick.unwrap_or(FIRST);
    loop {
        tokio::select! {
            () = sleep(pause) => {}
            () = e.renews.look.notified() => {}
        }
        let waits = look(&e, pretend.as_deref()).await;
        pause = quick.unwrap_or(if waits { BUSY } else { CALM });
    }
}

/// True: one is busy now.
async fn look(e: &Arc<Engine>, pretend: Option<&str>) -> bool {
    if !e.renews.is_on() {
        return false;
    }
    let agents = e.hub.agents();
    let here: Vec<(AgentKind, String)> = agents
        .into_iter()
        .filter(|a| BOTH.contains(&a.kind) && a.found)
        .filter_map(|a| Some((a.kind, a.version?)))
        .collect();
    let now = time::millis_now();
    let asked = lock(&e.renews.kept).asked;
    // A clock that was set back asks again.
    if !here.is_empty() && (now < asked || now - asked >= DAY) {
        let mut answered = false;
        for (agent, _) in &here {
            let newest = match pretend {
                Some(v) => (*agent == AgentKind::Claude).then(|| v.to_owned()),
                None => match agents::update::package(*agent) {
                    Some(package) => connect::latest(package).await,
                    None => None,
                },
            };
            if newest.is_some() {
                answered = true;
                let _ = e.renews.change(|k| k.of(*agent).newest = newest);
            }
        }
        if answered {
            let _ = e.renews.change(|k| k.asked = now);
        }
    }
    let mut waits = false;
    for (agent, version) in here {
        waits |= one(e, agent, &version).await;
    }
    waits
}

/// True: it's busy, so later.
async fn one(e: &Arc<Engine>, agent: AgentKind, version: &str) -> bool {
    let known = lock(&e.renews.kept).of(agent).clone();
    let Some(newest) = known.newest.filter(|n| newer(n, version)) else {
        // Also after the user updated it.
        trouble(e, agent, None);
        return false;
    };
    let now = time::millis_now();
    let lately = |(v, at): &(String, u64)| *v == newest && now >= *at && now - at < DAY;
    if known.tried.as_ref().is_some_and(lately) {
        return false;
    }
    let who = agents::name(agent);
    let parts = match e.fake {
        true => pretend_parts(e),
        false => blocking(move || Ok(before::parts(agent)))
            .await
            .ok()
            .flatten(),
    };
    let Some(parts) = parts else {
        let why = format!(
            "{who} {version} isn’t the newest: {newest} is out. Savrion can’t tell how it was installed, so update it the way you installed it."
        );
        trouble(e, agent, Some(why));
        return false;
    };
    if says_no(e, agent) {
        let why = format!(
            "{who} {version} isn’t the newest: {newest} is out. Its own settings turn automatic updates off, so Savrion leaves it."
        );
        trouble(e, agent, Some(why));
        return false;
    }
    let command = match e.fake {
        true => std::env::var("SAVRION_FAKE_OLD").ok(),
        false => agents::update::command(agent).map(Into::into),
    };
    let Some(command) = command else {
        return false;
    };
    // With a window open, a program of ours that waits for the next message stays too: it's quick for the user.
    if e.hub.watched() && runs(e, agent).await {
        return true;
    }
    let Ok(running) = Updates::begin(e, agent) else {
        return true;
    };
    if updates::free(e, agent).await.is_err() || !gone(e, agent).await {
        return true;
    }
    // The user can have turned it off meanwhile. And what can't be written down would be tried again and again.
    let tried = (newest.clone(), now);
    if !e.renews.is_on()
        || e.renews
            .change(|k| k.of(agent).tried = Some(tried))
            .is_err()
    {
        return false;
    }
    update(e, agent, version, &newest, &command, parts).await;
    drop(running);
    // The windows show the new version and its models.
    e.check_agents().await;
    false
}

async fn update(
    e: &Arc<Engine>,
    agent: AgentKind,
    version: &str,
    newest: &str,
    command: &str,
    parts: Parts,
) {
    let who = agents::name(agent);
    let (ran, back) = match updates::change(e, agent, command, Some(parts), true).await {
        Ok(done) => done,
        Err(p) => {
            let why = format!(
                "{who} stays on {version}: Savrion couldn’t keep a copy of it first. {} It tries again tomorrow.",
                p.text
            );
            return trouble(e, agent, Some(why));
        }
    };
    let now = match &back {
        Err(why) => return trouble(e, agent, Some(lost(agent, why))),
        Ok(_) => updates::version_now(e, agent).await,
    };
    let to = now.filter(|v| newer(v, version));
    if let Some(to) = to {
        let moved = AgentMoved {
            from: version.into(),
            to,
            at: time::now(),
        };
        let _ = tell(e, |k| {
            let one = k.of(agent);
            (one.updated, one.trouble) = (Some(moved), None);
        });
        return;
    }
    let why = match updates::ended(&ran) {
        // It can be on a slower channel by the user's own choice.
        None => format!("Its own command ran, but didn’t bring {newest}."),
        Some(_) if back == Ok(true) && ran.code.is_none() && ran.ended.is_none() => {
            "The new version didn’t start.".into()
        }
        Some(ended) => because(&ran.output).map_or(ended, Into::into),
    };
    let why = format!("{who} stays on {version}. {why} Savrion tries again tomorrow.");
    trouble(e, agent, Some(why));
}

fn lost(agent: AgentKind, why: &str) -> String {
    format!(
        "{} may not work now: its update failed, and Savrion couldn’t put the old version back. It tries again when Savrion starts. If that doesn’t help, install it again. ({why})",
        agents::name(agent)
    )
}

/// The usual reasons, in plain words. None: the words of the command don't say.
fn because(said: &str) -> Option<&'static str> {
    let said = said.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| said.contains(w));
    if has(&["enospc", "no space left", "not enough space"]) {
        Some("The disk is full.")
    } else if has(&["eacces", "eperm", "permission denied", "access is denied"]) {
        Some("Your account may not change the folder it’s in.")
    } else if has(&[
        "enotfound",
        "etimedout",
        "econnre",
        "eai_again",
        "could not resolve",
        "network error",
    ]) {
        Some("There was no good connection.")
    } else {
        None
    }
}

async fn runs(e: &Engine, agent: AgentKind) -> bool {
    let fake = e.fake;
    blocking(move || Ok(outside::runs(agent, fake)))
        .await
        .unwrap_or(true)
}

/// Our own programs were just closed, which takes a moment.
async fn gone(e: &Engine, agent: AgentKind) -> bool {
    for _ in 0..15 {
        if !runs(e, agent).await {
            return true;
        }
        sleep(Duration::from_millis(200)).await;
    }
    false
}

/// The user turned updates off in the agent itself. Only read.
fn says_no(e: &Engine, agent: AgentKind) -> bool {
    if e.fake {
        return false;
    }
    let home = e.plugins.home(agent).unwrap_or_default();
    if agent == AgentKind::Codex {
        let text = std::fs::read_to_string(home.join("config.toml")).unwrap_or_default();
        return codex_says_no(&text);
    }
    let text = std::fs::read_to_string(home.join("settings.json")).unwrap_or_default();
    let env = |name: &str| std::env::var(name).is_ok_and(|v| is_yes(&v));
    CLAUDE_NO.into_iter().any(env) || claude_says_no(&text)
}

const CLAUDE_NO: [&str; 2] = ["DISABLE_AUTOUPDATER", "DISABLE_UPDATES"];

fn is_yes(v: &str) -> bool {
    !matches!(
        v.trim().to_lowercase().as_str(),
        "" | "0" | "false" | "no" | "off"
    )
}

fn claude_says_no(settings: &str) -> bool {
    let all: serde_json::Value = serde_json::from_str(settings).unwrap_or_default();
    CLAUDE_NO.iter().any(|n| match &all["env"][n] {
        serde_json::Value::String(v) => is_yes(v),
        serde_json::Value::Number(n) => n.as_i64() != Some(0),
        v => v.as_bool() == Some(true),
    })
}

fn codex_says_no(config: &str) -> bool {
    let all: toml::Table = toml::from_str(config).unwrap_or_default();
    all.get("check_for_update_on_startup")
        .and_then(|v| v.as_bool())
        == Some(false)
}

/// The program of the pretend Claude is one file. `SAVRION_FAKE_INSTALL`: it was installed in a way that nobody knows.
fn pretend_parts(e: &Engine) -> Option<Parts> {
    let odd = std::env::var_os("SAVRION_FAKE_INSTALL").is_some();
    (!odd).then(|| Parts {
        links: vec![],
        whole: vec![e.data.join("updated")],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_released_engine_has_no_short_clock() {
        let said = |v: &str| Some(v.to_owned());
        assert_eq!(short_clock(false, said("3000")), None);
        assert_eq!(
            short_clock(true, said("3000")),
            Some(Duration::from_secs(3))
        );
        for odd in ["0", "-1", "", "soon"] {
            assert_eq!(short_clock(true, said(odd)), None);
        }
        assert_eq!(short_clock(true, None), None);
    }

    #[test]
    fn it_is_on_until_the_user_turns_it_off() {
        let tmp = tempfile::tempdir().unwrap();
        assert!(Renews::open(tmp.path()).is_on());
        let one = Renews::open(tmp.path());
        one.change(|k| k.off = true).unwrap();
        assert!(!Renews::open(tmp.path()).is_on());
    }

    #[test]
    fn the_choice_in_the_agent_itself_counts() {
        assert!(claude_says_no(r#"{"env":{"DISABLE_AUTOUPDATER":"1"}}"#));
        assert!(claude_says_no(r#"{"env":{"DISABLE_UPDATES":true}}"#));
        for on in ["", "{}", r#"{"env":{"DISABLE_AUTOUPDATER":"0"}}"#, "broken"] {
            assert!(!claude_says_no(on), "{on}");
        }
        assert!(codex_says_no("check_for_update_on_startup = false"));
        assert!(!codex_says_no("model = \"x\"") && !codex_says_no("= broken"));
    }

    #[test]
    fn the_usual_reasons_are_in_plain_words() {
        assert!(
            because("npm error code EACCES")
                .unwrap()
                .contains("may not change")
        );
        assert!(
            because("getaddrinfo ENOTFOUND registry")
                .unwrap()
                .contains("connection")
        );
        assert_eq!(because("something odd"), None);
    }
}
