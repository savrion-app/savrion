//! The subagents of a task: which ones there are, what each does, and how it ended. An event of one has its id in
//! `Event::helper`. The old lines and the code say "helper"; on screen it's always "subagent".

use super::*;

types! {
/// How a subagent ended. `Stopped`: by you, or because its agent was stopped or ended.
#[derive(Copy, Eq)] #[serde(rename_all = "snake_case")]
pub enum HelperEnd { Done, Failed, Stopped }

#[derive(Copy, Eq)] #[serde(rename_all = "snake_case")]
pub enum SubagentState { Working, Done, Failed, Stopped }

/// The subagent that asked `Task::question`. The title can be empty.
#[derive(Eq)]
pub struct AskedBy { pub helper: Id, pub title: String }

/// One subagent, as far as its agent tells. What isn't known is None, and then nothing is shown for it.
pub struct Subagent {
    pub id: Id,
    /// The agent that launched this helper. Absent for recordings and unknown origins.
    #[serde(default)] #[ts(optional = nullable)] pub agent: Option<AgentKind>,
    /// What the agent called it. Can be empty.
    pub title: String,
    /// The subagent that started this one. None: the agent itself did.
    pub parent: Option<Id>,
    /// Its role, such as "Explore".
    pub role: Option<String>,
    pub model: Option<String>,
    pub state: SubagentState,
    pub began: Time,
    pub ended: Option<Time>,
    /// How many steps it began.
    pub steps: u32,
    /// How many files it changed.
    pub files: u32,
    /// What it used, as its agent counts it.
    #[ts(type = "number | null")] pub tokens: Option<u64>,
    /// The step it does now, or its last one, without the changes of an edit.
    pub step: Option<Step>,
    /// That step still goes on.
    pub doing: bool,
    /// The question of this subagent that waits for you.
    pub asks: Option<Id>,
    /// The beginning of the last thing it said. Once it's done that is its answer. Or why it failed.
    pub said: Option<String>,
    /// `subagent.stop` works.
    pub can_stop: bool,
    /// The last event that changed this. A lower one is older.
    #[ts(type = "number")] pub seq: u64,
}
}
