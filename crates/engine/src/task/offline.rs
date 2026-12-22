//! A message that would start an agent without internet waits, and goes by itself once there is. `net.rs` says when that is.
//! The mark is saved with the message (`Queued::offline`), and it's gone before the agent gets the message, so a crash
//! can't send it twice.

use super::*;
use crate::net;

/// How long "there is internet" counts, so that the start of an agent doesn't ask at every step.
const FRESH: Duration = Duration::from_secs(10);

#[derive(Default)]
pub(super) struct Line {
    /// When there was internet for the last time, as far as this task asked.
    online: Option<Instant>,
    /// The next look, while something waits for it.
    next: Option<Instant>,
    looks: u32,
    asking: Option<JoinHandle<bool>>,
}

/// Waits for an answer about the internet. Never ends when nobody asked.
pub(super) async fn hear(line: &mut Line) -> bool {
    let online = match &mut line.asking {
        // Nobody knows. Then the agent finds out, as before.
        Some(job) => job.await.unwrap_or(true),
        None => std::future::pending().await,
    };
    line.asking = None;
    online
}

fn marked(q: &Queued) -> bool {
    q.offline == Some(true)
}

impl Worker {
    /// It can go when there is internet.
    fn would_go(&self, q: &Queued) -> bool {
        q.schedule.is_none()
            && self.auto.contains(&q.id)
            && !self.sent.contains(&q.id)
            && !self.extra.removing.contains(&q.id)
            && !held_back(q)
    }

    /// This one waits for the internet, and there is none.
    pub(super) fn no_net_for(&self, q: &Queued) -> bool {
        marked(q) && self.net.online.is_none_or(|at| at.elapsed() > FRESH)
    }

    /// A message that starts something waits here. A turn that goes on gets its messages as always: the agent tries again by
    /// itself, and "stop that" may not wait. True: nothing can start now, because Savrion still looks.
    pub(super) fn waits_for_net(&mut self) -> bool {
        let starts = !self.turn && self.sent.is_empty() && self.nudge.is_none();
        let new = |w: &Self| {
            w.task
                .queue
                .iter()
                .any(|q| q.offline.is_none() && w.would_go(q))
        };
        let old = self
            .task
            .queue
            .iter()
            .any(|q| marked(q) && self.would_go(q));
        let new = starts && new(self);
        if !new && !old {
            (self.net.next, self.net.looks) = (None, 0);
            return false;
        }
        let now = Instant::now();
        if self.net.online.is_some_and(|at| at.elapsed() <= FRESH) {
            return false;
        }
        if self.net.asking.is_some() {
            return new;
        }
        // It was looked at a moment ago, so another message joins the ones that wait.
        if self.net.next.is_some_and(|at| at > now) {
            self.no_net(new);
            return false;
        }
        let Some(need) = net::needs(&self.e, &self.task) else {
            self.net.online = Some(now);
            return false;
        };
        match net::known(&self.e) {
            Some(online) => {
                self.net_said(online);
                false
            }
            None => {
                let deep = self.net.looks.is_multiple_of(net::DEEP);
                self.net.asking = Some(tokio::spawn(net::there(need, deep)));
                new
            }
        }
    }

    /// The answer. `next` goes on from here.
    pub(super) fn net_said(&mut self, online: bool) {
        if online {
            self.net = Line {
                online: Some(Instant::now()),
                ..Line::default()
            };
            return;
        }
        let every = if self.e.fake {
            net::EVERY / 30
        } else {
            net::EVERY
        };
        self.net.online = None;
        self.net.next = Some(Instant::now() + every);
        self.net.looks += 1;
        let starts = !self.turn && self.sent.is_empty() && self.nudge.is_none();
        self.no_net(starts);
    }

    fn no_net(&mut self, starts: bool) {
        let new: Vec<Id> = self
            .task
            .queue
            .iter()
            .filter(|q| starts && q.offline.is_none() && self.would_go(q))
            .map(|q| q.id.clone())
            .collect();
        if new.is_empty() {
            return;
        }
        for q in self.task.queue.iter_mut().filter(|q| new.contains(&q.id)) {
            q.offline = Some(true);
        }
        // It was about to start. Nothing of it did.
        if self.task.state == TaskState::Starting {
            self.state(self.ended(self.task.lines), None);
            if self.extra.turn > 0 {
                return;
            }
            // Never begun, as `unanswered` in the window and the automations tell it.
            self.task.since = self.task.created.clone();
        }
        let _ = self.publish();
    }

    /// When to look again.
    pub(super) fn net_at(&self) -> Option<Instant> {
        let still = self.task.deleted.is_none() && self.task.put.archived.is_none();
        self.net.next.filter(|_| still && self.net.asking.is_none())
    }

    /// That moment is there. Checks, a Git job or an open terminal can hold `next` up for minutes, and a moment that stayed in
    /// the past would come again and again until then.
    pub(super) fn net_looks(&mut self) {
        self.net.next = None;
    }

    /// The user doesn't want to wait. It goes as it was sent.
    pub(super) fn send_anyway(&mut self, id: &Id) {
        if let Some(q) = self
            .task
            .queue
            .iter_mut()
            .find(|q| q.id == *id && marked(q))
        {
            q.offline = Some(false);
            self.auto.insert(id.clone());
        }
    }

    /// A message that is sent to an agent with nothing to do, while there surely is no internet. So it waits from the first
    /// moment that it's saved.
    pub(super) fn waits_at_once(&self, q: &Queued) -> bool {
        !busy(self.task.state)
            && self.task.state != TaskState::Question
            && !held_back(q)
            && net::needs(&self.e, &self.task).is_some_and(|n| net::surely_none(&self.e, &n))
    }

    /// Newer than what the last look said. That counts for a while, and the message would go after all.
    pub(super) fn net_is_gone(&mut self) {
        self.net.online = None;
    }

    /// The agent had no internet either. What waits for that goes on waiting, and so do the messages that were sent
    /// meanwhile and that the agent didn't get. They don't come back to the box.
    pub(super) fn keeps_waiting(&mut self, p: &Problem) -> Vec<Id> {
        if p.kind != ProblemKind::Offline {
            return vec![];
        }
        self.net.online = None;
        let none =
            || net::needs(&self.e, &self.task).is_some_and(|n| net::surely_none(&self.e, &n));
        let behind = self.task.queue.iter().any(|q| self.would_go(q)) && none();
        let waits = |q: &&Queued| marked(q) || behind && self.would_go(q);
        let waits = self.task.queue.iter().filter(waits);
        waits.map(|q| q.id.clone()).collect()
    }

    /// After `hold`, which took all moments away.
    pub(super) fn goes_on_waiting(&mut self, ids: Vec<Id>) {
        for q in self.task.queue.iter_mut().filter(|q| ids.contains(&q.id)) {
            q.offline = Some(true);
        }
        self.held.retain(|h| !ids.contains(h));
        self.auto.extend(ids);
    }
}
