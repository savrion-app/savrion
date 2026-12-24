//! Skills and plugins that people add in Savrion: one of our own, one from the catalogue, or one from a link or a folder.
//!
//! - **Look, then yes.** `look` gets the files and keeps them here. `add` only takes the stamp of what was shown, so what an agent
//!   gets is exactly what the user saw. Nothing of it runs on the way.
//! - **Where it goes.** A skill becomes a folder in the skills of Claude Code or Codex, so it also works outside Savrion. That is
//!   the only thing that is written there. `skills-added.json` knows each folder with a print of what was put in it.
//! - **Taking it out** moves only a folder that still is what was put there. One that the user changed is the user's.
//! - **A stranger's skill that changed** since the yes isn't used until the user looked at it again, as in `brought.rs`.
//! - **Plugins of the official collections** go through the agent's own command, and are only named in our file.

mod get;
mod look;
mod ready;
#[cfg(test)]
mod tests;

use super::{CODEX_PLUGIN, Plugins, name as agent_name, read};
use crate::engine::disk;
use crate::hub::lock;
use crate::{problem, time};
use get::{At, Kind, Link, Net, Place};
use look::{Files, Skill, on_disk, print};
use protocol::*;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

type Is<T> = Result<T, Problem>;

// ---------- what is kept

/// One folder that was put in the skills of one agent.
#[derive(Clone, Serialize, Deserialize)]
struct Put {
    /// The row on the page.
    id: String,
    name: String,
    /// One line for the `/` list.
    about: String,
    agent: AgentKind,
    folder: PathBuf,
    /// What was put there.
    print: String,
    /// What the user said yes to last. Another one than `print` when they said yes to a change.
    yes: String,
    from: Origin,
    at: Time,
}

/// A plugin that was added with the agent's own command.
#[derive(Clone, Serialize, Deserialize)]
struct Own {
    id: String,
    agent: AgentKind,
    /// As the agent names it: `name@market`.
    plugin: String,
    from: Origin,
    at: Time,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Origin {
    item: Option<String>,
    maker: Option<String>,
    source: String,
    version: Option<String>,
    licence: Option<String>,
    /// Not one of ours.
    outside: bool,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    skills: Vec<Put>,
    plugins: Vec<Own>,
}

enum What {
    Files(Vec<Skill>),
    Own(Vec<Own>),
    /// Folders that are there, with what they are now.
    Changed(Vec<(PathBuf, String)>),
}
struct Plan {
    stamp: String,
    from: Origin,
    about: Option<String>,
    what: What,
}

struct Gone {
    id: String,
    skills: Vec<(Put, PathBuf)>,
    plugins: Vec<Own>,
    off: bool,
    projects: Vec<(Id, bool)>,
}

#[derive(Default)]
pub struct Added {
    data: PathBuf,
    kept: Mutex<Kept>,
    plans: Mutex<Vec<Arc<Plan>>>,
    gone: Mutex<Option<Gone>>,
    /// One at a time: two at once could write in the same folder.
    one: Mutex<()>,
}

#[derive(PartialEq)]
enum Now {
    Missing,
    Same,
    /// With its print, when it still can be read as a skill.
    Changed(Option<String>),
}

fn now(put: &Put) -> Now {
    match on_disk(&put.folder) {
        None => Now::Missing,
        Some(Err(_)) => Now::Changed(None),
        Some(Ok(files)) => match print(&files) {
            p if p == put.print => Now::Same,
            p => Now::Changed(Some(p)),
        },
    }
}
/// A stranger's skill that is something else than what the user said yes to.
fn waits(put: &Put, now: &Now) -> bool {
    match now {
        Now::Missing => false,
        Now::Same => put.from.outside && put.yes != put.print,
        Now::Changed(p) => put.from.outside && p.as_ref() != Some(&put.yes),
    }
}
/// Its folder, and how the page calls it.
type SkillName<'a> = (&'a str, &'a str);

fn id_of(name: &str) -> String {
    format!("skill:{}", name.to_lowercase())
}

/// How one row of the page stands, for an item whose text is in `folder`.
pub struct Standing {
    pub ours: bool,
    pub waits: bool,
}

impl Added {
    pub fn open(data: &Path) -> Added {
        let kept = computer::load(&data.join("skills-added.json")).unwrap_or_default();
        Added {
            data: data.into(),
            kept: Mutex::new(kept),
            ..Added::default()
        }
    }

    fn save(&self, new: Kept) -> Is<()> {
        let text = serde_json::to_vec_pretty(&new).map_err(disk)?;
        computer::save(&self.data.join("skills-added.json"), &text).map_err(disk)?;
        *lock(&self.kept) = new;
        Ok(())
    }

    /// Changes with everything that is added, taken out or said yes to. Empty when nothing was added.
    pub fn stamp(&self) -> String {
        let kept = lock(&self.kept);
        if kept.skills.is_empty() && kept.plugins.is_empty() {
            return String::new();
        }
        serde_json::to_string(&*kept).unwrap_or_default()
    }

    /// Rows that are off for an agent, whatever the switches say: they changed since the yes.
    pub fn waiting(&self, agent: AgentKind) -> Vec<String> {
        let all = lock(&self.kept).skills.clone();
        all.into_iter()
            .filter(|p| p.agent == agent && p.from.outside && waits(p, &now(p)))
            .map(|p| p.id)
            .collect()
    }

    /// For each folder with a skill that came from here.
    pub fn standings(&self) -> Vec<(AgentKind, PathBuf, Standing)> {
        let all = lock(&self.kept).skills.clone();
        all.into_iter()
            .map(|p| {
                let now = now(&p);
                let s = Standing {
                    ours: now == Now::Same,
                    waits: waits(&p, &now),
                };
                (p.agent, p.folder, s)
            })
            .collect()
    }
    pub fn plugin_here(&self, id: &str) -> bool {
        lock(&self.kept).plugins.iter().any(|o| o.id == id)
    }

    /// What was added and is still there, for the page.
    pub fn list(&self) -> Vec<SkillAdded> {
        let kept = lock(&self.kept).clone();
        let mut all: Vec<SkillAdded> = vec![];
        let mut put =
            |id: &str, agent: AgentKind, from: &Origin, at: &Time, changed: bool, newer: bool| {
                match all.iter_mut().find(|a| a.id == id && a.item == from.item) {
                    Some(a) => {
                        a.agents.push(agent);
                        a.changed |= changed;
                        a.newer |= newer;
                    }
                    None => all.push(SkillAdded {
                        id: id.into(),
                        item: from.item.clone(),
                        maker: from.maker.clone(),
                        source: from.source.clone(),
                        version: from.version.as_deref().map(short),
                        licence: from.licence.clone(),
                        agents: vec![agent],
                        changed,
                        newer,
                        at: at.clone(),
                    }),
                }
            };
        for p in &kept.skills {
            let now = now(p);
            if now != Now::Missing {
                put(
                    &p.id,
                    p.agent,
                    &p.from,
                    &p.at,
                    now != Now::Same,
                    now == Now::Same && newer(p),
                );
            }
        }
        for o in &kept.plugins {
            put(&o.id, o.agent, &o.from, &o.at, false, false);
        }
        all
    }

    /// Adds what was put here to the `/` list of an agent, also before that agent ever started, and with our own short line.
    pub fn in_list(&self, list: &mut SkillList, on: impl Fn(&str) -> bool) {
        let all = lock(&self.kept).skills.clone();
        for p in all.into_iter().filter(|p| p.agent == list.agent) {
            let now = now(&p);
            if now == Now::Missing || waits(&p, &now) || !on(&p.id) {
                continue;
            }
            match list.skills.iter_mut().find(|s| s.name == p.name) {
                Some(s) if now == Now::Same && !p.about.is_empty() => s.about = p.about,
                Some(_) => {}
                None => list.skills.push(protocol::Skill {
                    name: p.name,
                    about: p.about,
                }),
            }
        }
        list.skills.sort_by_key(|s| s.name.to_lowercase());
    }
    pub fn agents(&self) -> Vec<AgentKind> {
        let mut all: Vec<AgentKind> = vec![];
        for p in &lock(&self.kept).skills {
            if !all.contains(&p.agent) {
                all.push(p.agent);
            }
        }
        all
    }

    fn keep_plan(&self, plan: Plan) {
        let mut all = lock(&self.plans);
        all.retain(|p| p.stamp != plan.stamp);
        // The one before stays too: a second window can have it open.
        if all.len() > 1 {
            all.remove(0);
        }
        all.push(Arc::new(plan));
    }
    fn plan(&self, stamp: &str) -> Is<Arc<Plan>> {
        let found = lock(&self.plans).iter().find(|p| p.stamp == stamp).cloned();
        found.ok_or_else(|| {
            problem(
                "This was looked at too long ago. Look at it once more.",
                None,
            )
        })
    }
}

/// A commit is only told by its beginning.
fn short(version: &str) -> String {
    if version.len() == 40 && version.chars().all(|c| c.is_ascii_hexdigit()) {
        version[..7].into()
    } else {
        read::clean(version, 40)
    }
}

pub fn ready() -> Vec<ReadySkill> {
    ready::all()
}

// ---------- the catalogue: the same file as the window has

#[derive(Deserialize)]
struct Listed {
    id: String,
    name: String,
    maker: String,
    about: String,
    source: String,
    licence: Option<String>,
    add: How,
}
#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum How {
    Files {
        repo: String,
        commit: String,
        paths: Vec<String>,
    },
    Own {
        claude: Option<Market>,
        codex: Option<Market>,
    },
}
#[derive(Deserialize)]
struct Market {
    market: Option<String>,
    plugin: String,
}

fn listed() -> &'static [Listed] {
    #[derive(Deserialize)]
    struct All {
        items: Vec<Listed>,
    }
    static ALL: OnceLock<Vec<Listed>> = OnceLock::new();
    ALL.get_or_init(|| {
        serde_json::from_str::<All>(include_str!("../../../../../catalogue/skills.json"))
            .map(|a| a.items)
            .unwrap_or_default()
    })
}
fn listed_one(id: &str) -> Is<&'static Listed> {
    listed()
        .iter()
        .find(|l| l.id == id)
        .ok_or_else(|| problem("This isn’t in the catalogue anymore.", None))
}

/// This Savrion knows another version than the one that is there.
fn newer(p: &Put) -> bool {
    let Some(item) = &p.from.item else {
        return false;
    };
    if let Some(id) = item.strip_prefix("savrion/") {
        return ready::get(id).is_some_and(|(files, ..)| print(&files) != p.print);
    }
    match listed().iter().find(|l| l.id == *item).map(|l| &l.add) {
        Some(How::Files { commit, .. }) => p.from.version.as_ref() != Some(commit),
        _ => false,
    }
}

// ---------- looking

fn empty(from: &Origin, kind: PlugKind, name: &str) -> SkillPlan {
    SkillPlan {
        stamp: String::new(),
        kind,
        name: name.into(),
        maker: from.maker.clone(),
        says: None,
        source: from.source.clone(),
        version: from.version.as_deref().map(short),
        licence: from.licence.clone(),
        skills: vec![],
        left: vec![],
        choices: vec![],
        commands: vec![],
        notes: vec![],
        no: None,
    }
}

fn stamp_of(plan: &SkillPlan, prints: &[String]) -> String {
    let mut hash = Sha256::new();
    let told = serde_json::to_string(plan).unwrap_or_default();
    for part in prints.iter().chain([&told]) {
        hash.update((part.len() as u64).to_le_bytes());
        hash.update(part.as_bytes());
    }
    look::hex(&hash.finalize()[..16])
}

/// Where this plugin has parts that Savrion doesn't take along.
fn left(place: &Place, top: &str, file: &serde_json::Value) -> Vec<String> {
    let start = if top.is_empty() {
        String::new()
    } else {
        format!("{top}/")
    };
    let has = |name: &str| {
        place.list.iter().any(|e| {
            e.path
                .strip_prefix(&start)
                .is_some_and(|p| p == name || name.ends_with('/') && p.starts_with(name))
        })
    };
    [
        (
            has(".mcp.json") || has("mcp.json") || !file["mcpServers"].is_null(),
            "its MCP servers",
        ),
        (has("hooks/") || !file["hooks"].is_null(), "its hooks"),
        (has("agents/") || !file["agents"].is_null(), "its subagents"),
        (
            has("commands/") || !file["commands"].is_null(),
            "its commands",
        ),
        (
            has(".lsp.json") || !file["lspServers"].is_null(),
            "its help for programming languages",
        ),
    ]
    .into_iter()
    .filter(|(there, _)| *there)
    .map(|(_, what)| what.to_string())
    .collect()
}

impl Plugins {
    /// The folder that a new skill of this agent goes in.
    fn root(&self, agent: AgentKind) -> Is<PathBuf> {
        let at = match agent {
            AgentKind::Claude => self.homes.claude.as_ref().map(|h| h.join("skills")),
            // `~/.agents/skills` is where Codex looks now. Its older place still counts, and a test has only that.
            AgentKind::Codex => self
                .homes
                .shared
                .clone()
                .or_else(|| self.homes.codex.as_ref().map(|h| h.join("skills"))),
            _ => None,
        };
        at.ok_or_else(|| {
            problem(
                &format!(
                    "Savrion doesn’t know where {} keeps its skills.",
                    agent_name(agent)
                ),
                None,
            )
        })
    }

    /// Whether this agent has another skill with this name, that didn't come from here or was changed.
    fn taken(&self, found: &read::Found, agent: AgentKind, s: &SkillName) -> bool {
        let Ok(folder) = self.root(agent).map(|r| r.join(s.0)) else {
            return false;
        };
        let mine = lock(&self.added.kept)
            .skills
            .iter()
            .find(|p| p.agent == agent && p.folder == folder)
            .cloned();
        if std::fs::symlink_metadata(&folder).is_ok() {
            return mine.is_none_or(|p| now(&p) != Now::Same);
        }
        found.items.iter().any(|i| {
            i.agent == agent
                && i.kind == PlugKind::Skill
                && i.from == PlugFrom::You
                && i.id == id_of(s.1)
        })
    }

    /// Everything but the plugins of a collection. `net`: asks the internet.
    fn look(&self, from: &SkillFrom, net: Net) -> Is<SkillPlan> {
        match from {
            SkillFrom::Ready { id } => {
                let (files, title, about) = ready::get(id)
                    .ok_or_else(|| problem("Savrion doesn’t have this skill.", None))?;
                let skill = look::skill(id, files).map_err(|why| problem(&why, None))?;
                let from = Origin {
                    item: Some(format!("savrion/{id}")),
                    maker: Some("Savrion".into()),
                    source: "Savrion".into(),
                    licence: Some("Apache-2.0".into()),
                    ..Origin::default()
                };
                Ok(self.planned(
                    empty(&from, PlugKind::Skill, title),
                    from,
                    Some(about.into()),
                    vec![skill],
                ))
            }
            SkillFrom::Listed { id } => {
                let l = listed_one(id)?;
                let How::Files {
                    repo,
                    commit,
                    paths,
                } = &l.add
                else {
                    return Err(problem("This one is added by the agent itself.", None));
                };
                let place = get::git_hub_place(net, repo, None, &paths[0], Some(commit))?;
                let from = Origin {
                    item: Some(l.id.clone()),
                    maker: Some(l.maker.clone()),
                    source: l.source.clone(),
                    version: Some(commit.clone()),
                    licence: l.licence.clone(),
                    outside: true,
                };
                let mut plan = empty(&from, PlugKind::Skill, &l.name);
                let skills = self.gather(net, &place, paths, &mut plan)?;
                Ok(self.planned(plan, from, Some(l.about.clone()), skills))
            }
            SkillFrom::Link { text } => match get::link(text)? {
                Link::GitHub {
                    repo,
                    rev,
                    path,
                    named,
                } => {
                    let place = get::git_hub_place(net, &repo, rev.as_deref(), &path, None)?;
                    let doubt = match (&rev, &place.at) {
                        (Some(rev), At::GitHub { commit, .. }) => {
                            get::doubt(net, &repo, rev, commit)
                        }
                        _ => None,
                    };
                    self.found(net, place, &path, named.as_deref(), doubt)
                }
                Link::File { url, host } => {
                    self.found(net, get::file_place(net, &url, &host)?, "", None, None)
                }
            },
            SkillFrom::Folder { path } => {
                self.found(net, get::folder_place(Path::new(path))?, "", None, None)
            }
            SkillFrom::Changed { id } => self.look_again(id),
        }
    }

    /// A place that the user named, of which nobody knows yet what is there. `doubt`: why it may not be from who it seems.
    fn found(
        &self,
        net: Net,
        place: Place,
        path: &str,
        named: Option<&str>,
        doubt: Option<&str>,
    ) -> Is<SkillPlan> {
        let source = match &place.at {
            At::GitHub { repo, .. } if path.is_empty() => format!("https://github.com/{repo}"),
            At::GitHub { repo, commit } => {
                format!("https://github.com/{repo}/tree/{commit}/{path}")
            }
            At::File { host, .. } => format!("https://{host}"),
            At::Folder(top) => top.to_string_lossy().into_owned(),
        };
        let mut from = Origin {
            source,
            outside: true,
            ..Origin::default()
        };
        match &place.at {
            At::GitHub { repo, commit } => {
                // The name of the project says nothing about who made this version of it.
                let maker = repo.split('/').next().filter(|_| doubt.is_none());
                from.maker = maker.map(Into::into);
                from.version = Some(commit.clone());
            }
            At::File { host, .. } => from.maker = Some(host.clone()),
            At::Folder(_) => {}
        }
        let last = |p: &str| p.rsplit('/').next().unwrap_or(p).to_string();
        let whole = match &place.at {
            At::GitHub { repo, .. } if path.is_empty() => last(repo),
            At::Folder(top) => top
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            _ => last(path),
        };
        let (dirs, plugin) = match get::which(&place, path, named)? {
            Kind::Several(dirs) => {
                let mut plan = empty(&from, PlugKind::Skill, &read::clean(&whole, 80));
                plan.notes.extend(doubt.map(Into::into));
                plan.choices = dirs
                    .iter()
                    .map(|d| SkillChoice {
                        name: read::clean(&last(d), 80),
                        from: place.deeper(d),
                    })
                    .collect();
                if let Some(name) = named {
                    plan.notes.push(format!(
                        "There is no single skill with the name {} here. Choose the one you want.",
                        read::clean(name, 80)
                    ));
                }
                return Ok(plan);
            }
            Kind::Skills { dirs, plugin } => (dirs, plugin),
        };
        let mut plan = empty(
            &from,
            if plugin.is_some() {
                PlugKind::Plugin
            } else {
                PlugKind::Skill
            },
            &read::clean(&whole, 80),
        );
        plan.notes.extend(doubt.map(Into::into));
        if let Some(top) = &plugin {
            let at = |f: &str| {
                if top.is_empty() {
                    f.to_string()
                } else {
                    format!("{top}/{f}")
                }
            };
            let file = [
                at(".claude-plugin/plugin.json"),
                at(".codex-plugin/plugin.json"),
            ]
            .into_iter()
            .find(|f| place.has(f).is_some_and(|e| !e.link && e.size < 1 << 20));
            let mut said = serde_json::Value::Null;
            if let Some(file) = file {
                said = place
                    .read(net, &[&file])?
                    .first()
                    .and_then(|b| serde_json::from_slice(b).ok())
                    .unwrap_or_default();
            }
            let text = |v: &serde_json::Value| {
                v.as_str()
                    .map(|s| read::clean(s, 80))
                    .filter(|s| !s.is_empty())
            };
            plan.name = text(&said["name"]).unwrap_or(plan.name);
            plan.says = text(&said["author"]["name"]).or_else(|| text(&said["author"]));
            from.licence = text(&said["license"]);
            plan.left = left(&place, top, &said);
        }
        let skills = self.gather(net, &place, &dirs, &mut plan)?;
        if let [one] = &skills[..] {
            if plugin.is_none() {
                plan.name = one.look.name.clone();
            }
            plan.says = plan.says.or_else(|| one.says.clone());
            from.licence = from.licence.or_else(|| one.licence.clone());
            if from.version.is_none() {
                from.version = one.version.clone();
            }
        }
        if from.licence.is_none() {
            from.licence = self.licence(net, &place, &dirs)?;
        }
        (plan.licence, plan.version) = (from.licence.clone(), from.version.as_deref().map(short));
        Ok(self.planned(plan, from, None, skills))
    }

    fn licence(&self, net: Net, place: &Place, dirs: &[String]) -> Is<Option<String>> {
        let is = |p: &str| {
            let (dir, name) = p.rsplit_once('/').unwrap_or(("", p));
            let name = name.to_lowercase();
            (dir.is_empty() || dirs.iter().any(|d| d == dir))
                && (name.starts_with("license") || name.starts_with("licence") || name == "copying")
        };
        // The nearest one counts.
        let mut all: Vec<&str> = place
            .list
            .iter()
            .filter(|e| !e.link && e.size < 200 << 10 && is(&e.path))
            .map(|e| e.path.as_str())
            .collect();
        all.sort_by_key(|p| std::cmp::Reverse(p.matches('/').count()));
        let Some(file) = all.first() else {
            return Ok(None);
        };
        let text = place.read(net, &[file])?.pop().unwrap_or_default();
        Ok(look::licence(&String::from_utf8_lossy(&text)))
    }

    /// The skills in these folders, whole. Looks at the names and sizes before it gets anything.
    fn gather(
        &self,
        net: Net,
        place: &Place,
        dirs: &[String],
        plan: &mut SkillPlan,
    ) -> Is<Vec<Skill>> {
        let single = dirs.len() == 1;
        let mut wanted: Vec<(&String, Vec<&get::Entry>)> = vec![];
        let (mut count, mut size) = (0, 0);
        for dir in dirs {
            let start = if dir.is_empty() {
                String::new()
            } else {
                format!("{dir}/")
            };
            // Hidden folders are for GitHub, for editors, or make a plugin of it. No skill uses them. In a project that is one
            // skill as a whole, hidden files are for others too.
            let own = |e: &&get::Entry| {
                e.path.strip_prefix(&start).is_some_and(|p| {
                    let mut parts = p.split('/').rev();
                    let name = parts.next().unwrap_or_default();
                    !parts.any(|p| p.starts_with('.') && p != "..")
                        && (!dir.is_empty() || !name.starts_with('.'))
                })
            };
            let mine: Vec<&get::Entry> = place.list.iter().filter(own).collect();
            if let Err(why) = look::fit(
                mine.iter()
                    .map(|e| (&e.path[start.len()..], e.size, e.link)),
            ) {
                self.refuse(plan, single, dir, why);
                continue;
            }
            count += mine.len();
            size += mine.iter().map(|e| e.size).sum::<u64>();
            wanted.push((dir, mine));
        }
        if count > get::FILES || size > get::BYTES {
            plan.no = Some(
                "Together these are too many files. Open one of its skills, and add that one."
                    .into(),
            );
            return Ok(vec![]);
        }
        let paths: Vec<&str> = wanted
            .iter()
            .flat_map(|w| w.1.iter().map(|e| e.path.as_str()))
            .collect();
        let mut got = place.read(net, &paths)?.into_iter();
        let mut all: Vec<Skill> = vec![];
        for (dir, mine) in wanted {
            let cut = if dir.is_empty() { 0 } else { dir.len() + 1 };
            let files: Files = mine
                .iter()
                .map(|e| (e.path[cut..].to_string(), got.next().unwrap_or_default()))
                .collect();
            let asks_more = files.iter().any(|(n, b)| {
                n == "agents/openai.yaml"
                    && String::from_utf8_lossy(b)
                        .lines()
                        .any(|l| l.starts_with("dependencies:"))
            });
            match look::skill(dir.rsplit('/').next().unwrap_or(dir), files) {
                Ok(s)
                    if all
                        .iter()
                        .any(|o| o.look.name.eq_ignore_ascii_case(&s.look.name)) => {}
                Ok(s) => {
                    if asks_more {
                        plan.notes.push(format!("{} works together with an MCP server that isn’t added with it. Its page says which one.", s.look.name));
                    }
                    all.push(s);
                }
                Err(why) => self.refuse(plan, single, dir, why),
            }
        }
        if all.is_empty() && plan.no.is_none() {
            plan.no = Some("None of its skills can be added.".into());
        }
        Ok(all)
    }
    fn refuse(&self, plan: &mut SkillPlan, single: bool, dir: &str, why: String) {
        if single {
            plan.no = Some(why);
        } else {
            plan.notes.push(format!(
                "{} is left out. {why}",
                read::clean(dir.rsplit('/').next().unwrap_or(dir), 80)
            ));
        }
    }

    /// Completes the plan, and keeps the files for the yes.
    fn planned(
        &self,
        mut plan: SkillPlan,
        from: Origin,
        about: Option<String>,
        mut skills: Vec<Skill>,
    ) -> SkillPlan {
        let found = read::read(&self.homes, None);
        for s in &mut skills {
            s.look.there = [AgentKind::Claude, AgentKind::Codex]
                .into_iter()
                .filter(|a| self.taken(&found, *a, &(s.look.name.as_str(), s.row.as_str())))
                .collect();
        }
        let kept = lock(&self.added.kept).skills.clone();
        for s in &skills {
            // The same one again is an update. Another one is worth a word.
            if let Some(old) = kept.iter().find(|p| {
                p.name == s.look.name && p.from.source != from.source && now(p) == Now::Same
            }) {
                plan.notes.push(format!(
                    "It takes the place of {}, which you added from {}.",
                    old.name,
                    read::clean(&old.from.source, 200)
                ));
            }
        }
        plan.skills = skills.iter().map(|s| s.look.clone()).collect();
        let prints: Vec<String> = skills.iter().map(|s| print(&s.files)).collect();
        plan.stamp = stamp_of(&plan, &prints);
        if plan.no.is_none() && !skills.is_empty() {
            self.added.keep_plan(Plan {
                stamp: plan.stamp.clone(),
                from,
                about,
                what: What::Files(skills),
            });
        }
        plan
    }

    /// One that changed after the yes, as it is on this computer now.
    fn look_again(&self, id: &str) -> Is<SkillPlan> {
        let all: Vec<Put> = lock(&self.added.kept)
            .skills
            .iter()
            .filter(|p| p.id == id)
            .cloned()
            .collect();
        let first = all
            .first()
            .ok_or_else(|| problem("This isn’t here anymore.", None))?;
        let mut plan = empty(&first.from, PlugKind::Skill, &first.name);
        let (mut changed, mut prints, mut skills) = (vec![], vec![], vec![]);
        for p in all.iter().filter(|p| waits(p, &now(p))) {
            let files = match on_disk(&p.folder) {
                None => continue,
                Some(Ok(files)) => files,
                Some(Err(why)) => {
                    plan.no = Some(why);
                    continue;
                }
            };
            let it = print(&files);
            match look::skill(&p.name, files) {
                Ok(s) if !prints.contains(&it) => skills.push(s.look),
                Ok(_) => {}
                Err(why) => plan.no = Some(why),
            }
            prints.push(it.clone());
            changed.push((p.folder.clone(), it));
        }
        if changed.is_empty() && plan.no.is_none() {
            return Err(problem(
                "It’s the same again as what you said yes to.",
                None,
            ));
        }
        plan.skills = skills;
        plan.stamp = stamp_of(&plan, &prints);
        if plan.no.is_none() {
            self.added.keep_plan(Plan {
                stamp: plan.stamp.clone(),
                from: first.from.clone(),
                about: None,
                what: What::Changed(changed),
            });
        }
        Ok(plan)
    }

    // ---------- adding

    /// Writes the folders. All of them, or none.
    fn put(
        &self,
        plan: &Plan,
        names: &[String],
        agents: &[AgentKind],
        only: Option<&Id>,
    ) -> Is<()> {
        let _one = lock(&self.added.one);
        let skills: Vec<&Skill> = match &plan.what {
            What::Files(all) => all
                .iter()
                .filter(|s| names.contains(&s.look.name))
                .collect(),
            What::Changed(all) => return self.yes_again(all),
            What::Own(_) => vec![],
        };
        let agents = known(agents)?;
        if skills.is_empty() {
            return Err(problem("Choose at least one skill.", None));
        }
        let found = read::read(&self.homes, None);
        let before = lock(&self.added.kept).clone();
        let (mut after, mut todo, mut fresh) = (before.clone(), vec![], vec![]);
        for agent in &agents {
            let root = self.root(*agent)?;
            for s in &skills {
                if self.taken(&found, *agent, &(s.look.name.as_str(), s.row.as_str())) {
                    let text = format!(
                        "{} already has another skill with the name {}. Remove or rename that one first.",
                        agent_name(*agent),
                        s.look.name
                    );
                    return Err(problem(&text, None));
                }
                let folder = root.join(&s.look.name);
                let it = print(&s.files);
                let id = id_of(&s.row);
                let old = after
                    .skills
                    .iter()
                    .position(|p| p.agent == *agent && p.folder == folder)
                    .map(|i| after.skills.remove(i));
                if old.is_none() {
                    fresh.push(id.clone());
                }
                let about = plan
                    .about
                    .clone()
                    .filter(|_| skills.len() == 1)
                    .unwrap_or_else(|| s.look.about.clone());
                if old
                    .as_ref()
                    .is_none_or(|p| p.print != it || !folder.is_dir())
                {
                    todo.push((folder.clone(), &s.files));
                }
                after.skills.push(Put {
                    id,
                    name: s.look.name.clone(),
                    about,
                    agent: *agent,
                    folder,
                    print: it.clone(),
                    yes: it,
                    from: plan.from.clone(),
                    at: time::now(),
                });
            }
        }
        // First on paper: a folder that nobody knows of could never be taken out again.
        self.added.save(after)?;
        let mut done: Vec<(PathBuf, Option<PathBuf>)> = vec![];
        for (i, (folder, files)) in todo.into_iter().enumerate() {
            match write(&folder, files, i) {
                Ok(old) => done.push((folder, old)),
                Err(e) => {
                    for (folder, old) in done {
                        let _ = std::fs::remove_dir_all(&folder);
                        if let Some(old) = old {
                            let _ = computer::rename(old, &folder);
                        }
                    }
                    self.added.save(before)?;
                    return Err(problem(
                        "The skill couldn’t be written. Is the disk full, or is the folder open somewhere?",
                        Some(e.to_string()),
                    ));
                }
            }
        }
        for old in done.into_iter().filter_map(|d| d.1) {
            let _ = std::fs::remove_dir_all(old);
        }
        self.begin(&fresh, only)
    }

    /// Nothing that an earlier one with this name was told counts for a new one. `only`: it's on in this project alone.
    fn begin(&self, ids: &[String], only: Option<&Id>) -> Is<()> {
        if ids.is_empty() {
            return Ok(());
        }
        self.change(|k| {
            for id in ids {
                k.off.remove(id);
                k.on.remove(id);
                k.projects.values_mut().for_each(|p| {
                    p.remove(id);
                });
                let codex = id.starts_with(CODEX_PLUGIN);
                match only {
                    Some(p) => {
                        if !codex {
                            k.off.insert(id.clone());
                        }
                        k.projects
                            .entry(p.clone())
                            .or_default()
                            .insert(id.clone(), true);
                    }
                    // Plugins of Codex are off until somebody switches them on, and this was that.
                    None if codex => drop(k.on.insert(id.clone())),
                    None => {}
                }
            }
            k.projects.retain(|_, p| !p.is_empty());
        })
    }

    /// The user looked at the change and wants it. What was put there stays known, so the changed one is never taken out.
    fn yes_again(&self, all: &[(PathBuf, String)]) -> Is<()> {
        let mut new = lock(&self.added.kept).clone();
        for (folder, seen) in all {
            let is = on_disk(folder).and_then(Result::ok).map(|f| print(&f));
            if is.as_ref() != Some(seen) {
                return Err(problem(
                    "It changed again since you looked. Look at it once more.",
                    None,
                ));
            }
            new.skills
                .iter_mut()
                .filter(|p| p.folder == *folder)
                .for_each(|p| p.yes = seen.clone());
        }
        self.added.save(new)
    }

    // ---------- taking out

    pub fn has_added(&self, id: &str) -> bool {
        let kept = lock(&self.added.kept);
        kept.skills.iter().any(|p| p.id == id) || kept.plugins.iter().any(|o| o.id == id)
    }

    /// Only a folder that still is what was put there. It isn't thrown away: Undo puts it back.
    fn take_out(&self, id: &str) -> Is<()> {
        let _one = lock(&self.added.one);
        let before = lock(&self.added.kept).clone();
        let mine: Vec<(Put, Now)> = before
            .skills
            .iter()
            .filter(|p| p.id == id)
            .map(|p| (p.clone(), now(p)))
            .collect();
        let same: Vec<Put> = mine
            .iter()
            .filter(|(_, n)| *n == Now::Same)
            .map(|(p, _)| p.clone())
            .collect();
        if same.is_empty() && mine.iter().any(|(_, n)| matches!(n, Now::Changed(_))) {
            return Err(problem(
                "This skill was changed after it was added, so it’s yours now and Savrion leaves it alone. If you don’t want it, switch it off or delete its folder.",
                None,
            ));
        }
        let bin = self.data.join("skills-gone");
        let _ = std::fs::remove_dir_all(&bin);
        std::fs::create_dir_all(&bin).map_err(disk)?;
        let mut moved: Vec<(Put, PathBuf)> = vec![];
        let back =
            |moved: &[(Put, PathBuf)]| moved.iter().for_each(|(p, at)| drop(shift(at, &p.folder)));
        for (i, p) in same.into_iter().enumerate() {
            let at = bin.join(i.to_string());
            if let Err(e) = shift(&p.folder, &at) {
                back(&moved);
                return Err(problem(
                    "Its folder is in use, so it couldn’t be taken out. Try again in a moment.",
                    Some(e.to_string()),
                ));
            }
            moved.push((p, at));
            let (p, at) = &moved[moved.len() - 1];
            // Somebody could write in it at that very moment.
            if on_disk(at)
                .and_then(Result::ok)
                .is_none_or(|f| print(&f) != p.print)
            {
                back(&moved);
                return Err(problem(
                    "It changed just now, so it stays where it is.",
                    None,
                ));
            }
        }
        let mut after = before;
        after.skills.retain(|p| {
            p.id != id
                || mine
                    .iter()
                    .any(|(m, n)| m.folder == p.folder && matches!(n, Now::Changed(_)))
        });
        if let Err(p) = self.added.save(after) {
            back(&moved);
            return Err(p);
        }
        self.set_aside(id, moved, vec![])
    }

    /// The agents only say what they know when they start again, so `/` forgets these here.
    fn unlist(&self, gone: &[(Put, PathBuf)]) {
        let mut all = lock(&self.skills);
        for l in all.iter_mut() {
            l.skills.retain(|s| {
                !gone.iter().any(|(p, _)| {
                    p.agent == l.agent && (s.name == p.name || id_of(&s.name) == p.id)
                })
            });
        }
        if let Ok(text) = serde_json::to_vec(&*all) {
            let _ = computer::save(&self.data.join("skills.json"), &text);
        }
    }

    /// Keeps what Undo needs, and takes it out of the switches.
    fn set_aside(&self, id: &str, skills: Vec<(Put, PathBuf)>, plugins: Vec<Own>) -> Is<()> {
        self.unlist(&skills);
        let mut gone = Gone {
            id: id.into(),
            skills,
            plugins,
            off: false,
            projects: vec![],
        };
        self.change(|k| {
            gone.off = k.off.remove(id);
            gone.projects = k
                .projects
                .iter()
                .filter_map(|(p, l)| Some((p.clone(), *l.get(id)?)))
                .collect();
            k.on.remove(id);
            k.projects.values_mut().for_each(|p| {
                p.remove(id);
            });
            k.projects.retain(|_, p| !p.is_empty());
        })?;
        *lock(&self.added.gone) = Some(gone);
        Ok(())
    }

    pub fn gone_skill(&self, id: &str) -> bool {
        lock(&self.added.gone).as_ref().is_some_and(|g| g.id == id)
    }

    fn put_back(&self, id: &str, g: Gone) -> Is<()> {
        let _one = lock(&self.added.one);
        if g.skills
            .iter()
            .any(|(p, _)| std::fs::symlink_metadata(&p.folder).is_ok())
        {
            return Err(problem(
                "There is another skill with this name now, so it can’t be put back.",
                None,
            ));
        }
        let mut new = lock(&self.added.kept).clone();
        new.skills.extend(g.skills.iter().map(|(p, _)| p.clone()));
        new.plugins.extend(g.plugins);
        self.added.save(new)?;
        for (p, at) in &g.skills {
            shift(at, &p.folder).map_err(disk)?;
        }
        self.change(|k| {
            if g.off {
                k.off.insert(id.into());
            }
            for (p, on) in g.projects {
                k.projects.entry(p).or_default().insert(id.into(), on);
            }
        })
    }

    // ---------- plugins of a collection: the agent does it itself

    async fn look_own(&self, id: &str) -> Is<SkillPlan> {
        let l = listed_one(id)?;
        let How::Own { claude, codex } = &l.add else {
            return Err(problem("This isn’t a plugin.", None));
        };
        let from = Origin {
            item: Some(l.id.clone()),
            maker: Some(l.maker.clone()),
            source: l.source.clone(),
            licence: l.licence.clone(),
            outside: true,
            version: None,
        };
        let mut plan = empty(&from, PlugKind::Plugin, &l.name);
        let found = read::read(&self.homes, None);
        let mut own = vec![];
        for (agent, market) in [(AgentKind::Claude, claude), (AgentKind::Codex, codex)] {
            let Some(m) = market else { continue };
            let (plugin, no) = match agent {
                AgentKind::Codex => match self.codex_name(&m.plugin).await {
                    Ok(name) => (name, None),
                    Err(p) => (m.plugin.clone(), Some(p.text)),
                },
                _ => (m.plugin.clone(), None),
            };
            let name = plugin.split('@').next().unwrap_or(&plugin).to_lowercase();
            let id = if agent == AgentKind::Codex {
                format!("{CODEX_PLUGIN}{name}")
            } else {
                format!("plugin:{name}")
            };
            let there = found.items.iter().any(|i| i.id == id && i.agent == agent);
            let no = there
                .then(|| format!("{} has this plugin already.", agent_name(agent)))
                .or(no);
            for args in commands(agent, m.market.as_deref(), &plugin) {
                plan.commands.push(PlugCommand {
                    agent,
                    command: agents::line(agent, &args),
                    no: no.clone(),
                });
            }
            if no.is_none() {
                own.push(Own {
                    id,
                    agent,
                    plugin,
                    from: from.clone(),
                    at: String::new(),
                });
            }
        }
        if own.is_empty() {
            plan.no = plan.commands.iter().find_map(|c| c.no.clone());
        }
        plan.stamp = stamp_of(&plan, &[]);
        self.added.keep_plan(Plan {
            stamp: plan.stamp.clone(),
            from,
            about: None,
            what: What::Own(own),
        });
        Ok(plan)
    }

    /// The collection of OpenAI has another name for each way to sign in, so Codex itself has to say it.
    async fn codex_name(&self, plugin: &str) -> Is<String> {
        let said = self
            .own(
                AgentKind::Codex,
                &["plugin", "list", "--available", "--json"].map(String::from),
                60,
            )
            .await?;
        named_in(&said, plugin).ok_or_else(|| problem("Codex doesn’t have this plugin in its collection. It can need a newer Codex, or another way to sign in.", None))
    }

    async fn own(&self, agent: AgentKind, args: &[String], seconds: u64) -> Is<String> {
        match self.fake {
            true => Ok(r#"{"available":[{"id":"expo@openai-curated"},{"id":"build-web-apps@openai-curated"}]}"#.into()),
            false => agents::own_says(agent, args, &self.env_of(agent), Duration::from_secs(seconds)).await,
        }
    }

    async fn add_own(&self, plan: &Plan, agents: &[AgentKind], only: Option<&Id>) -> Is<()> {
        let What::Own(all) = &plan.what else {
            return Err(problem("This isn’t a plugin.", None));
        };
        let agents = known(agents)?;
        let mut wrong = None;
        let mut done = vec![];
        for o in all.iter().filter(|o| agents.contains(&o.agent)) {
            let l = listed_one(plan.from.item.as_deref().unwrap_or_default())?;
            let How::Own { claude, .. } = &l.add else {
                continue;
            };
            let market = claude
                .as_ref()
                .filter(|_| o.agent == AgentKind::Claude)
                .and_then(|m| m.market.as_deref());
            let mut fine = true;
            for args in commands(o.agent, market, &o.plugin) {
                // It gets the files from the internet itself.
                if let Err(p) = self.own(o.agent, &args, 300).await {
                    (wrong, fine) = (Some(p), false);
                    break;
                }
            }
            if fine {
                done.push(Own {
                    at: time::now(),
                    ..o.clone()
                });
            }
        }
        if done.is_empty() {
            return Err(wrong.unwrap_or_else(|| problem("Choose at least one agent.", None)));
        }
        let mut new = lock(&self.added.kept).clone();
        new.plugins.retain(|o| !done.iter().any(|d| d.id == o.id));
        new.plugins.extend(done.iter().cloned());
        self.added.save(new)?;
        self.begin(&done.iter().map(|o| o.id.clone()).collect::<Vec<_>>(), only)?;
        wrong.map_or(Ok(()), Err)
    }

    /// Also of the other agent, when both were added as one.
    async fn take_out_own(&self, id: &str) -> Is<()> {
        let all = lock(&self.added.kept).plugins.clone();
        let item = all.iter().find(|o| o.id == id).map(|o| o.from.item.clone());
        let mine: Vec<Own> = all
            .into_iter()
            .filter(|o| Some(&o.from.item) == item.as_ref())
            .collect();
        for o in &mine {
            let there = read::read(&self.homes, None)
                .items
                .iter()
                .any(|i| i.id == o.id && i.agent == o.agent);
            // The user took it out over there already.
            if there || self.fake {
                let words = if o.agent == AgentKind::Codex {
                    vec!["plugin", "remove", &o.plugin]
                } else {
                    vec!["plugin", "uninstall", &o.plugin, "--scope", "user"]
                };
                self.own(
                    o.agent,
                    &words.into_iter().map(String::from).collect::<Vec<_>>(),
                    60,
                )
                .await?;
            }
            let mut new = lock(&self.added.kept).clone();
            new.plugins.retain(|n| n.id != o.id);
            self.added.save(new)?;
        }
        self.set_aside(id, vec![], mine)
    }
}

/// What is typed for it. Those of Claude first add the collection, which does nothing when it's there already.
fn commands(agent: AgentKind, market: Option<&str>, plugin: &str) -> Vec<Vec<String>> {
    let words = |l: &[&str]| l.iter().map(|w| w.to_string()).collect::<Vec<_>>();
    match agent {
        AgentKind::Codex => vec![words(&["plugin", "add", plugin])],
        _ => {
            let first =
                market.map(|m| words(&["plugin", "marketplace", "add", m, "--scope", "user"]));
            first
                .into_iter()
                .chain([words(&["plugin", "install", plugin, "--scope", "user"])])
                .collect()
        }
    }
}

/// Finds `plugin@market` of a collection of OpenAI anywhere in what Codex says. Which fields it has differs with each version.
fn named_in(said: &str, plugin: &str) -> Option<String> {
    fn all(v: &serde_json::Value, plugin: &str, out: &mut Vec<String>) {
        match v {
            serde_json::Value::String(s)
                if s.split_once('@')
                    .is_some_and(|(n, m)| n == plugin && is_openai(m)) =>
            {
                out.push(s.clone())
            }
            serde_json::Value::Array(l) => l.iter().for_each(|v| all(v, plugin, out)),
            serde_json::Value::Object(o) => {
                let market = ["marketplace", "marketplaceName", "marketplace_name"]
                    .iter()
                    .find_map(|k| o.get(*k)?.as_str());
                if let Some(m) =
                    market.filter(|m| is_openai(m) && o.get("name").is_some_and(|n| n == plugin))
                {
                    out.push(format!("{plugin}@{m}"));
                }
                o.values().for_each(|v| all(v, plugin, out));
            }
            _ => {}
        }
    }
    fn is_openai(market: &str) -> bool {
        market.starts_with("openai-")
            && market
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-')
    }
    let mut out = vec![];
    // Something can stand before it, such as a warning.
    let start = said.find(['{', '['])?;
    all(
        &serde_json::from_str(&said[start..]).ok()?,
        plugin,
        &mut out,
    );
    out.into_iter().next()
}

/// Only the two that read skills, each once.
fn known(agents: &[AgentKind]) -> Is<Vec<AgentKind>> {
    let mut all = vec![];
    for a in agents {
        if matches!(a, AgentKind::Claude | AgentKind::Codex) && !all.contains(a) {
            all.push(*a);
        }
    }
    if all.is_empty() {
        Err(problem("Choose at least one agent.", None))
    } else {
        Ok(all)
    }
}

/// Puts a whole folder in place at once, so that an agent never sees half of it. What was there is moved aside, and its new place
/// comes back.
fn write(folder: &Path, files: &Files, n: usize) -> std::io::Result<Option<PathBuf>> {
    let root = folder.parent().unwrap_or(folder);
    std::fs::create_dir_all(root)?;
    let beside = |what: &str| root.join(format!(".savrion-{what}-{}-{n}", std::process::id()));
    let (new, old) = (beside("new"), beside("old"));
    let _ = std::fs::remove_dir_all(&new);
    let _ = std::fs::remove_dir_all(&old);
    let done = (|| {
        for (name, bytes) in files {
            let file = new.join(name);
            std::fs::create_dir_all(file.parent().unwrap_or(&new))?;
            std::fs::write(file, bytes)?;
        }
        let had = folder.exists();
        if had {
            computer::rename(folder, &old)?;
        }
        if let Err(e) = computer::rename(&new, folder) {
            if had {
                let _ = computer::rename(&old, folder);
            }
            return Err(e);
        }
        Ok(had.then(|| old.clone()))
    })();
    if done.is_err() {
        let _ = std::fs::remove_dir_all(&new);
    }
    done
}

/// Moves a folder, also to another disk. It moves as a whole or stays as it was: when a program has something in it open,
/// Windows lets nobody move it, but would let us delete the rest.
fn shift(from: &Path, to: &Path) -> std::io::Result<()> {
    if let Some(parent) = to.parent() {
        std::fs::create_dir_all(parent)?;
    }
    if computer::rename(from, to).is_ok() {
        return Ok(());
    }
    let files = on_disk(from)
        .and_then(Result::ok)
        .ok_or_else(|| std::io::Error::other("the folder can’t be read"))?;
    let (was_there, root) = (to.exists(), from.parent().unwrap_or(from));
    let name = from.file_name().unwrap_or_default().to_string_lossy();
    let gone = root.join(format!(".savrion-gone-{}-{name}", std::process::id()));
    let moved = (|| {
        for (name, bytes) in &files {
            let file = to.join(name);
            std::fs::create_dir_all(file.parent().unwrap_or(to))?;
            std::fs::write(file, bytes)?;
        }
        // Out of the way in one step. What is in use refuses that, and then nothing was deleted yet.
        let _ = std::fs::remove_dir_all(&gone);
        computer::rename(from, &gone)
    })();
    match moved {
        Ok(()) => drop(std::fs::remove_dir_all(&gone)),
        Err(_) if !was_there => drop(std::fs::remove_dir_all(to)),
        Err(_) => {}
    }
    moved
}

// ---------- calls of the window

/// With `--fake` nothing asks the internet.
fn offline(_: &[get::Ask]) -> Is<Vec<get::Got>> {
    Err(problem(
        "It couldn’t be read. Is this computer online? If it is, try again in a moment.",
        None,
    ))
}

pub async fn look(e: &Arc<crate::engine::Engine>, from: SkillFrom) -> Is<Reply> {
    if let SkillFrom::Listed { id } = &from
        && matches!(listed_one(id)?.add, How::Own { .. })
    {
        return Ok(Reply::SkillPlan {
            plan: e.plugins.look_own(id).await?,
        });
    }
    let net: fn(&[get::Ask]) -> Is<Vec<get::Got>> =
        if e.plugins.fake { offline } else { get::curl };
    look_with(e, from, net).await
}

/// It only reads, so Savrion doesn't wait for it when it ends: an answer from the internet can take minutes.
async fn look_with(
    e: &Arc<crate::engine::Engine>,
    from: SkillFrom,
    net: impl Fn(&[get::Ask]) -> Is<Vec<get::Got>> + Send + 'static,
) -> Is<Reply> {
    let e = e.clone();
    crate::engine::blocking_light(move || {
        Ok(Reply::SkillPlan {
            plan: e.plugins.look(&from, &net)?,
        })
    })
    .await
}

pub async fn add(
    e: &Arc<crate::engine::Engine>,
    stamp: String,
    skills: Vec<String>,
    agents: Vec<AgentKind>,
    project: Option<Id>,
) -> Is<()> {
    let plan = e.plugins.added.plan(&stamp)?;
    if matches!(plan.what, What::Own(_)) {
        return e.plugins.add_own(&plan, &agents, project.as_ref()).await;
    }
    let e = e.clone();
    crate::engine::blocking(move || e.plugins.put(&plan, &skills, &agents, project.as_ref())).await
}

pub async fn remove(e: &Arc<crate::engine::Engine>, id: &str) -> Is<()> {
    if e.plugins.added.plugin_here(id) {
        return e.plugins.take_out_own(id).await;
    }
    let (e, id) = (e.clone(), id.to_string());
    crate::engine::blocking(move || e.plugins.take_out(&id)).await
}

pub async fn back(e: &Arc<crate::engine::Engine>, id: &str) -> Is<()> {
    let gone = lock(&e.plugins.added.gone).take_if(|g| g.id == id);
    let gone =
        gone.ok_or_else(|| problem("This can’t be brought back anymore. Add it again.", None))?;
    for o in &gone.plugins {
        for args in commands(o.agent, None, &o.plugin) {
            e.plugins.own(o.agent, &args, 300).await?;
        }
    }
    let (e, id) = (e.clone(), id.to_string());
    crate::engine::blocking(move || e.plugins.put_back(&id, gone)).await
}
