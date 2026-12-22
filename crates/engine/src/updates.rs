//! Updates an agent from the window: only after a click on the command itself, and never while that agent works. A message
//! that comes meanwhile waits, and starts the new program.

use crate::engine::{Asker, Engine, nobody};
use crate::hub::lock;
use crate::{problem, terms};
use agents::run::Ended;
use protocol::*;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::{Notify, watch};
use tokio::time::sleep;

/// This long the programs of quiet chats have to close.
const CLOSES: Duration = Duration::from_secs(20);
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
struct Running(Arc<Engine>);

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

    fn begin(e: &Arc<Engine>, agent: AgentKind) -> Result<Running, Problem> {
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
    let stop = lock(&e.updates.stop).clone();
    let ran = agents::update::run(&e.data, command, &stop).await;
    drop(running);
    let agents = e.check_agents().await;
    let ended = match (&ran.ended, ran.code) {
        (Some(Ended::Stopped), _) => Some("You stopped it.".into()),
        (Some(Ended::NotStarted(why)), _) => Some(format!("It couldn’t start: {why}")),
        (Some(Ended::TooLong), _) => Some("It took too long.".into()),
        (None, Some(0)) => None,
        (None, Some(code)) => Some(format!("It ended with code {code}.")),
        (None, None) => Some("It ended halfway.".into()),
    };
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

/// Closes the programs of this agent that wait for the next message: Windows can't replace a program that runs. An error when
/// one of them works.
async fn free(e: &Arc<Engine>, agent: AgentKind) -> Result<(), Problem> {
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
