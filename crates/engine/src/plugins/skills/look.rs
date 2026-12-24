//! What a skill is, told from its files: its name, what it can do by itself and what it lets the agent do. The files come from a
//! stranger. Nothing here follows them or runs them.

use super::super::{brought, read};
use super::get::{self, is_part};
use protocol::SkillLook;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::Path;

/// By their path in the folder of the skill, with `/`.
pub type Files = Vec<(String, Vec<u8>)>;

#[derive(Debug, Clone)]
pub struct Skill {
    /// How the page and Codex call it: the name in its text, or its folder.
    pub row: String,
    pub files: Files,
    pub look: SkillLook,
    /// What it says itself: its maker, its version and its licence.
    pub says: Option<String>,
    pub version: Option<String>,
    pub licence: Option<String>,
}

/// As much of the text as the window shows.
const TEXT: usize = 40_000;
/// Files that only a program needs, or that start something when somebody opens them. A skill has no use for them.
const PROGRAMS: [&str; 14] = [
    "exe", "dll", "com", "scr", "msi", "msix", "lnk", "url", "sys", "cpl", "hta", "reg", "so",
    "dylib",
];
/// Tools that only look.
const LOOKS: [&str; 9] = [
    "Read",
    "Grep",
    "Glob",
    "LS",
    "Skill",
    "TodoWrite",
    "TodoRead",
    "AskUserQuestion",
    "NotebookRead",
];
/// Claude has these itself.
const TAKEN: [&str; 3] = ["synced", "anthropic-skills", "savrion"];

/// `folder`: how its folder is called. `Err`: why it can't be used.
pub fn skill(folder: &str, mut files: Files) -> Result<Skill, String> {
    files.sort();
    fit(files
        .iter()
        .map(|(n, b)| (n.as_str(), b.len() as u64, false)))?;
    let main = files
        .iter()
        .find(|(n, _)| n == "SKILL.md")
        .ok_or("It has no SKILL.md.")?;
    // In another way of writing letters everything could stand there.
    let text = std::str::from_utf8(&main.1)
        .ok()
        .filter(|t| !t.contains('\0'));
    let text = text.ok_or("Its SKILL.md isn’t plain text, so Savrion can’t tell what it does.")?;
    // The mark that some editors put first. A second one would be a sign that not everybody skips.
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let top = top(text);
    let get = |key: &str| {
        top.get(key)
            .map(|v| read::clean(v, 300))
            .filter(|v| !v.is_empty())
    };
    // Those run by themselves at moments that the user doesn't see, also in the agent's own program.
    if top.contains_key(ODD) {
        return Err("The lines at its top aren’t written in the usual way, so Savrion can’t tell what it does.".into());
    }
    if files.iter().any(|(n, _)| {
        n.split('/')
            .any(|p| p.ends_with("-plugin") && p.starts_with('.'))
    }) {
        return Err(
            "It’s a whole plugin inside a skill, and that can run commands by itself.".into(),
        );
    }
    if top.keys().any(|k| k.eq_ignore_ascii_case("hooks")) {
        return Err("It has hooks: commands that run by themselves while an agent works. Savrion doesn’t add those.".into());
    }
    let name = [top.get("name").map(String::as_str), Some(folder)]
        .into_iter()
        .flatten()
        .map(str::trim)
        .find(|n| is_name(n));
    let name = name
        .ok_or("Its name has signs that can’t be in the name of a folder.")?
        .to_string();
    let bytes: Vec<(std::path::PathBuf, Vec<u8>)> =
        files.iter().map(|(n, b)| (n.into(), b.clone())).collect();
    let (runs, scripts) = brought::runs_of_skill(&bytes);
    let tells = [
        "```bash",
        "```sh",
        "```zsh",
        "```shell",
        "```console",
        "```powershell",
        "```cmd",
        "```bat",
    ]
    .iter()
    .any(|w| text.contains(w));
    let row = read::clean(
        top.get("name")
            .filter(|n| !n.is_empty())
            .map_or(folder, String::as_str),
        80,
    );
    let look = SkillLook {
        about: get("description").unwrap_or_default(),
        text: text.chars().take(TEXT).collect(),
        runs,
        allows: allows(top.get("allowed-tools").map_or("", String::as_str)),
        scripts,
        files: files.len() as u32,
        tells,
        there: vec![],
        name,
    };
    Ok(Skill {
        row,
        says: get("author").or_else(|| get("metadata.author")),
        version: get("version").or_else(|| get("metadata.version")),
        licence: get("license"),
        look,
        files,
    })
}

/// Only what can be in a skill, and not too much of it. Looks at the names and sizes, before anything is read.
pub fn fit<'a>(files: impl Iterator<Item = (&'a str, u64, bool)>) -> Result<(), String> {
    let (mut count, mut size) = (0, 0);
    let mut names = std::collections::HashSet::new();
    for (name, bytes, link) in files {
        if link {
            return Err("It has a link to somewhere else, so it can’t be added.".into());
        }
        if !name.split('/').all(is_part) || name.len() > 200 {
            return Err("One of its files has a name that isn’t safe to use.".into());
        }
        let ending = name
            .rsplit('/')
            .next()
            .and_then(|n| n.rsplit_once('.'))
            .map_or(String::new(), |e| e.1.to_lowercase());
        if PROGRAMS.contains(&ending.as_str()) {
            return Err(format!(
                "It brings a program along ({}), so it can’t be added.",
                read::clean(name, 80)
            ));
        }
        // On Windows these are one file.
        if !names.insert(name.to_lowercase()) {
            return Err("Two of its files have the same name.".into());
        }
        (count, size) = (count + 1, size + bytes);
        if count > get::FILES || size > get::BYTES || bytes > get::ONE {
            return Err("It has too many files, or they are too big.".into());
        }
    }
    Ok(())
}

pub fn is_name(name: &str) -> bool {
    is_part(name)
        && name.len() <= 64
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
        && !name.starts_with(['.', '-'])
        && !TAKEN.iter().any(|t| name.eq_ignore_ascii_case(t))
}

/// The key for lines that nobody could be sure of: another reader could find something else in them, such as hooks.
const ODD: &str = "?";

/// Keys that give a skill power. One that only looks like it, such as `Allowed_Tools`, isn't understood.
const POWERS: [&str; 2] = ["hooks", "allowed-tools"];

fn is_power(key: &str) -> bool {
    let plain = |k: &str| k.replace(['-', '_'], "").to_ascii_lowercase();
    POWERS.iter().any(|p| plain(p) == plain(key))
}

/// `key: value`, with a key of plain letters and nothing between it and the colon.
fn pair(line: &str) -> Option<(&str, &str)> {
    line.split_once(':').filter(|(k, v)| {
        !k.is_empty()
            && k.chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
            && (v.is_empty() || v.starts_with(' '))
    })
}

fn is_fence(line: &str) -> bool {
    line.trim_end_matches([' ', '\t']) == "---"
}

/// Not a top, and another reader could take it for one: with something before it, or as YAML of its own.
fn almost(text: &str) -> bool {
    let seen = |c: char| c.is_ascii_graphic() || c.is_alphanumeric();
    let text = text.trim_start_matches(|c: char| !seen(c));
    text.starts_with("---") || text.starts_with("%YAML")
}

/// After the top comes a second one. A line across the page is fine.
fn again(rest: &str) -> bool {
    let mut lines = rest.lines().skip_while(|l| l.trim().is_empty());
    let first = lines.next().is_some_and(is_fence);
    let key =
        |l: &str| l.trim_start().starts_with(['{', '"', '\'', '?']) || pair(l.trim()).is_some();
    first && lines.next().is_some_and(key) && lines.any(is_fence)
}

/// The few lines at the top, as far as they are simple: `key: value`, a list, a text over several lines, and one step deeper as
/// `metadata.author`. A line that isn't understood is kept with the key before it, so nothing disappears without a trace.
///
/// YAML can say one thing in many ways: with quotes and escapes around a key, everything one step deeper, as a map between
/// braces, by a name for something that stands elsewhere. Those aren't read here. They are ODD, and then nobody adds the skill.
pub fn top(text: &str) -> BTreeMap<String, String> {
    let mut all: BTreeMap<String, String> = BTreeMap::new();
    let mut odd = false;
    let mut lines = text.split_inclusive('\n');
    if !lines.next().is_some_and(|l| is_fence(ended(l))) {
        if almost(text) {
            all.insert(ODD.into(), String::new());
        }
        return all;
    }
    let mut key = String::new();
    // What the last key has: nothing on its own line yet, or a text in which every sign is only text.
    let (mut empty, mut block) = (false, false);
    // Everything about the tools as it stands there, because the quotes say how to read it.
    let mut tools = String::new();
    let mut closed = false;
    for line in lines.by_ref() {
        let line = ended(line);
        if is_fence(line) {
            closed = true;
            break;
        }
        // For YAML some of these are the end of a line.
        odd |= line.chars().any(|c| {
            c.is_control() && c != '\t' || matches!(c, '\u{85}' | '\u{2028}' | '\u{2029}')
        });
        // Only these two are space for YAML.
        let bare = line.trim_matches([' ', '\t']);
        if bare.is_empty() {
            continue;
        }
        let deeper = line.starts_with([' ', '\t']);
        // One quote that is still open: then it's no remark.
        let open = |q: char| key == "allowed-tools" && tools.matches(q).count() % 2 == 1;
        if bare.starts_with('#') && !(deeper && block) {
            odd |= open('"') || open('\'');
            continue;
        }
        // Somebody else's end, a step to the side that YAML doesn't know, or a beginning that is deeper than what follows.
        odd |= matches!(bare, "---" | "...")
            || !block
                && line[..line.len() - line.trim_start_matches([' ', '\t']).len()].contains('\t')
            || line.starts_with('\t')
            || deeper && key.is_empty();
        let value = |v: &str| {
            let v = v.trim();
            let quoted = v.len() > 1
                && (v.starts_with('"') && v.ends_with('"')
                    || v.starts_with('\'') && v.ends_with('\''));
            if quoted {
                v[1..v.len() - 1].to_string()
            } else {
                v.to_string()
            }
        };
        let item = bare == "-" || bare.starts_with("- ");
        match pair(bare) {
            Some((k, v)) if !deeper => {
                key = k.to_string();
                let v = v.trim();
                let header = v.starts_with(['>', '|']);
                block = header && v.len() <= 3 && v[1..].chars().all(|c| "+-123456789".contains(c));
                empty = v.is_empty();
                // Twice the same: which one counts differs. And a value that stands somewhere else, or is of a kind of its own.
                odd |= all.contains_key(&key)
                    || header && !block
                    || v.starts_with(['&', '*', '!'])
                    || is_power(k)
                        && !POWERS
                            .iter()
                            .any(|p| k.eq_ignore_ascii_case(p) && (*p == "hooks" || k == *p));
                if key == "allowed-tools" {
                    tools = format!("{v}\n");
                }
                all.insert(key.clone(), if block { String::new() } else { value(v) });
            }
            // The first letter of a line is a key, or one of a list that belongs to a key.
            _ if !deeper && !(item && empty) => odd = true,
            Some((k, v)) if key == "metadata" && !block => {
                drop(all.insert(format!("metadata.{k}"), value(v)))
            }
            deep => {
                odd |= !block && key != "metadata" && deep.is_some_and(|(k, _)| is_power(k));
                if key == "allowed-tools" {
                    tools += bare;
                    tools.push('\n');
                }
                let old = all.entry(key.clone()).or_default();
                if !old.is_empty() {
                    old.push(' ');
                }
                old.push_str(&value(bare.strip_prefix("- ").unwrap_or(bare)));
            }
        }
    }
    // With an escape a name can be any other one. And `*it` is what was called `&it` before.
    odd |= tools.contains('"') && tools.contains('\\')
        || all.get("name").is_some_and(|n| n.contains('\\'))
        || tools
            .lines()
            .flat_map(|l| parts(l.strip_prefix("- ").unwrap_or(l)))
            .any(|t| t.starts_with(['&', '*', '!']));
    if odd || !closed || again(&lines.collect::<String>()) {
        all.insert(ODD.into(), String::new());
    }
    all
}

/// A line without its end, also one of Windows.
fn ended(line: &str) -> &str {
    let line = line.strip_suffix('\n').unwrap_or(line);
    line.strip_suffix('\r').unwrap_or(line)
}

/// `Read, Bash(git *), Write` and the same with spaces or as a list. What only looks isn't worth a word.
pub fn allows(text: &str) -> Vec<String> {
    let mut all: Vec<String> = parts(text)
        .into_iter()
        .map(|t| read::clean(t.trim_matches(['"', '\'']), 200))
        .filter(|t| !t.is_empty() && !LOOKS.contains(&t.as_str()))
        .collect();
    all.dedup();
    all
}

/// One for each tool, as it's written there, with its quotes.
fn parts(text: &str) -> Vec<String> {
    let (mut all, mut now, mut deep) = (vec![], String::new(), 0);
    for c in text.trim_matches(['[', ']']).chars() {
        match c {
            '(' => deep += 1,
            ')' => deep -= 1,
            _ => {}
        }
        if deep <= 0 && (c == ',' || c.is_whitespace()) {
            all.push(std::mem::take(&mut now));
        } else {
            now.push(c);
        }
    }
    all.push(now);
    all
}

/// Names exactly these files. The same for the same ones, wherever they are.
pub fn print(files: &Files) -> String {
    let mut sorted: Vec<&(String, Vec<u8>)> = files.iter().collect();
    sorted.sort();
    let mut hash = Sha256::new();
    for (name, bytes) in sorted {
        hash.update((name.len() as u64).to_le_bytes());
        hash.update(name.as_bytes());
        hash.update((bytes.len() as u64).to_le_bytes());
        hash.update(bytes);
    }
    hex(&hash.finalize())
}
pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// What Python and the file manager leave behind by themselves isn't a change of the user.
const LEFT_BEHIND: [&str; 5] = [
    "__pycache__",
    ".DS_Store",
    "Thumbs.db",
    "desktop.ini",
    ".pytest_cache",
];

/// What is in a folder of a skill now. `None`: it isn't there. `Err`: there is something in it that never came from here.
pub fn on_disk(folder: &Path) -> Option<Result<Files, String>> {
    // The folder itself can be a link too, and then it isn't the one that was made here.
    let there = std::fs::symlink_metadata(folder).ok()?;
    if !there.is_dir() || read::is_link(folder) {
        return Some(Err("It’s a link to somewhere else now.".into()));
    }
    let (mut files, mut todo, mut size) = (vec![], vec![(folder.to_path_buf(), String::new())], 0);
    while let Some((at, before)) = todo.pop() {
        for path in read::entries(&at) {
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                return Some(Err("One of its files has a name that can’t be read.".into()));
            };
            if LEFT_BEHIND.contains(&name) {
                continue;
            }
            let full = format!("{before}{name}");
            if read::is_link(&path) {
                return Some(Err("It has a link to somewhere else.".into()));
            }
            if path.is_dir() {
                todo.push((path, format!("{full}/")));
            } else {
                size += std::fs::metadata(&path).map_or(0, |m| m.len());
                if files.len() >= get::FILES || size > get::BYTES {
                    return Some(Err("It has too many files, or they are too big.".into()));
                }
                match computer::read_plain(&path) {
                    Ok(bytes) => files.push((full, bytes)),
                    Err(_) => return Some(Err("One of its files can’t be read.".into())),
                }
            }
            if todo.len() > get::FILES {
                return Some(Err("It has too many folders.".into()));
            }
        }
    }
    files.sort();
    Some(Ok(files))
}

/// Which licence a file with one is, by its first lines.
pub fn licence(text: &str) -> Option<String> {
    let head: String = text.chars().take(2500).collect::<String>().to_lowercase();
    let has = |w: &str| head.contains(w);
    let name = if has("apache license") {
        "Apache-2.0"
    } else if has("mit license") || has("permission is hereby granted, free of charge") {
        "MIT"
    } else if has("gnu affero general public license") {
        "AGPL"
    } else if has("gnu lesser general public license") {
        "LGPL"
    } else if has("gnu general public license") {
        "GPL"
    } else if has("mozilla public license") {
        "MPL-2.0"
    } else if has("redistribution and use in source and binary forms") {
        "BSD"
    } else if has("attribution-sharealike 4.0") {
        "CC-BY-SA-4.0"
    } else if has("attribution 4.0") {
        "CC-BY-4.0"
    } else {
        return None;
    };
    Some(name.into())
}

#[cfg(all(test, unix))]
mod tests {
    #[test]
    fn a_skill_with_a_pipe_in_it_waits_for_nothing() {
        let tmp = tempfile::tempdir().unwrap();
        crate::fifo::make(&tmp.path().join("run.sh"));
        let said = crate::fifo::in_time(move || super::on_disk(tmp.path()));
        assert_eq!(said, Some(Err("One of its files can’t be read.".into())));
    }
}
