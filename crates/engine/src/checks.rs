//! Which commands of an agent are checks: tests, types, lint, format and build. Review shows their last result, so it
//! doesn't have to guess from the output. And the user's own list of checks of a project: kept in our data, never in the
//! project or the copy, with a first suggestion read from the project's folder.

use protocol::CheckKind::{self, *};
use protocol::{CheckList, Id, OwnCheck, Problem};
use std::path::{Path, PathBuf};

/// The kinds of check in a command, each once, in the order of `CheckKind`. Empty: it's no check.
pub fn kinds(command: &str) -> Vec<CheckKind> {
    let mut found = vec![];
    for piece in command.split(['&', '|', ';', '\n', '(', ')']) {
        found.extend(kind(piece));
    }
    let order = [Test, Types, Lint, Format, Build];
    order.into_iter().filter(|k| found.contains(k)).collect()
}

/// One command, without what runs it (`npx`, `pnpm exec`, `python -m`, a path) and without settings like `CI=1`.
fn kind(piece: &str) -> Option<CheckKind> {
    let words: Vec<String> = piece
        .split_whitespace()
        .map(|w| w.trim_matches(['"', '\'']).to_ascii_lowercase())
        .filter(|w| !w.contains('=') || w.starts_with('-'))
        .collect();
    let program = |w: &str| {
        let name = w.rsplit(['/', '\\']).next().unwrap_or(w);
        let name = name
            .strip_suffix(".exe")
            .or(name.strip_suffix(".cmd"))
            .unwrap_or(name);
        name.to_string()
    };
    let mut words: Vec<String> = words.iter().map(|w| program(w)).collect();
    // What only starts the real program.
    loop {
        let (first, second) = (words.first(), words.get(1).map(String::as_str));
        let skip = match (first.map(String::as_str), second) {
            (Some("npx" | "bunx" | "time" | "env" | "call"), _) => 1,
            (Some("pnpm" | "yarn" | "npm" | "bun"), Some("exec" | "dlx")) => 2,
            (Some("python" | "python3" | "py" | "uv" | "poetry"), Some("-m" | "run")) => 2,
            _ => break,
        };
        words.drain(..skip.min(words.len()));
    }
    let (first, rest) = words.split_first()?;
    let second = rest.first().map(String::as_str).unwrap_or_default();
    // `npm run lint`, `yarn test`, `pnpm build`: the script's name says it.
    let script = match first.as_str() {
        "npm" | "pnpm" | "yarn" | "bun" => match second {
            "run" | "run-script" => rest.get(1).map(String::as_str).unwrap_or_default(),
            s => s,
        },
        _ => "",
    };
    if !script.is_empty() {
        let base = script.split([':', '-']).next().unwrap_or(script);
        return match base {
            "test" | "tests" | "e2e" | "vitest" | "jest" => Some(Test),
            "typecheck" | "types" | "type" | "tsc" => Some(Types),
            "lint" | "eslint" => Some(Lint),
            "format" | "fmt" | "prettier" => Some(Format),
            "build" | "compile" => Some(Build),
            _ => None,
        };
    }
    let has = |w: &str| rest.iter().any(|r| r == w);
    match (first.as_str(), second) {
        ("cargo", "test" | "nextest")
        | ("go" | "deno" | "bun" | "dotnet" | "mvn" | "gradle" | "swift", "test") => Some(Test),
        (
            "pytest" | "jest" | "vitest" | "mocha" | "ava" | "tap" | "unittest" | "rspec"
            | "phpunit",
            _,
        ) => Some(Test),
        ("node", _) if has("--test") => Some(Test),
        ("cargo", "check") | ("tsc" | "vue-tsc" | "mypy" | "pyright" | "flow", _) => Some(Types),
        ("cargo", "clippy")
        | ("eslint" | "flake8" | "pylint" | "golangci-lint" | "stylelint" | "rubocop", _) => {
            Some(Lint)
        }
        ("ruff", "check") | ("biome", "lint" | "check") | ("go", "vet") | ("deno", "lint") => {
            Some(Lint)
        }
        ("ruff" | "deno" | "biome" | "dotnet", "format" | "fmt") | ("cargo", "fmt") => Some(Format),
        ("prettier" | "black" | "gofmt" | "rustfmt" | "isort", _) => Some(Format),
        ("cargo" | "go" | "dotnet" | "gradle" | "vite" | "next" | "swift", "build")
        | ("make" | "msbuild", _) => Some(Build),
        ("mvn", "package" | "compile") => Some(Build),
        _ => None,
    }
}

/// How long one check may take until the user says otherwise.
const FIRST_LIMIT: u32 = 600;
/// Files of the project that are read for the suggestion. Larger ones are left alone.
const LARGEST: u64 = 1 << 20;

fn file(data: &Path, project: &Id) -> Option<PathBuf> {
    let plain = !project.is_empty() && project.chars().all(|c| c.is_ascii_alphanumeric());
    plain.then(|| data.join("checks").join(format!("{project}.json")))
}

/// The list the user confirmed for this project. None: never.
pub fn saved(data: &Path, project: &Id) -> Option<CheckList> {
    computer::load(&file(data, project)?)
}

/// Keeps the list as the user confirmed it, after a check that each line can run as one command.
pub fn save(data: &Path, project: &Id, list: &CheckList) -> Result<(), Problem> {
    let wrong = |text: &str, detail: Option<String>| Problem {
        kind: protocol::ProblemKind::Other,
        text: text.into(),
        detail,
    };
    if list.seconds == 0 {
        return Err(wrong("A check needs at least one second.", None));
    }
    for c in &list.checks {
        if c.command.trim().is_empty() {
            return Err(wrong("A check needs a command.", None));
        }
        if c.command.chars().any(char::is_control) {
            return Err(wrong(
                "A check is one line. Put several commands in one with &&.",
                Some(c.command.clone()),
            ));
        }
    }
    let path = file(data, project).ok_or_else(|| wrong("This project is gone.", None))?;
    let text = serde_json::to_string_pretty(list).map_err(crate::engine::disk)?;
    computer::save(&path, text.as_bytes()).map_err(crate::engine::disk)
}

/// What the project's own files suggest, one per kind. Only read, nothing runs. The user sees and confirms it first.
pub fn suggest(folder: &Path) -> CheckList {
    let read = |name: &str| {
        let path = folder.join(name);
        let small =
            std::fs::symlink_metadata(&path).is_ok_and(|m| m.is_file() && m.len() <= LARGEST);
        small.then(|| std::fs::read_to_string(&path).ok()).flatten()
    };
    let mut found: Vec<OwnCheck> = vec![];
    let mut add = |kind: CheckKind, command: String| {
        if !found.iter().any(|c| c.kind == kind) {
            found.push(OwnCheck { kind, command });
        }
    };
    if let Some(scripts) = read("package.json")
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .and_then(|v| v.get("scripts").and_then(|s| s.as_object()).cloned())
    {
        let runner = [
            ("pnpm-lock.yaml", "pnpm"),
            ("yarn.lock", "yarn"),
            ("bun.lockb", "bun"),
            ("bun.lock", "bun"),
        ]
        .into_iter()
        .find(|(lock, _)| folder.join(lock).is_file())
        .map_or("npm", |(_, runner)| runner);
        // Only scripts that check: `format` itself would change files.
        let wanted: [(CheckKind, &[&str]); 5] = [
            (Test, &["test"]),
            (
                Types,
                &["typecheck", "type-check", "types", "check-types", "tsc"],
            ),
            (Lint, &["lint"]),
            (
                Format,
                &[
                    "format:check",
                    "fmt:check",
                    "check-format",
                    "prettier:check",
                ],
            ),
            (Build, &["build"]),
        ];
        for (kind, names) in wanted {
            let Some(name) = names.iter().find(|n| {
                scripts
                    .get(**n)
                    .and_then(|s| s.as_str())
                    .is_some_and(|s| !s.contains("no test specified"))
            }) else {
                continue;
            };
            add(
                kind,
                match *name {
                    "test" => format!("{runner} test"),
                    name => format!("{runner} run {name}"),
                },
            );
        }
    }
    if read("Cargo.toml").is_some() {
        add(Test, "cargo test".into());
        add(Lint, "cargo clippy --all-targets".into());
        add(Format, "cargo fmt --check".into());
    }
    if read("go.mod").is_some() {
        add(Test, "go test ./...".into());
        add(Lint, "go vet ./...".into());
        add(Format, "gofmt -l .".into());
    }
    if read("deno.json").or_else(|| read("deno.jsonc")).is_some() {
        add(Test, "deno test".into());
        add(Lint, "deno lint".into());
        add(Format, "deno fmt --check".into());
    }
    let python = read("pyproject.toml");
    if python.is_some() || read("pytest.ini").is_some() || read("setup.cfg").is_some() {
        add(Test, "python -m pytest".into());
    }
    if python.is_some_and(|p| p.contains("[tool.ruff")) {
        add(Lint, "ruff check .".into());
        add(Format, "ruff format --check .".into());
    }
    if read("Makefile").is_some_and(|m| m.lines().any(|l| l.starts_with("test:"))) {
        add(Test, "make test".into());
    }
    found.sort_by_key(|c| c.kind as u8);
    CheckList {
        checks: found,
        seconds: FIRST_LIMIT,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_suggestion_comes_from_the_project_and_the_list_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path();
        std::fs::write(
            p.join("package.json"),
            r#"{"scripts":{"test":"vitest run","lint":"eslint .","format":"prettier -w .","format:check":"prettier -c .","typecheck":"tsc","dev":"vite"}}"#,
        )
        .unwrap();
        std::fs::write(p.join("pnpm-lock.yaml"), "").unwrap();
        let got: Vec<(CheckKind, String)> = suggest(p)
            .checks
            .into_iter()
            .map(|c| (c.kind, c.command))
            .collect();
        let want = [
            (Test, "pnpm test"),
            (Types, "pnpm run typecheck"),
            (Lint, "pnpm run lint"),
            (Format, "pnpm run format:check"),
        ];
        assert_eq!(got, want.map(|(k, c)| (k, c.to_string())));
        std::fs::write(
            p.join("package.json"),
            r#"{"scripts":{"test":"echo \"Error: no test specified\" && exit 1"}}"#,
        )
        .unwrap();
        std::fs::write(p.join("Cargo.toml"), "[package]").unwrap();
        let got = suggest(p).checks;
        assert_eq!(got[0].command, "cargo test");
        assert_eq!(suggest(&p.join("nothing")).checks, []);

        let data = p.join("data");
        let project: Id = "01ABC".into();
        assert_eq!(saved(&data, &project), None);
        let mut list = suggest(p);
        save(&data, &project, &list).unwrap();
        assert_eq!(saved(&data, &project), Some(list.clone()));
        list.checks[0].command = "cargo test\r\ndel /q *".into();
        assert!(save(&data, &project, &list).is_err());
        list.checks[0].command = "  ".into();
        assert!(save(&data, &project, &list).is_err());
        assert!(save(&data, &"../x".into(), &suggest(p)).is_err());
    }

    #[test]
    fn checks_are_told_from_other_commands() {
        let cases: &[(&str, &[CheckKind])] = &[
            ("npm test", &[Test]),
            ("npm run test:unit -- --watch=false", &[Test]),
            ("pnpm exec vitest run", &[Test]),
            ("npx jest src", &[Test]),
            ("cargo test -p engine", &[Test]),
            ("python -m pytest -q", &[Test]),
            ("node --test", &[Test]),
            ("CI=1 go test ./...", &[Test]),
            ("npx tsc --noEmit", &[Types]),
            ("npm run typecheck", &[Types]),
            ("cargo check", &[Types]),
            ("npm run lint", &[Lint]),
            ("cargo clippy -- -D warnings", &[Lint]),
            ("ruff check .", &[Lint]),
            ("npx prettier --check .", &[Format]),
            ("cargo fmt --check", &[Format]),
            ("ruff format", &[Format]),
            ("npm run build", &[Build]),
            ("cargo build --release", &[Build]),
            (
                "cargo fmt && cargo clippy && cargo test",
                &[Test, Lint, Format],
            ),
            (r".\node_modules\.bin\eslint.cmd src", &[Lint]),
        ];
        for (command, want) in cases {
            assert_eq!(kinds(command), *want, "{command}");
        }
        for not in [
            "ls -la",
            "cat test/cart.test.js",
            "git status",
            "npm install",
            "echo npm test",
            "grep -r build src",
            "rm -rf build",
            "npm run dev",
            "Get-Content a.txt",
        ] {
            assert_eq!(kinds(not), [], "{not}");
        }
    }
}
