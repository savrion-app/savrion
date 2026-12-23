//! Updates the program of an agent with its own command: after the user read that command and clicked, or by itself when the
//! user left that on (self_update.rs in the engine). It runs as the user would type it in a terminal, without a window: the small program that npm and others put in front of an agent knows how it
//! was installed, and the real one behind it doesn't.

use crate::installed;
use crate::run::{Ran, step};
use protocol::AgentKind;
use std::path::Path;
use tokio::sync::Notify;

/// The program's own way, from its documentation. None: Savrion doesn't know one.
pub fn command(kind: AgentKind) -> Option<&'static str> {
    let known = crate::OLDEST.iter().find(|(k, ..)| *k == kind)?;
    Some(known.2)
}

/// Which version the program says it is now. None: it doesn't answer.
pub async fn version(kind: AgentKind) -> Option<String> {
    crate::check_one(kind, &[]).await.version
}

/// The word that starts it, also for the name of a folder. `agents::name` is for people.
pub fn word(kind: AgentKind) -> Option<&'static str> {
    command(kind)?.split(' ').next()
}

/// The package that says which version is the newest, also for who has it from its own installer.
pub fn package(kind: AgentKind) -> Option<&'static str> {
    match kind {
        AgentKind::Claude => Some("@anthropic-ai/claude-code"),
        AgentKind::Codex => Some("@openai/codex"),
        _ => None,
    }
}

/// `a` came after `b`. What isn't three numbers says nothing.
pub fn newer(a: &str, b: &str) -> bool {
    let read = |v: &str| -> Option<Vec<u32>> {
        let plain = v.split(['-', '+']).next()?;
        let parts: Option<Vec<u32>> = plain.split('.').map(|p| p.parse().ok()).collect();
        parts.filter(|p| p.len() == 3)
    };
    matches!((read(a), read(b)), (Some(a), Some(b)) if a > b)
}

/// Runs `line` in `folder` until it's done or `stop`. It has no end of its own: how long it takes depends on the internet.
pub async fn run(folder: &Path, line: &str, stop: &Notify) -> Ran {
    computer::refresh();
    crate::ready().await;
    // Also where installers put their commands without telling PATH, because Savrion finds an agent there too.
    let mut path = computer::folders();
    for f in installed::folders() {
        if !path.contains(&f) {
            path.push(f);
        }
    }
    let path = std::env::join_paths(path).unwrap_or_default();
    let path = path.to_string_lossy().into_owned();
    let env = match path.is_empty() {
        true => vec![],
        false => vec![("PATH", path.as_str())],
    };
    step(folder, line, &env, false, stop, |_| {}).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newer_counts_numbers_and_never_guesses() {
        assert!(newer("2.1.100", "2.1.99") && newer("1.0.0", "0.177.3"));
        for (a, b) in [
            ("2.1.99", "2.1.99"),
            ("2.1.99", "2.1.100"),
            // A trial of the next one isn't older than the last one.
            ("0.178.0", "0.178.0-alpha.3"),
            ("next", "2.1.99"),
            ("2.2", "2.1.99"),
            ("2.1.99", "pretend"),
        ] {
            assert!(!newer(a, b), "{a} {b}");
        }
    }

    #[test]
    fn it_runs_what_the_window_shows() {
        assert_eq!(command(AgentKind::Codex), Some("codex update"));
        assert_eq!(command(AgentKind::Fake), None);
        assert_eq!(word(AgentKind::Claude), Some("claude"));
        assert_eq!(word(AgentKind::Codex), Some("codex"));
        for (kind, _, line) in crate::OLDEST {
            assert_eq!(crate::old(kind, "0.0.1").as_deref(), Some(line));
            assert_eq!(command(kind), Some(line));
        }
    }
}
