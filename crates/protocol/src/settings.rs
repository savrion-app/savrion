//! What the settings show and keep that only the engine knows: the user's own rules, use over time, and what this computer gives.

use super::*;

types! {
/// A rule of the user for every agent, in their own words.
#[derive(Eq)]
pub struct HouseRule {
    pub id: Id, pub text: String, pub on: bool,
    /// Only in these projects. Empty: in all of them.
    pub projects: Vec<Id>,
}

/// What one task used in one hour, with one agent and model, as the agent said it at the end of each turn.
pub struct UsageRow {
    pub task: Id, pub project: Id, pub title: String, pub agent: AgentKind,
    /// None: the agent's default, or not known anymore.
    pub model: Option<String>,
    /// Hours since 1970, so the window can make days of its own clock.
    #[ts(type = "number")] pub hour: u64,
    /// Tokens read new, read again from the agent's cache, and written.
    #[ts(type = "number")] pub input: u64, #[ts(type = "number")] pub cached: u64, #[ts(type = "number")] pub output: u64,
    pub turns: u32,
    /// How long the agent worked.
    #[ts(type = "number")] pub ms: u64,
    /// US dollars, as far as the agent said it: only when it's paid per use.
    #[serde(default)] #[ts(as = "Option<f64>", optional)] pub cost: f64,
}

/// The highest a limit of a plan stood in one hour, in percent, as far as a task of Savrion heard it.
pub struct UsageLimit { pub agent: AgentKind, /** "": the usual one. */ #[serde(default)] #[ts(as = "Option<Id>", optional)] pub account: Id, pub name: String, #[ts(type = "number")] pub hour: u64, pub used: f32 }

/// What runs for one task now: its agent and everything that started.
pub struct Load {
    /// None: Savrion itself.
    pub task: Option<Id>,
    /// Bytes.
    #[ts(type = "number")] pub memory: u64,
    /// Percent of the whole computer, measured over half a second.
    pub cpu: f32,
    pub programs: u32,
    /// Those of them that go on after their turn, such as a website.
    #[serde(default)] pub goes_on: Vec<ProgramLoad>,
}

pub struct Resources {
    /// Bytes of this computer, and what is still free.
    #[ts(type = "number")] pub memory: u64, #[ts(type = "number")] pub free: u64,
    /// Percent of the whole computer, all programs together.
    pub cpu: f32,
    pub loads: Vec<Load>,
}

/// Bytes on this computer in Savrion's own folder.
pub struct Storage {
    /// Where it all is.
    pub folder: String,
    #[ts(type = "number")] pub chats: u64,
    /// Pictures, long texts and files that went along with messages.
    #[ts(type = "number")] pub files: u64,
    /// The copies of the code, per task, the largest first.
    pub copies: Vec<CopySize>,
    /// What was in files of your own folders before a task changed them there, for Undo.
    #[ts(type = "number")] pub desks: u64,
    /// What was moved away before a command deleted it. Savrion never empties this: see `held.read`. Some of it can be on
    /// another drive than the rest.
    #[ts(type = "number")] pub held: u64,
    /// Everything else, such as settings.
    #[ts(type = "number")] pub other: u64,
    /// What is still free on that drive.
    #[ts(type = "number")] pub free: u64,
    /// How large that drive is. 0: this computer doesn't say.
    #[ts(type = "number")] pub size: u64,
}
pub struct CopySize { pub task: Id, #[ts(type = "number")] pub size: u64 }
}
