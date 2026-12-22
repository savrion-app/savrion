//! Going back to an earlier message, a new chat that goes on from one, and going on after a limit.

use super::*;

types! {
/// What was said after a message that the user went back to. It's whole in a chat of its own, and `task.back.undo` brings
/// it back.
pub struct KeptPart {
    /// Its chat.
    pub id: Id,
    /// When the user went back.
    pub at: Time,
    /// The first message that isn't in the chat anymore.
    pub text: String,
    /// How many messages of the user it has.
    pub messages: u32,
    /// How many files went back with it. They come along when it comes back.
    pub files: u32,
}

/// What the agent still knows after going back.
#[derive(Copy, Eq)] #[serde(rename_all = "snake_case")]
pub enum Forgets {
    /// Its own chat is cut off there, so it has everything before and nothing after.
    Cut,
    /// It can't do that. A new chat of the agent begins, and gets what was said until there as text.
    Told,
    /// Nothing was said before this message, so it begins fresh.
    Fresh,
}

/// What `task.back` would do. Nothing has changed yet.
pub struct BackLook {
    /// The messages of the user that go out of the chat, with this one.
    pub messages: u32,
    /// What happens to the files. None: they can only stay, and `stay` says why.
    pub undo: Option<Undo>,
    #[serde(default)] #[ts(optional = nullable)] pub stay: Option<String>,
    /// What doesn't go back with it, such as a commit. Short sentences.
    pub notes: Vec<String>,
    pub forgets: Forgets,
    /// The agent that goes on. It can be another one than now, when the task moved after this message.
    pub agent: AgentKind,
    /// The agent works now, so it's stopped first.
    pub busy: bool,
}

/// A question on the side that was answered.
#[derive(Eq)]
pub struct AsideSaid { pub question: String, pub answer: String }

/// It goes on by itself when the limit that stopped it starts again.
#[derive(Default)]
pub struct GoesOn {
    /// When. None: no limit stopped it now, or Savrion doesn't know when that one starts again.
    #[serde(default)] #[ts(optional = nullable)] pub at: Option<Time>,
}
}
