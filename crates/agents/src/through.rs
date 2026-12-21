//! A model of OpenRouter for an agent that can use it, by the agent's own documented settings and only in what Savrion starts:
//! no file of the agent changes. The agent never gets the user's key. It gets an address on this computer and a word that opens
//! it for this one chat: see `crates/connect/src/gate.rs`.
//!
//! - OpenCode: https://opencode.ai/docs/providers/, `baseURL` of a provider. Version 2 reads the settings of 1 as well.
//! - Codex: https://learn.chatgpt.com/docs/config-file/config-reference, `model_providers`. OpenRouter has the Responses API.
//! - Goose: https://goose-docs.ai/docs/getting-started/providers, its variables win over its settings.
//!
//! Qwen Code can use it too, but there a model in the user's own settings wins over what we would give, so it could quietly be
//! another one. OpenRouter itself says that Claude Code only surely works with the models of Anthropic.

use crate::*;
use serde_json::{Value, json};

/// Before the id of a model that goes this way, in `Start::model` and in lists of models.
pub const PREFIX: &str = "openrouter:";
/// How Codex calls it. "openrouter" could be one of the user.
const CODEX: &str = "savrion-openrouter";
const WORD: &str = "SAVRION_OPENROUTER";

#[derive(Clone, PartialEq)]
pub struct Through {
    /// Such as `http://127.0.0.1:50000`.
    pub address: String,
    pub word: String,
}

impl std::fmt::Debug for Through {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Through")
    }
}

/// Which agents can. `preset`: the known agent that an added one is.
pub fn can_go_through(kind: AgentKind, preset: Option<&str>) -> bool {
    match kind {
        AgentKind::OpenCode | AgentKind::Codex => true,
        AgentKind::Acp(_) => preset == Some("goose"),
        // The test agent says which model it got.
        AgentKind::Fake => true,
        AgentKind::Claude => false,
    }
}

impl Through {
    /// The model as this agent calls it. None: it gets it another way.
    pub(crate) fn model(kind: AgentKind, id: &str) -> Option<String> {
        let id = id.strip_prefix(PREFIX).unwrap_or(id);
        match kind {
            AgentKind::OpenCode => Some(format!("openrouter/{id}")),
            AgentKind::Acp(_) => None,
            _ => Some(id.into()),
        }
    }

    /// For `OPENCODE_CONFIG_CONTENT`.
    pub(crate) fn opencode(&self, id: &str) -> Value {
        let id = id.strip_prefix(PREFIX).unwrap_or(id);
        json!({ "openrouter": {
            "options": { "baseURL": format!("{}/api/v1", self.address), "apiKey": self.word },
            // One that is newer than OpenCode's own list works too.
            "models": { id: {} },
        } })
    }

    /// Each for a `-c` of Codex. The word itself goes in its environment.
    pub(crate) fn codex(&self) -> [String; 2] {
        let url = format!("{}/api/v1", self.address);
        [
            format!("model_provider=\"{CODEX}\""),
            format!(
                "model_providers.{CODEX}={{name=\"OpenRouter\",base_url=\"{url}\",env_key=\"{WORD}\",wire_api=\"responses\"}}"
            ),
        ]
    }

    pub(crate) fn codex_name() -> &'static str {
        CODEX
    }

    /// What the program of the agent gets in its environment.
    pub(crate) fn env(&self, kind: AgentKind, id: &str) -> Vec<(&'static str, String)> {
        let id = id.strip_prefix(PREFIX).unwrap_or(id);
        match kind {
            AgentKind::Codex => vec![(WORD, self.word.clone())],
            // Goose. Its variables win over its settings and its keyring.
            AgentKind::Acp(_) => vec![
                ("GOOSE_PROVIDER", "openrouter".into()),
                ("GOOSE_MODEL", id.into()),
                ("OPENROUTER_HOST", self.address.clone()),
                ("OPENROUTER_API_KEY", self.word.clone()),
            ],
            // Version 2 of OpenCode only takes it from here.
            AgentKind::OpenCode => vec![("OPENROUTER_API_KEY", self.word.clone())],
            _ => vec![],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_agent_gets_its_own_documented_settings() {
        let t = Through {
            address: "http://127.0.0.1:5".into(),
            word: "savrion-word".into(),
        };
        let id = "openrouter:z-ai/glm-5.4";
        assert_eq!(
            Through::model(AgentKind::OpenCode, id).unwrap(),
            "openrouter/z-ai/glm-5.4"
        );
        assert_eq!(
            Through::model(AgentKind::Codex, id).unwrap(),
            "z-ai/glm-5.4"
        );
        let c = t.opencode(id);
        assert_eq!(
            c["openrouter"]["options"]["baseURL"],
            "http://127.0.0.1:5/api/v1"
        );
        assert!(c["openrouter"]["models"]["z-ai/glm-5.4"].is_object());
        let args = t.codex().join(" ");
        assert!(
            args.contains("wire_api=\"responses\"") && !args.contains("savrion-word"),
            "arguments can be read by others"
        );
        let goose = AgentKind::Acp(AcpId::new("goose").unwrap());
        assert!(
            t.env(goose, id)
                .contains(&("GOOSE_MODEL", "z-ai/glm-5.4".into()))
        );
        assert!(!format!("{t:?}").contains("word"));
        assert!(
            can_go_through(goose, Some("goose"))
                && !can_go_through(goose, Some("qwen"))
                && !can_go_through(AgentKind::Claude, None)
        );
    }
}
