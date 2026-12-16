//! What the project's own files ask for: one install per lock file, and the scripts that the project brings along.

use super::runs::runs;
use super::{on_path, read, within};
use protocol::{SetupFound, SetupScript, SetupWhat};
use serde_json::Value;
use std::collections::HashSet;
use std::path::Path;

/// Folders with projects that are only an example or part of a test.
const ASIDE: [&str; 13] = [
    "test",
    "tests",
    "__tests__",
    "fixtures",
    "fixture",
    "example",
    "examples",
    "samples",
    "templates",
    "vendor",
    "third_party",
    "node_modules",
    "testdata",
];

struct Install {
    from: &'static str,
    command: String,
    program: &'static str,
    /// Savrion would choose it.
    sure: bool,
}

/// `names`: the files that a copy has.
pub fn found(top: &Path, names: &[String]) -> Vec<SetupFound> {
    let all: HashSet<&str> = names.iter().map(String::as_str).collect();
    let folder = |n: &String| n.rsplit_once('/').map_or("", |(d, _)| d).to_string();
    let depth = |d: &str| {
        if d.is_empty() {
            0
        } else {
            1 + d.matches('/').count()
        }
    };
    let aside = |d: &str| {
        d.split('/')
            .any(|p| ASIDE.contains(&p.to_lowercase().as_str()))
    };
    let dirs: HashSet<String> = names.iter().map(folder).collect();
    let mut dirs: Vec<String> = dirs.into_iter().filter(|d| !aside(d)).collect();
    dirs.sort_by_key(|d| (depth(d), d.clone()));

    let mut list: Vec<SetupFound> = vec![];
    for dir in dirs {
        for i in installs(top, &dir, &all) {
            let command = match dir.as_str() {
                "" => i.command,
                dir if cfg!(windows) => {
                    format!("cd {} && {}", quoted(&dir.replace('/', "\\")), i.command)
                }
                dir => format!("cd {} && {}", quoted(dir), i.command),
            };
            list.push(SetupFound {
                command,
                what: SetupWhat::Packages,
                from: within(&dir, i.from),
                suggest: i.sure && depth(&dir) <= 2,
                script: None,
                missing: on_path(i.program).is_none().then(|| i.program.into()),
            });
        }
    }
    let runner = list
        .iter()
        .filter(|f| !f.from.contains('/'))
        .filter_map(|f| f.command.split(' ').next())
        .find(|r| ["npm", "pnpm", "yarn", "bun"].contains(r));
    let runner = runner.unwrap_or("npm").to_string();
    for (from, command) in scripts(top, &all, &runner) {
        if list.iter().any(|f| f.command == command) {
            continue;
        }
        let program = match command.strip_prefix('"') {
            Some(c) => c.split('"').next(),
            None => command.split(' ').next(),
        };
        let program = program.unwrap_or("").to_string();
        let found =
            program.contains(['/', '\\', ':']) || ["call", "cd"].contains(&program.as_str());
        let code = runs(top, &command);
        // The script itself, before what it starts.
        let script = code.get_key_value(&from).or(code.iter().next());
        list.push(SetupFound {
            script: script.map(|(path, text)| SetupScript {
                path: path.clone(),
                text: text.clone(),
            }),
            missing: (!found && on_path(&program).is_none()).then_some(program),
            command,
            what: SetupWhat::Own,
            from,
            suggest: false,
        });
    }
    list
}

fn quoted(dir: &str) -> String {
    match dir.contains([' ', '&', '(', ')', '\'', '^', ',', ';', '=']) {
        true => format!("\"{dir}\""),
        false => dir.into(),
    }
}

fn installs(top: &Path, dir: &str, all: &HashSet<&str>) -> Vec<Install> {
    let has = |n: &str| all.contains(within(dir, n).as_str());
    let mut out: Vec<Install> = vec![];
    let mut add = |from, command: &str, program, sure| {
        let command = command.to_string();
        out.push(Install {
            from,
            command,
            program,
            sure,
        });
    };
    if has("pnpm-lock.yaml") {
        add(
            "pnpm-lock.yaml",
            "pnpm install --frozen-lockfile",
            "pnpm",
            true,
        );
    } else if has("yarn.lock") {
        let how = match has(".yarnrc.yml") {
            true => "yarn install --immutable",
            false => "yarn install --frozen-lockfile",
        };
        add("yarn.lock", how, "yarn", true);
    } else if let Some(lock) = ["bun.lock", "bun.lockb"].into_iter().find(|l| has(l)) {
        // By itself bun makes hard links, and then a change in one copy changes every project.
        add(
            lock,
            "bun install --frozen-lockfile --backend=copyfile",
            "bun",
            true,
        );
    } else if let Some(lock) = ["package-lock.json", "npm-shrinkwrap.json"]
        .into_iter()
        .find(|l| has(l))
    {
        add(lock, "npm ci", "npm", true);
    } else if has("package.json") && dir.is_empty() {
        let json = read(top, "package.json").and_then(|t| serde_json::from_str::<Value>(&t).ok());
        let some = |v: &Value, k: &str| v[k].as_object().is_some_and(|o| !o.is_empty());
        if json.is_some_and(|v| some(&v, "dependencies") || some(&v, "devDependencies")) {
            // A lock file that the project doesn't have would look like a change of the agent.
            add("package.json", "npm install --no-package-lock", "npm", true);
        }
    }
    if has("uv.lock") {
        add("uv.lock", "uv sync --frozen", "uv", true);
    } else if has("poetry.lock") {
        add(
            "poetry.lock",
            "poetry install --no-interaction",
            "poetry",
            true,
        );
    } else if has("Pipfile.lock") {
        add("Pipfile.lock", "pipenv sync --dev", "pipenv", true);
    } else if has("requirements.txt") {
        if on_path("uv").is_some() {
            // uv makes the folder `.venv` such that Git never sees it.
            let how = "uv venv --allow-existing && uv pip install -r requirements.txt";
            add("requirements.txt", how, "uv", true);
        } else {
            let python = if cfg!(windows) {
                r".venv\Scripts\python"
            } else {
                ".venv/bin/python"
            };
            let how =
                format!("python -m venv .venv && {python} -m pip install -r requirements.txt");
            // Otherwise thousands of files would look like the agent's work.
            let named = |t: String| {
                t.lines()
                    .any(|l| matches!(l.trim().trim_matches('/'), ".venv" | ".venv*"))
            };
            let ignored = [".gitignore".into(), within(dir, ".gitignore")];
            let ignored = ignored.iter().filter_map(|f| read(top, f)).any(named);
            add("requirements.txt", &how, "python", ignored);
        }
    }
    for (from, how, program) in [
        ("Cargo.lock", "cargo fetch --locked", "cargo"),
        ("go.sum", "go mod download", "go"),
        (
            "composer.lock",
            "composer install --no-interaction",
            "composer",
        ),
        ("Gemfile.lock", "bundle install", "bundle"),
        ("deno.lock", "deno install --frozen", "deno"),
        (
            "packages.lock.json",
            "dotnet restore --locked-mode",
            "dotnet",
        ),
    ] {
        if has(from) {
            add(from, how, program, true);
        }
    }
    out
}

/// Scripts that get the project ready, by the names people give them, also the ones they wrote for other apps.
fn scripts(top: &Path, all: &HashSet<&str>, runner: &str) -> Vec<(String, String)> {
    let json = |name: &str| {
        let text = all.contains(name).then(|| read(top, name)).flatten()?;
        serde_json::from_str::<Value>(&text).ok()
    };
    let mut out: Vec<(String, String)> = vec![];
    for (name, at) in [
        ("conductor.json", "/scripts/setup"),
        (".superset/config.json", "/setup"),
        (".cursor/environment.json", "/install"),
        (".cursor/worktrees.json", "/setup-worktree"),
    ] {
        let Some(v) = json(name).and_then(|v| v.pointer(at).cloned()) else {
            continue;
        };
        let lines: Vec<&str> = match &v {
            Value::Array(all) => all.iter().filter_map(Value::as_str).collect(),
            v => v.as_str().into_iter().collect(),
        };
        let one = |l: &&str| !l.is_empty() && !l.chars().any(char::is_control);
        let lines = lines.into_iter().map(str::trim).filter(one);
        out.extend(lines.map(|l| (name.into(), l.into())));
    }
    if let Some(v) = json("package.json") {
        for name in ["setup", "bootstrap"] {
            if v["scripts"][name].is_string() {
                out.push(("package.json".into(), format!("{runner} run {name}")));
            }
        }
    }
    for dir in ["", "scripts/", "script/", "bin/"] {
        for name in ["setup", "bootstrap", "dev-setup"] {
            for end in [
                ".sh", "", ".ps1", ".cmd", ".bat", ".js", ".mjs", ".cjs", ".py",
            ] {
                let path = format!("{dir}{name}{end}");
                // `setup.py` at the top belongs to the package itself and gets nothing ready.
                if !all.contains(path.as_str()) || path == "setup.py" {
                    continue;
                }
                let command = match end {
                    ".sh" | "" => format!("{} {path}", shell()),
                    ".ps1" => format!("powershell -NoProfile -ExecutionPolicy Bypass -File {path}"),
                    // Without its folder Windows doesn't find it: see `by_name` in `task/ready.rs`.
                    ".cmd" | ".bat" if cfg!(windows) => {
                        let path = path.replace('/', "\\");
                        let here = if path.contains('\\') { "" } else { ".\\" };
                        format!("call {here}{path}")
                    }
                    ".js" | ".mjs" | ".cjs" => format!("node {path}"),
                    ".py" => format!("python {path}"),
                    _ => continue,
                };
                out.push((path, command));
            }
        }
    }
    if read(top, "Makefile").is_some_and(|m| m.lines().any(|l| l.starts_with("setup:"))) {
        out.push(("Makefile".into(), "make setup".into()));
    }
    out
}

/// On Windows the one that comes with Git. Never `bash` by its name alone, because that one starts Linux.
fn shell() -> String {
    if !cfg!(windows) || on_path("sh").is_some() {
        return "sh".into();
    }
    let own = on_path("git").and_then(|g| Some(g.parent()?.parent()?.join(r"bin\sh.exe")));
    let own = own.filter(|s| s.is_file());
    own.map_or("sh".into(), |s| format!("\"{}\"", s.display()))
}
