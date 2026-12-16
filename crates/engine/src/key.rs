//! Whether an API key on this computer pays for Claude, or the plan: what the user chose, kept for the next start. The
//! key itself is never read. See `crates/agents/src/key.rs`.

use crate::engine::disk;
use crate::problem;
use protocol::{AgentKind, Problem};
use std::path::{Path, PathBuf};

fn file(data: &Path) -> PathBuf {
    data.join("agent-key.json")
}

/// Before anything starts Claude.
pub fn load(data: &Path) {
    agents::use_key(computer::load(&file(data)));
}

pub fn choose(data: &Path, agent: AgentKind, used: bool) -> Result<(), Problem> {
    if agent != AgentKind::Claude {
        return Err(problem("Only Claude Code has this choice.", None));
    }
    let json = serde_json::to_vec(&used).map_err(disk)?;
    computer::save(&file(data), &json).map_err(disk)?;
    agents::use_key(Some(used));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_choice_is_kept_and_only_for_claude() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(computer::load::<bool>(&file(dir.path())), None);
        choose(dir.path(), AgentKind::Claude, true).unwrap();
        assert_eq!(computer::load(&file(dir.path())), Some(true));
        assert!(choose(dir.path(), AgentKind::Codex, false).is_err());
        assert_eq!(computer::load(&file(dir.path())), Some(true));
    }
}
