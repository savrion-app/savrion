//! Resets that the maker of an agent gave an account to keep: using one starts the limits of its plan again at once.

use super::*;

types! {
/// What one account has of them. Only there when it has any, or when `unsure`.
#[derive(Default)]
pub struct Resets {
    /// How many can be used now, as the agent's own program says it.
    pub count: u32,
    /// Those it told more about, the first to expire first. It can be fewer than `count`, or none.
    #[serde(default)] pub list: Vec<SavedReset>,
    /// Savrion asked to use one and never heard whether that worked. Trying again asks for that same one.
    #[serde(default)] pub unsure: bool,
}
pub struct SavedReset {
    /// How its maker calls it and what it does, in the maker's own words.
    pub name: Option<String>, pub about: Option<String>,
    /// Until when it can be used. None: it doesn't expire, or that isn't known (`dated` false).
    pub until: Option<Time>,
    pub dated: bool,
}

/// What was looked up this moment, for the question before one is used. The reply to `reset.look`.
pub struct ResetOffer {
    /// Names this one use. Give it to `reset.use`: however often that is asked with the same key, one reset goes at most.
    pub key: Id,
    pub agent: AgentKind, pub account: Id,
    pub limits: Vec<Limit>,
    pub count: u32,
    /// The one that goes, as far as the agent tells it: the first to expire.
    pub reset: SavedReset,
    /// It was asked for before, and no answer came. This asks for that same one.
    pub again: bool,
}

#[derive(Copy, Eq)] #[serde(rename_all = "snake_case")]
pub enum ResetEnd {
    /// It was used, and the limits started again.
    Used,
    /// This same one was used already, so nothing more was taken.
    Already,
    /// No limit could be started again. Nothing was used.
    Nothing,
    /// There is none to use anymore. Nothing was used.
    Gone,
    /// No answer came, so it isn't known. The same key asks for the same one.
    Unsure,
}
}
