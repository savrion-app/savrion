//! What the message box asks for while you write.

use super::*;

types! {
/// A file or folder that `files.find` found.
pub struct Hit {
    /// From the top of the project, with `/`. A folder ends with one.
    pub path: String,
    /// None: a file. Otherwise how many files are in the folder, also deeper.
    pub files: Option<u32>,
    /// Which signs of `path` the text is in, counted as JavaScript does.
    pub at: Vec<u32>,
}

/// What an agent said it knows in a project, the last time it started there. Names and words come from files of the
/// project or of the user: show them as text.
pub struct SkillList { pub project: Id, pub agent: AgentKind, pub skills: Vec<Skill> }
/// A name that starts with `/` is a command of the agent itself, which goes at the start of a message as it is.
#[derive(Eq)]
pub struct Skill { pub name: String, pub about: String }
}
