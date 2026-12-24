//! What Claude Code and Codex have, from their own files. Only reads, and follows nothing that a file says. The files are made
//! by others and change with every version: what isn't known is left out, and a broken or huge file costs only that file.
//!
//! Values of environment variables, headers and anything else that can be a secret are never shown: only `Item::secrets` and
//! `Item::raw` hold them, to take them out of what a server says and to see whether something can be used elsewhere.

use protocol::{AgentKind, PlugFrom, PlugKind, PlugTrouble};
use serde::Deserialize;
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};

/// Where the two keep their settings. None: not there, or not to be looked at.
#[derive(Clone, Debug, Default)]
pub struct Homes {
    pub claude: Option<PathBuf>,
    /// Claude's own list of servers. It lies beside the folder, unless the user moved that.
    pub claude_list: Option<PathBuf>,
    pub codex: Option<PathBuf>,
    /// Skills for any agent: `~/.agents/skills`. Of these two only Codex reads it.
    pub shared: Option<PathBuf>,
}

/// One thing that one agent has.
#[derive(Clone, Debug)]
pub struct Item {
    /// The same for the same thing in another agent.
    pub id: String,
    pub kind: PlugKind,
    pub agent: AgentKind,
    /// How the agent itself calls it.
    pub key: String,
    /// What it says as its name.
    pub name: String,
    pub about: String,
    pub from: PlugFrom,
    pub stuck: Option<&'static str>,
    /// The agent never gets it from Savrion.
    pub never: bool,
    pub off: bool,
    pub runs: Option<String>,
    pub names: Vec<String>,
    pub secrets: Vec<String>,
    /// Plugins: the names of its skills as the agent lists them, and how many servers.
    pub gives: Vec<String>,
    pub servers: usize,
    /// Skills: the file with its text. Plugins: their folder.
    pub file: Option<PathBuf>,
    /// Servers: exactly what the agent's settings say.
    pub raw: Value,
    /// A file in the project itself brings it, so it needs a yes of the user. See `brought.rs`.
    pub brought: bool,
}

#[derive(Default)]
pub struct Found {
    pub items: Vec<Item>,
    pub trouble: Vec<PlugTrouble>,
}

const CLAUDE_FOLDER: &str = "Claude Code keeps this for one folder only. Add it for all your projects there to use it here.";
/// Our own tools stand under this name, so a server that somebody else made could pass for them.
pub const OURS: &str = "It has the name that Savrion uses for its own tools, so it can’t be used.";
const WITH_PLUGIN: &str = "It comes with this plugin. Switch the plugin off to leave it out.";
/// Claude's list also holds its whole history, and that can be many megabytes.
const LIST: u64 = 200 << 20;
const SETTINGS: u64 = 8 << 20;
/// Only the beginning of a skill says what it is.
const HEAD: u64 = 64 << 10;
const MANY: usize = 3000;

/// `project`: its folder, when that should be looked at too.
pub fn read(homes: &Homes, project: Option<&Path>) -> Found {
    let mut f = Found::default();
    if let Some(home) = &homes.claude {
        f.claude(home, homes.claude_list.as_deref(), project);
    }
    if let Some(home) = &homes.codex {
        f.codex(home, homes.shared.as_deref(), project);
    }
    f
}

/// Only what a project itself brings along, the same for every account. `trouble` is empty: `read` tells that too.
pub fn in_project(top: &Path) -> Found {
    let mut f = Found::default();
    f.claude_project(top);
    f.codex_project(top, |_| false);
    f.items.retain(|i| i.brought);
    f.trouble.clear();
    f
}

impl Found {
    fn trouble(&mut self, agent: AgentKind, file: &Path, why: String) {
        let file = file.to_string_lossy().into_owned();
        self.trouble.push(PlugTrouble { agent, file, why });
    }

    /// None: not there, or something is wrong with it, and then that is in the list.
    fn bytes(&mut self, agent: AgentKind, file: &Path, most: u64) -> Option<Vec<u8>> {
        let meta = std::fs::metadata(file).ok().filter(|m| m.is_file())?;
        if meta.len() > most {
            self.trouble(
                agent,
                file,
                format!(
                    "It’s {} MB, and that is too much for a file with settings.",
                    meta.len() >> 20
                ),
            );
            return None;
        }
        match std::fs::read(file) {
            // PowerShell 5 puts these three in front.
            Ok(b) => Some(
                b.strip_prefix(b"\xef\xbb\xbf")
                    .map(<[u8]>::to_vec)
                    .unwrap_or(b),
            ),
            Err(e) => {
                self.trouble(
                    agent,
                    file,
                    format!("Windows doesn’t let Savrion read it: {}.", e.kind()),
                );
                None
            }
        }
    }

    /// What's wrong in it is only told by its line: the words of the reader can have a piece of the file in them.
    fn json<T: for<'a> Deserialize<'a>>(
        &mut self,
        agent: AgentKind,
        file: &Path,
        most: u64,
    ) -> Option<T> {
        let bytes = self.bytes(agent, file, most)?;
        match serde_json::from_slice(&bytes) {
            Ok(v) => Some(v),
            Err(e) => {
                self.trouble(
                    agent,
                    file,
                    format!("It can’t be read. Something is wrong at line {}.", e.line()),
                );
                None
            }
        }
    }

    fn add(
        &mut self,
        agent: AgentKind,
        kind: PlugKind,
        key: &str,
        from: PlugFrom,
    ) -> Option<&mut Item> {
        if key.is_empty() || key.len() > 200 || self.items.len() >= MANY {
            return None;
        }
        let word = match kind {
            PlugKind::Skill => "skill",
            PlugKind::Server => "server",
            PlugKind::Plugin => "plugin",
        };
        // The same plugin from two places is one thing to people.
        let word = if kind == PlugKind::Plugin && agent == AgentKind::Codex {
            "codex-plugin"
        } else {
            word
        };
        let name = if kind == PlugKind::Plugin {
            key.split('@').next().unwrap_or(key)
        } else {
            key
        };
        let of = match &from {
            PlugFrom::Plugin { name } => format!("{}:", name.to_lowercase()),
            _ => String::new(),
        };
        self.items.push(Item {
            id: format!("{word}:{of}{}", name.to_lowercase()),
            kind,
            agent,
            key: key.into(),
            name: clean(name, 80),
            about: String::new(),
            from,
            stuck: None,
            never: false,
            off: false,
            runs: None,
            names: vec![],
            secrets: vec![],
            gives: vec![],
            servers: 0,
            file: None,
            raw: Value::Null,
            brought: false,
        });
        self.items.last_mut()
    }

    /// `key`: how the agent calls it. The row goes by the name in its text, so that it's the same one in both agents.
    fn skill(
        &mut self,
        agent: AgentKind,
        key: &str,
        s: &Skill,
        from: PlugFrom,
    ) -> Option<&mut Item> {
        let of = match &from {
            PlugFrom::Plugin { name } => format!("{}:", name.to_lowercase()),
            _ => String::new(),
        };
        let item = self.add(agent, PlugKind::Skill, key, from)?;
        item.id = format!("skill:{of}{}", s.name.to_lowercase());
        (item.name, item.about, item.file) =
            (s.name.clone(), s.about.clone(), Some(s.file.clone()));
        Some(item)
    }

    // ---------- Claude Code

    fn claude(&mut self, home: &Path, list: Option<&Path>, project: Option<&Path>) {
        const C: AgentKind = AgentKind::Claude;
        let settings: Value = self
            .json(C, &home.join("settings.json"), SETTINGS)
            .unwrap_or_default();
        let own_off = |name: &str| settings["skillOverrides"][name] == "off";
        for s in skills(&home.join("skills"), 1, true) {
            let off = own_off(&s.folder);
            if let Some(i) = self.skill(C, &s.folder, &s, PlugFrom::You) {
                i.off = off;
            }
        }
        for s in commands(&home.join("commands"), true) {
            let off = own_off(&s.folder);
            if let Some(i) = self.skill(C, &s.folder, &s, PlugFrom::You) {
                i.off = off;
            }
        }
        self.claude_plugins(home, &settings["enabledPlugins"]);

        #[derive(Default, Deserialize)]
        #[serde(default, rename_all = "camelCase")]
        struct List {
            mcp_servers: Value,
            projects: BTreeMap<String, InProject>,
        }
        #[derive(Default, Deserialize)]
        #[serde(default, rename_all = "camelCase")]
        struct InProject {
            mcp_servers: Value,
        }
        let list: List = list.and_then(|f| self.json(C, f, LIST)).unwrap_or_default();
        self.servers(C, &list.mcp_servers, &PlugFrom::You, None);

        let Some(top) = project else { return };
        self.claude_project(top);
        let plain = |p: &str| p.replace('\\', "/").trim_end_matches('/').to_lowercase();
        let here = plain(&top.to_string_lossy());
        for (_, p) in list.projects.iter().filter(|(k, _)| plain(k) == here) {
            self.servers(C, &p.mcp_servers, &PlugFrom::Project, Some(CLAUDE_FOLDER));
        }
    }

    fn claude_project(&mut self, top: &Path) {
        const C: AgentKind = AgentKind::Claude;
        let its = skills(&top.join(".claude/skills"), 1, false).into_iter();
        for s in its.chain(commands(&top.join(".claude/commands"), false)) {
            if let Some(i) = self.skill(C, &s.folder, &s, PlugFrom::Project) {
                (i.never, i.brought) = (true, true);
            }
        }
        if let Some(file) = own_file(top, ".mcp.json") {
            let v: Value = self.json(C, &file, SETTINGS).unwrap_or_default();
            self.brings(C, &v["mcpServers"]);
        }
    }

    /// Servers in a file of the project itself.
    fn brings(&mut self, agent: AgentKind, all: &Value) {
        let before = self.items.len();
        self.servers(agent, all, &PlugFrom::Project, None);
        for i in &mut self.items[before..] {
            (i.never, i.brought) = (true, true);
        }
    }

    fn claude_plugins(&mut self, home: &Path, enabled: &Value) {
        const C: AgentKind = AgentKind::Claude;
        let Some(enabled) = enabled.as_object().filter(|e| !e.is_empty()) else {
            return;
        };
        let file = home.join("plugins/installed_plugins.json");
        let installed: Value = self.json(C, &file, SETTINGS).unwrap_or_default();
        for (key, on) in enabled.iter().take(MANY) {
            let of_user = |p: &&Value| p["scope"] == "user" || p["scope"].is_null();
            let all = installed["plugins"][key].as_array();
            let path = all
                .and_then(|a| a.iter().find(of_user))
                .and_then(|p| p["installPath"].as_str());
            let folder = path
                .map(PathBuf::from)
                .filter(|p| p.is_absolute() && !is_far(p));
            self.plugin(C, key, on == false, folder.as_deref(), ".claude-plugin");
        }
    }

    /// A plugin with everything that comes along.
    fn plugin(
        &mut self,
        agent: AgentKind,
        key: &str,
        off: bool,
        folder: Option<&Path>,
        about: &str,
    ) {
        let name = key.split('@').next().unwrap_or(key).to_string();
        let mut file = Value::Null;
        if let Some(folder) = folder {
            file = self
                .json(agent, &folder.join(about).join("plugin.json"), SETTINGS)
                .unwrap_or_default();
        }
        let from = PlugFrom::Plugin { name: name.clone() };
        let mut gives = vec![];
        let before = self.items.len();
        if let Some(folder) = folder {
            for s in skills(&folder.join("skills"), 1, true) {
                gives.extend([
                    s.folder.clone(),
                    s.name.clone(),
                    format!("{name}:{}", s.folder),
                ]);
                if let Some(i) = self.skill(agent, &s.folder, &s, from.clone()) {
                    (i.stuck, i.off) = (Some(WITH_PLUGIN), off);
                }
            }
            for s in commands(&folder.join("commands"), true) {
                gives.push(format!("{name}:{}", s.folder));
                if let Some(i) = self.skill(agent, &s.folder, &s, from.clone()) {
                    (i.stuck, i.off) = (Some(WITH_PLUGIN), off);
                }
            }
        }
        let skills = self.items.len() - before;
        if let Some(folder) = folder {
            let beside: Value = self
                .json(agent, &folder.join(".mcp.json"), SETTINGS)
                .unwrap_or_default();
            let said = match &file["mcpServers"] {
                Value::String(path) => match inside(folder, path) {
                    Some(f) => self.json(agent, &f, SETTINGS).unwrap_or_default(),
                    None => Value::Null,
                },
                v => v.clone(),
            };
            for v in [&beside, &said] {
                let servers = if v["mcpServers"].is_object() {
                    &v["mcpServers"]
                } else {
                    v
                };
                self.servers(agent, servers, &from, None);
            }
            for i in self.items[before..]
                .iter_mut()
                .filter(|i| i.kind == PlugKind::Server)
            {
                i.off = off;
                if poses(i) {
                    i.stuck = Some(OURS);
                }
                if agent == AgentKind::Claude {
                    i.key = format!("plugin:{name}:{}", i.key);
                }
            }
        }
        let servers = self.items.len() - before - skills;
        if let Some(i) = self.add(agent, PlugKind::Plugin, key, PlugFrom::You) {
            i.about = clean(file["description"].as_str().unwrap_or_default(), 300);
            (i.off, i.gives, i.servers, i.file) =
                (off, gives, servers, folder.map(Path::to_path_buf));
        }
    }

    // ---------- Codex

    fn codex(&mut self, home: &Path, shared: Option<&Path>, project: Option<&Path>) {
        const C: AgentKind = AgentKind::Codex;
        let config = self.toml(&home.join("config.toml"));
        let rules = config["skills"]["config"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        let own_off = |s: &Skill| {
            rules.iter().any(|r| {
                let same = |p: &str| {
                    s.file.as_os_str().eq_ignore_ascii_case(p)
                        || s.file
                            .parent()
                            .is_some_and(|f| f.as_os_str().eq_ignore_ascii_case(p))
                };
                r["enabled"] == false
                    && (r["name"] == s.name.as_str() || r["path"].as_str().is_some_and(same))
            })
        };
        let mut all: Vec<Skill> = vec![];
        let folders = [Some(home.join("skills")), shared.map(Path::to_path_buf)];
        for folder in folders.into_iter().flatten() {
            all.extend(skills(&folder, 3, true));
        }
        for s in all {
            let off = own_off(&s);
            if let Some(i) = self.skill(C, &s.said, &s, PlugFrom::You) {
                i.off = off;
            }
        }
        for (key, p) in config["plugins"]
            .as_object()
            .into_iter()
            .flatten()
            .take(MANY)
        {
            let (name, market) = key.split_once('@').unwrap_or((key, ""));
            let plain =
                |s: &str| !s.is_empty() && !s.contains(['/', '\\', ':']) && !s.starts_with('.');
            let folder = (plain(name) && plain(market))
                .then(|| home.join("plugins/cache").join(market).join(name));
            // The newest of the versions that are there.
            let folder = folder.and_then(|f| entries(&f).into_iter().rev().find(|e| e.is_dir()));
            self.plugin(
                C,
                key,
                p["enabled"] == false,
                folder.as_deref(),
                ".codex-plugin",
            );
        }
        self.servers(C, &config["mcp_servers"], &PlugFrom::You, None);
        if let Some(top) = project {
            self.codex_project(top, own_off);
        }
    }

    fn codex_project(&mut self, top: &Path, off: impl Fn(&Skill) -> bool) {
        const C: AgentKind = AgentKind::Codex;
        for s in skills(&top.join(".agents/skills"), 3, false) {
            let off = off(&s);
            if let Some(i) = self.skill(C, &s.said, &s, PlugFrom::Project) {
                (i.off, i.never, i.brought) = (off, true, true);
            }
        }
        if let Some(file) = own_file(top, ".codex/config.toml") {
            let config = self.toml(&file);
            self.brings(C, &config["mcp_servers"]);
        }
    }

    fn toml(&mut self, file: &Path) -> Value {
        const C: AgentKind = AgentKind::Codex;
        let Some(bytes) = self.bytes(C, file, SETTINGS) else {
            return Value::Null;
        };
        let text = String::from_utf8_lossy(&bytes);
        match toml::from_str::<toml::Table>(&text) {
            Ok(t) => serde_json::to_value(t).unwrap_or_default(),
            Err(e) => {
                let at = e.span().map_or(0, |s| s.start).min(text.len());
                let line = text.as_bytes()[..at]
                    .iter()
                    .filter(|b| **b == b'\n')
                    .count()
                    + 1;
                self.trouble(
                    C,
                    file,
                    format!("It can’t be read. Something is wrong at line {line}."),
                );
                Value::Null
            }
        }
    }

    // ---------- tool servers

    fn servers(
        &mut self,
        agent: AgentKind,
        all: &Value,
        from: &PlugFrom,
        stuck: Option<&'static str>,
    ) {
        for (key, v) in all.as_object().into_iter().flatten().take(MANY) {
            let told = match server(v) {
                Some(told) => told,
                None => continue,
            };
            if let Some(i) = self.add(agent, PlugKind::Server, key, from.clone()) {
                (i.about, i.runs, i.names, i.secrets) = told;
                (i.stuck, i.never, i.off) = (stuck, stuck.is_some(), v["enabled"] == false);
                i.raw = v.clone();
            }
        }
    }
}

/// A few words, what it runs, the names of what it gets, and the values that nobody may see.
type Told = (String, Option<String>, Vec<String>, Vec<String>);

fn server(v: &Value) -> Option<Told> {
    let (mut names, mut secrets) = (vec![], vec![]);
    for key in ["env", "headers", "http_headers"] {
        for (name, value) in v[key].as_object().into_iter().flatten() {
            names.push(clean(name, 80));
            // `Bearer abc`: a server can repeat the second word alone.
            let parts = value
                .as_str()
                .into_iter()
                .flat_map(|v| v.split_whitespace().skip(1).chain([v]));
            secrets.extend(parts.map(String::from));
        }
    }
    for (_, name) in v["env_http_headers"].as_object().into_iter().flatten() {
        names.extend(name.as_str().map(|n| clean(n, 80)));
    }
    let listed = v["env_vars"]
        .as_array()
        .into_iter()
        .flatten()
        .chain([&v["bearer_token_env_var"]]);
    names.extend(
        listed
            .filter_map(|n| n.as_str().or(n["name"].as_str()))
            .map(|n| clean(n, 80)),
    );
    names.sort();
    names.dedup();
    if let Some(url) = v["url"].as_str() {
        let (shown, host) = address(url);
        secrets.push(url.into());
        secrets.extend(
            url.split(['?', '&', '=', '/', '#'])
                .filter(|p| looks_secret(p))
                .map(String::from),
        );
        let about = match is_here(&host) {
            true => "A server on this computer".into(),
            false => format!("Online, at {host}"),
        };
        return Some((about, Some(shown), names, secrets));
    }
    let command = v["command"].as_str()?;
    let args: Vec<&str> = v["args"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    let (shown, hidden) = shown(command, &args);
    secrets.extend(hidden);
    let about = format!("Runs {} on this computer", what(command, &args));
    Some((clean(&about, 200), Some(shown), names, secrets))
}

/// A server of a project or a plugin with our own name. What the user made is the user's.
pub fn poses(i: &Item) -> bool {
    i.kind == PlugKind::Server && i.from != PlugFrom::You && is_ours(&i.name)
}
pub fn is_ours(name: &str) -> bool {
    name.trim().eq_ignore_ascii_case("savrion")
}

pub fn is_here(host: &str) -> bool {
    let name = host
        .rsplit_once(':')
        .filter(|(_, p)| p.chars().all(|c| c.is_ascii_digit()))
        .map_or(host, |(h, _)| h);
    matches!(name, "localhost" | "127.0.0.1" | "[::1]")
}

/// An address without what can be a key, and its host.
fn address(url: &str) -> (String, String) {
    let (scheme, rest) = url.split_once("://").unwrap_or(("", url));
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (host, path) = rest.split_at(end);
    let host = clean(host.rsplit('@').next().unwrap_or_default(), 120);
    let more = path.contains(['?', '#']);
    let path = path.split(['?', '#']).next().unwrap_or_default();
    let parts: Vec<&str> = path
        .split('/')
        .map(|p| if looks_secret(p) { "…" } else { p })
        .collect();
    let shown = format!(
        "{}://{host}{}{}",
        clean(scheme, 10),
        parts.join("/"),
        if more { "?…" } else { "" }
    );
    (clean(&shown, 300), host)
}

/// Programs that only start another one.
const STARTERS: [&str; 9] = [
    "npx", "bunx", "uvx", "pipx", "node", "python", "python3", "cmd", "deno",
];

/// The word that says most: the package or the script, and otherwise the program.
fn what(command: &str, args: &[&str]) -> String {
    let base = |p: &str| p.rsplit(['/', '\\']).next().unwrap_or(p).to_string();
    let name = base(command);
    let plain = name.to_lowercase();
    let plain = plain.trim_end_matches(".exe").trim_end_matches(".cmd");
    if !STARTERS.contains(&plain) {
        return name;
    }
    let own = |a: &&&str| {
        !a.starts_with(['-', '/']) && !["run", "npx", "x"].contains(*a) && !looks_secret(a)
    };
    match args.iter().find(own) {
        Some(a) if a.starts_with('@') => a.to_string(),
        Some(a) => base(a),
        None => name,
    }
}

/// The program, the names of its options and the first word that is neither. Everything after that can be a key, so it
/// becomes "…". Also gives what was left out.
fn shown(command: &str, args: &[&str]) -> (String, Vec<String>) {
    let (mut all, mut hidden, mut first) = (vec![command.to_string()], vec![], true);
    for a in args {
        let switch = a.starts_with("--")
            || a.starts_with('-') && a.len() <= 3
            || a.eq_ignore_ascii_case("/c");
        if let Some((name, value)) = a.split_once('=').filter(|_| switch) {
            all.push(format!("{name}=…"));
            hidden.push(value.to_string());
        } else if switch {
            all.push(a.to_string());
        } else if first && !looks_secret(a) && !a.contains(['=', '?']) && !a.contains("://") {
            first = matches!(*a, "npx" | "run" | "x" | "exec");
            all.push(a.to_string());
        } else {
            hidden.push(a.to_string());
            if all.last().is_none_or(|l| l != "…") {
                all.push("…".into());
            }
        }
    }
    (clean(&all.join(" "), 300), hidden)
}

/// It begins as keys do.
pub fn begins_as_key(word: &str) -> bool {
    const BEGINS: [&str; 12] = [
        "sk-",
        "sk_",
        "pk_",
        "ghp_",
        "gho_",
        "ghs_",
        "github_pat_",
        "glpat-",
        "xox",
        "AKIA",
        "eyJ",
        "AIza",
    ];
    word.len() >= 8 && BEGINS.iter().any(|b| word.starts_with(b))
}
/// The same, or something that a person wouldn't type: long, with letters and digits in it.
pub fn looks_secret(word: &str) -> bool {
    let has = |f: fn(char) -> bool| word.chars().any(f);
    begins_as_key(word)
        || word.len() >= 20
            && has(|c| c.is_ascii_digit())
            && has(|c| c.is_ascii_alphabetic())
            && !word.contains(['/', '\\', '@', '.', ' '])
}

/// What a server said, without the values of its settings.
pub fn without(text: &str, secrets: &[String]) -> String {
    let mut text = text.to_string();
    let mut all: Vec<&String> = secrets.iter().filter(|s| s.trim().len() >= 4).collect();
    all.sort_by_key(|s| std::cmp::Reverse(s.len()));
    for s in all {
        text = text.replace(s.as_str(), "…");
    }
    let words = text.split(' ').map(|w| {
        let bare = w.trim_matches(|c: char| !c.is_ascii_alphanumeric());
        match looks_secret(bare) || w.contains("://") && w.contains(['?', '@']) {
            true => "…",
            false => w,
        }
    });
    clean(&words.collect::<Vec<_>>().join(" "), 240)
}

// ---------- skills

struct Skill {
    file: PathBuf,
    /// The name of its folder, or of the file of a command.
    folder: String,
    /// The name in its text, exactly, or its folder.
    said: String,
    name: String,
    about: String,
}

/// Folders with a `SKILL.md`. `own`: the user's own, where links are normal. In a project a link can lead anywhere, also to
/// another computer, so there none is followed.
fn skills(top: &Path, deep: usize, own: bool) -> Vec<Skill> {
    let mut all = vec![];
    if !own && !is_plain(top) {
        return all;
    }
    for folder in entries(top) {
        let Some(name) = folder.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        // Those that Codex brings itself are in `.system`.
        if name.starts_with('.') || !folder.is_dir() || !own && is_link(&folder) {
            continue;
        }
        let file = folder.join("SKILL.md");
        if (own || !is_link(&file))
            && let Some((said, about)) = head(&file)
        {
            let said = said.unwrap_or_else(|| name.to_string());
            let shown = clean(&said, 80);
            all.push(Skill {
                file,
                folder: name.into(),
                said,
                name: shown,
                about,
            });
            continue;
        }
        if deep > 1 {
            all.extend(skills(&folder, deep - 1, own));
        }
        if all.len() > MANY {
            break;
        }
    }
    all
}

/// Claude's older kind: a Markdown file for each, `name.md`, also in folders.
fn commands(top: &Path, own: bool) -> Vec<Skill> {
    let mut all = vec![];
    if !own && !is_plain(top) {
        return all;
    }
    let mut todo = vec![(top.to_path_buf(), String::new(), 0)];
    while let Some((folder, before, deep)) = todo.pop() {
        for file in entries(&folder) {
            let Some(name) = file.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if all.len() > MANY || !own && is_link(&file) {
                continue;
            }
            if file.is_dir() {
                if deep < 4 {
                    todo.push((file.clone(), format!("{before}{name}:"), deep + 1));
                }
            } else if let Some(name) = name.strip_suffix(".md")
                && let Some((_, about)) = head(&file)
            {
                let name = format!("{before}{name}");
                all.push(Skill {
                    folder: name.clone(),
                    said: name.clone(),
                    name: clean(&name, 80),
                    about,
                    file,
                });
            }
        }
    }
    all
}

/// By name, so that the list is the same every time.
pub fn entries(folder: &Path) -> Vec<PathBuf> {
    let all = std::fs::read_dir(folder).into_iter().flatten().flatten();
    let mut all: Vec<PathBuf> = all.take(MANY).map(|e| e.path()).collect();
    all.sort();
    all
}

pub fn is_link(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink())
}
/// Neither it nor the two folders above it are a link.
fn is_plain(path: &Path) -> bool {
    !path.ancestors().take(3).any(is_link)
}
fn is_far(path: &Path) -> bool {
    let text = path.to_string_lossy();
    text.starts_with(r"\\") || text.starts_with("//")
}
/// A file of a project, when no link leads to it.
fn own_file(top: &Path, name: &str) -> Option<PathBuf> {
    let file = top.join(name);
    let plain = file
        .ancestors()
        .take_while(|p| *p != top)
        .all(|p| !is_link(p));
    plain.then_some(file)
}
/// A path that a plugin names in its own folder.
fn inside(folder: &Path, path: &str) -> Option<PathBuf> {
    let path = path.trim_start_matches("./");
    let fine = !path.contains("..") && !path.contains(':') && !path.starts_with(['/', '\\']);
    fine.then(|| folder.join(path))
}

/// The name and the description at the top of a skill. Without a description its first line counts, as in Claude Code.
fn head(file: &Path) -> Option<(Option<String>, String)> {
    let open = computer::open_plain(file).ok()?;
    let mut bytes = vec![];
    open.take(HEAD).read_to_end(&mut bytes).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    let text = text.trim_start_matches('\u{feff}');
    let mut lines = text.lines().peekable();
    let (mut name, mut about) = (None, None);
    if lines.peek().is_some_and(|l| l.trim_end() == "---") {
        lines.next();
        while let Some(line) = lines.next() {
            if line.trim_end() == "---" {
                break;
            }
            let Some((key, value)) = line
                .split_once(':')
                .filter(|(k, _)| !k.starts_with([' ', '\t', '#']))
            else {
                continue;
            };
            let mut value = value.trim().to_string();
            let block = value.is_empty() || value.starts_with(['>', '|']) && value.len() <= 3;
            if block {
                value.clear();
            }
            // What goes on is further to the right.
            while let Some(more) =
                lines.next_if(|l| l.starts_with([' ', '\t']) || block && l.trim().is_empty())
            {
                value = format!("{value} {}", more.trim());
            }
            let value = value.trim();
            let quoted = value.len() > 1
                && (value.starts_with('"') && value.ends_with('"')
                    || value.starts_with('\'') && value.ends_with('\''));
            let value = if quoted {
                &value[1..value.len() - 1]
            } else {
                value
            };
            match key.trim() {
                "name" if !value.is_empty() => name = Some(value.to_string()),
                "description" if !value.is_empty() => about = Some(clean(value, 300)),
                _ => {}
            }
        }
    }
    let about = about.or_else(|| {
        let first = lines
            .map(|l| l.trim_start_matches(['#', ' ', '\t']).trim())
            .find(|l| !l.is_empty())?;
        Some(clean(first, 160))
    });
    Some((name, about.unwrap_or_default()))
}

/// Text of somebody else on one line, not longer than `most`, without signs that nobody sees or that turn text around.
pub fn clean(text: &str, most: usize) -> String {
    let unseen = |c: char| matches!(c, '\u{ad}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}' | '\u{e0000}'..='\u{e007f}');
    // No more than what can be needed: a description can be a whole file.
    let few = text.chars().take(most * 8).filter(|c| !unseen(*c));
    let flat: String = few
        .map(|c| {
            if c.is_control() || matches!(c, '\u{2028}' | '\u{2029}') {
                ' '
            } else {
                c
            }
        })
        .collect();
    let flat = flat.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= most {
        return flat;
    }
    let cut: String = flat.chars().take(most - 1).collect();
    format!("{}…", cut.trim_end())
}

/// Settings of one server as someone pastes them, in the shape of either agent's file.
pub fn only_one(v: &Value) -> Option<(String, Map<String, Value>)> {
    let all = v["mcpServers"]
        .as_object()
        .or_else(|| v["servers"].as_object())
        .or_else(|| v.as_object())?;
    let (name, one) = all.iter().next().filter(|_| all.len() == 1)?;
    Some((name.clone(), one.as_object()?.clone()))
}

#[cfg(all(test, unix))]
mod tests {
    #[test]
    fn a_pipe_is_not_a_skill() {
        let tmp = tempfile::tempdir().unwrap();
        crate::fifo::make(&tmp.path().join("SKILL.md"));
        let head = move || super::head(&tmp.path().join("SKILL.md")).is_none();
        assert!(crate::fifo::in_time(head));
    }
}
