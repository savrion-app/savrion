//! What would be disturbed if Savrion ended now. Asked before an update, and the window says it in words.

use super::*;

types! {
/// All empty and not `soon`: nobody would notice.
#[derive(Default)]
pub struct Calm {
    /// Tasks whose work would be lost: an agent, a check, a merge, a command in a terminal. Never end Savrion while there are any.
    pub works: Vec<String>,
    /// What an agent started and that goes on, such as a website. It ends with Savrion, and the user can start it again.
    pub runs: Vec<String>,
    /// Tasks with messages that wait to be sent. They are kept.
    pub waits: Vec<String>,
    /// An automation starts by itself within a few minutes.
    pub soon: bool,
}
}
