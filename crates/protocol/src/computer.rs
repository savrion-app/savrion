//! What the window says about this computer: Git that isn't there, work that takes long, and what a clone lacks.

use super::*;

types! {
/// Work with Git that goes on for long without an end: a drive that doesn't answer, or another Git that holds the folder.
/// Nothing is wrong yet, and it can still end by itself.
pub struct Wait {
    /// For `wait.stop`.
    pub id: Id,
    /// What Savrion waits for, in one sentence.
    pub text: String,
    /// Since when.
    pub at: Time,
}

/// What a repository has that a clone doesn't bring along: large files that are kept elsewhere (Git LFS), and other
/// repositories inside it (submodules).
pub struct Extras {
    /// How many files are only a short placeholder now.
    pub large: u32,
    /// How many folders of other repositories are empty now.
    pub inside: u32,
    /// Where those come from, such as `github.com/owner/name`. Each place once.
    pub from: Vec<String>,
    /// Git LFS is installed. Without it the large files can't be fetched.
    pub lfs: bool,
}
}
