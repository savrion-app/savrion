//! Chats from other programs, what was said in all of them, and where a task stands in the list: on top, for later or away.

use super::*;

types! {
/// Where the user put a task. All of it is about the list and nothing about the work, but for `archived`.
#[derive(Default)]
pub struct Put {
    /// On top, whatever its project.
    #[serde(default)] pub pinned: bool,
    /// When it went in the archive: its agent was stopped, and the chat and the code stay. A new message brings it back.
    #[serde(default)] #[ts(optional = nullable)] pub archived: Option<Time>,
    /// Out of the way until then. It goes on working, and it comes back sooner when it fails or asks something.
    #[serde(default)] #[ts(optional = nullable)] pub later: Option<Later>,
    /// It was brought over from another program.
    #[serde(default)] #[ts(optional = nullable)] pub from: Option<OldFrom>,
}

/// None of `until`, `limit` and `ci`: until the user brings it back.
#[derive(Default)]
pub struct Later {
    /// When it was put away.
    pub at: Time,
    pub until: Option<Time>,
    /// Until this limit of its agent starts again. `until` is when that is, as far as we know.
    pub limit: Option<String>,
    /// Until CI of its pull request is done, passed or not.
    pub ci: bool,
}

/// `Later` as the user asks for it.
#[derive(Default)]
pub struct LaterUntil {
    #[serde(default)] #[ts(optional = nullable)] pub until: Option<Time>,
    #[serde(default)] #[ts(optional = nullable)] pub limit: Option<String>,
    #[serde(default)] #[ts(as = "Option<bool>", optional)] pub ci: bool,
}

pub struct OldFrom {
    pub agent: AgentKind,
    /// The folder it worked in.
    pub folder: String,
    /// That folder isn't there anymore, or it was none of a project, so the chat has no project here.
    pub gone: bool,
    /// The user went on with it here.
    #[serde(default)] pub on: bool,
}

/// What Claude Code and Codex have on this computer.
pub struct OldChats {
    /// The last used first.
    pub projects: Vec<OldProject>,
    /// The programs whose folder is there.
    pub programs: Vec<AgentKind>,
    pub skipped: OldSkipped,
    /// Chats that are in the list here already, and of which the messages still have to be copied.
    pub left: u32,
}
pub struct OldProject {
    /// Names it in `old.bring`.
    pub key: String,
    pub name: String,
    /// None: these chats were in a place that is no project, such as the home folder.
    pub folder: Option<String>,
    /// That folder isn't there anymore, so these chats come without a project.
    pub gone: bool,
    pub claude: u32, pub codex: u32,
    /// How many of those are here already, and didn't change since.
    pub here: u32,
    pub last: Time,
}
/// Files that don't come along, by why.
#[derive(Copy, Eq, Default)]
pub struct OldSkipped {
    /// Nothing was said in them.
    pub empty: u32,
    /// The work of a subagent.
    pub helpers: u32,
    /// The same chat, saved twice.
    pub doubles: u32,
    /// Nobody can read them.
    pub broken: u32,
}

/// One message with the words that were looked for.
pub struct SaidLine {
    pub task: Id, pub chat: Id,
    #[ts(type = "number")] pub seq: u64,
    pub at: Time,
    /// The user said it, and not the agent.
    pub mine: bool,
    /// The sentence with the words, or a part of it.
    pub text: String,
}
}
