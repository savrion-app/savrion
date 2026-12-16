//! Agents that can do a step and only tell about it afterwards. Nobody can stop such a step, so every file has a copy
//! before the agent hears a message, and what changes in the folder while it works counts as maybe its own. Then Undo works.

use super::*;
use crate::ground::Ground;

impl Worker {
    /// OpenCode asks first for everything: see `crates/agents/src/acp/opencode.rs`.
    pub(super) fn tells_late(&self) -> bool {
        matches!(self.e.plays(self.task.agent), AgentKind::Acp(_))
    }

    /// Waits until every file that can have a copy has one. An error: then nothing may go to the agent.
    pub(super) fn keep_first(&self) -> impl Future<Output = Result<(), Problem>> + Send + use<> {
        let desk = match self.ground() {
            Ground::Desk(desk) if self.tells_late() => Some(desk),
            _ => None,
        };
        let (e, task, keeps) = (self.e.clone(), self.task.id.clone(), self.keeps.clone());
        // Before it waits: a Stop from here on counts.
        let run = keeps.run();
        async move {
            let Some(desk) = desk else { return Ok(()) };
            let done = keeps.wait(&e, &desk, &time::new_id(), run).await;
            crate::gitless::or_without(&desk, &task, done, vec![]).map(drop)
        }
    }

    /// From here on anything that changes can be of the agent. It ends with the turn, in `steps_over`.
    pub(super) fn cover(&self) {
        if let (true, Ground::Desk(desk)) = (self.tells_late(), self.ground()) {
            let step = format!("turn {}", time::new_id());
            let _ = self
                .e
                .git
                .desk_begin_command(&desk, &self.task.id, &step, &[]);
        }
    }
}
