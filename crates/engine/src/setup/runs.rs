//! What a command runs of the project itself. The user said yes to exactly that, so when it changes Savrion asks again,
//! also when the new code came with a pull request of someone else.

use super::{own, plain_name, read, within};
use agents::Place;
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::Path;

/// The text of each file that decides what the command does, by its name.
pub type Runs = BTreeMap<String, String>;

/// A script that starts a script that starts a script. More than that isn't followed.
const DEEP: u32 = 4;

/// If it only installs packages. Only such a step can be left out when the same packages are kept ready.
pub fn installs_packages(step: &str) -> bool {
    let (_, rest) = in_folder(step);
    if rest.contains(['&', '|', ';', '>', '<', '%', '^']) {
        return rest.starts_with("uv venv --allow-existing && uv pip install -r ")
            || rest.starts_with("python -m venv .venv && ");
    }
    let mut words = rest.split_whitespace();
    let what = words.next().unwrap_or("");
    let does = words.next().unwrap_or("");
    matches!(
        (what, does),
        ("npm" | "pnpm" | "yarn" | "bun", "install" | "ci" | "i")
            | ("poetry" | "composer" | "bundle" | "deno", "install")
            | ("uv" | "pipenv", "sync")
            | ("cargo", "fetch")
            | ("go", "mod")
            | ("dotnet", "restore")
    )
}

/// `cd web && npm ci` is `npm ci` in the folder `web`.
pub fn in_folder(step: &str) -> (String, &str) {
    let step = step.trim();
    let Some((dir, rest)) = step.strip_prefix("cd ").and_then(|s| s.split_once("&&")) else {
        return (String::new(), step);
    };
    let dir = dir.trim().trim_matches('"').replace('\\', "/");
    let dir = dir.trim_start_matches("./").trim_end_matches('/');
    match dir {
        "." => (String::new(), rest.trim()),
        dir if plain_name(dir) => (dir.into(), rest.trim()),
        _ => (String::new(), step),
    }
}

/// As far as the project's files say. A script that is put together while it runs can't be seen here.
pub fn runs(top: &Path, step: &str) -> Runs {
    let (dir, rest) = in_folder(step);
    let mut look = Look {
        top,
        found: Runs::new(),
    };
    look.command(&dir, rest, 0);
    look.found
}

struct Look<'a> {
    top: &'a Path,
    found: Runs,
}

impl Look<'_> {
    /// Keeps a whole file. None: there is no such file, or it's there already.
    fn file(&mut self, dir: &str, name: &str) -> Option<String> {
        let path = within(dir, name);
        // A file with values runs nothing, and what is in it is never kept or shown.
        if !plain_name(&path) || self.found.contains_key(&path) || own::holds_keys(&path) {
            return None;
        }
        // The copy has other line endings than the user's folder.
        let text = match read(self.top, &path) {
            Some(text) => text.replace('\r', ""),
            None => {
                let inside = agents::place(self.top, &path) == Place::Inside;
                let m = std::fs::metadata(self.top.join(&path)).ok();
                let m = m.filter(|m| m.is_file() && inside)?;
                format!("A file of {} bytes.", m.len())
            }
        };
        self.found.insert(path, text.clone());
        Some(text)
    }

    /// Keeps a part of a file, when the rest of it changes nothing that runs.
    fn part(&mut self, path: &str, take: impl FnOnce(&str) -> Option<String>) {
        if self.found.contains_key(path) {
            return;
        }
        let text = read(self.top, path).map(|t| t.replace('\r', ""));
        if let Some(text) = text.and_then(|t| take(&t)).filter(|t| !t.is_empty()) {
            self.found.insert(path.into(), text);
        }
    }

    fn command(&mut self, dir: &str, command: &str, deep: u32) {
        if deep > DEEP {
            return;
        }
        let words: Vec<&str> = command
            .split(|c: char| c.is_whitespace() || "&|;()<>\"'`=,$".contains(c))
            .filter(|w| !w.is_empty())
            .collect();
        for w in &words {
            self.word(dir, w, deep);
        }
        let short = |w: &str| {
            let w = w.rsplit(['/', '\\']).next().unwrap_or(w).to_lowercase();
            w.trim_end_matches(".cmd")
                .trim_end_matches(".exe")
                .to_string()
        };
        for (i, w) in words.iter().enumerate() {
            match short(w).as_str() {
                "npm" | "npx" | "pnpm" | "yarn" | "bun" => self.manager(dir, &words[i + 1..], deep),
                "cargo" => drop(self.file(dir, ".cargo/config.toml")),
                "make" => drop(self.file(dir, "Makefile")),
                "bundle" => drop(self.file(dir, "Gemfile")),
                "composer" => self.part(&within(dir, "composer.json"), |t| {
                    let v: Value = serde_json::from_str(t).ok()?;
                    serde_json::to_string_pretty(v.get("scripts")?).ok()
                }),
                "uv" | "pip" | "python" | "poetry" | "pipenv" => {
                    self.file(dir, "setup.py");
                    // Builds the project's own package, which runs code while it's installed.
                    self.part(&within(dir, "pyproject.toml"), |t| {
                        let part = &t[t.find("[build-system]")?..];
                        let end = part[1..].find("\n[").map_or(part.len(), |i| i + 1);
                        Some(part[..end].trim_end().into())
                    });
                }
                _ => {}
            }
        }
    }

    /// A word of a command that names a file of the project, also without its ending: `node scripts/setup`.
    fn word(&mut self, dir: &str, word: &str, deep: u32) {
        let name = word.replace('\\', "/");
        let name = name.trim_start_matches("./");
        let mut text = self.file(dir, name);
        if text.is_none() && name.contains('/') {
            let ends = [".js", ".mjs", ".cjs", ".ts", "/index.js"];
            text = ends
                .iter()
                .find_map(|e| self.file(dir, &format!("{name}{e}")));
        }
        let last = name.rsplit('/').next().unwrap_or(name);
        let shell = !last.contains('.')
            || [".sh", ".cmd", ".bat", ".ps1"]
                .iter()
                .any(|e| last.ends_with(e));
        // What a script of the shell starts itself, from the folder it runs in.
        for line in text.iter().filter(|_| shell).flat_map(|t| t.lines()) {
            if !line.trim_start().starts_with('#') {
                self.command(dir, line, deep + 1);
            }
        }
    }

    /// npm and the like run scripts of the project's own `package.json`, also while they install.
    fn manager(&mut self, dir: &str, words: &[&str], deep: u32) {
        let plain = |w: &&&str| !w.starts_with('-');
        let mut words = words.iter().filter(plain).copied();
        let first = words.next().unwrap_or("install");
        let install = ["install", "ci", "i", "add", "rebuild"].contains(&first);
        let around = |n: &str| vec![format!("pre{n}"), n.to_string(), format!("post{n}")];
        let names: Vec<String> = match first {
            _ if install => [around("install"), around("prepare"), around("prepublish")].concat(),
            "run" | "run-script" => around(words.next().unwrap_or("")),
            name => around(name),
        };
        for at in if dir.is_empty() {
            vec![""]
        } else {
            vec!["", dir]
        } {
            for settings in [".npmrc", ".yarnrc", ".yarnrc.yml", "bunfig.toml"] {
                // They can hold a token. That is never kept, and it changes nothing that runs.
                let secret = |l: &str| {
                    let l = l.to_lowercase();
                    ["auth", "token", "password"].iter().any(|w| l.contains(w))
                };
                self.part(&within(at, settings), |t| {
                    Some(
                        t.lines()
                            .filter(|l| !secret(l))
                            .collect::<Vec<_>>()
                            .join("\n"),
                    )
                });
            }
        }
        self.file(dir, ".pnpmfile.cjs");
        let mut at = vec![dir.to_string()];
        let own = read(self.top, &within(dir, "package.json"));
        self.file(dir, "pnpm-workspace.yaml");
        let several = own.is_some_and(|t| t.contains("\"workspaces\""))
            || self.found.contains_key(&within(dir, "pnpm-workspace.yaml"));
        if install && several {
            packages(self.top, dir, &mut at);
        }
        let mut next: Vec<(String, String)> = vec![];
        for d in at {
            self.part(&within(&d, "package.json"), |t| {
                let v: Value = serde_json::from_str(t).ok()?;
                let script = |n: &String| Some((n.clone(), v["scripts"][n].as_str()?.to_string()));
                let scripts: Vec<(String, String)> = names.iter().filter_map(script).collect();
                next.extend(scripts.iter().map(|(_, s)| (d.clone(), s.clone())));
                let lines = scripts.iter().map(|(n, s)| format!("{n}: {s}"));
                Some(lines.collect::<Vec<_>>().join("\n"))
            });
        }
        for (d, script) in next {
            self.command(&d, &script, deep + 1);
        }
    }
}

/// The folders below that have a `package.json` of their own. Never through a link.
fn packages(top: &Path, dir: &str, found: &mut Vec<String>) {
    let skip = ["node_modules", "target", "dist", "build"];
    let mut all: Vec<_> = std::fs::read_dir(top.join(dir))
        .into_iter()
        .flatten()
        .flatten()
        .collect();
    all.sort_by_key(std::fs::DirEntry::file_name);
    for e in all {
        let name = e.file_name().to_string_lossy().into_owned();
        // A link is no folder here.
        if !e.file_type().is_ok_and(|t| t.is_dir())
            || name.starts_with('.')
            || skip.contains(&name.as_str())
        {
            continue;
        }
        let path = within(dir, &name);
        if top.join(&path).join("package.json").is_file() {
            found.push(path.clone());
        }
        packages(top, &path, found);
    }
}
