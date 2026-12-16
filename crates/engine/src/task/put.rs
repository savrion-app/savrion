//! Pin, Archive and Put away until. See `protocol::Put`.

use super::*;

impl Worker {
    /// Keeps where the task stands now.
    fn stands(&mut self) -> Result<Reply, Problem> {
        self.publish()?;
        crate::later::CHANGED.notify_one();
        Ok(Reply::Task {
            task: self.task.clone(),
        })
    }

    pub(super) fn pin(&mut self, pinned: bool) -> Result<Reply, Problem> {
        self.task.put.pinned = pinned;
        self.stands()
    }

    pub(super) fn archive(&mut self, archived: bool) -> Result<Reply, Problem> {
        if !archived {
            self.task.put.archived = None;
            return self.stands();
        }
        if self.task.put.archived.is_some() {
            return self.stands();
        }
        if self.task.state == TaskState::Merging {
            let text = "This task is being merged. Press Undo first, or wait until it's done.";
            return Err(problem(text, None));
        }
        // Nothing of it runs anymore, as after Delete. Only its code and its chat stay as they are.
        self.close();
        self.end_programs();
        self.hold();
        self.drop_checks();
        self.drop_setup();
        self.e.terms.close_task(&self.e, &self.task.id);
        (self.nudge, self.stopping, self.undoing, self.backing) = (None, None, None, None);
        (self.only_plan, self.task.moving) = (false, None);
        self.cut_turn();
        self.give_back();
        if busy(self.task.state) {
            self.state(TaskState::Stopped, None);
        }
        (self.task.put.archived, self.task.put.later) = (Some(time::now()), None);
        self.stands()
    }

    pub(super) fn put_away(&mut self, later: Option<LaterUntil>) -> Result<Reply, Problem> {
        let Some(l) = later else {
            self.task.put.later = None;
            return self.stands();
        };
        if l.ci && self.task.github.as_ref().is_none_or(|g| g.pull.is_none()) {
            return Err(problem(
                "This task has no pull request, so there is no CI to wait for.",
                None,
            ));
        }
        let until = self.moment(l.until, l.limit.as_deref())?;
        if until.as_deref().and_then(time::millis) <= time::millis(&time::now()) && until.is_some()
        {
            return Err(problem("That moment has already passed.", until));
        }
        self.task.put.later = Some(Later {
            at: time::now(),
            until,
            limit: l.limit,
            ci: l.ci,
        });
        self.task.put.archived = None;
        self.end_programs();
        self.stands()
    }

    /// Something happened that the user has to know about, so it's no longer out of the way.
    pub(super) fn comes_back(&mut self, state: TaskState) {
        let matters = matches!(state, TaskState::Question | TaskState::Failed);
        if matters && self.task.state != state {
            self.task.put.later = None;
        }
    }

    /// What its own program knew of a chat that was brought over is gone. So a new one begins, with everything that was
    /// said in front of the next message.
    pub(super) fn begins_again(&mut self) {
        let name = crate::bring::name_of(self.task.agent);
        (self.extra.session, self.extra.at) = (None, None);
        let text = format!(
            "{name} can't go on with this chat anymore. So a new one began, and it got everything that was said here."
        );
        if !self.add(None, Body::Note { text }) {
            return;
        }
        let events = self.e.store.read(&self.task.chat, None, u32::MAX);
        let (chat, all) = crate::lost::words(&events.map(|(e, _)| e).unwrap_or_default());
        let mut words = format!("{}{chat}", crate::lost::BEGINS);
        let mut whole = PathBuf::new();
        if let Some(all) = all {
            let file = files::keep_for(&self.e.data, &self.task.id, "whole chat.md", &all).ok();
            words += &crate::lost::pointer(file.as_deref());
            whole = file.unwrap_or_default();
        }
        if self.task.queue.iter().any(|q| self.can_go(q)) {
            self.extra.handover = Some((words + "\n", whole));
        } else {
            self.nudge = Some((words, When::AfterStep));
        }
        let _ = self.publish();
        self.state(TaskState::Starting, None);
    }

    /// The first time that a chat goes on here, what is different is said once.
    pub(super) fn goes_on_here(&mut self) {
        let Some(from) = self
            .task
            .put
            .from
            .as_ref()
            .filter(|f| f.gone && !f.folder.is_empty())
        else {
            return;
        };
        let text = format!(
            "The folder {} isn't there anymore, so this chat goes on in a folder of its own. Move it to a project to work there.",
            from.folder
        );
        self.add(None, Body::Note { text });
    }
}
