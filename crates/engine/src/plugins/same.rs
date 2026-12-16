//! Another account that gets the skills, plugins, rules and tool servers of the usual one. Skills are links to the same
//! folders, plugins and servers go along when the agent starts, and the rules are one file that points to or repeats the
//! usual one. A server that has a value in its settings which can be a secret is left out: that isn't copied.

use super::read::{Found, Homes, Item};
use agents::Plugs;
use protocol::{AccountHas, AgentKind, PlugFrom, PlugKind};
use serde_json::Value;
use std::path::{Path, PathBuf};

/// The first line of a file with rules that Savrion made. One without it is the user's own and stays as it is.
const MARK: &str = "<!-- Made by Savrion: the same rules as your usual account. Savrion writes this file again at each start. -->";

/// The folder of an account, and whether it gets what the usual one has.
#[derive(Clone)]
pub struct Other {
    pub folder: PathBuf,
    pub same: bool,
}

impl Other {
    pub fn homes(&self, agent: AgentKind, usual: &Homes) -> Homes {
        let folder = Some(self.folder.clone());
        match agent {
            AgentKind::Codex => Homes {
                codex: folder,
                shared: usual.shared.clone(),
                ..Homes::default()
            },
            _ => Homes {
                claude_list: Some(self.folder.join(".claude.json")),
                claude: folder,
                ..Homes::default()
            },
        }
    }
}

fn rules(agent: AgentKind) -> &'static str {
    if agent == AgentKind::Codex {
        "AGENTS.md"
    } else {
        "CLAUDE.md"
    }
}

fn home(agent: AgentKind, homes: &Homes) -> Option<&Path> {
    if agent == AgentKind::Codex {
        homes.codex.as_deref()
    } else {
        homes.claude.as_deref()
    }
}

/// Puts the links and the rules in the folder of the account, or takes them out. Only touches what Savrion made.
pub fn settle(agent: AgentKind, other: &Other, usual: &Homes) -> std::io::Result<()> {
    let Some(from) = home(agent, usual) else {
        return Ok(());
    };
    let skills = other.folder.join("skills");
    // Those of before that aren't there anymore, or aren't wanted.
    let links = super::read::entries(&skills)
        .into_iter()
        .chain(FOLDERS.map(|f| other.folder.join(f)));
    for link in links.filter(|l| computer::leads_to(l).is_some_and(|to| to.starts_with(from))) {
        if !other.same || !link.is_dir() {
            computer::unlink_folder(&link)?;
        }
    }
    let (file, theirs) = (other.folder.join(rules(agent)), from.join(rules(agent)));
    let mine = std::fs::read_to_string(&file).ok();
    let made = mine.as_ref().is_some_and(|t| t.starts_with(MARK));
    let said = std::fs::read_to_string(&theirs)
        .ok()
        .filter(|t| other.same && !t.trim().is_empty());
    match said {
        Some(said) if mine.is_none() || made => {
            // Claude reads the file itself at this place, with everything that it names. Codex can't do that.
            let text = match agent {
                AgentKind::Codex => format!("{MARK}\n{said}"),
                _ => format!("{MARK}\n@{}\n", theirs.to_string_lossy().replace('\\', "/")),
            };
            if mine.as_ref() != Some(&text) {
                std::fs::create_dir_all(&other.folder)?;
                std::fs::write(&file, text)?;
            }
        }
        None if made => std::fs::remove_file(&file)?,
        _ => {}
    }
    if !other.same {
        return Ok(());
    }
    for skill in super::read::entries(&from.join("skills")) {
        let Some(name) = skill
            .file_name()
            .filter(|n| !n.to_string_lossy().starts_with('.'))
        else {
            continue;
        };
        let link = skills.join(name);
        if skill.is_dir() && std::fs::symlink_metadata(&link).is_err() {
            std::fs::create_dir_all(&skills)?;
            computer::link_folder(&link, &skill)?;
        }
    }
    for name in FOLDERS.into_iter().filter(|_| agent == AgentKind::Claude) {
        let (to, link) = (from.join(name), other.folder.join(name));
        if to.is_dir() && std::fs::symlink_metadata(&link).is_err() {
            std::fs::create_dir_all(&other.folder)?;
            computer::link_folder(&link, &to)?;
        }
    }
    Ok(())
}

/// Claude's own folders with one file for each thing. A link can only be to a whole folder.
const FOLDERS: [&str; 2] = ["commands", "agents"];

fn yours(found: &Found, agent: AgentKind, kind: PlugKind) -> impl Iterator<Item = &Item> {
    let mine = move |i: &&Item| {
        i.agent == agent && i.kind == kind && i.from == PlugFrom::You && !i.off && !i.never
    };
    found.items.iter().filter(mine)
}

/// Whether a server works with nothing but what may be told again: names of variables, and no values.
fn open(i: &Item) -> bool {
    let plain = |v: &Value| {
        v.as_str().is_some_and(|v| {
            v.is_empty() || v.contains("${") && v.split("${").skip(1).all(|p| p.contains('}'))
        })
    };
    let fine = ["env", "headers", "http_headers"].iter().all(|k| {
        i.raw[k]
            .as_object()
            .into_iter()
            .flatten()
            .all(|(_, v)| plain(v))
    });
    fine && !i.runs.as_deref().unwrap_or_default().contains('…')
}

/// Whether the account has plugins of its own. Claude can look in one place only.
fn own_plugins(own: &Found, agent: AgentKind) -> bool {
    own.items
        .iter()
        .any(|i| i.agent == agent && i.kind == PlugKind::Plugin)
}

/// What the agent gets besides what is in its own folder. `on`: the switches of the user.
pub fn give(
    out: &mut Plugs,
    env: &mut Vec<(String, String)>,
    agent: AgentKind,
    own: &Found,
    usual: &Found,
    homes: &Homes,
    on: impl Fn(&Item) -> bool,
) {
    let has = |key: &str| {
        own.items
            .iter()
            .any(|i| i.agent == agent && i.kind == PlugKind::Server && i.key == key)
    };
    for i in yours(usual, agent, PlugKind::Server).filter(|i| open(i) && on(i) && !has(&i.key)) {
        out.raw.push((i.key.clone(), i.raw.clone()));
    }
    if agent == AgentKind::Claude && !own_plugins(own, agent) {
        out.on = yours(usual, agent, PlugKind::Plugin)
            .filter(|i| on(i))
            .map(|i| i.key.clone())
            .collect();
        if let Some(home) = homes.claude.as_ref().filter(|_| !out.on.is_empty()) {
            env.push((
                "CLAUDE_CODE_PLUGIN_CACHE_DIR".into(),
                home.join("plugins").to_string_lossy().into_owned(),
            ));
        }
    }
}

/// What an agent has with this account, and with `same` what it lacks of the usual one.
pub fn has(agent: AgentKind, other: &Other, own: &Found, usual: &Found) -> AccountHas {
    let count = |found, kind| yours(found, agent, kind).count() as u32;
    let mut has = AccountHas {
        skills: count(own, PlugKind::Skill),
        plugins: count(own, PlugKind::Plugin),
        servers: count(own, PlugKind::Server),
        rules: std::fs::metadata(other.folder.join(rules(agent))).is_ok_and(|m| m.len() > 0),
        lacks: vec![],
    };
    if !other.same {
        return has;
    }
    let theirs: Vec<&Item> = yours(usual, agent, PlugKind::Server).collect();
    let (fine, secret): (Vec<_>, Vec<_>) = theirs.into_iter().partition(|i| open(i));
    has.servers += fine
        .iter()
        .filter(|f| {
            !own.items
                .iter()
                .any(|i| i.kind == PlugKind::Server && i.key == f.key)
        })
        .count() as u32;
    if !secret.is_empty() {
        let names = secret
            .iter()
            .map(|i| i.name.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        has.lacks.push(format!(
            "{names}: a key is in the settings, and Savrion doesn’t copy that"
        ));
    }
    let plugins = count(usual, PlugKind::Plugin);
    if plugins > 0 {
        match agent {
            AgentKind::Claude if !own_plugins(own, agent) => has.plugins = plugins,
            AgentKind::Claude => has.lacks.push(
                "Plugins: this account has its own, and Claude Code looks in one place only".into(),
            ),
            _ => has
                .lacks
                .push("Plugins: Codex can’t share them. Add them once more in this account".into()),
        }
    }
    has
}

#[cfg(test)]
#[path = "same_tests.rs"]
mod tests;
