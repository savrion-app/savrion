//! More than one account of an agent, and limits on use that the user sets.

use super::*;

types! {
/// Another account of Claude Code or Codex, beside the usual one. It has a folder of its own where the agent's own program keeps
/// the sign-in, the settings and the chats. Nothing of a sign-in is ever in here.
pub struct Account {
    /// "" is the usual account, and that one is never in a list of these.
    pub id: Id,
    pub name: String,
    pub folder: String,
    /// Savrion made that folder, so it can delete it.
    pub ours: bool,
    /// None: we don't know until it runs.
    pub signed_in: Option<bool>,
    pub models: Vec<Model>,
    pub limits: Vec<Limit>,
    /// See `AgentInfo::resets`.
    #[serde(default, skip_serializing_if = "Option::is_none")] #[ts(optional = nullable)] pub resets: Option<Resets>,
    /// It gets the skills, plugins, rules and tool servers of the usual account, as far as that works.
    pub same: bool,
    pub has: AccountHas,
    /// New tasks in these projects use it.
    pub projects: Vec<Id>,
}
/// What an agent finds when it starts with this account.
#[derive(Default)]
pub struct AccountHas {
    pub skills: u32, pub plugins: u32, pub servers: u32,
    /// Its own rules for every project: CLAUDE.md or AGENTS.md.
    pub rules: bool,
    /// With `same`: what the usual account has and this one doesn't get, in our words.
    pub lacks: Vec<String>,
}

/// An account as it was called then, for the chat.
pub struct AccountWas { pub id: Id, pub name: String }
pub struct MovedAccount { pub from: AccountWas, pub to: AccountWas }

#[derive(Copy, Eq)] #[serde(rename_all = "snake_case")]
pub enum CapUnit {
    /// Of one limit of the plan, as the maker of the agent says it. Also what is used outside Savrion.
    Percent,
    Tokens,
    /// US dollars, as the agent counts them. Only for an agent that is paid per use.
    Money,
}
#[derive(Copy, Eq)] #[serde(rename_all = "snake_case")]
pub enum CapPer { Task, Day, Week }

/// A limit that the user made. There is none until then.
pub struct Cap {
    /// "" for a new one.
    pub id: Id,
    /// None: every agent that says how much it uses.
    pub agent: Option<AgentKind>,
    pub unit: CapUnit,
    /// For percent it says nothing: then `limit` counts, the name of a limit of the plan such as "5 hours" or "Week".
    pub per: CapPer,
    #[serde(default)] #[ts(optional = nullable)] pub limit: Option<String>,
    pub amount: f64,
    /// What counts for it now. For a task: the most that one task used. None: not known now. The engine fills it in.
    #[serde(default)] #[ts(optional = nullable)] pub used: Option<f64>,
    /// What the user added for now, after it was reached. It's gone in the next period.
    #[serde(default)] pub more: f64,
}

/// A task that waits at a limit. Its question has the answers `more`, `free`, `other` and `stop`.
pub struct Capped { pub cap: Id, pub question: Id }
}
