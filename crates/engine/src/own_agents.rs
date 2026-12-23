//! The agents that speak the Agent Client Protocol: whether OpenCode may be used, and the ones that the user added. Only
//! the user changes this list. See `crates/agents/src/acp.rs`.

use crate::engine::{Asker, Engine, blocking, disk};
use crate::problem;
use agents::Own;
use protocol::*;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

#[derive(Default, Clone, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    /// Off until the user switches it on: nothing of it starts before that.
    opencode: bool,
    own: Vec<One>,
    /// Only a new list with no removals can know that a name has no old chats.
    /// Older lists did not record removals, so they default to false.
    unused_names: bool,
    /// Undo lasts for this engine run. Neither removed commands nor their hashes go on disk.
    #[serde(skip)]
    undo: HashMap<[u8; 32], (String, bool)>,
}

#[derive(Clone, Serialize, Deserialize)]
struct One {
    id: String,
    name: String,
    command: String,
    on: bool,
    /// It did a step without asking first, while Savrion wanted a question. Then Ask me can't hold its steps.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    unasked: bool,
}

pub struct OwnAgents {
    file: PathBuf,
    kept: Mutex<Kept>,
    /// The ones that told their models since the engine started. Asking makes a chat in the agent, so it's done once.
    told: Mutex<HashSet<AgentKind>>,
}

fn lock<T>(of: &Mutex<T>) -> MutexGuard<'_, T> {
    of.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Kept {
    /// So that the agents crate knows what starts them.
    fn tell(&self) {
        let one = |o: &One| {
            Some(Own {
                id: AcpId::new(&o.id)?,
                name: o.name.clone(),
                command: o.command.clone(),
                unasked: o.unasked,
            })
        };
        agents::use_own(self.own.iter().filter_map(one).collect());
    }
}

impl OwnAgents {
    /// Before anything starts an agent.
    pub fn open(data: &Path) -> OwnAgents {
        let file = data.join("agents.json");
        let fresh = matches!(file.try_exists(), Ok(false));
        let kept: Kept = computer::load(&file).unwrap_or_else(|| Kept {
            unused_names: fresh
                && data.join("list.jsonl").metadata().map_or_else(
                    |e| e.kind() == std::io::ErrorKind::NotFound,
                    |m| m.len() == 0,
                ),
            ..Kept::default()
        });
        kept.tell();
        OwnAgents {
            file,
            kept: Mutex::new(kept),
            told: Mutex::default(),
        }
    }

    fn change(&self, how: impl FnOnce(&mut Kept) -> Result<(), Problem>) -> Result<(), Problem> {
        let mut kept = lock(&self.kept);
        let mut new = kept.clone();
        how(&mut new)?;
        computer::save(&self.file, &serde_json::to_vec_pretty(&new).map_err(disk)?)
            .map_err(disk)?;
        new.tell();
        *kept = new;
        Ok(())
    }

    pub fn switch(&self, agent: AgentKind, on: bool) -> Result<(), Problem> {
        self.change(|kept| {
            match agent {
                AgentKind::OpenCode => kept.opencode = on,
                AgentKind::Acp(id) => {
                    let one = kept.own.iter_mut().find(|o| o.id == id.text());
                    one.ok_or_else(|| problem("This agent isn't in the list anymore.", None))?
                        .on = on;
                }
                _ => return Err(problem("This agent can't be switched off here.", None)),
            }
            Ok(())
        })?;
        lock(&self.told).remove(&agent);
        Ok(())
    }

    pub fn add(&self, name: &str, command: &str) -> Result<(), Problem> {
        let (name, command) = (agents::one_line(name), command.trim());
        if name.is_empty() || name.chars().count() > 60 {
            return Err(problem(
                "Give the agent a name, of 60 letters at most.",
                None,
            ));
        }
        // It can be a name that only the shell of the user knows, and that is asked since a moment, or only now.
        computer::refresh();
        computer::settle();
        agents::from_line(command)?;
        self.change(|kept| {
            let same = |o: &One| o.name.to_lowercase() == name.to_lowercase();
            let ours = ["claude", "claude code", "codex", "opencode"];
            if kept.own.iter().any(same) || ours.contains(&name.to_lowercase().as_str()) {
                return Err(problem("There is an agent with this name already.", None));
            }
            let (id, on) = kept
                .undo
                .remove(&identity(&name, command))
                .unwrap_or_else(|| {
                    let mut id = id(&name, |id| kept.own.iter().any(|o| o.id == id));
                    if !kept.unused_names {
                        // A legacy name never has two consecutive dashes in its first 14 bytes.
                        id.truncate(12);
                        id.push_str("--");
                        id.push_str(&crate::time::new_id().to_ascii_lowercase());
                    }
                    (id, true)
                });
            kept.own.push(One {
                id,
                name: name.clone(),
                command: command.into(),
                on,
                unasked: false,
            });
            Ok(())
        })
    }

    pub fn remove(&self, agent: AgentKind) -> Result<(), Problem> {
        let AgentKind::Acp(id) = agent else {
            return Err(problem(
                "Only an agent that you added can be taken out.",
                None,
            ));
        };
        self.change(|kept| {
            if let Some(i) = kept.own.iter().position(|o| o.id == id.text()) {
                let one = kept.own.remove(i);
                kept.unused_names = false;
                kept.undo
                    .insert(identity(&one.name, &one.command), (one.id, one.on));
            }
            Ok(())
        })?;
        lock(&self.told).remove(&agent);
        Ok(())
    }

    /// Why this agent can't work now, if it can't.
    pub fn refuse(&self, agent: AgentKind) -> Option<Problem> {
        let kept = lock(&self.kept);
        let on = match agent {
            AgentKind::OpenCode => Some(kept.opencode),
            AgentKind::Acp(id) => kept.own.iter().find(|o| o.id == id.text()).map(|o| o.on),
            _ => Some(true),
        };
        let name = agents::name(agent);
        match on {
            Some(true) => None,
            Some(false) => Some(problem(
                &format!("{name} is switched off. Switch it on in Settings, Agents and models."),
                None,
            )),
            None => Some(problem(
                "You took this agent out of Settings. Choose another agent to go on.",
                None,
            )),
        }
    }

    fn list(&self) -> Vec<AgentInfo> {
        let kept = lock(&self.kept);
        let mut all = vec![agents::unasked(AgentKind::OpenCode, None, kept.opencode)];
        for o in &kept.own {
            if let Some(id) = AcpId::new(&o.id) {
                all.push(agents::unasked(
                    AgentKind::Acp(id),
                    Some(o.command.clone()),
                    o.on,
                ));
            }
        }
        all
    }

    /// Looks at all of them, each on its own. Nothing starts of one that is off.
    pub async fn check(&self, fake: bool) -> Vec<AgentInfo> {
        self.keep_unasked();
        let mut looks = vec![];
        for info in self.list() {
            // A pretend Savrion starts no real agent, but one that a test added is as pretend as the rest.
            if fake && info.kind == AgentKind::OpenCode {
                looks.push(tokio::spawn(async move { info }));
                continue;
            }
            let on = info.acp.as_ref().is_some_and(|a| a.on);
            let first = on && lock(&self.told).insert(info.kind);
            looks.push(tokio::spawn(agents::check_acp(info, first)));
        }
        let mut all = vec![];
        for look in looks {
            if let Ok(info) = look.await {
                // It didn't tell, so the next look asks again.
                if info.version.is_none() || info.signed_in == Some(false) {
                    lock(&self.told).remove(&info.kind);
                }
                all.push(info);
            }
        }
        all
    }
}

impl OwnAgents {
    /// Keeps on disk which agents did a step without asking first, so that the window still says so after a restart.
    pub fn keep_unasked(&self) {
        let did =
            |o: &One| AcpId::new(&o.id).is_some_and(|id| agents::did_unasked(AgentKind::Acp(id)));
        let new: Vec<String> = lock(&self.kept)
            .own
            .iter()
            .filter(|o| !o.unasked && did(o))
            .map(|o| o.id.clone())
            .collect();
        if new.is_empty() {
            return;
        }
        let _ = self.change(|kept| {
            for o in kept.own.iter_mut().filter(|o| new.contains(&o.id)) {
                o.unasked = true;
            }
            Ok(())
        });
    }
}

fn identity(name: &str, command: &str) -> [u8; 32] {
    Sha256::new()
        .chain_update(name)
        .chain_update([0])
        .chain_update(command)
        .finalize()
        .into()
}

/// A new id from the name: `My agent` becomes `my-agent`, or `my-agent-2`.
fn id(name: &str, taken: impl Fn(&str) -> bool) -> String {
    let letter = |c: char| {
        if c.is_ascii_alphanumeric() {
            c.to_ascii_lowercase()
        } else {
            ' '
        }
    };
    let plain: String = name.chars().map(letter).collect();
    let mut plain: String = plain
        .split_whitespace()
        .collect::<Vec<_>>()
        .join("-")
        .chars()
        .take(30)
        .collect();
    if plain.is_empty() {
        plain = "agent".into();
    }
    if !taken(&plain) {
        return plain;
    }
    (2..)
        .map(|n| format!("{plain}-{n}"))
        .find(|id| !taken(id))
        .unwrap_or(plain)
}

impl Engine {
    /// Changes the list, and then looks at all agents, so that the answer says if it works.
    pub fn own_change(
        self: &Arc<Self>,
        to: Asker,
        how: impl FnOnce(&Engine) -> Result<(), Problem> + Send + 'static,
    ) {
        let e = self.clone();
        tokio::spawn(async move {
            let engine = e.clone();
            to.reply(match blocking(move || how(&engine)).await {
                Ok(()) => Ok(Reply::Agents {
                    agents: e.check_agents().await,
                }),
                Err(p) => Err(p),
            });
        });
    }

    /// Who does the work of this agent. With --fake the recording plays every agent that would be a real one.
    pub fn plays(&self, agent: AgentKind) -> AgentKind {
        match agent {
            AgentKind::Acp(_) => agent,
            _ if self.fake => AgentKind::Fake,
            _ => agent,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Saving a list also updates the process-wide agent lookup.
    static LIST: Mutex<()> = Mutex::new(());

    #[test]
    fn the_list_is_kept_and_only_holds_what_can_start() {
        let _guard = lock(&LIST);
        let dir = tempfile::tempdir().unwrap();
        let command = format!("\"{}\" --acp", std::env::current_exe().unwrap().display());
        let all = OwnAgents::open(dir.path());
        assert!(
            all.refuse(AgentKind::OpenCode).is_some() && all.refuse(AgentKind::Claude).is_none()
        );
        all.switch(AgentKind::OpenCode, true).unwrap();
        all.add("My  agent", &command).unwrap();
        for (name, line) in [
            ("my agent", command.as_str()),
            ("Codex", &command),
            ("", &command),
            ("b", "surely-not-there"),
            ("b", ""),
        ] {
            assert!(all.add(name, line).is_err(), "{name} {line}");
        }
        assert!(
            all.switch(AgentKind::Claude, false).is_err()
                && all.remove(AgentKind::OpenCode).is_err()
        );

        let all = OwnAgents::open(dir.path());
        let list = all.list();
        assert_eq!(list.len(), 2);
        let own = list[1].clone();
        assert_eq!(serde_json::to_value(own.kind).unwrap(), "acp:my-agent");
        let acp = own.acp.unwrap();
        assert_eq!(
            (acp.name.as_str(), acp.command),
            ("My agent", Some(command.clone()))
        );
        assert!(all.refuse(AgentKind::OpenCode).is_none() && all.refuse(own.kind).is_none());
        all.switch(own.kind, false).unwrap();
        assert!(
            all.refuse(own.kind)
                .unwrap()
                .text
                .contains("My agent is switched off")
        );
        all.remove(own.kind).unwrap();
        assert!(all.refuse(own.kind).is_some() && all.list().len() == 1);
    }

    #[test]
    fn a_replacement_command_cannot_continue_the_removed_agents_chats() {
        let _guard = lock(&LIST);
        let dir = tempfile::tempdir().unwrap();
        let exe = std::env::current_exe().unwrap();
        let first = format!("\"{}\" --pretend-first", exe.display());
        let second = format!("\"{}\" --pretend-second", exe.display());
        let all = OwnAgents::open(dir.path());
        all.add("Example", &first).unwrap();
        let original = all.list()[1].kind;
        all.remove(original).unwrap();
        all.add("Example", &second).unwrap();
        let replacement = all.list()[1].kind;
        assert_ne!(replacement, original);
        assert!(all.refuse(original).is_some());
        all.remove(replacement).unwrap();
        // Undo is identified by the original name and command, even after another removal.
        all.add("Example", &first).unwrap();
        assert_eq!(all.list()[1].kind, original);
        all.remove(original).unwrap();
        let saved = std::fs::read_to_string(&all.file).unwrap();
        assert!(!saved.contains("--pretend-"));
        let reopened = OwnAgents::open(dir.path());
        reopened.add("Example!", &second).unwrap();
        assert!(reopened.refuse(original).is_some());
        assert!(reopened.refuse(replacement).is_some());
    }

    #[test]
    fn undo_preserves_an_existing_agents_id_and_off_switch() {
        let _guard = lock(&LIST);
        let dir = tempfile::tempdir().unwrap();
        let command = format!(
            "\"{}\" --pretend-old",
            std::env::current_exe().unwrap().display()
        );
        let legacy = serde_json::json!({
            "opencode": false,
            "own": [{"id":"example-2", "name":"Example", "command":command, "on":false}]
        });
        std::fs::write(dir.path().join("agents.json"), legacy.to_string()).unwrap();
        let all = OwnAgents::open(dir.path());
        let original = AgentKind::Acp(AcpId::new("example-2").unwrap());
        assert_eq!(all.list()[1].kind, original);
        lock(&all.told).insert(original);
        all.remove(original).unwrap();
        all.add("Example", &command).unwrap();
        assert_eq!(all.list()[1].kind, original);
        assert!(all.refuse(original).is_some());
        assert!(!lock(&all.told).contains(&original));
    }

    #[test]
    fn a_legacy_list_cannot_reassign_an_unknown_removed_agent() {
        let _guard = lock(&LIST);
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("agents.json"), r#"{"own":[]}"#).unwrap();
        let all = OwnAgents::open(dir.path());
        let command = format!(
            "\"{}\" --pretend-new",
            std::env::current_exe().unwrap().display()
        );
        all.add("Example", &command).unwrap();
        let removed = AgentKind::Acp(AcpId::new("example").unwrap());
        assert!(all.refuse(removed).is_some());
    }

    #[tokio::test]
    async fn a_step_without_asking_is_kept_on_disk_at_once() {
        let _guard = lock(&LIST);
        let dir = tempfile::tempdir().unwrap();
        let e = Engine::open(dir.path(), true).unwrap();
        let command = format!(
            "\"{}\" --pretend-unasked",
            std::env::current_exe().unwrap().display()
        );
        e.own.add("Unasked keeper", &command).unwrap();
        let kind = e.own.list()[1].kind;
        agents::saw_unasked(kind);
        // No agent check ran in between: a restart now still knows it.
        let saved: serde_json::Value =
            serde_json::from_slice(&std::fs::read(dir.path().join("agents.json")).unwrap())
                .unwrap();
        assert_eq!(saved["own"][0]["unasked"], true);
    }

    #[test]
    fn an_id_is_made_of_the_name() {
        assert_eq!(id("My agent!", |_| false), "my-agent");
        assert_eq!(id("My agent", |i| i == "my-agent"), "my-agent-2");
        assert_eq!(id("\u{fc}\u{f1}", |_| false), "agent");
    }
}
