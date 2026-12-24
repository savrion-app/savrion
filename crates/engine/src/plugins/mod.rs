//! Plugins, the simple part: one list of the skills, tool servers (MCP) and plugins that the user has in Claude Code and
//! Codex, with a switch for everywhere and one for each project. Off means that Savrion starts an agent without it, with
//! options at the start (`agents::Plugs`). No file of an agent changes. The only exception is a server that the user adds with
//! the agent's own command, after reading that command.
//!
//! The choices are in `plugins.json`, and what was heard about servers in `plugins-seen.json`.

mod brought;
mod link;
mod read;
mod same;
mod sign;
mod skills;
#[cfg(test)]
mod tests;

use crate::engine::{Asker, Engine, blocking, disk};
use crate::hub::lock;
use crate::{problem, time};
use agents::{Plugs, Server};
use protocol::*;
use read::{Found, Homes, Item};
pub use same::Other;
use serde::{Deserialize, Serialize};
use std::collections::hash_map::DefaultHasher;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use tokio::sync::Notify;

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    /// Off everywhere, by the id of a row.
    off: BTreeSet<String>,
    /// Plugins of Codex that the user switched on. Those are off until then: they only work since Codex can hold their steps.
    on: BTreeSet<String>,
    /// What a project says otherwise.
    projects: BTreeMap<Id, BTreeMap<String, bool>>,
    added: Vec<Added>,
}

#[derive(Clone, Serialize, Deserialize)]
struct Added {
    server: Server,
    /// Who gets it. `written`: it's in their own settings, put there by their own command.
    agents: Vec<AgentKind>,
    written: bool,
}

impl Added {
    fn id(&self) -> String {
        id_of(&self.server.name)
    }
}

fn id_of(server: &str) -> String {
    format!("server:{}", server.to_lowercase())
}

impl Kept {
    fn on(&self, id: &str, project: Option<&Id>) -> bool {
        let here = project.and_then(|p| self.projects.get(p)?.get(id));
        here.copied().unwrap_or_else(|| self.everywhere(id))
    }

    fn everywhere(&self, id: &str) -> bool {
        if id.starts_with(CODEX_PLUGIN) {
            self.on.contains(id)
        } else {
            !self.off.contains(id)
        }
    }

    /// Also off when its plugin is.
    fn item_on(&self, i: &Item, project: Option<&Id>) -> bool {
        if read::poses(i) {
            return false;
        }
        let plugin = match &i.from {
            PlugFrom::Plugin { name } => {
                let kind = if i.agent == AgentKind::Codex {
                    CODEX_PLUGIN
                } else {
                    "plugin:"
                };
                self.on(&format!("{kind}{}", name.to_lowercase()), project)
            }
            _ => true,
        };
        plugin && self.on(&i.id, project)
    }
}

const CODEX_PLUGIN: &str = "codex-plugin:";

/// The last one that was taken out, with what the switches said of it.
struct Gone {
    added: Added,
    off: bool,
    projects: Vec<(Id, bool)>,
}

#[derive(Default)]
pub struct Plugins {
    homes: Homes,
    /// Where the homes are, for agents that run only to look: a test has its own.
    env: Vec<(AgentKind, (String, String))>,
    fake: bool,
    data: PathBuf,
    kept: Mutex<Kept>,
    /// By agent and by the name that the agent gives a server.
    seen: Mutex<BTreeMap<String, PlugSeen>>,
    /// What agents said they know, whole. The window gets it without what is off.
    skills: Mutex<Vec<SkillList>>,
    gone: Mutex<Option<Gone>>,
    /// The sign-in that waits for the browser now.
    signing: Mutex<Option<Arc<Notify>>>,
    /// How often one began or ended: an agent that runs then starts again, with the next message.
    signs: AtomicU64,
    /// What the user said about what projects bring along.
    brought: brought::Kept,
    /// Skills and plugins that were added here.
    added: skills::Added,
}

fn word(agent: AgentKind) -> &'static str {
    if agent == AgentKind::Codex {
        "codex"
    } else {
        "claude"
    }
}
fn seen_as(agent: AgentKind, key: &str) -> String {
    format!("{}:{key}", word(agent))
}
fn name(agent: AgentKind) -> &'static str {
    if agent == AgentKind::Codex {
        "Codex"
    } else {
        "Claude Code"
    }
}

impl Plugins {
    pub fn open(data: &Path, fake: bool) -> Plugins {
        let var = |name| {
            std::env::var_os(name)
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
        };
        // Tests and a second Savrion never read the settings of the user.
        let own = !fake && var("SAVRION_DATA").is_none();
        let home = || var(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).filter(|_| own);
        let (test_claude, test_codex) = (var("SAVRION_PLUGS_CLAUDE"), var("SAVRION_PLUGS_CODEX"));
        let moved = var("CLAUDE_CONFIG_DIR").filter(|_| own && var("CLAUDECODE").is_none());
        let claude = test_claude.clone().or_else(|| moved.clone());
        let homes = Homes {
            claude_list: claude.clone().or_else(home).map(|h| h.join(".claude.json")),
            claude: claude.or_else(|| Some(home()?.join(".claude"))),
            codex: test_codex
                .clone()
                .or_else(|| var("CODEX_HOME").filter(|_| own))
                .or_else(|| Some(home()?.join(".codex"))),
            shared: home().map(|h| h.join(".agents/skills")),
        };
        let one = |agent, name: &str, at: Option<PathBuf>| {
            Some((
                agent,
                (name.to_string(), at?.to_string_lossy().into_owned()),
            ))
        };
        let env = [
            one(AgentKind::Claude, "CLAUDE_CONFIG_DIR", test_claude),
            one(AgentKind::Codex, "CODEX_HOME", test_codex),
        ];
        Plugins {
            homes,
            env: env.into_iter().flatten().collect(),
            fake,
            data: data.into(),
            kept: Mutex::new(computer::load(&data.join("plugins.json")).unwrap_or_default()),
            seen: Mutex::new(computer::load(&data.join("plugins-seen.json")).unwrap_or_default()),
            skills: Mutex::new(computer::load(&data.join("skills.json")).unwrap_or_default()),
            gone: Mutex::default(),
            signing: Mutex::default(),
            signs: AtomicU64::default(),
            brought: brought::Kept::open(data),
            added: skills::Added::open(data),
        }
    }

    fn change(&self, how: impl FnOnce(&mut Kept)) -> Result<(), Problem> {
        let mut kept = lock(&self.kept);
        let mut new = kept.clone();
        how(&mut new);
        let text = serde_json::to_vec_pretty(&new).map_err(disk)?;
        computer::save(&self.data.join("plugins.json"), &text).map_err(disk)?;
        *kept = new;
        Ok(())
    }

    fn env_of(&self, agent: AgentKind) -> Vec<(String, String)> {
        self.env
            .iter()
            .filter(|(a, _)| *a == agent)
            .map(|(_, e)| e.clone())
            .collect()
    }

    /// What the switches say, with everything off that changed since the user said yes to it.
    fn kept_now(&self, agent: AgentKind) -> Kept {
        let mut kept = lock(&self.kept).clone();
        for id in self.added.waiting(agent) {
            kept.projects.values_mut().for_each(|p| {
                p.remove(&id);
            });
            kept.off.insert(id);
        }
        kept
    }

    /// Changes when what an agent of this project would start with can be different.
    pub fn stamp(&self, project: &Id) -> u64 {
        let kept = lock(&self.kept);
        let mut h = DefaultHasher::new();
        (
            &kept.off,
            &kept.on,
            kept.projects.get(project),
            self.brought.stamp(project),
        )
            .hash(&mut h);
        serde_json::to_string(&kept.added)
            .unwrap_or_default()
            .hash(&mut h);
        // Only when there is something, so a message that was planned in Savrion 0.1 isn't one with other plugins now.
        let new = (self.added.stamp(), self.signs.load(Ordering::Relaxed));
        if new != Default::default() {
            new.hash(&mut h);
        }
        h.finish()
    }

    /// What an agent starts without and with. Reads the files of now: Codex doesn't start when it has to leave out something
    /// that isn't there. Takes a few milliseconds, so not on the thread of a worker. `env` can get more for the agent.
    pub fn for_start(
        &self,
        agent: AgentKind,
        project: &Id,
        folder: &Path,
        other: Option<&Other>,
        env: &mut Vec<(String, String)>,
    ) -> Result<Plugs, Problem> {
        if !matches!(agent, AgentKind::Claude | AgentKind::Codex) {
            return Ok(Plugs::default());
        }
        let kept = self.kept_now(agent);
        let homes = other.map_or_else(|| self.homes.clone(), |o| o.homes(agent, &self.homes));
        // A task without a project has nobody's files in its folder but its own.
        let found = read::read(&homes, (!project.is_empty()).then_some(folder));
        let mut out = plugs(&kept, &found, agent, Some(project), |_| false);
        let on = |i: &Item| kept.item_on(i, Some(project));
        if let Some(other) = other {
            same::settle(agent, other, &self.homes).map_err(disk)?;
            if other.same {
                same::give(
                    &mut out,
                    env,
                    agent,
                    &found,
                    &read::read(&self.homes, None),
                    &self.homes,
                    on,
                );
            }
        }
        if !project.is_empty() {
            let things = self
                .brought
                .things(project, &read::in_project(folder), folder);
            let own = |name: &str| {
                found.items.iter().any(|i| {
                    i.agent == agent && i.kind == PlugKind::Server && !i.brought && i.key == name
                })
            };
            brought::give(
                &mut out,
                agent,
                &things,
                folder,
                &self.data.join("brought").join(project),
                on,
                own,
            )?;
        }
        Ok(out)
    }

    /// Where the usual account of an agent keeps its settings.
    pub fn home(&self, agent: AgentKind) -> Option<PathBuf> {
        if agent == AgentKind::Codex {
            self.homes.codex.clone()
        } else {
            self.homes.claude.clone()
        }
    }

    /// What an agent has with another account, from its files.
    pub fn has(&self, agent: AgentKind, other: &Other) -> AccountHas {
        // So that what is told is true at once.
        let _ = same::settle(agent, other, &self.homes);
        let own = read::read(&other.homes(agent, &self.homes), None);
        same::has(agent, other, &own, &read::read(&self.homes, None))
    }

    fn things(&self, project: &Project) -> Vec<brought::Thing> {
        let top = Path::new(&project.folder);
        self.brought
            .things(&project.id, &read::in_project(top), top)
    }

    /// Names that the `/` menu leaves out.
    fn hidden(&self, agent: AgentKind, project: &Project) -> HashSet<String> {
        let kept = self.kept_now(agent);
        if agent != AgentKind::Codex
            && kept.off.is_empty()
            && kept
                .projects
                .get(&project.id)
                .is_none_or(BTreeMap::is_empty)
        {
            return HashSet::new();
        }
        let found = read::read(&self.homes, Some(Path::new(&project.folder)));
        let id = Some(&project.id);
        let (mut off, mut on) = (HashSet::new(), HashSet::new());
        for i in found
            .items
            .iter()
            .filter(|i| i.agent == agent && !i.never && !i.off)
        {
            let own = matches!(i.kind, PlugKind::Skill) && i.stuck.is_none();
            let names = match i.kind {
                PlugKind::Skill if own => vec![i.name.clone(), i.key.clone()],
                PlugKind::Plugin => i.gives.clone(),
                _ => continue,
            };
            if kept.item_on(i, id) {
                &mut on
            } else {
                &mut off
            }
            .extend(names);
        }
        // Two things can have one name, and then the one that is on still shows it.
        off.retain(|n| !on.contains(n));
        off
    }
}

/// `only`: for a look at a few servers, those that start although they are off.
fn plugs(
    kept: &Kept,
    found: &Found,
    agent: AgentKind,
    project: Option<&Id>,
    only: impl Fn(&str) -> bool,
) -> Plugs {
    let mut out = Plugs::default();
    let mut own = HashSet::new();
    for i in found
        .items
        .iter()
        .filter(|i| i.agent == agent && !i.never && !i.off)
    {
        if i.kind == PlugKind::Server {
            own.insert(i.key.to_lowercase());
        }
        // `codex_plugins` does what is in a plugin: the user can have a server of the same name.
        let inner = agent == AgentKind::Codex && matches!(i.from, PlugFrom::Plugin { .. });
        let on = kept.item_on(i, project) || only(&i.id);
        if on || inner || i.kind == PlugKind::Skill && i.stuck.is_some() {
            continue;
        }
        match i.kind {
            PlugKind::Skill => out.skills.push(i.key.clone()),
            PlugKind::Server => out.servers.push(i.key.clone()),
            PlugKind::Plugin => out.plugins.push(i.key.clone()),
        }
    }
    if agent == AgentKind::Codex {
        codex_plugins(kept, found, project, &mut out);
    }
    for a in &kept.added {
        let wanted =
            !a.written && a.agents.contains(&agent) && (kept.on(&a.id(), project) || only(&a.id()));
        // The user made one with the same name over there. Theirs counts.
        if wanted && a.server.unfit(agent).is_none() && !own.contains(&a.server.name.to_lowercase())
        {
            out.added.push(a.server.clone());
        }
    }
    for l in [&mut out.skills, &mut out.servers, &mut out.plugins] {
        l.sort();
        l.dedup();
    }
    out
}

/// Codex has all of its plugins or none. What is in one that is off is switched off by itself.
fn codex_plugins(kept: &Kept, found: &Found, project: Option<&Id>, out: &mut Plugs) {
    out.plugins.clear();
    let all = || {
        found
            .items
            .iter()
            .filter(|i| i.agent == AgentKind::Codex && !i.off)
    };
    let plugins = || all().filter(|i| i.kind == PlugKind::Plugin);
    let inner = |i: &&Item| matches!(i.from, PlugFrom::Plugin { .. });
    // The names of servers in a plugin only exist while Codex starts with plugins, and it refuses to start otherwise.
    let names: HashSet<&String> = all()
        .filter(|i| i.kind == PlugKind::Server && i.from == PlugFrom::You)
        .map(|i| &i.key)
        .collect();
    out.servers.retain(|n| names.contains(n));
    if !plugins().any(|i| kept.on(&i.id, project)) {
        return;
    }
    // One that can't be read could bring anything.
    if plugins().any(|i| i.file.is_none() && !kept.on(&i.id, project)) {
        return;
    }
    out.with_plugins = true;
    for p in plugins().filter(|i| !kept.on(&i.id, project)) {
        // All versions that are there: Codex chooses one by itself.
        let home = p.file.as_ref().and_then(|f| f.parent());
        out.skills_at
            .extend(home.map(brought::texts).unwrap_or_default());
    }
    for s in all().filter(inner).filter(|i| !kept.item_on(i, project)) {
        match (s.kind, &s.file) {
            (PlugKind::Skill, Some(file)) => out.skills_at.push(file.clone()),
            (PlugKind::Server, _)
                if !names.contains(&s.key) && !out.raw.iter().any(|(n, _)| *n == s.key) =>
            {
                out.raw.push((s.key.clone(), agents::off()))
            }
            _ => {}
        }
    }
    out.skills_at.sort();
    out.skills_at.dedup();
}

// ---------- what agents say

/// The skills an agent said it knows, for `/`. It leaves out what is off itself, so the last whole list is kept beside it.
pub fn skills_heard(e: &Engine, project: &Id, agent: AgentKind, mut skills: Vec<Skill>) {
    let hidden = e
        .hub
        .project(project)
        .map(|p| e.plugins.hidden(agent, &p))
        .unwrap_or_default();
    {
        let mut all = lock(&e.plugins.skills);
        if let Some(old) = all
            .iter()
            .find(|l| l.project == *project && l.agent == agent)
        {
            let lost = old.skills.iter().filter(|s| hidden.contains(&s.name));
            skills.extend(lost.cloned().collect::<Vec<_>>());
        }
        skills.sort_by_key(|s| s.name.to_lowercase());
        skills.dedup_by(|a, b| a.name == b.name);
        let list = SkillList {
            project: project.clone(),
            agent,
            skills,
        };
        if !all.contains(&list) {
            all.retain(|l| l.project != *project || l.agent != agent);
            all.push(list);
            if let Ok(text) = serde_json::to_vec(&*all) {
                let _ = computer::save(&e.plugins.data.join("skills.json"), &text);
            }
        }
    }
    show_skills(e, Some(project));
}

fn filter_skills(skills: &mut Vec<Skill>, hidden: impl FnOnce() -> HashSet<String>) {
    // Discovering hidden skills can read both agent homes and the project.
    // Still publish an empty list to clear an earlier one.
    if skills.is_empty() {
        return;
    }
    let hidden = hidden();
    skills.retain(|s| !hidden.contains(&s.name));
}

/// Gives the windows the lists as the switches want them.
pub fn show_skills(e: &Engine, project: Option<&Id>) {
    let all = lock(&e.plugins.skills).clone();
    let mut all: Vec<SkillList> = all
        .into_iter()
        .filter(|l| project.is_none_or(|p| l.project == *p))
        .collect();
    // One that was just added is there at once, also for an agent that didn't start in this project yet.
    for agent in e.plugins.added.agents() {
        for p in e.hub.projects() {
            if project.is_none_or(|only| p.id == *only)
                && !all.iter().any(|l| l.project == p.id && l.agent == agent)
            {
                all.push(SkillList {
                    project: p.id,
                    agent,
                    skills: vec![],
                });
            }
        }
    }
    for mut list in all {
        let Some(p) = e.hub.project(&list.project) else {
            continue;
        };
        filter_skills(&mut list.skills, || e.plugins.hidden(list.agent, &p));
        let kept = lock(&e.plugins.kept).clone();
        e.plugins
            .added
            .in_list(&mut list, |id| kept.on(id, Some(&p.id)));
        e.hub.change(Change::Skills { list });
    }
}

/// What a chat told about its servers.
pub fn heard(e: &Engine, agent: AgentKind, servers: Vec<(String, PlugState)>) {
    // Their reasons can have a piece of the settings in them.
    let bad = servers
        .iter()
        .any(|s| matches!(s.1, PlugState::Failed { .. }));
    let found = if bad {
        read::read(&e.plugins.homes, None)
    } else {
        Found::default()
    };
    e.plugins.saw(agent, servers, &found);
}

impl Plugins {
    fn saw(&self, agent: AgentKind, servers: Vec<(String, PlugState)>, found: &Found) {
        let mut seen = lock(&self.seen);
        for (key, mut state) in servers {
            if let PlugState::Failed { why } = &mut state {
                let of = found
                    .items
                    .iter()
                    .filter(|i| i.agent == agent && i.kind == PlugKind::Server);
                let secrets: Vec<String> = of.flat_map(|i| i.secrets.iter().cloned()).collect();
                *why = read::without(why, &secrets);
            }
            if key.len() <= 200 && seen.len() < 5000 {
                let key = seen_as(agent, &key);
                let sign = sign::after(seen.get(&key), &state);
                seen.insert(
                    key,
                    PlugSeen {
                        state,
                        at: time::now(),
                        sign,
                    },
                );
            }
        }
        self.save_seen(&seen);
    }

    fn save_seen(&self, seen: &BTreeMap<String, PlugSeen>) {
        if let Ok(text) = serde_json::to_vec(seen) {
            let _ = computer::save(&self.data.join("plugins-seen.json"), &text);
        }
    }
}

// ---------- the page

const ACCOUNT: &str = "It comes from your account at Claude. Switch it off there.";

impl Plugins {
    /// Everything there is, from files only.
    pub fn page(&self, project: Option<&Project>) -> PlugPage {
        let found = read::read(&self.homes, project.map(|p| Path::new(&p.folder)));
        let kept = lock(&self.kept).clone();
        let seen = lock(&self.seen).clone();
        let put = self.added.standings();
        let id = project.map(|p| &p.id);
        let said: BTreeMap<String, (BroughtState, Option<String>)> = match project {
            Some(p) => self
                .things(p)
                .into_iter()
                .map(|t| (t.shown.id, (t.shown.state, t.shown.no)))
                .collect(),
            None => BTreeMap::new(),
        };
        let mut rows: BTreeMap<String, Plug> = BTreeMap::new();
        let empty = |id: &str, kind, name: &str, about: &str| Plug {
            id: id.into(),
            kind,
            name: name.into(),
            about: about.into(),
            of: vec![],
            brings: vec![],
            everywhere: kept.everywhere(id),
            here: id_here(&kept, project, id),
            added: false,
        };
        for i in &found.items {
            let row = rows
                .entry(i.id.clone())
                .or_insert_with(|| empty(&i.id, i.kind, &i.name, &i.about));
            if row.about.is_empty() {
                row.about = i.about.clone();
            }
            // Twice in one agent: both say what they are, and the switch is the same.
            let written = kept
                .added
                .iter()
                .any(|a| a.written && a.id() == i.id && a.agents.contains(&i.agent));
            row.added |= written && i.from == PlugFrom::You;
            if i.kind == PlugKind::Plugin && row.brings.is_empty() {
                row.brings = brings(&found, i);
            }
            let with = matches!(i.from, PlugFrom::Plugin { .. })
                && kept.on(&i.id, id)
                && !kept.item_on(i, id);
            let brought = said.get(&i.id).filter(|_| i.brought).cloned();
            let (state, no) = brought.unzip();
            let here = i.file.as_deref().and_then(Path::parent);
            let put = put
                .iter()
                .find(|(agent, at, _)| *agent == i.agent && Some(at.as_path()) == here);
            row.added |= put.is_some_and(|p| p.2.ours)
                || i.kind == PlugKind::Plugin && self.added.plugin_here(&i.id);
            let changed = put.is_some_and(|p| p.2.waits);
            let state = state.or(changed.then_some(BroughtState::Changed));
            let never = i.never && state != Some(BroughtState::Yes) || changed;
            let no = no
                .flatten()
                .or_else(|| state.and_then(waits).map(Into::into));
            row.of.push(PlugOf {
                agent: i.agent,
                from: if written && i.from == PlugFrom::You {
                    PlugFrom::Written
                } else {
                    i.from.clone()
                },
                stuck: no.or(i
                    .stuck
                    .or(with.then_some("Its plugin is off, so this is too."))
                    .map(Into::into)),
                never,
                off: i.off,
                runs: i.runs.clone(),
                names: i.names.clone(),
                seen: seen
                    .get(&seen_as(i.agent, &i.key))
                    .filter(|_| i.kind == PlugKind::Server && !never)
                    .cloned(),
                brought: state,
            });
        }
        for a in kept.added.iter().filter(|a| !a.written) {
            let (online, about) = match &a.server.runs {
                agents::Runs::Address { url } => {
                    let host = url
                        .split_once("://")
                        .map_or("", |u| u.1)
                        .split('/')
                        .next()
                        .unwrap_or_default();
                    (
                        !read::is_here(host),
                        format!("Online, at {}", read::clean(host, 120)),
                    )
                }
                agents::Runs::Program { .. } => (false, "Runs a program on this computer".into()),
            };
            let about = if online {
                about
            } else {
                about.replace("Online, at", "On this computer, at")
            };
            let id = a.id();
            let row = rows
                .entry(id.clone())
                .or_insert_with(|| empty(&id, PlugKind::Server, &a.server.name, &about));
            row.added = true;
            for agent in &a.agents {
                let stuck = row.of.iter().any(|o| o.agent == *agent && !o.never);
                let stuck = stuck.then(|| {
                    format!(
                        "{} has one of its own with this name, and uses that.",
                        name(*agent)
                    )
                });
                let mut names: Vec<String> = a.server.names.clone();
                names.extend(a.server.headers.iter().map(|h| h.1.clone()));
                row.of.push(PlugOf {
                    agent: *agent,
                    from: PlugFrom::Savrion,
                    never: stuck.is_some(),
                    stuck,
                    off: false,
                    runs: Some(link::runs(&a.server)),
                    names,
                    seen: seen.get(&seen_as(*agent, &a.server.name)).cloned(),
                    brought: None,
                });
            }
        }
        // Only a chat can tell about these: they are in no file.
        for (key, s) in seen
            .iter()
            .filter_map(|(k, s)| Some((k.strip_prefix("claude:claude.ai ")?, s)))
        {
            let shown = read::clean(key, 80);
            let mut row = empty(
                &format!("server:claude.ai {}", key.to_lowercase()),
                PlugKind::Server,
                &shown,
                "Online, through your account at Claude",
            );
            row.of.push(PlugOf {
                agent: AgentKind::Claude,
                from: PlugFrom::Account,
                stuck: Some(ACCOUNT.into()),
                never: false,
                off: false,
                runs: None,
                names: vec![],
                seen: Some(s.clone()),
                brought: None,
            });
            rows.insert(row.id.clone(), row);
        }
        let mut plugs: Vec<Plug> = rows.into_values().collect();
        plugs.sort_by_key(|p| (p.name.to_lowercase(), p.id.clone()));
        let trouble = found.trouble.into_iter().take(20).map(|t| PlugTrouble {
            file: read::clean(&t.file, 300),
            ..t
        });
        PlugPage {
            plugs,
            trouble: trouble.collect(),
            ready: skills::ready(),
            skills: self.added.list(),
        }
    }

    fn switch(&self, id: &str, project: Option<&Id>, on: Option<bool>) -> Result<(), Problem> {
        if id.is_empty() || id.len() > 400 {
            return Err(problem("This isn’t in the list anymore.", None));
        }
        self.change(|k| match (project, on) {
            (None, Some(true)) if id.starts_with(CODEX_PLUGIN) => drop(k.on.insert(id.into())),
            (None, _) if id.starts_with(CODEX_PLUGIN) => drop(k.on.remove(id)),
            (None, Some(true)) => drop(k.off.remove(id)),
            (None, _) => drop(k.off.insert(id.into())),
            (Some(p), on) => {
                let everywhere = k.everywhere(id);
                let here = k.projects.entry(p.clone()).or_default();
                match on.filter(|on| *on != everywhere) {
                    Some(on) => drop(here.insert(id.into(), on)),
                    // The same as everywhere.
                    None => drop(here.remove(id)),
                }
                if here.is_empty() {
                    k.projects.remove(p);
                }
            }
        })
    }

    // ---------- adding and taking out

    /// Only after the user read the plan and said yes.
    async fn add(
        &self,
        text: &str,
        wanted: &str,
        shown: &str,
        agents: Vec<AgentKind>,
        write: bool,
        project: Option<&Project>,
    ) -> Result<(), Problem> {
        let (server, _) = link::parse(text, Some(wanted))?;
        if link::runs(&server) != shown {
            return Err(problem(
                "This would run something else than what you saw. Look at it once more.",
                None,
            ));
        }
        let mut to: Vec<AgentKind> = vec![];
        for a in agents {
            if !matches!(a, AgentKind::Claude | AgentKind::Codex) || to.contains(&a) {
                continue;
            }
            if let Some(why) = server.unfit(a) {
                return Err(problem(why, None));
            }
            to.push(a);
        }
        if to.is_empty() {
            return Err(problem("Choose at least one agent.", None));
        }
        self.free(&server.name, &to, project)?;
        let mut done = to.clone();
        let mut wrong = None;
        if write {
            let mut all = vec![];
            for a in &to {
                all.push((
                    *a,
                    server
                        .own_command(*a)
                        .map_err(|(_, why)| problem(&why, None))?,
                ));
            }
            done.clear();
            for (a, args) in all {
                match self.run_own(a, &args).await {
                    Ok(()) => done.push(a),
                    Err(p) => wrong = Some(p),
                }
            }
        }
        if !done.is_empty() {
            self.keep(
                Added {
                    server,
                    agents: done,
                    written: write,
                },
                project.map(|p| &p.id),
            )?;
        }
        wrong.map_or(Ok(()), Err)
    }

    async fn run_own(&self, agent: AgentKind, args: &[String]) -> Result<(), Problem> {
        match self.fake {
            true => Ok(()),
            false => agents::run_own(agent, args, &self.env_of(agent)).await,
        }
    }

    fn keep(&self, added: Added, only: Option<&Id>) -> Result<(), Problem> {
        self.change(|k| {
            let id = added.id();
            // Nothing that an earlier one with this name was told.
            k.off.remove(&id);
            k.projects.values_mut().for_each(|p| {
                p.remove(&id);
            });
            if let Some(p) = only {
                k.off.insert(id.clone());
                k.projects.entry(p.clone()).or_default().insert(id, true);
            }
            k.projects.retain(|_, p| !p.is_empty());
            k.added.push(added);
        })
    }

    fn free(
        &self,
        name: &str,
        agents: &[AgentKind],
        project: Option<&Project>,
    ) -> Result<(), Problem> {
        let found = read::read(&self.homes, project.map(|p| Path::new(&p.folder)));
        let id = id_of(name);
        let there = found
            .items
            .iter()
            .find(|i| i.id == id && !i.never && agents.contains(&i.agent));
        let who = match there {
            Some(i) => self::name(i.agent),
            None if lock(&self.kept).added.iter().any(|a| a.id() == id) => "Savrion",
            None => return Ok(()),
        };
        Err(problem(
            &format!("{who} already has one with the name {name}. Choose another name."),
            None,
        ))
    }

    /// Takes out what was added here, and nothing else.
    async fn remove(&self, id: &str) -> Result<(), Problem> {
        let added = lock(&self.kept)
            .added
            .iter()
            .find(|a| a.id() == id)
            .cloned();
        let added = added.ok_or_else(|| {
            problem(
                "This wasn’t added here, so it can’t be taken out here.",
                None,
            )
        })?;
        if added.written {
            let found = read::read(&self.homes, None);
            let key = &added.server.name;
            let mine = |a: &AgentKind| {
                found.items.iter().find(|i| {
                    i.agent == *a
                        && i.kind == PlugKind::Server
                        && i.key == *key
                        && i.from == PlugFrom::You
                })
            };
            for a in &added.agents {
                // The user took it out over there already.
                if mine(a).is_none() && !self.fake {
                    continue;
                }
                let scope: &[&str] = if *a == AgentKind::Claude {
                    &["--scope", "user"]
                } else {
                    &[]
                };
                let words = ["mcp", "remove"].iter().chain(scope).map(|w| w.to_string());
                let args: Vec<String> = words.chain([key.clone()]).collect();
                self.run_own(*a, &args).await?;
            }
        }
        let stays = self.forget(&added).await;
        let mut gone = None;
        self.change(|k| {
            let projects = k
                .projects
                .iter()
                .filter_map(|(p, l)| Some((p.clone(), *l.get(id)?)));
            gone = Some(Gone {
                off: k.off.contains(id),
                projects: projects.collect(),
                added,
            });
            k.added.retain(|a| a.id() != id);
            k.off.remove(id);
            k.projects.values_mut().for_each(|p| {
                p.remove(id);
            });
            k.projects.retain(|_, p| !p.is_empty());
        })?;
        *lock(&self.gone) = gone;
        stays
    }

    async fn back(&self, id: &str) -> Result<(), Problem> {
        let gone = lock(&self.gone).take_if(|g| g.added.id() == id);
        let gone =
            gone.ok_or_else(|| problem("This can’t be brought back anymore. Add it again.", None))?;
        self.free(&gone.added.server.name, &gone.added.agents, None)?;
        if gone.added.written {
            for a in &gone.added.agents {
                let args = gone
                    .added
                    .server
                    .own_command(*a)
                    .map_err(|(_, why)| problem(&why, None))?;
                self.run_own(*a, &args).await?;
            }
        }
        self.change(|k| {
            if gone.off {
                k.off.insert(id.into());
            }
            for (p, on) in gone.projects {
                k.projects.entry(p).or_default().insert(id.into(), on);
            }
            k.added.push(gone.added);
        })
    }

    // ---------- Check

    /// Starts only these, for a moment, also when they are off. What doesn't answer is told as that.
    async fn check(
        self: &Plugins,
        ids: &[String],
        project: Option<&Project>,
    ) -> Result<(), Problem> {
        let (kept, found) = (
            lock(&self.kept).clone(),
            read::read(&self.homes, project.map(|p| Path::new(&p.folder))),
        );
        let wanted = |id: &str| ids.iter().any(|i| i == id);
        let mut wrong = None;
        for agent in [AgentKind::Claude, AgentKind::Codex] {
            let (with, names) = only(&kept, &found, agent, project.map(|p| &p.id), wanted);
            if names.is_empty() {
                continue;
            }
            let said = match self.fake {
                true => Ok(pretend(&names)),
                false => agents::try_servers(agent, with, &names, &self.env_of(agent)).await,
            };
            match said {
                Ok(mut said) => {
                    for n in names {
                        if !said.iter().any(|(s, _)| *s == n) {
                            said.push((
                                n,
                                PlugState::Failed {
                                    why: "It didn’t answer in time.".into(),
                                },
                            ));
                        }
                    }
                    self.saw(agent, said, &found);
                }
                Err(p) => wrong = Some(p),
            }
        }
        wrong.map_or(Ok(()), Err)
    }
}

/// What an agent starts with for a look at these servers alone, also when they are off, and their names there.
fn only(
    kept: &Kept,
    found: &Found,
    agent: AgentKind,
    project: Option<&Id>,
    wanted: impl Fn(&str) -> bool,
) -> (Plugs, Vec<String>) {
    let all = || {
        found
            .items
            .iter()
            .filter(|i| i.agent == agent && i.kind == PlugKind::Server && !i.never && !i.off)
    };
    let own = all().filter(|i| wanted(&i.id));
    let mut names: Vec<String> = own.map(|i| i.key.clone()).collect();
    let mut with = plugs(kept, found, agent, project, &wanted);
    with.added.retain(|s| wanted(&id_of(&s.name)));
    names.extend(with.added.iter().map(|s| s.name.clone()));
    names.sort();
    names.dedup();
    // None of the others starts, also not one that is on.
    with.servers = all()
        .map(|i| i.key.clone())
        .filter(|k| !names.contains(k))
        .collect();
    with.servers.sort();
    with.servers.dedup();
    (with, names)
}

/// With `--fake` nothing starts. The name of a server says how it is.
fn pretend(names: &[String]) -> Vec<(String, PlugState)> {
    let state = |n: &String| match n {
        n if n.contains("broken") => PlugState::Failed {
            why: "It stopped as soon as it started.".into(),
        },
        n if n.contains("account") => PlugState::SignIn {
            how: format!("claude mcp login {n}"),
        },
        _ => PlugState::Works,
    };
    names.iter().map(|n| (n.clone(), state(n))).collect()
}

/// Why something of the project isn't used yet.
fn waits(state: BroughtState) -> Option<&'static str> {
    match state {
        BroughtState::Asks => Some(
            "This project brings it along. Claude Code and Codex start without it until you say yes.",
        ),
        BroughtState::Changed => {
            Some("It changed after your yes, so it isn’t used until you look at it again.")
        }
        BroughtState::No => Some("You said no to it for this project."),
        BroughtState::Yes => None,
    }
}

fn id_here(kept: &Kept, project: Option<&Project>, id: &str) -> Option<bool> {
    kept.projects.get(&project?.id)?.get(id).copied()
}

fn brings(found: &Found, plugin: &Item) -> Vec<String> {
    let mine = |i: &&Item| {
        i.agent == plugin.agent
            && matches!(&i.from, PlugFrom::Plugin { name } if plugin.key.split('@').next() == Some(name))
    };
    let skills = found
        .items
        .iter()
        .filter(mine)
        .filter(|i| i.kind == PlugKind::Skill)
        .count();
    let say = |n: usize, one: &str, more: &str| {
        (n > 0).then(|| {
            if n == 1 {
                format!("1 {one}")
            } else {
                format!("{n} {more}")
            }
        })
    };
    [
        say(skills, "skill", "skills"),
        say(plugin.servers, "tool server", "tool servers"),
    ]
    .into_iter()
    .flatten()
    .collect()
}

impl Plugins {
    fn brings(&self, project: Option<&Project>) -> Brought {
        let things = project.map(|p| self.things(p)).unwrap_or_default();
        let stamp = brought::stamp(&things);
        Brought {
            project: project.map(|p| p.id.clone()).unwrap_or_default(),
            items: things.into_iter().map(|t| t.shown).collect(),
            stamp,
        }
    }
}

// ---------- calls of the window

pub fn call(e: &Arc<Engine>, call: Call, to: Asker) {
    let e = e.clone();
    tokio::spawn(async move { to.reply(answer(&e, call).await) });
}

async fn answer(e: &Arc<Engine>, call: Call) -> Result<Reply, Problem> {
    let find = |id: &Option<Id>| match id {
        Some(id) => e
            .hub
            .project(id)
            .map(Some)
            .ok_or_else(|| problem("This project is gone.", None)),
        None => Ok(None),
    };
    let project = match call {
        Call::PluginsRead { project } => find(&project)?,
        Call::PluginsLook { text, name } => {
            return blocking(move || {
                let (server, notes) = link::parse(&text, name.as_deref())?;
                let there = |n: &str| std::env::var_os(n).is_some_and(|v| !v.is_empty());
                Ok(Reply::PluginPlan {
                    plan: link::plan(&server, notes, there),
                })
            })
            .await;
        }
        Call::PluginsSwitch { id, project, on } => {
            let p = find(&project)?;
            let e = e.clone();
            blocking(move || {
                e.plugins.switch(&id, project.as_ref(), on)?;
                show_skills(&e, project.as_ref());
                Ok(())
            })
            .await?;
            p
        }
        Call::BroughtRead { project } => {
            let (e, p) = (e.clone(), find(&Some(project))?);
            return blocking(move || {
                Ok(Reply::Brings {
                    brought: e.plugins.brings(p.as_ref()),
                })
            })
            .await;
        }
        Call::BroughtAnswer {
            project,
            stamp,
            yes,
            no,
        } => {
            let (e, p) = (e.clone(), find(&Some(project))?);
            return blocking(move || {
                if let Some(p) = &p {
                    e.plugins.brought.answer(
                        &e.plugins.data,
                        &p.id,
                        &e.plugins.things(p),
                        &stamp,
                        &yes,
                        &no,
                    )?;
                }
                Ok(Reply::Brings {
                    brought: e.plugins.brings(p.as_ref()),
                })
            })
            .await;
        }
        Call::PluginsCheck { ids, project } => {
            let p = find(&project)?;
            e.plugins.check(&ids, p.as_ref()).await?;
            p
        }
        Call::PluginsSignIn { id, agent, project } => {
            let p = find(&project)?;
            let page = |url| {
                e.hub.change(Change::PlugSignIn {
                    id: id.clone(),
                    agent,
                    url,
                })
            };
            e.plugins.sign_in(&id, agent, p.as_ref(), page).await?;
            p
        }
        Call::PluginsSignInStop {} => {
            e.plugins.stop_sign_in();
            return Ok(Reply::Done);
        }
        Call::PluginsSignOut { id, agent, project } => {
            let p = find(&project)?;
            e.plugins.sign_out(&id, agent, p.as_ref()).await?;
            p
        }
        Call::PluginsAdd {
            text,
            name,
            runs,
            agents,
            write,
            project,
        } => {
            let p = find(&project)?;
            e.plugins
                .add(&text, &name, &runs, agents, write, p.as_ref())
                .await?;
            p
        }
        Call::PluginsRemove { id, project } => {
            let p = find(&project)?;
            if e.plugins.has_added(&id) {
                skills::remove(e, &id).await?;
                show_skills(e, None);
            } else {
                e.plugins.remove(&id).await?;
            }
            p
        }
        Call::PluginsBack { id, project } => {
            let p = find(&project)?;
            if e.plugins.gone_skill(&id) {
                skills::back(e, &id).await?;
                show_skills(e, None);
            } else {
                e.plugins.back(&id).await?;
            }
            p
        }
        Call::SkillsLook { from } => return skills::look(e, from).await,
        Call::SkillsAdd {
            stamp,
            skills,
            agents,
            project,
        } => {
            let p = find(&project)?;
            skills::add(e, stamp, skills, agents, project).await?;
            show_skills(e, None);
            p
        }
        _ => return Err(problem("This doesn’t work yet.", None)),
    };
    let e = e.clone();
    blocking(move || {
        Ok(Reply::Plugins {
            page: e.plugins.page(project.as_ref()),
        })
    })
    .await
}
