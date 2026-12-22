//! Another account of an agent: a folder of its own where the agent's own program keeps the sign-in, the settings and the
//! chats. Claude Code and Codex each have one variable for that. Nothing here opens such a folder.

use crate::job::command;
use crate::{AgentKind, Problem, ProblemKind, problem};
use std::path::Path;
use std::process::Stdio;
use tokio::process::Command;

/// Says that the folder is an account of its own. It never reaches the agent.
const MARK: &str = "SAVRION_ACCOUNT";

/// What the program of an agent takes before the sign-in in its folder: those on this computer belong to the usual account.
/// `CLAUDE_SECURESTORAGE_CONFIG_DIR` and `CODEX_SQLITE_HOME` put a part of the folder somewhere else again.
const CLAUDE: [&str; 11] = [
    "ANTHROPIC_API_KEY",
    "ANTHROPIC_AUTH_TOKEN",
    "ANTHROPIC_BASE_URL",
    "CLAUDE_CODE_OAUTH_TOKEN",
    "CLAUDE_CODE_OAUTH_REFRESH_TOKEN",
    "CLAUDE_CODE_USE_BEDROCK",
    "CLAUDE_CODE_USE_VERTEX",
    "CLAUDE_CODE_USE_FOUNDRY",
    "CLAUDE_CODE_PLUGIN_CACHE_DIR",
    "CLAUDE_SECURESTORAGE_CONFIG_DIR",
    "CLAUDE_CONFIG_DIR",
];
const CODEX: [&str; 4] = [
    "CODEX_API_KEY",
    "CODEX_ACCESS_TOKEN",
    "CODEX_SQLITE_HOME",
    "CODEX_HOME",
];

/// For `Start::env` and everything else that takes one. Empty: this agent can't have more than one account here.
pub fn account_env(kind: AgentKind, folder: &Path) -> Vec<(String, String)> {
    let name = match kind {
        AgentKind::Claude => "CLAUDE_CONFIG_DIR",
        AgentKind::Codex => "CODEX_HOME",
        _ => return vec![],
    };
    let folder = folder.to_string_lossy().into_owned();
    vec![(name.into(), folder), (MARK.into(), "1".into())]
}

pub(crate) fn is_other(env: &[(String, String)]) -> bool {
    env.iter().any(|(k, _)| k == MARK)
}

/// The environment for a program of an agent.
pub(crate) fn give(c: &mut Command, env: &[(String, String)]) {
    if is_other(env) {
        for name in CLAUDE.iter().chain(&CODEX) {
            c.env_remove(name);
        }
    }
    c.envs(env.iter().filter(|(k, _)| k != MARK).map(|(k, v)| (k, v)));
}

/// Signs out of another account with the agent's own program, so that its sign-in ends at the company too.
pub async fn sign_out(kind: AgentKind, folder: &Path) -> Result<(), Problem> {
    let cannot = |detail: &str| {
        problem(
            ProblemKind::Other,
            &format!("{} didn't sign out.", crate::name(kind)),
            Some(detail.into()),
        )
    };
    let env = account_env(kind, folder);
    let exe = crate::installed::find(kind).ok_or_else(|| cannot("not installed"))?;
    if env.is_empty() {
        return Err(cannot("no other accounts"));
    }
    let mut c = command(exe);
    let args: &[&str] = if kind == AgentKind::Claude {
        &["auth", "logout"]
    } else {
        &["logout"]
    };
    give(&mut c, &env);
    c.args(args)
        .current_dir(std::env::temp_dir())
        .stdin(Stdio::null());
    let out = tokio::time::timeout(std::time::Duration::from_secs(20), c.output()).await;
    // What it says stays out of this.
    match out {
        Ok(Ok(out)) if out.status.success() => Ok(()),
        Ok(Ok(out)) => Err(cannot(&out.status.to_string())),
        Ok(Err(e)) => Err(cannot(&e.to_string())),
        Err(_) => Err(cannot("no answer in 20 seconds")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whether an agent has a message is looked up in the folder of its own account.
    #[test]
    fn what_an_agent_was_told_is_in_the_folder_of_its_account() {
        let tmp = tempfile::tempdir().unwrap();
        let id = "c3f343cc-8b2b-4dde-a07e-3d389aab03ba";
        let put = |name: &str, line: &str| {
            let file = tmp.path().join(name);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, format!("{line}\n")).unwrap();
        };
        let told = |kind| crate::told(kind, &account_env(kind, tmp.path()), id);
        assert_eq!(told(AgentKind::Claude), None);
        assert_eq!(told(AgentKind::Codex), None);
        put(
            &format!("projects/C--work/{id}.jsonl"),
            r#"{"type":"user","message":{"content":"Fix it"}}"#,
        );
        put(
            &format!("sessions/2026/12/16/rollout-2026-12-16T02-19-15-{id}.jsonl"),
            r#"{"type":"event_msg","payload":{"type":"user_message","message":"Fix that"}}"#,
        );
        assert_eq!(told(AgentKind::Claude).unwrap(), ["Fix it"]);
        assert_eq!(told(AgentKind::Codex).unwrap(), ["Fix that"]);
        assert_eq!(told(AgentKind::OpenCode), None);
    }

    #[test]
    fn another_account_gets_its_own_folder_and_no_key_of_the_computer() {
        for (kind, name) in [
            (AgentKind::Claude, "CLAUDE_CONFIG_DIR"),
            (AgentKind::Codex, "CODEX_HOME"),
        ] {
            let mut env = account_env(kind, Path::new("C:/there"));
            env.push(("OTHER".into(), "x".into()));
            let mut c = command("x");
            give(&mut c, &env);
            let all: Vec<_> = c.as_std().get_envs().collect();
            let of = |n: &str| {
                all.iter()
                    .find(|(k, _)| *k == n)
                    .map(|(_, v)| v.map(|v| v.to_string_lossy().into_owned()))
            };
            assert_eq!(of(name), Some(Some("C:/there".into())));
            assert_eq!(of("OTHER"), Some(Some("x".into())));
            for gone in [
                "ANTHROPIC_API_KEY",
                "CLAUDE_CODE_OAUTH_TOKEN",
                "CLAUDE_SECURESTORAGE_CONFIG_DIR",
                "CODEX_ACCESS_TOKEN",
                "CODEX_SQLITE_HOME",
            ] {
                assert_eq!(of(gone), Some(None), "{gone}");
            }
            assert_eq!(of(MARK), None);
        }
        assert!(account_env(AgentKind::OpenCode, Path::new("x")).is_empty());
        // The usual account is left as it is.
        let mut c = command("x");
        give(&mut c, &[("A".into(), "b".into())]);
        assert_eq!(
            c.as_std().get_envs().count(),
            1 + command("x").as_std().get_envs().count()
        );
    }
}
