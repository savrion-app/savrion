//! Updates an agent: from the window, after a click on the command itself, or by itself (self_update.rs). Never while that
//! agent works, and one at a time. A message that comes meanwhile waits, and starts the new program.
//!
//! Before the command runs, the agent as it is goes into a folder of ours (`agents::before`). When the new one doesn't answer
//! afterwards, the old one comes back. That folder is only there during an update, so one that is there when the engine starts
//! is of an update that was cut off.

use crate::engine::{Asker, Engine, blocking, disk, job, nobody};
use crate::hub::lock;
use crate::{problem, terms};
use agents::before::{self, Parts};
use agents::run::{Ended, Ran};
use protocol::*;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::{Notify, watch};
use tokio::time::sleep;

/// This long the programs of quiet chats have to close.
const CLOSES: Duration = Duration::from_secs(20);
/// Messages to the agent wait meanwhile, so a command that hangs while nobody looks has to end.
const MOST: Duration = Duration::from_secs(15 * 60);
/// The end of what the command said. More doesn't help anybody.
const SAID: usize = 4000;

pub struct Updates {
    now: watch::Sender<Option<AgentKind>>,
    /// Ends the one that runs.
    stop: Mutex<Arc<Notify>>,
    /// The chats that were asked to close their program, and what they said. False: it works.
    rests: Mutex<HashMap<Id, Option<bool>>>,
}

impl Default for Updates {
    fn default() -> Self {
        Self {
            now: watch::Sender::new(None),
            stop: Mutex::default(),
            rests: Mutex::default(),
        }
    }
}

/// It goes on as long as this lives.
pub struct Running(Arc<Engine>);

impl Drop for Running {
    fn drop(&mut self) {
        self.0.updates.now.send_replace(None);
        lock(&self.0.updates.rests).clear();
    }
}

impl Updates {
    pub fn any(&self) -> Option<AgentKind> {
        *self.now.borrow()
    }

    /// Until this agent isn't being updated. For what is about to start it.
    pub async fn over(&self, agent: AgentKind) {
        let mut now = self.now.subscribe();
        let _ = now.wait_for(|a| *a != Some(agent)).await;
    }

    /// What a chat answers to `TaskRest`.
    pub fn rested(&self, task: &Id, gone: bool) {
        if let Some(said) = lock(&self.rests).get_mut(task) {
            *said = Some(gone);
        }
    }

    pub fn begin(e: &Arc<Engine>, agent: AgentKind) -> Result<Running, Problem> {
        let mine = e.updates.now.send_if_modified(|now| {
            let free = now.is_none();
            if free {
                *now = Some(agent);
            }
            free
        });
        match mine {
            true => {
                // A Stop of an earlier one doesn't count.
                *lock(&e.updates.stop) = Arc::default();
                Ok(Running(e.clone()))
            }
            false => Err(problem(
                "An agent is already being updated. Wait until that's done.",
                None,
            )),
        }
    }
}

pub fn call(e: &Arc<Engine>, call: Call, to: Asker) {
    let e = e.clone();
    tokio::spawn(async move {
        to.reply(match call {
            Call::AgentUpdate { agent, command } => update(&e, agent, &command).await,
            Call::AgentUpdateStop {} => {
                if e.updates.any().is_some() {
                    lock(&e.updates.stop).notify_one();
                }
                Ok(Reply::Done)
            }
            _ => Err(problem("This doesn't work yet.", None)),
        })
    });
}

fn version(all: &[AgentInfo], agent: AgentKind) -> Option<String> {
    all.iter().find(|a| a.kind == agent)?.version.clone()
}

async fn update(e: &Arc<Engine>, agent: AgentKind, command: &str) -> Result<Reply, Problem> {
    let known = e.hub.agents();
    // The words on the screen are the words that run. A version that isn't known as old can still be too old for its own
    // settings, so the command of this agent is always good.
    let same = |a: &AgentInfo| a.kind == agent && (!e.fake || a.old.as_deref() == Some(command));
    if !known.iter().any(same) || (!e.fake && agents::update::command(agent) != Some(command)) {
        return Err(problem(
            "Savrion doesn't know this command for it now. Check the agents again in Settings.",
            None,
        ));
    }
    let running = Updates::begin(e, agent)?;
    // From here on nothing of it starts. What already works goes first.
    free(e, agent).await?;
    // Without a copy it goes on all the same: the user asked for it.
    let parts = match e.fake {
        true => None,
        false => blocking(move || Ok(before::parts(agent))).await?,
    };
    let (ran, _) = change(e, agent, command, parts, false).await?;
    drop(running);
    let agents = e.check_agents().await;
    // What Settings says about it may not be true anymore.
    e.renews.look_now();
    let ended = ended(&ran);
    // As wide as a line can be, so nothing is folded.
    let said = terms::plain(&ran.output, (1000, 100));
    let skip = said.chars().count().saturating_sub(SAID);
    Ok(Reply::AgentUpdated {
        before: version(&known, agent),
        after: version(&agents, agent),
        agents,
        ended,
        said: said.chars().skip(skip).collect(),
    })
}

/// How the command ended, unless it ended well.
pub fn ended(ran: &Ran) -> Option<String> {
    match (&ran.ended, ran.code) {
        (Some(Ended::Stopped), _) => Some("You stopped it.".into()),
        (Some(Ended::NotStarted(why)), _) => Some(format!("It couldn’t start: {why}")),
        (Some(Ended::TooLong), _) => Some("It took too long.".into()),
        (None, Some(0)) => None,
        (None, Some(code)) => Some(format!("It ended with code {code}.")),
        (None, None) => Some("It ended halfway.".into()),
    }
}

/// The old one is back in its place, or nothing had to come back.
pub type Back = Result<bool, String>;

/// Runs the command, for somebody who holds `Running` and freed the agent. The engine stays until the agent is whole again.
/// `alone`: nobody asked for it now. Then it only runs with a way back, and has to end. An error: it didn't run.
pub async fn change(
    e: &Arc<Engine>,
    agent: AgentKind,
    command: &str,
    parts: Option<Parts>,
    alone: bool,
) -> Result<(Ran, Back), Problem> {
    let _stays = job();
    let folder = copy_of(e, agent);
    // A copy that couldn't be put back earlier can be the only one that works, so a new one never takes its place.
    let lost = folder.exists() && settle(e, agent, true).await.is_err();
    if lost && alone {
        return Err(problem(
            "The old version isn't back in its place yet.",
            None,
        ));
    }
    let safe = match parts {
        _ if lost => true,
        Some(parts) => {
            let work = move || before::keep(&folder, &parts).map_err(disk);
            match blocking(work).await {
                Err(p) if alone => return Err(p),
                kept => kept.is_ok(),
            }
        }
        None => false,
    };
    let stop = lock(&e.updates.stop).clone();
    let run = agents::update::run(&e.data, command, &stop);
    tokio::pin!(run);
    let mut ran = tokio::select! {
        ran = &mut run => ran,
        () = sleep(if alone { MOST } else { Duration::MAX }) => {
            stop.notify_one();
            let ran = run.await;
            Ran { ended: ran.ended.map(|_| Ended::TooLong), ..ran }
        }
    };
    let bad = ended(&ran).is_some();
    let back = match safe {
        true => settle(e, agent, bad).await,
        false => Ok(false),
    };
    if back == Ok(true) && ran.ended.is_none() && ran.code == Some(0) {
        // It said that all went well, but what it left doesn't start.
        ran.code = None;
    }
    Ok((ran, back))
}

/// Where the agent is kept during an update.
pub fn copy_of(e: &Engine, agent: AgentKind) -> PathBuf {
    let name = agents::update::word(agent).unwrap_or("agent");
    e.data.join("before-update").join(name)
}

/// After an update: the old one comes back if the new one doesn't answer. `bad`: the command failed or was cut off, so a
/// part that is gone counts too.
pub async fn settle(e: &Arc<Engine>, agent: AgentKind, bad: bool) -> Back {
    let folder = copy_of(e, agent);
    let at = folder.clone();
    let Ok(Some(parts)) = blocking(move || Ok(before::kept(&at))).await else {
        let _ = blocking(move || before::forget(&folder).map_err(disk)).await;
        return Ok(false);
    };
    let whole = !bad || before::all_there(&parts);
    let mut answers = false;
    // A virus scanner can hold a new program for a while.
    for n in 0..if whole { 3 } else { 0 } {
        if n > 0 && !e.fake {
            sleep(Duration::from_secs(5)).await;
        }
        if version_now(e, agent).await.is_some() {
            answers = true;
            break;
        }
    }
    blocking(move || {
        let back = match answers {
            true => Ok(false),
            false => before::put_back(&folder)
                .map(|()| true)
                .map_err(|e| e.to_string()),
        };
        // What couldn't be put back is tried again when the engine starts.
        if back.is_ok() {
            let _ = before::forget(&folder);
        }
        Ok(back)
    })
    .await
    .unwrap_or_else(|p| Err(p.text))
}

/// What the program itself says. `check_agents` keeps the last answer of one that is silent.
pub async fn version_now(e: &Engine, agent: AgentKind) -> Option<String> {
    if e.fake {
        let text = std::fs::read_to_string(e.data.join("updated")).ok()?;
        return Some(text.trim().to_owned()).filter(|t| !t.is_empty());
    }
    agents::update::version(agent).await
}

/// Closes the programs of this agent that wait for the next message: Windows can't replace a program that runs. An error when
/// one of them works.
pub async fn free(e: &Arc<Engine>, agent: AgentKind) -> Result<(), Problem> {
    let name = agents::name(agent);
    let works = |title: &str| {
        Err(problem(
            &format!(
                "{name} still works on “{title}”. Stop it first, or wait until it's done. Nothing was updated."
            ),
            None,
        ))
    };
    let title = |id: &Id| e.hub.task(id).map(|t| t.title).unwrap_or_default();
    if let Some(title) = e.hub.works_with(agent) {
        return works(&title);
    }
    if let Some(task) = e.errands.with(agent).or_else(|| e.asides.with(agent)) {
        return works(&title(&task));
    }
    // The one for a task that the user is writing.
    e.spare.close().await;
    let open = e.hub.tasks_where(|t| t.agent == agent);
    let open: Vec<Id> = open.into_iter().map(|t| t.id).collect();
    let open: Vec<Id> = open.into_iter().filter(|id| e.has_worker(id)).collect();
    *lock(&e.updates.rests) = open.iter().map(|id| (id.clone(), None)).collect();
    for task in open {
        e.call(Call::TaskRest { task }, nobody());
    }
    let began = Instant::now();
    loop {
        let said = lock(&e.updates.rests).clone();
        if let Some((task, _)) = said.iter().find(|(_, s)| **s == Some(false)) {
            return works(&title(task));
        }
        // A worker that ended by itself in the meantime had no program anymore.
        let waits = said.iter().find(|(id, s)| s.is_none() && e.has_worker(id));
        let Some((task, _)) = waits else {
            return Ok(());
        };
        if began.elapsed() > CLOSES {
            return works(&title(task));
        }
        sleep(Duration::from_millis(50)).await;
    }
}
