//! The subagents of the task: what each does, stopping one, and those that go on after the agent's answer.

use super::*;
use crate::subagents::Subagents;

/// The agent itself goes on when its last subagent is done. If it doesn't within this time, the task is done.
const SETTLE: Duration = Duration::from_millis(1500);

pub(super) fn is_about(helper: &Option<Id>, body: &Body) -> bool {
    use Body::{HelperDone, HelperInfo, HelperStarted};
    helper.is_some()
        || matches!(
            body,
            HelperStarted { .. } | HelperInfo { .. } | HelperDone { .. }
        )
}

impl Worker {
    pub(super) fn subagents_work(&self) -> bool {
        self.task.subagents > 0
    }

    /// A subagent does something after the agent's own turn. That begins no new turn.
    pub(super) fn goes_on_alone(&self, helper: &Option<Id>, body: Option<&Body>) -> bool {
        let about = body.map_or(helper.is_some(), |b| is_about(helper, b));
        about && !self.turn && self.stopping.is_none()
    }

    /// Keeps the list up to date with a line that was just saved, and shows what changed.
    pub(super) fn subagent_heard(&mut self, e: &Event) {
        let closes = matches!(
            e.body,
            Body::Answered { .. } | Body::Expired { .. } | Body::Reopened { .. }
        );
        if !is_about(&e.helper, &e.body) && !(closes && self.subagents.is_some()) {
            return;
        }
        let one = match &mut self.subagents {
            Some(all) => all.add(e, self.task.agent, self.e.fake).cloned(),
            // The first one since this worker began. Those from before are in the chat, with this line as the last.
            none => {
                let all =
                    Subagents::read(&self.e.store, &self.task.chat, self.task.agent, self.e.fake)
                        .unwrap_or_default();
                none.insert(all).changed_by(e.seq).cloned()
            }
        };
        let (Some(one), Some(all)) = (one, &self.subagents) else {
            return;
        };
        self.task.subagents = all.working().count() as u32;
        self.e.hub.change(Change::Subagent {
            task: self.task.id.clone(),
            subagent: one,
        });
    }

    /// After a line of a subagent was saved: the task works as long as one does.
    pub(super) fn subagents_moved(&mut self) {
        if self.turn || self.stopping.is_some() {
            let _ = self.publish();
        } else if self.subagents_work() {
            self.settles = None;
            if matches!(self.task.state, TaskState::Working | TaskState::Question) {
                let _ = self.publish();
            } else {
                self.going_on();
            }
        } else {
            let _ = self.publish();
            self.settles = Some(Instant::now() + SETTLE);
        }
    }

    pub(super) fn asking_subagent(&self) -> Option<AskedBy> {
        let question = &self.task.question.as_ref()?.id;
        let mut working = self.subagents.iter().flat_map(Subagents::working);
        let one = working.find(|s| s.asks.as_ref() == Some(question))?;
        let (helper, title) = (one.id.clone(), one.title.clone());
        Some(AskedBy { helper, title })
    }

    /// The last subagent is done, and the agent didn't go on.
    pub(super) fn settle(&mut self) {
        self.settles = None;
        if self.settled() {
            self.turn_over();
            self.steps_over();
            self.running.clear();
            self.quiet = Instant::now();
            self.count(None);
        }
    }

    /// Nothing works anymore, but the task still says so.
    pub(super) fn settled(&self) -> bool {
        let waits = self.task.queue.iter().any(|q| self.can_go(q));
        self.task.state == TaskState::Working
            && !self.turn
            && !self.subagents_work()
            && self.sent.is_empty()
            && !waits
    }

    /// The agent was ended, and its subagents with it.
    pub(super) fn subagents_over(&mut self) {
        if !self.subagents_work() {
            return;
        }
        let all = self.subagents.iter().flat_map(Subagents::working);
        let ids: Vec<Id> = all.map(|s| s.id.clone()).collect();
        for id in ids {
            // First this: saving can fail, and that comes here again.
            self.task.subagents = 0;
            let ended = Body::HelperDone {
                id,
                ok: false,
                end: Some(HelperEnd::Stopped),
                why: None,
            };
            if !self.add(None, ended) {
                return;
            }
        }
        self.settles = (!self.turn).then(Instant::now);
    }

    pub(super) fn stop_subagent(&mut self, id: Id) -> Result<Reply, Problem> {
        let mut working = self.subagents.iter().flat_map(Subagents::working);
        match working.find(|s| s.id == id) {
            // It was faster.
            None => return Ok(Reply::Done),
            Some(s) if !s.can_stop => {
                return Err(problem(
                    "This agent can't stop one subagent. Stop the agent instead.",
                    None,
                ));
            }
            Some(_) => {}
        }
        self.tell(In::StopHelper { helper: id });
        Ok(Reply::Done)
    }
}
