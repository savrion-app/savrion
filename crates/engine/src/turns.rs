//! How long this user's turns take, per agent and effort, for a rough estimate before a task starts. Only numbers: no
//! text of a task is in here.

use protocol::{AgentKind, Effort, Estimate};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Fewer turns than this say too little.
pub const ENOUGH: usize = 5;
/// Only recent turns: agents and projects change.
const KEPT: usize = 30;

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
struct Turn {
    agent: AgentKind,
    effort: Option<Effort>,
    ms: u64,
}

pub struct Turns {
    file: PathBuf,
    list: Mutex<Vec<Turn>>,
}

impl Turns {
    /// A file that can't be read starts empty: it is only an estimate.
    pub fn open(data: &Path) -> Self {
        let file = data.join("turns.json");
        let list = std::fs::read(&file)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        Self {
            file,
            list: Mutex::new(list),
        }
    }

    pub fn add(&self, agent: AgentKind, effort: Option<Effort>, ms: u64) {
        let mut list = self.list.lock().unwrap_or_else(|e| e.into_inner());
        list.push(Turn { agent, effort, ms });
        // The oldest of the same kind goes first.
        let same = |t: &Turn| t.agent == agent && t.effort == effort;
        if list.iter().filter(|t| same(t)).count() > KEPT
            && let Some(i) = list.iter().position(same)
        {
            list.remove(i);
        }
        if let Ok(bytes) = serde_json::to_vec(&*list) {
            let _ = computer::save(&self.file, &bytes);
        }
    }

    /// Per effort with enough turns: the middle one, so one very long turn doesn't count much.
    pub fn estimates(&self, agent: AgentKind) -> Vec<Estimate> {
        let list = self.list.lock().unwrap_or_else(|e| e.into_inner());
        let mut efforts: Vec<Option<Effort>> = vec![];
        for t in list.iter().filter(|t| t.agent == agent) {
            if !efforts.contains(&t.effort) {
                efforts.push(t.effort);
            }
        }
        efforts
            .into_iter()
            .filter_map(|effort| {
                let mut ms: Vec<u64> = list
                    .iter()
                    .filter(|t| t.agent == agent && t.effort == effort)
                    .map(|t| t.ms)
                    .collect();
                if ms.len() < ENOUGH {
                    return None;
                }
                ms.sort_unstable();
                Some(Estimate {
                    effort,
                    ms: ms[ms.len() / 2],
                    turns: ms.len() as u32,
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_estimate_needs_enough_turns_of_its_own() {
        let dir = tempfile::tempdir().unwrap();
        let t = Turns::open(dir.path());
        for ms in [10, 20, 30, 40] {
            t.add(AgentKind::Claude, Some(Effort::High), ms * 1000);
        }
        t.add(AgentKind::Claude, None, 5000);
        assert!(t.estimates(AgentKind::Claude).is_empty());
        t.add(AgentKind::Claude, Some(Effort::High), 900_000);
        // Kept for the next start.
        let t = Turns::open(dir.path());
        let got = t.estimates(AgentKind::Claude);
        assert_eq!(got.len(), 1);
        assert_eq!(
            (got[0].effort, got[0].ms, got[0].turns),
            (Some(Effort::High), 30_000, 5)
        );
        assert!(t.estimates(AgentKind::Codex).is_empty());
        for _ in 0..KEPT + 5 {
            t.add(AgentKind::Claude, Some(Effort::High), 1000);
        }
        assert_eq!(t.estimates(AgentKind::Claude)[0].turns as usize, KEPT);
        std::fs::write(dir.path().join("turns.json"), "not json").unwrap();
        assert!(
            Turns::open(dir.path())
                .estimates(AgentKind::Claude)
                .is_empty()
        );
    }
}
