//! Updates the program of an agent with its own command, because the user read that command and clicked. It runs as the user
//! would type it in a terminal, without a window: the small program that npm and others put in front of an agent knows how it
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
    fn it_runs_what_the_window_shows() {
        assert_eq!(command(AgentKind::Codex), Some("codex update"));
        assert_eq!(command(AgentKind::Fake), None);
        for (kind, _, line) in crate::OLDEST {
            assert_eq!(crate::old(kind, "0.0.1").as_deref(), Some(line));
            assert_eq!(command(kind), Some(line));
        }
    }
}
