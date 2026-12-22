//! The branches of a project: where a new task begins, and which one is open in the user's own folder.
//! Names come from other people's repositories. They are only ever data: shown as text, and never an option of a command.

use super::*;

types! {
/// One branch by its own name, such as `main`. `remote` None: it's on this computer. Otherwise the user has it only as
/// what they last heard of that remote, such as `origin`.
#[derive(Eq)]
pub struct BranchRef {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")] #[ts(optional = nullable)] pub remote: Option<String>,
}

#[derive(Eq)]
pub struct BranchInfo {
    pub name: String,
    /// As in `BranchRef`. A branch on a remote that is here too is in the list once, without it.
    #[serde(default, skip_serializing_if = "Option::is_none")] #[ts(optional = nullable)] pub remote: Option<String>,
    /// Another folder (a Git worktree) has it open, so it can't be opened here.
    #[serde(default, skip_serializing_if = "Option::is_none")] #[ts(optional = nullable)] pub elsewhere: Option<String>,
}

#[derive(Eq)]
pub struct Branches {
    /// What is open in the folder. None: the project has no branches, because it has no Git of its own or no commit yet.
    pub open: Option<Head>,
    /// The one with the newest commit first.
    pub list: Vec<BranchInfo>,
}

/// Another branch is open in the folder now.
#[derive(Eq)]
pub struct BranchOpened {
    pub branch: String,
    /// So many files with changes that aren't committed came along. They are the same as before.
    pub along: u32,
    /// Files that another program held on to. They still have the text of the branch before.
    pub stuck: Vec<String>,
}
}
