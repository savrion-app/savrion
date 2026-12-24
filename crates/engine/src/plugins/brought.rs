//! Skills and tool servers that a project brings along (`.claude/skills`, `.claude/commands`, `.mcp.json`, `.agents/skills`,
//! `.codex/config.toml`). They come from whoever wrote the project and can run programs, so an agent starts without them
//! until the user says yes to exactly what is there. When one of them changes after that, it's left out until the next yes.
//!
//! The answers are in `brought.json`, each with a print of what the user saw. Claude gets its skills as a copy of those
//! files, so that nothing can change between the look and the start. Codex reads its skills in the project.

use super::link::names_secret;
use super::read::{self, Found, Item};
use crate::engine::disk;
use crate::hub::lock;
use crate::{problem, time};
use agents::Plugs;
use protocol::*;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// What is in the files of a skill.
type Files = Vec<(PathBuf, Vec<u8>)>;
/// A thing as one agent sees it, its files, and why it can't be used.
type Row = (Item, Files, Option<String>);

/// More than this isn't a skill anymore, and nobody could look at it.
const MOST: u64 = 20 << 20;
const FILES: usize = 1000;
/// Signs of one line and lines of one thing in the window. What needs more can't be used: nobody could look at all of it.
const LINE: usize = 2000;
const LINES: usize = 50;
/// How long a copy of skills stays after its last start.
const KEEP: u64 = 7 * 86_400_000;

#[derive(Clone, Serialize, Deserialize)]
struct Answer {
    yes: bool,
    print: String,
}
type Answers = BTreeMap<Id, BTreeMap<String, Answer>>;

#[derive(Default)]
pub struct Kept(Mutex<Answers>);

/// What one row of the project is now.
pub struct Thing {
    pub shown: BroughtItem,
    print: String,
    /// What each agent would get of it.
    of: Vec<(Item, Files)>,
}

impl Kept {
    pub fn open(data: &Path) -> Kept {
        Kept(Mutex::new(
            computer::load(&data.join("brought.json")).unwrap_or_default(),
        ))
    }

    /// Changes with every answer for this project.
    pub fn stamp(&self, project: &Id) -> String {
        let all = lock(&self.0);
        let mine = all.get(project).into_iter().flatten();
        mine.map(|(id, a)| format!("{id} {} {}\n", a.yes, a.print))
            .collect()
    }

    /// `found`: from `read::in_project`. `top`: the folder it was read from.
    pub fn things(&self, project: &Id, found: &Found, top: &Path) -> Vec<Thing> {
        let mut rows: BTreeMap<String, Vec<Row>> = BTreeMap::new();
        for i in found.items.iter().filter(|i| i.brought) {
            let (files, no) = match contents(i, top) {
                Ok(files) => {
                    let no = refused(i).or_else(|| too_long(&runs(i, &files).0));
                    (files, no)
                }
                Err(no) => (vec![], Some(no)),
            };
            rows.entry(i.id.clone())
                .or_default()
                .push((i.clone(), files, no));
        }
        let answers = lock(&self.0).get(project).cloned().unwrap_or_default();
        let thing = |(id, all): (String, Vec<Row>)| {
            let mut hash = Sha256::new();
            let mut part = |bytes: &[u8]| {
                hash.update((bytes.len() as u64).to_le_bytes());
                hash.update(bytes);
            };
            for (i, files, no) in &all {
                part(super::word(i.agent).as_bytes());
                part(i.key.as_bytes());
                part(i.raw.to_string().as_bytes());
                part(no.as_deref().unwrap_or_default().as_bytes());
                for (name, bytes) in files {
                    part(name.to_string_lossy().as_bytes());
                    part(bytes);
                }
                // A yes is also for what was shown. When Savrion shows more than before, it asks again.
                part(runs(i, files).0.join("\n").as_bytes());
            }
            let print = hex(&hash.finalize());
            let state = match answers.get(&id) {
                None => BroughtState::Asks,
                Some(a) if !a.yes => BroughtState::No,
                Some(a) if a.print == print => BroughtState::Yes,
                Some(_) => BroughtState::Changed,
            };
            let first = &all[0].0;
            let mut shown = BroughtItem {
                kind: first.kind,
                name: first.name.clone(),
                about: first.about.clone(),
                agents: vec![],
                state,
                runs: vec![],
                files: vec![],
                no: all.iter().find_map(|(_, _, no)| no.clone()),
                id,
            };
            for (i, files, _) in &all {
                if !shown.agents.contains(&i.agent) {
                    shown.agents.push(i.agent);
                }
                let (runs, can) = runs(i, files);
                for (all, more) in [(&mut shown.runs, runs), (&mut shown.files, can)] {
                    more.into_iter().for_each(|m| {
                        if !all.contains(&m) && all.len() < 2 * LINES {
                            all.push(m)
                        }
                    });
                }
            }
            Thing {
                shown,
                print,
                of: all.into_iter().map(|(i, files, _)| (i, files)).collect(),
            }
        };
        rows.into_iter().map(thing).collect()
    }

    /// Only for what is still exactly what the user saw.
    pub fn answer(
        &self,
        data: &Path,
        project: &Id,
        things: &[Thing],
        seen: &str,
        yes: &[String],
        no: &[String],
    ) -> Result<(), Problem> {
        if stamp(things) != seen {
            return Err(problem(
                "This project changed since you looked. Look at it once more.",
                None,
            ));
        }
        let mut all = lock(&self.0);
        let mut new = all.clone();
        let mine = new.entry(project.clone()).or_default();
        for t in things {
            let id = &t.shown.id;
            let said = yes.contains(id) && t.shown.no.is_none();
            if said || no.contains(id) {
                mine.insert(
                    id.clone(),
                    Answer {
                        yes: said,
                        print: t.print.clone(),
                    },
                );
            }
        }
        computer::save(
            &data.join("brought.json"),
            &serde_json::to_vec_pretty(&new).map_err(disk)?,
        )
        .map_err(disk)?;
        *all = new;
        Ok(())
    }
}

/// Names exactly what is there.
pub fn stamp(things: &[Thing]) -> String {
    let mut hash = Sha256::new();
    for t in things {
        hash.update(format!("{} {}\n", t.shown.id, t.print));
    }
    hex(&hash.finalize())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().take(16).map(|b| format!("{b:02x}")).collect()
}

/// Everything that counts as part of it: all files of a skill, or the files of the project that a server names.
fn contents(i: &Item, top: &Path) -> Result<Files, String> {
    let mut all = vec![];
    let mut size = 0;
    let mut take = |name: PathBuf, file: &Path| -> Result<(), String> {
        size += std::fs::metadata(file).map_or(0, |m| m.len());
        if size > MOST || all.len() >= FILES {
            return Err("It has too many files, or they are too big.".into());
        }
        let bytes = computer::read_plain(file)
            .map_err(|_| "One of its files can’t be read.".to_string())?;
        all.push((name, bytes));
        Ok(())
    };
    match (i.kind, &i.file) {
        (PlugKind::Skill, Some(file)) if file.file_name().is_some_and(|n| n == "SKILL.md") => {
            let home = file.parent().unwrap_or(file);
            let mut todo = vec![home.to_path_buf()];
            let mut folders = 0;
            while let Some(folder) = todo.pop() {
                folders += 1;
                for path in read::entries(&folder) {
                    if read::is_link(&path) {
                        return Err("It has a link to somewhere else, so it can’t be used.".into());
                    }
                    if path.is_dir() {
                        if folders + todo.len() > FILES {
                            return Err("It has too many files, or they are too big.".into());
                        }
                        todo.push(path);
                    } else if let Ok(name) = path.strip_prefix(home) {
                        take(name.into(), &path)?;
                    }
                }
            }
        }
        (PlugKind::Skill, Some(file)) => take(file.file_name().unwrap_or_default().into(), file)?,
        (PlugKind::Server, _) => {
            let words = i.raw["args"]
                .as_array()
                .into_iter()
                .flatten()
                .chain([&i.raw["command"]]);
            // `NODE_OPTIONS=--require ./x.js`
            let env = i.raw["env"]
                .as_object()
                .into_iter()
                .flatten()
                .filter_map(|(_, v)| v.as_str());
            let words: Vec<&str> = words
                .filter_map(Value::as_str)
                .chain(env.flat_map(str::split_whitespace))
                .collect();
            let own = i.raw["cwd"]
                .as_str()
                .filter(|f| !f.contains(".."))
                .map(|f| top.join(f))
                .filter(|f| f != top);
            for from in [Some(top.to_path_buf()), own].into_iter().flatten() {
                for word in &words {
                    // `--config=./x.json` names a file too.
                    let path = word
                        .rsplit('=')
                        .next()
                        .unwrap_or(word)
                        .trim_start_matches("./");
                    let file = from.join(path);
                    if !path.is_empty()
                        && !path.contains("..")
                        && file.starts_with(top)
                        && file.is_file()
                    {
                        take(path.into(), &file)?;
                    }
                }
            }
        }
        _ => {}
    }
    all.sort();
    Ok(all)
}

/// The commands that run when the skill is used, before the model reads it, and the files that can be run.
pub(super) fn runs_of_skill(files: &[(PathBuf, Vec<u8>)]) -> (Vec<String>, Vec<String>) {
    const RUN: [&str; 16] = [
        "ps1", "sh", "bash", "py", "js", "mjs", "cjs", "ts", "cmd", "bat", "exe", "rb", "pl",
        "php", "vbs", "jar",
    ];
    let (mut runs, mut can) = (vec![], vec![]);
    for (name, bytes) in files {
        let ending = name
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or_default()
            .to_lowercase();
        if RUN.contains(&ending.as_str()) {
            can.push(read::clean(&name.to_string_lossy().replace('\\', "/"), 200));
        }
        if ending != "md" {
            continue;
        }
        let text = String::from_utf8_lossy(bytes);
        // A block that begins with three backticks and `!`. Claude's own pattern: ```!\s*\n?([\s\S]*?)\n?```
        for part in text.split("```!").skip(1) {
            let command = part.split("```").next().unwrap_or(part).trim();
            if !command.is_empty() {
                runs.push(command.to_string());
            }
        }
        // `!` and a command between backticks, or a whole block of them.
        for part in text.split("!`").skip(1) {
            let (block, part) = match part.strip_prefix("``") {
                Some(rest) => (true, rest),
                None => (false, part),
            };
            let end = if block {
                part.find("```")
            } else {
                part.find('`')
            };
            // Without an end Claude runs nothing.
            if let Some(end) = end {
                runs.push(part[..end].trim().to_string());
            }
        }
    }
    (runs, can)
}

/// What the user sees of it: what it runs, and the files that can be run.
fn runs(i: &Item, files: &[(PathBuf, Vec<u8>)]) -> (Vec<String>, Vec<String>) {
    match i.kind {
        PlugKind::Skill => runs_of_skill(files),
        _ => (runs_of_server(&i.raw), vec![]),
    }
}

fn too_long(lines: &[String]) -> Option<String> {
    let long = lines.len() > LINES || lines.iter().any(|l| l.chars().count() > LINE);
    long.then(|| "It runs more than can be shown here, so it can’t be used.".into())
}

/// The settings of a server that we know, and so can show. An agent can have others that start a program, such as
/// `headersHelper` of Claude Code. Those of Codex that say nothing about what runs aren't shown: how long it waits, and which
/// tools it leaves out.
const CLAUDE: [&str; 8] = [
    "type", "command", "args", "url", "env", "headers", "cwd", "timeout",
];
const CODEX: [&str; 16] = [
    "command",
    "args",
    "url",
    "env",
    "env_vars",
    "cwd",
    "http_headers",
    "env_http_headers",
    "bearer_token_env_var",
    "enabled",
    "required",
    "startup_timeout_sec",
    "startup_timeout_ms",
    "tool_timeout_sec",
    "enabled_tools",
    "disabled_tools",
];

/// Why a server can't be used: the agent would get something that the user doesn't see.
fn refused(i: &Item) -> Option<String> {
    if i.kind == PlugKind::Skill {
        return None;
    }
    if read::poses(i) {
        return Some(read::OURS.into());
    }
    let known: &[&str] = if i.agent == AgentKind::Codex {
        &CODEX
    } else {
        &CLAUDE
    };
    let words = |v: &Value| v.as_array().is_some_and(|a| a.iter().all(Value::is_string));
    let pairs = |v: &Value| {
        v.as_object()
            .is_some_and(|o| o.values().all(Value::is_string))
    };
    let fine = |key: &str, v: &Value| {
        known.contains(&key)
            && match key {
                "type" | "command" | "url" | "cwd" | "bearer_token_env_var" => v.is_string(),
                "args" | "enabled_tools" | "disabled_tools" => words(v),
                "env" | "headers" | "http_headers" | "env_http_headers" => pairs(v),
                "env_vars" => v.as_array().is_some_and(|a| {
                    a.iter()
                        .all(|n| n.is_string() || n["name"].is_string() && pairs(n))
                }),
                _ => v.is_number() || v.is_boolean(),
            }
    };
    if let Some((key, _)) = i.raw.as_object()?.iter().find(|(k, v)| !fine(k, v)) {
        return Some(format!(
            "It has a setting that Savrion doesn’t know, so it can’t be used: {}",
            read::clean(key, 60)
        ));
    }
    let both = i.raw.get("command").is_some() && i.raw.get("url").is_some();
    both.then(|| {
        "It has a command and an address, so nobody knows which one counts. It can’t be used."
            .into()
    })
}

/// A word that is only there to prove who you are. Somebody can make a package, a file or an encoded command look like that, so
/// it needs a name that says so, or the beginning that real keys have.
fn is_key(name: &str, word: &str) -> bool {
    let plain = word
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || "-_=+~".contains(c))
        || word.starts_with("eyJ");
    plain
        && !word.starts_with('-')
        && read::looks_secret(word)
        && (names_secret(name) || read::begins_as_key(word))
}

const HIDDEN: &str = "…";

/// All of it, so that nobody says yes to something that isn't shown. Only a key is left out, and then that is said.
/// Signs that nobody can see stay in: the window shows them by their number.
fn runs_of_server(v: &Value) -> Vec<String> {
    let hidden = std::cell::Cell::new(false);
    let hide = |name: &str, word: &str| match is_key(name, word) {
        true => {
            hidden.set(true);
            HIDDEN.to_string()
        }
        false => word.to_string(),
    };
    let value = |name: &str, v: &str| {
        v.split(' ')
            .map(|w| hide(name, w))
            .collect::<Vec<_>>()
            .join(" ")
    };
    let line = |text: String| text.replace('\r', "\\r").replace('\n', "\\n");
    let mut all = vec![];
    if let Some(url) = v["url"].as_str() {
        // An address only leads somewhere, so in its path anything that could be a key is left out. Never in the name of the site.
        let part = |(n, part): (usize, &str)| {
            let one = |p: &str| {
                let (name, value) = p.split_once('=').map_or(("", p), |(n, v)| (n, v));
                let secret = n > 2 && read::looks_secret(value);
                hidden.set(hidden.get() || secret);
                match (secret, name) {
                    (false, _) => p.to_string(),
                    (true, "") => HIDDEN.into(),
                    (true, name) => format!("{name}={HIDDEN}"),
                }
            };
            part.split('&').map(one).collect::<Vec<_>>().join("&")
        };
        all.push(line(
            url.split('/')
                .enumerate()
                .map(part)
                .collect::<Vec<_>>()
                .join("/"),
        ));
    }
    if let Some(command) = v["command"].as_str() {
        let mut words = vec![command.to_string()];
        let mut before = "";
        for arg in v["args"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            words.push(match arg.split_once('=') {
                Some((name, value)) if name.starts_with('-') => {
                    format!("{name}={}", hide(name, value))
                }
                // `-e`, `-enc`: code for Node or PowerShell, never a key.
                _ if before.to_lowercase().starts_with("-e") => arg.into(),
                _ => hide(if before.starts_with('-') { before } else { "" }, arg),
            });
            before = arg;
        }
        let quoted = words.into_iter().map(|w| {
            if w.is_empty() || w.contains(' ') {
                format!("\"{w}\"")
            } else {
                w
            }
        });
        all.push(line(quoted.collect::<Vec<_>>().join(" ")));
    }
    if let Some(folder) = v["cwd"].as_str() {
        all.push(line(format!("In the folder: {folder}")));
    }
    for (name, v) in v["env"].as_object().into_iter().flatten() {
        all.push(line(format!(
            "With {name}={}",
            value(name, v.as_str().unwrap_or_default())
        )));
    }
    for (name, v) in ["headers", "http_headers"]
        .iter()
        .filter_map(|k| v[k].as_object())
        .flatten()
    {
        all.push(line(format!(
            "Sends {name}: {}",
            value(name, v.as_str().unwrap_or_default())
        )));
    }
    let names = wanted(v);
    if !names.is_empty() {
        all.push(line(format!(
            "Gets from this computer: {}",
            names.join(", ")
        )));
    }
    if hidden.get() {
        all.push(format!(
            "{HIDDEN} is something that looks like a key, so it isn’t shown"
        ));
    }
    all
}

/// Names of variables of this computer whose values it would get.
fn wanted(v: &Value) -> Vec<String> {
    let mut names = vec![];
    let text = v.to_string();
    for part in text.split("${").skip(1) {
        let name: String = part
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
            .collect();
        names.push(name);
    }
    let listed = v["env_vars"]
        .as_array()
        .into_iter()
        .flatten()
        .chain([&v["bearer_token_env_var"]]);
    names.extend(
        listed
            .filter_map(|n| n.as_str().or(n["name"].as_str()))
            .map(Into::into),
    );
    names.extend(
        v["env_http_headers"]
            .as_object()
            .into_iter()
            .flatten()
            .filter_map(|(_, n)| n.as_str())
            .map(Into::into),
    );
    names.retain(|n| !n.is_empty());
    names.sort();
    names.dedup();
    names
}

/// Adds what the user said yes to, and switches off everything else that the agent would read by itself. `on`: the switch
/// of a row. `own`: the user has a server with this name, and that counts. `copies`: where those go.
pub fn give(
    out: &mut Plugs,
    agent: AgentKind,
    things: &[Thing],
    top: &Path,
    copies: &Path,
    on: impl Fn(&Item) -> bool,
    own: impl Fn(&str) -> bool,
) -> Result<(), Problem> {
    let mut copy: Vec<(PathBuf, &[u8])> = vec![];
    let mut fine: Vec<PathBuf> = vec![];
    for t in things {
        let yes = t.shown.state == BroughtState::Yes && t.shown.no.is_none();
        for (i, files) in
            t.of.iter()
                .filter(|(i, _)| yes && i.agent == agent && on(i))
        {
            match (i.kind, agent) {
                (PlugKind::Server, _) => {
                    if refused(i).is_none()
                        && i.raw["enabled"] != false
                        && !own(&i.key)
                        && !out.raw.iter().any(|(n, _)| *n == i.key)
                    {
                        out.raw.push((i.key.clone(), i.raw.clone()));
                    }
                }
                (_, AgentKind::Claude) => {
                    let command = i
                        .file
                        .as_ref()
                        .is_some_and(|f| f.file_name().is_none_or(|n| n != "SKILL.md"));
                    for (name, bytes) in files {
                        let path = match command {
                            true => Path::new("commands")
                                .join(i.key.replace(':', "/"))
                                .with_extension("md"),
                            false => Path::new("skills").join(&i.key).join(name),
                        };
                        copy.push((path, bytes));
                    }
                }
                _ => fine.extend(i.file.clone()),
            }
        }
    }
    if agent == AgentKind::Codex {
        for folder in [".agents/skills", ".codex/skills"] {
            for file in texts(&top.join(folder)) {
                if !fine.contains(&file) {
                    out.skills_at.push(file);
                }
            }
        }
    }
    if !copy.is_empty() {
        out.folder = Some(copied(copy, copies).map_err(disk)?);
    }
    Ok(())
}

/// Every `SKILL.md`, also behind a link: Codex follows those.
pub fn texts(top: &Path) -> Vec<PathBuf> {
    let (mut all, mut todo, mut looked) = (vec![], vec![(top.to_path_buf(), 0)], 0);
    while let Some((folder, deep)) = todo.pop() {
        looked += 1;
        if looked > 4000 {
            break;
        }
        for path in read::entries(&folder) {
            if path.is_dir() {
                if deep < 8 {
                    todo.push((path, deep + 1));
                }
            } else if path
                .file_name()
                .is_some_and(|n| n.eq_ignore_ascii_case("SKILL.md"))
            {
                // The agent can look at where a link leads.
                all.extend(computer::leads_to(&folder).map(|to| to.join("SKILL.md")));
                all.push(path);
            }
        }
    }
    all
}

/// The files as the user saw them, in the shape of a plugin. The same ones are only written once.
fn copied(files: Vec<(PathBuf, &[u8])>, home: &Path) -> std::io::Result<PathBuf> {
    let about = json!({ "name": "project", "version": "1.0.0", "description": "Skills that this project brings along" }).to_string();
    let mut files = files;
    files.push((".claude-plugin/plugin.json".into(), about.as_bytes()));
    files.sort();
    let mut hash = Sha256::new();
    for (name, bytes) in &files {
        hash.update(name.to_string_lossy().as_bytes());
        hash.update((bytes.len() as u64).to_le_bytes());
        hash.update(bytes);
    }
    let folder = home.join(hex(&hash.finalize()));
    // An agent with full access can write there, so what is in it is looked at each time.
    let same = files
        .iter()
        .all(|(name, bytes)| std::fs::read(folder.join(name)).is_ok_and(|b| b == *bytes))
        && count(&folder) == files.len();
    if !same {
        let _ = std::fs::remove_dir_all(&folder);
        for (name, bytes) in files {
            let file = folder.join(name);
            std::fs::create_dir_all(file.parent().unwrap_or(&folder))?;
            std::fs::write(file, bytes)?;
        }
    }
    let used = folder.with_extension("used");
    std::fs::write(&used, time::now())?;
    let now = time::millis(&time::now()).unwrap_or(0);
    for old in read::entries(home)
        .into_iter()
        .filter(|p| p.extension().is_some_and(|e| e == "used") && *p != used)
    {
        let at = std::fs::read_to_string(&old)
            .ok()
            .and_then(|t| time::millis(&t))
            .unwrap_or(0);
        if at + KEEP < now && std::fs::remove_dir_all(old.with_extension("")).is_ok() {
            let _ = std::fs::remove_file(old);
        }
    }
    Ok(folder)
}

fn count(folder: &Path) -> usize {
    read::entries(folder)
        .into_iter()
        .map(|p| if p.is_dir() { count(&p) } else { 1 })
        .sum()
}

#[cfg(test)]
#[path = "brought_tests.rs"]
mod tests;
