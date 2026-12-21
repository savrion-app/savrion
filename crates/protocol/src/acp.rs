//! Agents that speak the Agent Client Protocol. OpenCode is one that Savrion knows; the user can add others.

use super::*;
use std::collections::HashSet;
use std::sync::{LazyLock, Mutex, PoisonError};

/// On the pipe and on disk a word: `claude`, `codex`, `opencode`, or `acp:` and the id of an agent that the user added.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, TS)]
#[ts(
    export,
    export_to = "protocol.ts",
    type = "\"claude\" | \"codex\" | \"opencode\" | \"fake\" | `acp:${string}`"
)]
pub enum AgentKind {
    Claude,
    Codex,
    OpenCode,
    /// Replays a recording. Only in tests and with `--fake`.
    Fake,
    /// One that the user added. See `agent.add`.
    Acp(AcpId),
}

/// The id of an agent that the user added: small letters, digits and `-`. Each is kept in memory once, because an
/// `AgentKind` is copied everywhere and there are only a few.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct AcpId(&'static str);

impl AcpId {
    /// None: that can't be an id.
    pub fn new(id: &str) -> Option<AcpId> {
        static ALL: LazyLock<Mutex<HashSet<&'static str>>> = LazyLock::new(Default::default);
        let fine = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
        if id.is_empty() || id.len() > 40 || !id.chars().all(fine) {
            return None;
        }
        let mut all = ALL.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(known) = all.get(id) {
            return Some(AcpId(known));
        }
        let new: &'static str = Box::leak(id.into());
        all.insert(new);
        Some(AcpId(new))
    }

    pub fn text(self) -> &'static str {
        self.0
    }
}

impl AgentKind {
    /// Speaks the Agent Client Protocol.
    pub fn is_acp(self) -> bool {
        matches!(self, AgentKind::OpenCode | AgentKind::Acp(_))
    }
}

impl Serialize for AgentKind {
    fn serialize<S: serde::Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        match self {
            AgentKind::Claude => to.serialize_str("claude"),
            AgentKind::Codex => to.serialize_str("codex"),
            AgentKind::OpenCode => to.serialize_str("opencode"),
            AgentKind::Fake => to.serialize_str("fake"),
            AgentKind::Acp(id) => to.collect_str(&format_args!("acp:{}", id.0)),
        }
    }
}

impl<'a> Deserialize<'a> for AgentKind {
    fn deserialize<D: serde::Deserializer<'a>>(from: D) -> Result<Self, D::Error> {
        let word = String::deserialize(from)?;
        let own = || word.strip_prefix("acp:").and_then(AcpId::new);
        match word.as_str() {
            "claude" => Ok(AgentKind::Claude),
            "codex" => Ok(AgentKind::Codex),
            "opencode" => Ok(AgentKind::OpenCode),
            "fake" => Ok(AgentKind::Fake),
            _ => own()
                .map(AgentKind::Acp)
                .ok_or_else(|| serde::de::Error::custom("an agent that nobody knows")),
        }
    }
}

types! {
/// What is different for an agent that speaks the Agent Client Protocol.
pub struct AcpInfo {
    pub name: String,
    /// What starts it, as the user wrote it. None: Savrion knows where it is.
    pub command: Option<String>,
    /// Off: nothing of it is started, also not to look at it. `agent.switch` changes that.
    pub on: bool,
    /// Why it didn't answer the last time Savrion asked, in plain words.
    pub trouble: Option<String>,
    /// It asks before every step, so Savrion can keep the files first. False: it can do steps and only tell about them
    /// afterwards, so the window says what can't be protected.
    pub asks_first: bool,
    /// The agent that Savrion knows by name, when its command is that one's: see `agents.known`. For its logo.
    #[serde(default)]
    pub preset: Option<String>,
}

/// Whether an agent that Savrion knows asks before each step, as far as its makers say.
#[derive(Copy, Eq)] #[serde(rename_all = "snake_case")]
pub enum AsksFirst {
    Yes,
    /** Nobody confirmed it. Savrion treats it as one that may not ask. */
    Unconfirmed,
    /** It acts without asking, and Savrion can't hold its steps, such as Aider. */
    No,
}

/// An agent that Savrion knows by name, and whether its program is on this computer.
pub struct KnownAgent {
    /// Also the name of its logo.
    pub id: String,
    pub name: String,
    /// What starts it. `agent.add` with this command turns it on.
    pub command: String,
    /// Its program is in a folder where programs are. Nothing of it was started to find out.
    pub found: bool,
    pub asks: AsksFirst,
    /// A line for a terminal that installs it, when a package manager can.
    pub get: Option<String>,
    pub sign_in: String,
    pub link: String,
}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_agent_is_one_word_and_only_one_we_know() {
        let own = AgentKind::Acp(AcpId::new("my-agent").unwrap());
        for (kind, word) in [
            (AgentKind::Claude, "claude"),
            (AgentKind::Codex, "codex"),
            (AgentKind::OpenCode, "opencode"),
            (AgentKind::Fake, "fake"),
            (own, "acp:my-agent"),
        ] {
            assert_eq!(serde_json::to_value(kind).unwrap(), word);
            assert_eq!(
                serde_json::from_value::<AgentKind>(word.into()).unwrap(),
                kind
            );
        }
        for odd in ["", "acp:", "acp:../x", "acp:A", "OpenCode", "gemini"] {
            assert!(
                serde_json::from_value::<AgentKind>(odd.into()).is_err(),
                "{odd}"
            );
        }
    }
}
