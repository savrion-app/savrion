//! One agent that starts while the user types on New task, for exactly what is chosen there. A task that begins with the
//! very same start takes it over. Otherwise it's closed, and the task starts its own as if this wasn't there.

use crate::engine::{Engine, blocking};
use crate::hub::lock;
use crate::{files, task};
use agents::{In, Out, Session, Start};
use protocol::*;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::mpsc::unbounded_channel;
use tokio::time::{Instant, sleep_until, timeout};

/// An agent that no task took is closed after this.
const STAYS: Duration = Duration::from_secs(120);

#[derive(Default)]
pub struct Spare(Mutex<Kept>);

#[derive(Default)]
struct Kept {
    /// The choices it's for, and until when. None: there is none, and none is on its way.
    wish: Option<(Call, Instant)>,
    /// Goes up with every new wish, so that a start that is still on its way knows it's too late.
    number: u64,
    one: Option<One>,
}

struct One {
    kind: AgentKind,
    how: Start,
    session: Session,
}

impl Kept {
    fn end(&mut self) {
        self.wish = None;
        self.number += 1;
        if let Some(one) = self.one.take() {
            end(one.session);
        }
    }
}

/// Closes it like a task does: it may leave by itself, and is ended when it doesn't.
fn end(mut session: Session) {
    let _ = session.tx.send(In::Close);
    tokio::spawn(async move {
        let gone =
            async { while !matches!(session.rx.recv().await, None | Some(Out::Gone { .. })) {} };
        let _ = timeout(Duration::from_secs(10), gone).await;
    });
}

/// The user types on New task with these choices.
pub fn warm(e: &Arc<Engine>, call: Call) {
    let stays = std::env::var("SAVRION_FAKE_SPARE").ok();
    let stays = stays.filter(|_| e.fake).and_then(|ms| ms.parse().ok());
    let until = Instant::now() + stays.map_or(STAYS, Duration::from_millis);
    let number = {
        let mut kept = lock(&e.spare.0);
        if let Some((was, at)) = &mut kept.wish
            && *was == call
        {
            *at = until;
            return;
        }
        kept.end();
        if !may(e, &call) {
            return;
        }
        kept.wish = Some((call.clone(), until));
        kept.number
    };
    let e = e.clone();
    tokio::spawn(async move {
        let (engine, kind) = (e.clone(), e.plays(agent_of(&call)));
        let started = match blocking(move || how(&engine, call)).await {
            Ok(how) => agents::start(kind, how.clone()).await.map(|s| (how, s)),
            Err(p) => Err(p),
        };
        {
            let mut kept = lock(&e.spare.0);
            match started {
                Ok((_, session)) if kept.number != number => return end(session),
                Ok((how, session)) => kept.one = Some(One { kind, how, session }),
                // Nobody asked for it. The wish stays, so that it isn't tried with every letter.
                Err(_) => {}
            }
        }
        loop {
            let at = {
                let mut kept = lock(&e.spare.0);
                match &kept.wish {
                    Some((_, at)) if kept.number == number && *at > Instant::now() => *at,
                    Some(_) if kept.number == number => return kept.end(),
                    _ => return,
                }
            };
            sleep_until(at).await;
        }
    });
}

fn agent_of(call: &Call) -> AgentKind {
    match call {
        Call::AgentWarm { agent, .. } => *agent,
        _ => AgentKind::Fake,
    }
}

fn may(e: &Engine, call: &Call) -> bool {
    let Call::AgentWarm {
        project,
        agent,
        account,
        works,
        ..
    } = call
    else {
        return false;
    };
    // Only there its place is known before the task is.
    *works == WorksIn::Folder
        && e.hub.has_project(project)
        && (*agent != AgentKind::Fake || e.fake)
        && task::ahead::ready(e, *agent, account)
}

/// Exactly what the task will start with: see `start_agent` in `task.rs`. When that knows more, they differ, and then this
/// one isn't used.
fn how(e: &Engine, call: Call) -> Result<Start, Problem> {
    let gone = || crate::problem("This project is gone.", None);
    let Call::AgentWarm {
        project,
        agent,
        account,
        model,
        effort,
        setting,
        ..
    } = call
    else {
        return Err(gone());
    };
    let cwd = PathBuf::from(e.hub.project(&project).ok_or_else(gone)?.folder);
    computer::keep_out(&cwd);
    let mut how = Start {
        real: e.git.programs_allowed(&cwd),
        cwd,
        setting,
        model,
        effort,
        resume: None,
        fork: false,
        at: None,
        said: vec![],
        env: task::copies_env(),
        plugs: Default::default(),
        money: false,
    };
    let account = e.accounts.find(agent, &account)?;
    if let Some(one) = &account {
        how.env.extend(agents::account_env(one.agent, &one.folder));
    }
    let other = account.map(|o| o.other());
    how.plugs = e
        .plugins
        .for_start(agent, &project, &how.cwd, other.as_ref(), &mut how.env)?;
    how.plugs.page = (cfg!(windows) || e.fake).then(|| files::pages(&e.data));
    Ok(how)
}

impl Spare {
    /// The one for a task that starts now, if it's there, alive and exactly the same. Whatever is there otherwise ends.
    pub fn take(&self, kind: AgentKind, how: &Start) -> Option<Session> {
        // A chat that goes on has nothing to do with it.
        if how.resume.is_some() {
            return None;
        }
        let one = {
            let mut kept = lock(&self.0);
            let one = kept.one.take();
            kept.end();
            one?
        };
        if one.kind != kind || one.how != *how {
            end(one.session);
            return None;
        }
        let Session { tx, mut rx } = one.session;
        let (out, all) = unbounded_channel();
        // What it said until now. One that ended is no use.
        while let Ok(said) = rx.try_recv() {
            if matches!(said, Out::Gone { .. }) {
                return None;
            }
            let _ = out.send(said);
        }
        tokio::spawn(async move {
            loop {
                tokio::select! {
                    said = rx.recv() => match said {
                        Some(said) => if out.send(said).is_err() { return },
                        None => return,
                    },
                    _ = out.closed() => return,
                }
            }
        });
        Some(Session { tx, rx: all })
    }
}
