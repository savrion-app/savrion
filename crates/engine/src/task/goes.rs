//! A limit of the agent's company stopped the task: it goes on by itself when that starts again, if the user switched that
//! on. And the text for another agent, to read and change before the task moves.

use super::*;

/// The company's clock isn't ours, so a moment later.
const LATER: u64 = 20_000;

impl Worker {
    pub(super) fn set_goes_on(&mut self, on: bool) -> Result<Reply, Problem> {
        self.task.goes_on = on.then(GoesOn::default);
        if on && self.at_limit() {
            let at = self.limit_ends();
            if at.is_none() {
                self.task.goes_on = None;
                let text = "Savrion doesn't know when this limit starts again, so it can't go on by itself.";
                return Err(problem(text, None));
            }
            self.task.goes_on = Some(GoesOn { at });
        }
        self.publish()?;
        Ok(Reply::Task {
            task: self.task.clone(),
        })
    }

    pub(super) fn at_limit(&self) -> bool {
        let full = self
            .task
            .problem
            .as_ref()
            .is_some_and(|p| p.kind == ProblemKind::PlanLimit);
        self.task.state == TaskState::Failed && full
    }

    /// When the limit that stopped it starts again. With more than one that is used up, the last of them.
    fn limit_ends(&self) -> Option<String> {
        let now = time::millis(&time::now())?;
        let ends = |limits: &[Limit]| {
            let full = limits
                .iter()
                .filter(|l| l.used >= 100.0)
                .filter_map(|l| l.resets.clone());
            full.filter(|r| time::millis(r) > Some(now))
                .max_by_key(|r| time::millis(r))
        };
        // The chat tells the limits of exactly this account.
        let (events, _) = self.e.store.read(&self.task.chat, None, 200).ok()?;
        let told = events.iter().rev().find_map(|e| match &e.body {
            Body::PlanLimit { limits } => Some(limits),
            _ => None,
        });
        told.and_then(|l| ends(l)).or_else(|| {
            let all = self.e.hub.agents();
            let own = all
                .iter()
                .find(|a| a.kind == self.task.agent && self.task.account.is_empty())?;
            ends(&own.limits)
        })
    }

    /// The turn failed, and the task says so already.
    pub(super) fn stopped_by_limit(&mut self, p: &Problem) {
        if p.kind != ProblemKind::PlanLimit || self.task.goes_on.is_none() || self.moving.is_some()
        {
            return;
        }
        let at = self.limit_ends();
        if at.is_none() {
            let text = "Savrion doesn't know when this limit starts again, so this task doesn't go on by itself.";
            self.add(None, Body::Note { text: text.into() });
        }
        self.task.goes_on = Some(GoesOn { at });
        let _ = self.publish();
    }

    /// When it goes on by itself.
    pub(super) fn goes_on_at(&self) -> Option<Instant> {
        let at = time::millis(self.task.goes_on.as_ref()?.at.as_deref()?)?
            + if self.e.fake { 0 } else { LATER };
        let now = time::millis(&time::now())?;
        // Nothing else may be going on, or it would be asked for again and again.
        self.job
            .is_none()
            .then(|| Instant::now() + Duration::from_millis(at.saturating_sub(now)))
    }

    pub(super) fn goes_on_now(&mut self) {
        self.task.goes_on = Some(GoesOn::default());
        // The user did something else with it in the meantime.
        if !self.at_limit() || self.task.deleted.is_some() || self.task.put.archived.is_some() {
            let _ = self.publish();
            return;
        }
        self.add(None, Body::WentOn {});
        let _ = self.go_on();
    }

    /// A saved reset started these limits again before their time. What waited for that goes on now, as the user set it.
    pub(super) fn lifted(&mut self, limits: &[String]) {
        let now = time::now();
        if self.at_limit() && self.task.goes_on.is_some() {
            // Already past, so it goes at once, or when what runs now is over.
            let at = Some(time::ago(LATER));
            self.task.goes_on = Some(GoesOn { at });
        }
        for q in &mut self.task.queue {
            if q.limit.as_ref().is_some_and(|l| limits.contains(l)) {
                (q.until, q.limit) = (Some(now.clone()), None);
            }
        }
        let _ = self.publish();
    }

    /// A restart of Savrion cut its turn off, and the user wants that it goes on by itself: see again.rs.
    pub(super) fn goes_again(&mut self) -> Result<Reply, Problem> {
        // Someone was faster, such as the user with Continue.
        if self.task.state != TaskState::Stopped || !self.cut_off || self.extra.session.is_none() {
            return Ok(Reply::Done);
        }
        let text = "It goes on by itself after the restart.".into();
        self.add(None, Body::Note { text });
        self.go_on()
    }

    /// What another agent would be told now.
    pub(super) fn draft_handover(&self, to: Asker) {
        let (e, task, extra, ground) = (
            self.e.clone(),
            self.task.clone(),
            self.extra.clone(),
            self.ground(),
        );
        let stopped = busy(self.task.state) || self.at_limit();
        let work = move || {
            let (text, _) = handover_of(&e, &task, &extra, &ground, stopped)?;
            Ok(Reply::Text { text })
        };
        tokio::spawn(async move { to.reply(blocking(work).await) });
    }
}

/// The message for the new agent, without the place of the notes, and the notes.
pub(super) fn handover_of(
    e: &Engine,
    task: &Task,
    extra: &Extra,
    ground: &crate::ground::Ground,
    stopped: bool,
) -> Result<(String, String), Problem> {
    let (events, _) = e.store.read(&task.chat, None, u32::MAX).map_err(disk)?;
    let files = match extra.start.is_empty() {
        true => vec![],
        false => ground
            .files(e, &task.id, &extra.start)
            .map(|seen| seen.files)
            .unwrap_or_default(),
    };
    Ok(crate::handover::write(
        &events, &files, task.lines, task.agent, stopped,
    ))
}
