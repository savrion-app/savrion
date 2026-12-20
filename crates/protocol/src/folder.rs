//! Where a task works: in the user's own folder, in its own copy of it, or in a folder of its own without a project.

use super::*;

types! {
#[derive(Copy, Eq, Default)] #[serde(rename_all = "snake_case")]
pub enum WorksIn {
    /// Directly in the project's own folder, the usual way. Every change is there at once: nothing to merge.
    Folder,
    /// In its own copy. Its changes come into the folder with `task.merge`.
    #[default] Copy,
    /// Without a project. `Task::project` is "" and `Task::folder` is its own folder, with only what it made itself.
    Alone,
}

/// What is open in a folder of the user. `branch` None: no branch is open (Git calls it a detached HEAD), and `commit`
/// says where it is instead: the short commit id. A new repository without commits has a branch and no commit.
#[derive(Eq)]
pub struct Head {
    pub branch: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")] #[ts(optional = nullable)] pub commit: Option<String>,
}

/// A file that another task in the same folder changed too.
#[derive(Eq)]
pub struct AlsoChanged { pub path: String, pub task: Id }

/// A file that Undo doesn't touch, and why, in our words: "You changed it afterwards."
#[derive(Eq)]
pub struct LeftAlone { pub path: String, pub why: String }

/// What an Undo did, or with `look` what it would do.
#[derive(Eq)]
pub struct Undo {
    /// These files are as they were. A file that the task made is gone.
    pub back: Vec<String>,
    /// Only the task's part went out of these. What you or another task did in them later is still there.
    pub part: Vec<String>,
    pub left: Vec<LeftAlone>,
    /// Of `back` and `part`, the files that changed while a command ran that didn't name them. Most likely the command did
    /// it, but what you saved yourself at that moment is in it too.
    #[serde(default)] #[ts(as = "Option<Vec<String>>", optional)] pub maybe: Vec<String>,
}

/// What would be gone for good.
#[derive(Default)]
pub struct Lost {
    /// The largest first, at most 200 of them. Packages that can be installed again aren't in it.
    pub files: Vec<LeftAlone>,
    /// All of them together, also those that aren't in `files`.
    pub count: u32,
    #[ts(type = "number")] pub bytes: u64,
}

/// Something that a command was going to delete and that Savrion moved away first. Only the user deletes it for good.
pub struct Held {
    pub id: Id,
    /// It can be gone by now.
    pub task: Id,
    /// What the task is called, or was.
    pub title: String,
    /// Where it was.
    pub path: String,
    pub at: Time,
    /// At least this much, when it's a very large folder.
    #[ts(type = "number")] pub bytes: u64,
    pub folder: bool,
}

/// What `task.commit` would commit: what this task changed and nothing else.
pub struct CommitDraft {
    /// Made from the work. The user can change it.
    pub message: String,
    /// The branch that is open in the folder.
    pub branch: String,
    pub files: Vec<FileChange>,
    /// Never go along: files with keys, and files where the task's part can't be told from someone else's.
    pub left: Vec<LeftAlone>,
    /// Give it to `task.commit`.
    pub state: String,
}
}
