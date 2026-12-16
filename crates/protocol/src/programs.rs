//! What an agent started and that goes on after its turn, such as a website. At most one line for each address or window.

use super::*;

types! {
#[derive(Copy, Eq)] #[serde(rename_all = "snake_case")]
pub enum ProgramState {
    /// It was started, and doesn't answer yet.
    Starting,
    Running,
    Stopped,
    /// Something else on this computer listens at that address now, such as a server of the user.
    Other,
}

pub struct Program {
    pub id: Id,
    /// `localhost:5173`, or what stands above its window.
    pub name: String,
    /// To open it. None: it has a window of its own, or it isn't something for a browser.
    #[serde(default)] #[ts(optional = nullable)] pub address: Option<String>,
    pub state: ProgramState,
    /// How `task.program.start` starts it again. None: Savrion doesn't know that, or it was never there.
    #[serde(default)] #[ts(optional = nullable)] pub command: Option<String>,
    /// When it got this state.
    pub since: Time,
    /// Why it ended by itself or didn't start, when that is known.
    #[serde(default)] #[ts(optional = nullable)] pub why: Option<String>,
}

/// What a program of a task takes.
pub struct ProgramLoad { pub id: Id, pub name: String, /** Bytes. */ #[ts(type = "number")] pub memory: u64 }
}
