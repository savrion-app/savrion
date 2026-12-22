//! What the user already has in Claude Code and Codex: skills, tool servers (MCP) and plugins. Every name, text and reason
//! here comes from files of others: show it as text. Values of environment variables and headers are never in it.

use super::*;

types! {
#[derive(Copy, Eq)] #[serde(rename_all = "snake_case")]
pub enum PlugKind { Skill, Server, Plugin }

/// Where an agent has it from.
#[serde(tag = "is", rename_all = "snake_case")]
pub enum PlugFrom {
    /// The user's own settings of that agent.
    You,
    /// The project's folder.
    Project,
    /// It came along with a plugin.
    Plugin { name: String },
    /// The user's account at Claude. Only heard in a chat.
    Account,
    /// Added in Savrion, and only for what Savrion starts.
    Savrion,
    /// Added in Savrion, and written with the agent's own command.
    Written,
}

#[serde(tag = "is", rename_all = "snake_case")]
pub enum PlugState {
    Works,
    /// `how`: the agent's own command to sign in, for a terminal.
    SignIn { how: String },
    Failed { why: String },
}
/// What Savrion knows of the sign-in of an agent at an online server. The sign-in itself is kept by the agent.
#[derive(Copy, Eq)] #[serde(rename_all = "snake_case")]
pub enum PlugSign { /** Signed in from here. */ In, /** It worked before, and now it asks for a sign-in. */ Expired, /** The last try ended with no. */ Refused }

/// What was heard the last time: in a chat, or because the user pressed Check or signed in.
pub struct PlugSeen {
    pub state: PlugState, pub at: Time,
    #[serde(default)] #[ts(optional = nullable)] pub sign: Option<PlugSign>,
}

/// One agent that has it.
pub struct PlugOf {
    pub agent: AgentKind, pub from: PlugFrom,
    /// Why Savrion can't start this agent without it, or never starts it with it. None: the switch counts.
    pub stuck: Option<String>,
    /// Savrion never gives it to this agent, whatever the switch says.
    pub never: bool,
    /// Switched off in the agent itself. Savrion leaves that.
    pub off: bool,
    /// Servers: the program or the address, with "…" for everything that could be a secret.
    pub runs: Option<String>,
    /// Names of the environment variables and headers that it gets.
    pub names: Vec<String>,
    pub seen: Option<PlugSeen>,
    /// The project brings it along: whether the user said yes to it as it is now.
    #[serde(default)] #[ts(optional = nullable)] pub brought: Option<BroughtState>,
}

#[derive(Copy, Eq)] #[serde(rename_all = "snake_case")]
pub enum BroughtState { /** Never answered. */ Asks, /** Used, or only its switch is off. */ Yes, No, /** There was a yes, and then it changed. */ Changed }

/// A skill or a tool server that a project brings along. Nothing of it runs before a yes to exactly this.
pub struct BroughtItem {
    /// The same as its row on the page.
    pub id: String, pub kind: PlugKind, pub name: String, pub about: String, pub agents: Vec<AgentKind>,
    pub state: BroughtState,
    /// Servers: the whole program or address, with "…" for what could be a secret. Skills: the commands that run when
    /// the skill is used, before the agent reads it.
    pub runs: Vec<String>,
    /// Skills: files beside the text that the agent can run.
    pub files: Vec<String>,
    /// Why it can't be used, whatever the answer.
    pub no: Option<String>,
}
pub struct Brought {
    pub project: Id, pub items: Vec<BroughtItem>,
    /// Names exactly what is in here now. Give it along with the answer.
    pub stamp: String,
}

/// One row. The same thing in two agents is one.
pub struct Plug {
    pub id: String, pub kind: PlugKind, pub name: String, pub about: String, pub of: Vec<PlugOf>,
    /// Plugins: what comes along, as "3 skills".
    pub brings: Vec<String>,
    /// On in every project that says nothing else.
    pub everywhere: bool,
    /// What the project that was asked for says. None: the same as everywhere.
    pub here: Option<bool>,
    /// Added in Savrion, so it can be taken out here.
    pub added: bool,
}

/// A file that couldn't be read. Nothing of it is in the list.
pub struct PlugTrouble { pub agent: AgentKind, pub file: String, pub why: String }
pub struct PlugPage {
    pub plugs: Vec<Plug>, pub trouble: Vec<PlugTrouble>,
    /// Skills that come with Savrion, also when they were added.
    pub ready: Vec<ReadySkill>,
    /// What was added here of skills and plugins.
    pub skills: Vec<SkillAdded>,
}

pub struct PlugName { pub name: String, /** This computer has a variable with this name. */ pub there: bool }
/// Adding it with the agent's own command. `no`: why that doesn't work, and then the command is for the user.
pub struct PlugCommand { pub agent: AgentKind, pub command: String, pub no: Option<String> }
/// What exactly would be added. Nothing ran and nothing was downloaded for this.
pub struct PlugPlan {
    pub name: String,
    /// The whole command or address.
    pub runs: String,
    /// It runs somewhere else, and not on this computer.
    pub online: bool,
    /// Who it comes from, as far as the text says.
    pub source: String,
    pub names: Vec<PlugName>,
    pub notes: Vec<String>,
    pub commands: Vec<PlugCommand>,
}
}
