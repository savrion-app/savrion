//! The task list and chat are separate append-only files. Keep the old route
//! in the list until the chat records the move. No messages leave in between.
use super::*;
use store::PendingHandoff;

pub(super) fn unresolved() -> Problem {
    problem(
        "Savrion couldn't check which agent received this task. Restart Savrion before continuing.",
        None,
    )
}

fn apply(t: &mut Task, x: &mut Extra, route: PendingHandoff, handover: String) {
    t.agent = route.agent;
    t.account = route.account;
    t.model = route.model;
    t.effort = route.effort;
    t.subagent_model = None;
    t.moving = None;
    (x.session, x.cut, x.at) = (None, None, None);
    x.handover = Some((handover, route.file));
}

fn committed(t: &Task, route: &PendingHandoff, event: &Event) -> Option<String> {
    match &event.body {
        Body::Moved {
            from,
            to,
            model,
            account,
            handover,
            ..
        } if event.seq == route.seq
            && event.task == t.id
            && event.chat == t.chat
            && *from == t.agent
            && *to == route.agent
            && model == &route.model
            && match account {
                Some(pair) => pair.from.id == t.account && pair.to.id == route.account,
                None => t.account.is_empty() && route.account.is_empty(),
            } =>
        {
            Some(handover.clone())
        }
        _ => None,
    }
}

impl Worker {
    pub(super) fn save_handoff(
        &mut self,
        route: PendingHandoff,
        line: Body,
    ) -> Result<(), Problem> {
        let mut staged = self.extra.clone();
        staged.pending_handoff = Some(Box::new(route.clone()));
        let store = &self.e.store;
        let t = &self.task;
        let saved = store
            .put_task(t, &staged)
            .and_then(|()| store.append(&t.id, &t.chat, staged.turn, None, line));
        let event = saved.map_err(|e| {
            let p = disk(e);
            self.disk_broke(p.clone());
            p
        })?;
        self.finish_handoff(route, event)
    }

    pub(super) fn finish_handoff(
        &mut self,
        route: PendingHandoff,
        event: Event,
    ) -> Result<(), Problem> {
        let handover = committed(&self.task, &route, &event);
        self.task.seq = event.seq;
        self.e.hub.change(Change::Event { event });
        let Some(handover) = handover else {
            let p = problem(
                "Savrion couldn't save the handoff. The original agent is still selected.",
                None,
            );
            self.disk_broke(p.clone());
            return Err(p);
        };
        self.past.clear();
        apply(&mut self.task, &mut self.extra, route, handover);
        self.e.house.forgot(&self.task);
        // From here a failed list write must not switch back. Recovery reads
        // the committed move, and disk_broke holds messages for the user.
        self.publish().map_err(|mut p| {
            let name = crate::handover::name(self.task.agent);
            p.text = format!("The task moved to {name}, but Savrion couldn't save the task list. Check the disk before continuing.");
            p
        })
    }
}

/// A crash can leave only the staged list, or both the stage and the move.
/// Never resume delivery automatically across this boundary.
pub(crate) fn recover(e: &Engine, t: &mut Task, x: &mut Extra) {
    let Some(route) = x.pending_handoff.take() else {
        return;
    };
    t.moving = None;
    if let Some(g) = &mut t.goes_on {
        g.at = None;
    }
    for q in &mut t.queue {
        (q.until, q.limit, q.offline) = (None, None, None);
    }
    t.state = TaskState::Stopped;
    t.problem = None;
    let before = Some(route.seq.saturating_add(1));
    let Ok((events, _)) = e.store.read(&t.chat, before, 1) else {
        x.pending_handoff = Some(route);
        t.state = TaskState::Failed;
        t.problem = Some(unresolved());
        return;
    };
    if let Some(event) = events.last().filter(|event| event.seq == route.seq) {
        match committed(t, &route, event) {
            Some(handover) => apply(t, x, *route, handover),
            // A move line that doesn't match the stage: can't tell what happened.
            None if matches!(event.body, Body::Moved { .. }) => {
                x.pending_handoff = Some(route);
                t.state = TaskState::Failed;
                t.problem = Some(unresolved());
                return;
            }
            // Another line took the move's place, so the move was never saved.
            // Keeping the stage would refuse this task after every restart.
            None => {
                let name = crate::handover::name(t.agent);
                t.problem = Some(problem(
                    &format!("The handoff didn't finish. {name} is still selected for this task."),
                    None,
                ));
            }
        }
    }
    // A failed cleanup still leaves the stage for the next restart.
    let _ = e.store.put_task(t, x);
}
