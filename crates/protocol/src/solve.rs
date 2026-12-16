//! When two changes don't fit together: a task and the newest code of its project, a pull request and the branch it goes
//! into, or two tasks. An agent puts them together in the copy of a task. Nothing merges or goes to GitHub by that alone.

use super::*;

types! {
/// Why a file clashes.
#[derive(Copy, Eq)] #[serde(rename_all = "snake_case")]
pub enum ClashKind {
    /// Both changed the same lines.
    Lines,
    /// Both made a new file with this name.
    BothNew,
    /// The task deleted it, and the project changed it.
    GoneHere,
    /// The project deleted it, and the task changed it.
    GoneThere,
    /// Another name or place on each side, or a folder where the other has a file.
    Names,
    /// Not text, such as a picture: one of both has to be chosen.
    Binary,
    /// The list that a package manager makes. It's made again, never mixed.
    Lock,
    /// The version of another repository inside this one. The copy doesn't have its files, so the project's version stays.
    Submodule,
}

/// What is in the file now, compared with both sides. Looked up, never what the agent says.
#[derive(Copy, Eq)] #[serde(rename_all = "snake_case")]
pub enum Kept { /** Something of both, or something new. */ Both, /** As in the project. */ Project, /** As the task made it. */ Task, /** The file is gone. */ Gone }

pub struct ClashFile {
    pub path: String,
    pub kind: ClashKind,
    /// Its name before both sides gave it another one.
    #[serde(default)] #[ts(optional = nullable)] pub from: Option<String>,
    /// Once the agent is done.
    #[serde(default)] #[ts(optional = nullable)] pub kept: Option<Kept>,
    /// What the agent says it decided. None: it said nothing about this file.
    #[serde(default)] #[ts(optional = nullable)] pub said: Option<String>,
    /// Why it isn't solved yet, in our words. Then nothing merges.
    #[serde(default)] #[ts(optional = nullable)] pub left: Option<String>,
}

/// A commit on the other side that changed one of those files: who, and why in their own words.
pub struct ClashCommit { pub commit: String, pub by: String, pub at: Time, pub title: String, /** The rest of the message. */ pub text: String, pub files: Vec<String> }

#[derive(Copy, Eq)] #[serde(rename_all = "snake_case")]
pub enum SolveStage {
    /// It clashes, and nothing was done about it. `task.solve` begins.
    Found,
    /// Savrion puts both versions in the copy.
    Fitting,
    /// The agent works on it, or was stopped in the middle.
    Working,
    /// The agent says it's done, but a file isn't: see `ClashFile::left`.
    Left,
    /// Every file is solved. The user looks at it and merges, or pushes.
    Solved,
}

/// A clash of this task with the code it has to go into.
pub struct Solve {
    pub stage: SolveStage,
    /// The branch, or the name of a folder without Git.
    pub into: String,
    /// That branch as it is on GitHub: the pull request of this task doesn't fit there. The result goes there with Push.
    pub github: bool,
    pub files: Vec<ClashFile>,
    /// At most 20, the newest first.
    pub commits: Vec<ClashCommit>,
    /// The user's own checks of this project. They run in the copy once the agent is done.
    pub checks: Vec<String>,
    /// `task.solve.back` puts the copy back as it was before.
    pub back: bool,
}

/// Two tasks with a copy of their own that change the same lines, so the second can't merge after the first. One question
/// for both: which one goes first.
pub struct TaskClash {
    pub id: Id, pub project: Id,
    /// The one we suggest to merge first, and the other.
    pub tasks: Vec<Id>,
    pub files: Vec<String>,
    pub since: Time,
    /// The user's answer. The other task puts its work on top of it once this one is merged.
    #[serde(default)] #[ts(optional = nullable)] pub first: Option<Id>,
    /// What the user typed with it, for the agent that puts them together.
    #[serde(default)] #[ts(optional = nullable)] pub words: Option<String>,
}
}
