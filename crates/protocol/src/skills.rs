//! Skills and plugins that people add in Savrion: one of our own, one from the catalogue, or one from a link or a folder.
//! Every name and text of those last three comes from somebody else: show it as text, and never follow it.

use super::*;

types! {
/// One that comes with Savrion. No agent has it until the user adds it.
pub struct ReadySkill {
    /// Also the name of its folder, and what you type after `/`.
    pub id: String, pub title: String, pub about: String,
    /// `code`, `writing` and so on, as in the catalogue.
    pub group: String,
    #[ts(optional = nullable)] pub recommended: Option<u32>,
}

/// Where to get it from.
#[serde(tag = "is", rename_all = "snake_case")]
pub enum SkillFrom {
    Ready { id: String },
    /// An entry of `catalogue/skills.json`.
    Listed { id: String },
    /// A page on GitHub or skills.sh, or the address of a SKILL.md.
    Link { text: String },
    Folder { path: String },
    /// A row on the page that changed after the yes, as it is now. `id` is that of the row.
    Changed { id: String },
}

/// One skill, with everything that an agent would get of it. Nothing of it ran.
pub struct SkillLook {
    pub name: String, pub about: String,
    /// Its instructions, or the beginning of them.
    pub text: String,
    /// Commands that run by themselves when it's used, before the agent reads it.
    pub runs: Vec<String>,
    /// What the agent may do without asking the user while it's used.
    pub allows: Vec<String>,
    /// Files beside the text that can be run.
    pub scripts: Vec<String>,
    /// All its files.
    pub files: u32,
    /// Its text tells the agent to run commands.
    pub tells: bool,
    /// Agents that already have another one with this name.
    pub there: Vec<AgentKind>,
}

/// One of several at an address: look at that next.
pub struct SkillChoice { pub name: String, pub from: SkillFrom }

/// What would be added. Give `stamp` along with the yes.
pub struct SkillPlan {
    pub stamp: String, pub kind: PlugKind, pub name: String,
    /// Whose it is, as far as the place it comes from proves that: the owner on GitHub. Not what its text says.
    pub maker: Option<String>,
    /// What it says itself about who made it.
    pub says: Option<String>,
    /// Address or folder.
    pub source: String,
    /// The exact version, short.
    pub version: Option<String>,
    pub licence: Option<String>,
    pub skills: Vec<SkillLook>,
    /// Parts of a plugin that aren't taken along.
    pub left: Vec<String>,
    /// More than one was found. Then there is nothing to add yet.
    pub choices: Vec<SkillChoice>,
    /// It goes through the agents' own commands, and these are those. The agent gets the newest version itself.
    pub commands: Vec<PlugCommand>,
    pub notes: Vec<String>,
    /// Why it can't be added.
    pub no: Option<String>,
}

/// What was added here and is still there.
pub struct SkillAdded {
    /// The row on the page.
    pub id: String,
    /// `savrion/<id>` or the id in the catalogue. None: from a link or a folder.
    pub item: Option<String>,
    pub maker: Option<String>, pub source: String, pub version: Option<String>, pub licence: Option<String>,
    pub agents: Vec<AgentKind>,
    /// Changed since: it's the user's now, and Savrion leaves it alone.
    pub changed: bool,
    /// Our own, or one of the catalogue, and this Savrion has another version of it.
    pub newer: bool,
    pub at: Time,
}
}
