//! Starts the agent of a chat as soon as the user begins to type there, so that it's ready at Send. No message goes, so it
//! uses nothing of the plan. When nothing is sent it's closed like any other agent with nothing to do.

use super::Worker;
use crate::engine::Engine;
use crate::hub::lock;
use protocol::*;
use std::path::Path;
use tokio::time::Instant;

/// Whether an agent may start in this chat before there is a message. Only one that would simply go on: everything that
/// waits, has a problem or first needs something else begins with the message, as always.
pub(crate) fn may(e: &Engine, id: &Id) -> bool {
    let Some(t) = e.hub.task(id) else {
        return false;
    };
    let old = lock(&e.extras).get(id).is_none_or(|x| x.is_old());
    let rests = matches!(
        t.state,
        TaskState::Ready | TaskState::Answered | TaskState::Done | TaskState::Stopped
    );
    rests
        && !old
        && t.deleted.is_none()
        && t.put.archived.is_none()
        && t.put.later.is_none()
        && t.queue.is_empty()
        && t.question.is_none()
        && t.problem.is_none()
        && t.merge.is_none()
        && t.moving.is_none()
        && t.solve.is_none()
        && t.capped.is_none()
        // On another computer it can ask for a password, and through OpenRouter it first needs a key of its own.
        && t.spot.is_none()
        && !t.model.as_deref().is_some_and(crate::connect::through)
        && t.setup.as_ref().is_none_or(|s| s.ask.is_none() && !s.waits)
        && ready(e, t.agent, &t.account)
}

/// Whether an agent with this account may start before there is a message.
pub(crate) fn ready(e: &Engine, agent: AgentKind, account: &Id) -> bool {
    // Agents of others can open a browser or ask for something when they start.
    let known = matches!(
        agent,
        AgentKind::Claude | AgentKind::Codex | AgentKind::Fake
    );
    known
        && e.updates.any().is_none()
        && !e.caps.in_money(agent)
        && signed_in(e, agent, account)
        && !tight(e)
}

/// `SAVRION_FAKE_TIGHT`: a file that says little memory is free, as long as it's there. Other tests don't look at the memory
/// of the computer that they run on.
fn tight(e: &Engine) -> bool {
    match e.fake {
        true => std::env::var_os("SAVRION_FAKE_TIGHT").is_some_and(|f| Path::new(&f).exists()),
        false => crate::load::tight(),
    }
}

/// False: it's known that this account isn't signed in, or that the agent isn't there.
fn signed_in(e: &Engine, agent: AgentKind, account: &Id) -> bool {
    let agents = e.hub.agents();
    let Some(info) = agents.iter().find(|a| a.kind == agent) else {
        return false;
    };
    let one = info.accounts.iter().find(|a| a.id == *account);
    let of = match account.is_empty() {
        true => info.signed_in,
        false => one.map_or(Some(false), |a| a.signed_in),
    };
    info.version.is_some() && of != Some(false)
}

impl Worker {
    /// The user types in this chat.
    pub(super) fn warm(&mut self) {
        if !may(&self.e, &self.task.id) || self.turn || !self.sent.is_empty() {
            return;
        }
        if self.agent.is_some() {
            // They may still be typing when it would be closed.
            self.quiet = Instant::now();
            return;
        }
        let busy = self.job.is_some()
            || self.own_runs()
            || self.checking
            || self.stopping.is_some()
            || self.nudge.is_some()
            || self.reopened.is_some()
            || self.undoing.is_some()
            || self.backing.is_some()
            || self.merge.is_some()
            // Its own program has the chat now.
            || self.terminal.is_some()
            || !self.later.is_empty();
        let x = &self.extra;
        // Without a chat of its own, or with something to do first, it starts in another way than it would now.
        let other = x.session.is_none()
            || x.start.is_empty()
            || x.merged
            || x.cut.is_some()
            || x.handover.is_some()
            || x.pending_handoff.is_some()
            || x.going.is_some()
            || x.interrupted_chat.is_some()
            || !x.removing.is_empty();
        if busy || other || self.no_ahead {
            return;
        }
        self.ahead = true;
        self.start_agent();
    }

    /// A message came while the agent was starting for it.
    pub(super) fn ahead_is_needed(&mut self) {
        if self.ahead
            && !crate::hub::busy(self.task.state)
            && self.task.queue.iter().any(|q| self.can_go(q))
        {
            self.state(TaskState::Starting, None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::worker;
    use super::*;

    #[tokio::test]
    async fn only_a_chat_that_would_simply_go_on_may_start_ahead() {
        let tmp = tempfile::tempdir().unwrap();
        let (w, _orders, _says) = worker(tmp.path());
        let (e, id) = (w.e.clone(), w.task.id.clone());
        lock(&e.extras).insert(id.clone(), w.extra.clone());
        let mut info = e.hub.agents();
        if !info.iter().any(|a| a.kind == AgentKind::Fake) {
            let mut one = agents::unasked(AgentKind::OpenCode, None, true);
            (one.kind, one.version) = (AgentKind::Fake, Some("1".into()));
            info.push(one);
        }
        let is = |signed_in, version: Option<&str>| {
            let mut info = info.clone();
            for a in &mut info {
                (a.signed_in, a.version) = (signed_in, version.map(String::from));
            }
            e.hub.change(Change::Agents { agents: info });
        };
        is(Some(true), Some("1"));
        assert!(may(&e, &id));
        is(Some(false), Some("1"));
        assert!(!may(&e, &id), "signed out");
        is(None, None);
        assert!(!may(&e, &id), "not there");
        is(None, Some("1"));
        assert!(may(&e, &id), "nobody knows if it's signed in");

        type Edit = fn(&mut Task);
        let changes: [(&str, Edit); 8] = [
            ("is on another computer", |t| {
                t.spot = Some(Spot {
                    on: "one".into(),
                    kind: SpotKind::Wsl,
                    name: "Ubuntu".into(),
                    folder: "/home/me".into(),
                })
            }),
            ("goes through OpenRouter", |t| {
                t.model = Some(format!("{}some/model", agents::PREFIX))
            }),
            ("works", |t| t.state = TaskState::Working),
            ("asks", |t| t.state = TaskState::Question),
            ("failed", |t| t.state = TaskState::Failed),
            ("merged", |t| t.state = TaskState::Merged),
            ("has a problem", |t| {
                t.problem = Some(crate::problem("No.", None))
            }),
            ("of someone else", |t| t.agent = AgentKind::OpenCode),
        ];
        for (why, change) in changes {
            let mut t = w.task.clone();
            change(&mut t);
            e.hub.update_task(t);
            assert!(!may(&e, &id), "{why}");
        }
        assert!(!may(&e, &"other".into()));
    }

    #[tokio::test]
    async fn a_change_during_the_start_never_leaves_an_agent_with_the_old_choice() {
        for changed in [false, true] {
            let tmp = tempfile::tempdir().unwrap();
            let (mut w, mut orders, _says) = worker(tmp.path());
            let agent = w.agent.take().unwrap();
            (w.ahead, w.as_chosen) = (true, w.chosen());
            if changed {
                w.change_setting(Some(Setting::PlanFirst), None, None);
            }
            w.done(super::super::Done::Started(Ok(agent)));
            assert_eq!(w.agent.is_none(), changed);
            let closed = orders.try_recv().is_ok_and(|o| o == agents::In::Close);
            assert_eq!(closed, changed);
        }
    }
}
