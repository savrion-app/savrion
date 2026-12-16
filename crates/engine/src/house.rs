//! The user's own rules for every agent, such as "Answer in Dutch". They are kept in our data, never in a project. An
//! agent hears them along with a message of its task: with the first one, and again after they changed or after its memory
//! was made smaller. The chat shows only what the user wrote.

use crate::hub::lock;
use protocol::{AgentKind, HouseRule, Id, Problem, Reply, Task};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

#[derive(Serialize, Deserialize, Default)]
struct Kept {
    rules: Vec<HouseRule>,
    /// What the agent of each task was told last.
    #[serde(default)]
    told: HashMap<Id, (AgentKind, String)>,
}

pub struct House {
    file: PathBuf,
    kept: Mutex<Kept>,
}

impl House {
    pub fn open(data: &Path) -> Self {
        let file = data.join("rules.json");
        let kept = computer::load(&file);
        Self {
            file,
            kept: Mutex::new(kept.unwrap_or_default()),
        }
    }

    pub fn rules(&self) -> Vec<HouseRule> {
        lock(&self.kept).rules.clone()
    }

    /// Keeps the list as it is. One without words is left out.
    pub fn set(&self, rules: Vec<HouseRule>) -> Result<Reply, Problem> {
        let mut kept = lock(&self.kept);
        let mut new = rules;
        for r in &mut new {
            r.text = r.text.trim().to_string();
        }
        new.retain(|r| !r.text.is_empty());
        let old = std::mem::replace(&mut kept.rules, new);
        if let Err(e) = self.write(&kept) {
            kept.rules = old;
            return Err(crate::engine::disk(e));
        }
        Ok(Reply::Rules {
            rules: kept.rules.clone(),
        })
    }

    fn write(&self, kept: &Kept) -> std::io::Result<()> {
        computer::save(&self.file, &serde_json::to_vec_pretty(kept)?)
    }

    /// The message as the agent gets it: with the rules in front, when it doesn't know them yet. A message that starts
    /// with `/` or `$` is a command of the agent and goes as it is; the rules come with the next one.
    pub fn tell(&self, task: &Task, text: String) -> String {
        if text.starts_with(['/', '$']) {
            return text;
        }
        let mut kept = lock(&self.kept);
        let lines: Vec<String> = kept
            .rules
            .iter()
            .filter(|r| r.on && (r.projects.is_empty() || r.projects.contains(&task.project)))
            .map(|r| format!("- {}", r.text.replace('\n', "\n  ")))
            .collect();
        let now = lines.join("\n");
        let before = kept
            .told
            .get(&task.id)
            .filter(|(agent, _)| *agent == task.agent)
            .map_or("", |(_, told)| told.as_str());
        if before == now {
            return text;
        }
        let intro = match (before.is_empty(), now.is_empty()) {
            (_, true) => "The user's own rules that you were told before don't count anymore.",
            (true, _) => {
                "The user's own rules, from the settings of Savrion. Follow them in all you do, unless a message of the user says otherwise:"
            }
            _ => "The user changed their own rules. These take the place of the ones before:",
        };
        let out = format!("{intro}\n{now}\n\nThe user's message:\n{text}");
        kept.told.insert(task.id.clone(), (task.agent, now));
        // If this can't be written, the agent hears them once more after a restart.
        let _ = self.write(&kept);
        out
    }

    /// The agent may not know them anymore.
    pub fn forgot(&self, task: &Task) {
        let mut kept = lock(&self.kept);
        if kept.told.remove(&task.id).is_some() {
            let _ = self.write(&kept);
        }
    }

    /// Tasks that are gone need nothing kept.
    pub fn clean(&self, tasks: &[Id]) {
        let mut kept = lock(&self.kept);
        let before = kept.told.len();
        kept.told.retain(|id, _| tasks.contains(id));
        if kept.told.len() != before {
            let _ = self.write(&kept);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn task(id: &str, project: &str) -> Task {
        serde_json::from_value(serde_json::json!({
            "id": id, "project": project, "chat": "c", "title": "T", "agent": "claude", "model": null, "effort": null,
            "setting": "ask_me", "state": "working", "since": "2026-12-14T13:19:08Z", "created": "2026-12-14T13:19:08Z",
            "now": null, "lines": {"files":0,"added":0,"removed":0}, "seq": 0, "queue": [], "question": null,
            "problem": null, "merge": null, "context": null, "deleted": null
        }))
        .unwrap()
    }
    fn rule(text: &str, on: bool, projects: &[&str]) -> HouseRule {
        HouseRule {
            id: text.into(),
            text: text.into(),
            on,
            projects: projects.iter().map(|p| p.to_string()).collect(),
        }
    }

    #[test]
    fn an_agent_hears_the_rules_once_and_again_when_they_change() {
        let dir = tempfile::tempdir().unwrap();
        let (h, t) = (House::open(dir.path()), task("t", "p"));
        assert_eq!(h.tell(&t, "Hi".into()), "Hi");
        h.set(vec![
            rule("Answer in Dutch", true, &[]),
            rule("Off", false, &[]),
            rule("Elsewhere", true, &["q"]),
            rule("  ", true, &[]),
        ])
        .unwrap();
        assert_eq!(h.rules().len(), 3, "one without words is left out");
        let first = h.tell(&t, "Hi".into());
        assert!(
            first.contains("- Answer in Dutch\n") && first.ends_with("The user's message:\nHi")
        );
        assert!(!first.contains("Off") && !first.contains("Elsewhere"));
        assert_eq!(h.tell(&t, "More".into()), "More");
        // Also after a restart.
        let h = House::open(dir.path());
        assert_eq!(h.tell(&t, "More".into()), "More");
        // A command of the agent stays one.
        h.set(vec![rule("Short", true, &[])]).unwrap();
        assert_eq!(h.tell(&t, "/review".into()), "/review");
        assert!(h.tell(&t, "More".into()).contains("take the place"));
        h.forgot(&t);
        assert!(h.tell(&t, "More".into()).contains("- Short"));
        h.set(vec![]).unwrap();
        assert!(h.tell(&t, "More".into()).contains("don't count anymore"));
        assert_eq!(h.tell(&t, "More".into()), "More");
        h.clean(&[]);
        assert!(lock(&h.kept).told.is_empty());
    }
}
