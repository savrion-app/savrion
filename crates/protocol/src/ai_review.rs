//! One question to an agent beside the chat of a task, because the user asked for it with a click.

use super::*;

types! {
/// How much it matters.
#[derive(Copy, Eq)] #[serde(rename_all = "snake_case")]
pub enum FindingWeight { High, Medium, Low }

/// One thing an agent found in the changes of a task.
#[derive(Eq)]
pub struct ReviewFinding {
    pub file: String,
    /// In the file as it is now. None: about the whole file.
    pub line: Option<u32>,
    pub weight: FindingWeight,
    pub text: String,
}

/// What an agent said about the changes of a task.
#[derive(Eq)]
pub struct AiReview {
    pub id: Id,
    pub agent: AgentKind,
    pub at: Time,
    /// The changes it looked at, as `task.files` names them.
    pub state: String,
    /// The most serious first.
    pub findings: Vec<ReviewFinding>,
    /// Its answer as it wrote it, when there was no list in it that Savrion could read.
    pub text: Option<String>,
    /// Changed files it wasn't given: they can hold keys, or aren't text.
    pub left_out: Vec<String>,
}
}
