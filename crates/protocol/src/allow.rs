//! What agents may do from now on without a question, because the user said so on one.

use super::*;

types! {
/// Kept by Savrion and never in the project or the copy. Only an answer of the user makes one, and it covers exactly what
/// that question showed: the same command in the same folder, as long as the files that decide what it does stay the same.
pub struct AllowRule {
    pub id: Id, pub project: Id,
    /// None: in every task of the project.
    pub task: Option<Id>,
    pub kind: AllowKind,
    /// The whole command, or the site. Empty for edits and for searching the web.
    pub text: String,
    /// What else there is to know, in our words: where it runs, and what its script runs.
    pub line: Option<String>,
    pub made: Time,
    /// None: never yet.
    pub used: Option<Time>,
    pub uses: u32,
}
/// `edits`: every file in the copy of that task, except the ones that run by themselves later or that Review can't show.
#[derive(Copy, Eq)] #[serde(rename_all = "snake_case")]
pub enum AllowKind { Command, Edits, Site, Search, /** Using the page in the browser tab. */ Page }
}
