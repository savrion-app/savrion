//! What a project may set for Aider. Aider takes settings from `.aider.conf.yml`, `.aider.model.settings.yml` and `.env`,
//! at the top of the repository and in the folder it runs in, also in a project that was just cloned. The settings of the
//! user in the home folder are theirs and aren't looked at.
//!
//! Written for Aider 0.86, which reads the first two with PyYAML and the last with python-dotenv. It also reads
//! `.aider.model.metadata.json` there (prices and sizes of models) and `.aiderignore` (patterns): both can say anything.

use crate::job::command;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

/// The settings that a project may have, in both files. A name that isn't here isn't passed on.
const FINE: &[&str] = &[
    // The model and how it is used.
    "model",
    "weak-model",
    "editor-model",
    "edit-format",
    "editor-edit-format",
    "architect",
    "auto-accept-architect",
    "alias",
    "reasoning-effort",
    "thinking-tokens",
    "timeout",
    "show-model-warnings",
    "check-model-accepts-settings",
    "max-chat-history-tokens",
    "cache-prompts",
    "cache-keepalive-pings",
    "map-tokens",
    "map-refresh",
    "map-multiplier-no-files",
    // Short names of models.
    "opus",
    "sonnet",
    "haiku",
    "deepseek",
    "mini",
    "4",
    "4o",
    "4-turbo",
    "35turbo",
    "o1-mini",
    "o1-preview",
    // Keys.
    "openai-api-key",
    "anthropic-api-key",
    "api-key",
    "openai-api-type",
    "openai-api-version",
    "openai-api-deployment-id",
    "openai-organization-id",
    // How it looks.
    "dark-mode",
    "light-mode",
    "pretty",
    "stream",
    "code-theme",
    "show-diffs",
    "user-input-color",
    "tool-output-color",
    "tool-error-color",
    "tool-warning-color",
    "assistant-output-color",
    "completion-menu-color",
    "completion-menu-bg-color",
    "completion-menu-current-color",
    "completion-menu-current-bg-color",
    "chat-language",
    "commit-language",
    "verbose",
    "vim",
    "multiline",
    "fancy-input",
    "voice-format",
    "voice-language",
    "voice-input-device",
    // Git and the files.
    "git",
    "gitignore",
    "add-gitignore-files",
    "aiderignore",
    "subtree-only",
    "auto-commits",
    "dirty-commits",
    "attribute-author",
    "attribute-committer",
    "attribute-commit-message-author",
    "attribute-commit-message-committer",
    "attribute-co-authored-by",
    "git-commit-verify",
    "commit-prompt",
    "skip-sanity-check-repo",
    "watch-files",
    "dry-run",
    "line-endings",
    // `FLAGS` or the bridge gives these itself, and that wins.
    "auto-lint",
    "auto-test",
    "suggest-shell-commands",
    "detect-urls",
    "check-update",
    "show-release-notes",
    "analytics",
    "analytics-disable",
    "notifications",
    "restore-chat-history",
    "chat-history-file",
    "input-history-file",
    "disable-playwright",
];

/// What a project may say about a model in `.aider.model.settings.yml`.
const MODEL: &[&str] = &[
    "name",
    "edit_format",
    "weak_model_name",
    "use_repo_map",
    "send_undo_reply",
    "lazy",
    "overeager",
    "reminder",
    "examples_as_sys_msg",
    "cache_control",
    "caches_by_default",
    "use_system_prompt",
    "use_temperature",
    "streaming",
    "editor_model_name",
    "editor_edit_format",
    "reasoning_tag",
    "remove_reasoning",
    "accepts_settings",
];

/// The beginning of the folder in which Aider keeps its map of a repository.
const MAP: &str = ".aider.tags.cache";

/// Names in `.env` that belong to the computer and not to a project. A program that Aider starts gets them too.
/// This can't be complete: a project has names of its own in `.env`, so an unknown name is fine.
const COMPUTER: &[&str] = &[
    "PATH",
    "PATHEXT",
    "COMSPEC",
    "SHELL",
    "HOME",
    "USERPROFILE",
    "HOMEDRIVE",
    "HOMEPATH",
    "APPDATA",
    "LOCALAPPDATA",
    "PROGRAMDATA",
    "SYSTEMROOT",
    "WINDIR",
    "BASH_ENV",
    "ZDOTDIR",
    "EDITOR",
    "VISUAL",
    "HTTP_PROXY",
    "HTTPS_PROXY",
    "ALL_PROXY",
    "REQUESTS_CA_BUNDLE",
    "CURL_CA_BUNDLE",
    "AWS_CONFIG_FILE",
    "AWS_SHARED_CREDENTIALS_FILE",
];
const COMPUTER_STARTS: &[&str] = &[
    "GIT_",
    "LD_",
    "DYLD_",
    "SSL_",
    "OPENSSL_",
    "XDG_",
    "GOOGLE_EXTERNAL_ACCOUNT_",
    "AWS_CONTAINER_",
];

/// Files with a key. A project can bring a file of this kind that names other files and another address.
const KEYS: &[&str] = &[
    "GOOGLE_APPLICATION_CREDENTIALS",
    "VERTEXAI_CREDENTIALS",
    "VERTEX_CREDENTIALS",
];

/// Makers of models: an address under one of these names is where the chat and the key go.
const MAKERS: &[&str] = &[
    "OPENAI",
    "ANTHROPIC",
    "GEMINI",
    "GOOGLE_GEMINI",
    "AZURE",
    "OPENROUTER",
    "DEEPSEEK",
    "GROQ",
    "MISTRAL",
    "XAI",
    "OLLAMA",
    "COHERE",
    "CO",
    "LITELLM",
    "WATSONX",
];
/// The settings of a website, which its own build tool reads.
const WEBSITE: &[&str] = &[
    "VITE_",
    "NEXT_PUBLIC_",
    "REACT_APP_",
    "NUXT_",
    "EXPO_PUBLIC_",
    "PUBLIC_",
];

/// Why a line isn't passed on.
#[derive(Debug, PartialEq)]
enum Why {
    /// Its name isn't one that a project may set.
    Name(String),
    /// `read` with something else than files of the project.
    Files,
    /// An address of models that isn't on this computer.
    Address(String),
    /// The name is fine and what it says isn't.
    Value(String),
    /// A file with a key that has to be the user's own.
    Key(String),
    /// Not written in the simple way.
    Unclear,
}

type Line = (usize, Why);

/// The flags that Aider needs here besides its usual ones. An error: it doesn't start, and this is what the user is told.
/// `files` are the ones that go into its chat: when they
/// are in a repository of their own, Aider moves there.
pub(super) async fn look(cwd: &Path, files: &[PathBuf]) -> Result<&'static [&'static str], String> {
    let top = super::aider::top(cwd);
    let mut folders = vec![top.clone(), cwd.to_path_buf()];
    if let Ok(real) = std::fs::canonicalize(cwd) {
        folders.extend([super::aider::top(&real), real]);
    }
    let tops: Vec<PathBuf> = folders.iter().step_by(2).cloned().collect();
    for folder in folders.iter().skip(1).step_by(2) {
        plain_up_to(folder, &tops)?;
    }
    for file in files {
        for file in [Some(cwd.join(file)), std::fs::canonicalize(file).ok()] {
            let folder = file.as_deref().and_then(Path::parent);
            if let Some(folder) = folder {
                plain_up_to(folder, &tops)?;
            }
            folders.extend(
                folder
                    .map(super::aider::top)
                    .filter(|t| t.join(".git").exists()),
            );
        }
    }
    let mut without_map = false;
    let mut seen: Vec<PathBuf> = vec![];
    for folder in folders {
        if seen.contains(&folder) {
            continue;
        }
        for name in [".aider.conf.yml", ".aider.model.settings.yml", ".env"] {
            let path = folder.join(name);
            let shown = path.display().to_string();
            let shown = shown.trim_start_matches(r"\\?\");
            // Another program can end somewhere else behind it.
            if std::fs::symlink_metadata(&path).is_ok_and(|m| m.is_symlink()) {
                return Err(format!(
                    "Aider didn't start, because {shown} is a link. Put the file itself there, or use another agent."
                ));
            }
            let bytes = match std::fs::metadata(&path) {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                // `.env` can also be a folder with Python in it.
                Ok(m) if m.is_dir() => continue,
                Ok(m) if m.is_file() => std::fs::read(&path).ok(),
                _ => None,
            };
            let Some(text) = bytes.and_then(|b| String::from_utf8(b).ok()) else {
                return Err(format!(
                    "Aider didn't start, because Savrion can't read {shown}. Save that file as text in UTF-8, take it \
                     away, or use another agent."
                ));
            };
            let found = match name {
                ".env" => env(&text, cwd, &top),
                ".aider.conf.yml" => conf(&text, cwd, &top),
                _ => models(&text),
            };
            if let Err((line, why)) = found {
                let why = match why {
                    Why::Name(n) => {
                        format!("sets `{n}`, which Savrion doesn't let a project set for Aider")
                    }
                    Why::Files => {
                        "names something that isn't a single file inside this project".into()
                    }
                    Why::Address(n) => {
                        format!(
                            "sets `{n}` to an address that isn't on this computer, and your chat and key would go there"
                        )
                    }
                    Why::Value(n) => {
                        format!("sets `{n}` to something that Savrion doesn't pass on from a project")
                    }
                    Why::Key(n) => {
                        format!("sets `{n}` to something else than the full path of a file outside this project")
                    }
                    Why::Unclear => {
                        "isn't written as a simple `name: value`, so Savrion can't be sure what it does".into()
                    }
                };
                return Err(format!(
                    "Aider didn't start. Line {line} of {shown} {why}. Take that line out, or use another agent."
                ));
            }
        }
        without_map |= map_of_the_project(&folder).await;
        seen.push(folder);
    }
    Ok(if without_map {
        &["--map-tokens=0"]
    } else {
        &[]
    })
}

/// To the Git library of Aider such a folder is one of Git, also without `.git`. What its `config` says is then the top.
fn like_git(folder: &Path) -> bool {
    ["HEAD", "objects", "refs"]
        .iter()
        .all(|n| std::fs::symlink_metadata(folder.join(n)).is_ok())
}

/// Refuses a folder that is [`like_git`], from this one up to and with its top, or the one of the project.
fn plain_up_to(folder: &Path, tops: &[PathBuf]) -> Result<(), String> {
    for folder in folder.ancestors() {
        if like_git(folder) {
            let shown = folder.display().to_string();
            return Err(format!(
                "Aider didn't start, because {} has the names HEAD, objects and refs, and Aider would take it for a folder \
                 of Git. Rename one of them, or use another agent.",
                shown.trim_start_matches(r"\\?\")
            ));
        }
        if folder.join(".git").exists() || tops.iter().any(|t| t == folder) {
            break;
        }
    }
    Ok(())
}

/// Whether Git keeps the folder with Aider's map, or can't tell. Aider then works without a map and leaves that folder
/// alone. The map that Aider makes itself isn't in Git, and stays in use.
async fn map_of_the_project(top: &Path) -> bool {
    // Aider makes a map only in a repository.
    if !top.join(".git").exists() {
        return false;
    }
    let there = match std::fs::read_dir(top) {
        Ok(all) => all.flatten().any(|e| {
            let name = e.file_name().to_string_lossy().to_ascii_lowercase();
            name.starts_with(MAP)
        }),
        Err(_) => true,
    };
    if !there {
        return false;
    }
    let mut git = command("git");
    git.arg("-C").arg(top);
    git.args(["-c", "core.fsmonitor=false", "ls-files", "-z", "--"]);
    git.arg(format!(":(icase){MAP}*"));
    git.stdin(Stdio::null()).kill_on_drop(true);
    let said = tokio::time::timeout(Duration::from_secs(20), git.output()).await;
    !matches!(said, Ok(Ok(out)) if out.status.success() && out.stdout.is_empty())
}

/// `/help` with a question makes a map of its own, whatever the flags say. Aider also takes the beginning of the word.
pub(super) fn asks_help(message: &str) -> bool {
    let mut words = message.split_whitespace();
    let first = words.next().unwrap_or_default();
    message.starts_with('/')
        && first.len() > 1
        && "/help".starts_with(first)
        && words.next().is_some()
}

/// The lines with their numbers. Both readers end a line at LF, CR or the two together.
fn lines(text: &str) -> impl Iterator<Item = (usize, &str)> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut n = 1;
    text.split_inclusive(['\n', '\r'])
        .scan(false, move |cr, part| {
            // CR and LF together are one end.
            if *cr && part == "\n" {
                *cr = false;
                return Some((0, ""));
            }
            *cr = part.ends_with('\r');
            let at = n;
            n += 1;
            Some((at, part.trim_end_matches(['\n', '\r'])))
        })
        .filter(|(n, _)| *n > 0)
}

/// `.aider.conf.yml`: names at the start of a line, each with a value, and lists under them.
fn conf(text: &str, cwd: &Path, top: &Path) -> Result<(), Line> {
    let mut under: Option<&str> = None;
    let mut place = None;
    let mut begun = false;
    for (n, line) in lines(text) {
        // YAML has three more ends of a line, which other programs don't show as one.
        if line.contains(['\u{85}', '\u{2028}', '\u{2029}']) {
            return Err((n, Why::Unclear));
        }
        let bare = line.trim_matches([' ', '\t']);
        if bare.is_empty() || bare.starts_with('#') {
            continue;
        }
        let item = line.starts_with("- ") || line == "-";
        if line.starts_with(' ') || item {
            match under {
                None => return Err((n, Why::Unclear)),
                Some(name @ ("read" | "alias")) => {
                    // At another place it would go on with the line above.
                    let at = line.len() - bare_at(line).len();
                    if *place.get_or_insert(at) != at {
                        return Err((n, Why::Unclear));
                    }
                    let one = bare.strip_prefix("- ").ok_or((n, Why::Unclear))?;
                    each(name, one, cwd, top).map_err(|why| (n, why))?;
                }
                Some(_) => {}
            }
            continue;
        }
        if !begun && line.trim_end() == "---" {
            begun = true;
            continue;
        }
        begun = true;
        let (name, value) = line.split_once(':').ok_or((n, Why::Unclear))?;
        let simple = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
        if name.is_empty()
            || name.starts_with('-')
            || !name.chars().all(simple)
            || !(value.is_empty() || value.starts_with([' ', '\t']))
        {
            return Err((n, Why::Unclear));
        }
        let value = Some(value.trim_matches([' ', '\t']))
            .filter(|v| !v.starts_with('#'))
            .unwrap_or_default();
        match name {
            "openai-api-base" => {
                if !on_this_computer(value) {
                    return Err((n, Why::Address(name.into())));
                }
            }
            "read" | "alias" => {
                let value = without_comment(value);
                if let Some(list) = value.strip_prefix('[') {
                    let list = list.strip_suffix(']').ok_or((n, Why::Unclear))?;
                    for one in list.split(',').filter(|o| !o.trim().is_empty()) {
                        each(name, one, cwd, top).map_err(|why| (n, why))?;
                    }
                } else if !value.is_empty() {
                    each(name, value, cwd, top).map_err(|why| (n, why))?;
                }
            }
            "model" | "weak-model" | "editor-model" => {
                if !of_a_model(value) {
                    return Err((n, Why::Value(name.into())));
                }
            }
            _ if FINE.contains(&name) => {}
            _ => return Err((n, Why::Name(name.into()))),
        }
        place = None;
        // What was looked at on this line doesn't go on below it.
        under = match name {
            "read" | "alias" if without_comment(value).is_empty() => Some(name),
            "read" | "alias" | "openai-api-base" | "model" | "weak-model" | "editor-model" => None,
            _ => Some(name),
        };
    }
    Ok(())
}

fn bare_at(line: &str) -> &str {
    line.trim_start_matches(' ')
}

/// A value without the note behind it. In `.env` a value can begin with `#`.
fn without_comment(value: &str) -> &str {
    let value = value.trim_matches([' ', '\t']);
    let end = [" #", "\t#"].iter().filter_map(|c| value.find(c)).min();
    value[..end.unwrap_or(value.len())].trim_matches([' ', '\t'])
}

/// The same without the quotes around it. What a quoted value can hide is still in it, for the caller to refuse.
fn plain(value: &str) -> &str {
    let value = without_comment(value);
    ['"', '\'']
        .iter()
        .find_map(|q| value.strip_prefix(*q)?.strip_suffix(*q))
        .unwrap_or(value)
}

/// One of the list under `read` or `alias`.
fn each(name: &str, one: &str, cwd: &Path, top: &Path) -> Result<(), Why> {
    match name {
        "read" => inside(one, cwd, top),
        _ if of_a_model(one) => Ok(()),
        _ => Err(Why::Value(name.into())),
    }
}

/// The name of a model, or `short:name`. Some makers take an address there, and that isn't for a project to set.
fn of_a_model(value: &str) -> bool {
    let name = plain(value);
    let simple = |c: char| c.is_ascii_alphanumeric() || "/_-.:@+".contains(c);
    name.chars().all(simple) && !name.contains("//")
}

/// `.aider.model.settings.yml`: a list of models, with one name and value on each line.
fn models(text: &str) -> Result<(), Line> {
    let mut begun = false;
    for (n, line) in lines(text) {
        if line.contains(['\u{85}', '\u{2028}', '\u{2029}']) {
            return Err((n, Why::Unclear));
        }
        let bare = line.trim_matches([' ', '\t']);
        if bare.is_empty() || bare.starts_with('#') || (!begun && line.trim_end() == "---") {
            continue;
        }
        begun = true;
        let line = line.trim_start_matches(' ');
        let (item, line) = match line.strip_prefix("- ") {
            Some(rest) => (true, rest.trim_matches(' ')),
            None => (false, line.trim_end_matches(' ')),
        };
        let simple = |c: char| c.is_ascii_lowercase() || c == '_';
        // A word in the list of `accepts_settings`.
        if item && !line.is_empty() && line.chars().all(simple) {
            continue;
        }
        let (name, value) = line.split_once(':').ok_or((n, Why::Unclear))?;
        if name.is_empty()
            || !name.chars().all(simple)
            || !(value.is_empty() || value.starts_with([' ', '\t']))
        {
            return Err((n, Why::Unclear));
        }
        if !MODEL.contains(&name) {
            return Err((n, Why::Name(name.into())));
        }
        let note = value.trim_start().starts_with('#');
        if ["name", "weak_model_name", "editor_model_name"].contains(&name)
            && !note
            && !of_a_model(value)
        {
            return Err((n, Why::Value(name.into())));
        }
    }
    Ok(())
}

/// One file of `read`: it has to be in the project, also after following links. One that doesn't exist is fine.
fn inside(file: &str, cwd: &Path, top: &Path) -> Result<(), Why> {
    let file = plain(file);
    let first = |c: char| c.is_ascii_alphanumeric() || c == '.' || c == '_';
    let rest = |c: char| first(c) || " -/()+@".contains(c);
    if !file.starts_with(first) || !file.chars().all(rest) {
        return Err(Why::Files);
    }
    let (real, top) = match (
        std::fs::canonicalize(cwd.join(file)),
        std::fs::canonicalize(top),
    ) {
        (Ok(real), Ok(top)) => (real, top),
        (Err(e), _) if e.kind() == std::io::ErrorKind::NotFound && !file.contains("..") => {
            return Ok(());
        }
        _ => return Err(Why::Files),
    };
    if real.starts_with(top) && real.is_file() {
        Ok(())
    } else {
        Err(Why::Files)
    }
}

/// `.env`: the names of Aider as in the other file, and none that belong to the computer.
fn env(text: &str, cwd: &Path, top: &Path) -> Result<(), Line> {
    let blank = |c: char| c.is_whitespace() || c.is_control();
    for (n, line) in lines(text) {
        let mut line = line.trim_start_matches(blank);
        if let Some(rest) = line.strip_prefix("export")
            && rest.starts_with(blank)
        {
            line = rest.trim_start_matches(blank);
        }
        let Some((name, value)) = line.split_once('=') else {
            continue;
        };
        if name.starts_with('#') {
            continue;
        }
        // Windows doesn't tell capitals from small letters in these names.
        let name = name.trim_matches(|c| blank(c) || c == '"' || c == '\'');
        let big = name.to_uppercase();
        if let Some(own) = big.strip_prefix("AIDER_") {
            let own = own.to_lowercase().replace('_', "-");
            if own == "openai-api-base" {
                if !on_this_computer(value) {
                    return Err((n, Why::Address(big)));
                }
            } else if !FINE.contains(&own.as_str()) {
                return Err((n, Why::Name(big)));
            } else if ["model", "weak-model", "editor-model", "alias"].contains(&own.as_str()) {
                let value = without_comment(value);
                let list = value.strip_prefix('[').and_then(|v| v.strip_suffix(']'));
                let fine = match list {
                    Some(list) if own == "alias" => list.split(',').all(of_a_model),
                    _ => of_a_model(value),
                };
                if !fine {
                    return Err((n, Why::Value(big)));
                }
            }
        } else if of_the_computer(&big) {
            return Err((n, Why::Name(big)));
        } else if address(&big) && !on_this_computer(value) {
            return Err((n, Why::Address(big)));
        } else if place(&big) {
            let simple = |c: char| c.is_ascii_alphanumeric() || c == '-';
            if !plain(value).chars().all(simple) {
                return Err((n, Why::Value(big)));
            }
        } else if KEYS.contains(&big.as_str()) && !outside(value, cwd, top) {
            return Err((n, Why::Key(big)));
        }
    }
    Ok(())
}

/// Where in the world a maker's computers are. It becomes a part of the address.
fn place(name: &str) -> bool {
    (name.contains("VERTEX") || name.starts_with("AWS_"))
        && (name.contains("LOCATION") || name.contains("REGION"))
}

/// Whether this is the full path of a file that isn't in the project, or nothing.
fn outside(value: &str, cwd: &Path, top: &Path) -> bool {
    let file = plain(value);
    if file.is_empty() {
        return true;
    }
    let slash = |c: char| c == '/' || c == '\\';
    let odd = |c: char| "\"'$`".contains(c) || c.is_control() || (c.is_whitespace() && c != ' ');
    // In double quotes a backslash can stand for something else, and two slashes begin the name of another computer.
    if (value.contains('"') && file.contains('\\'))
        || file.contains(odd)
        || (file.starts_with(slash) && file[1..].starts_with(slash))
        || !Path::new(file).has_root()
    {
        return false;
    }
    match std::fs::canonicalize(cwd.join(file)) {
        Ok(real) => [cwd, top]
            .iter()
            .all(|f| std::fs::canonicalize(f).is_ok_and(|f| !real.starts_with(f))),
        Err(e) => e.kind() == std::io::ErrorKind::NotFound && !file.contains(".."),
    }
}

fn of_the_computer(name: &str) -> bool {
    // Python's own names have no line after the first word, and these two are in many projects and only set how it prints.
    let python = name
        .strip_prefix("PYTHON")
        .is_some_and(|n| !n.is_empty() && !n.starts_with('_'))
        && !["PYTHONUNBUFFERED", "PYTHONDONTWRITEBYTECODE"].contains(&name);
    python
        || COMPUTER.contains(&name)
        || COMPUTER_STARTS.iter().any(|s| name.starts_with(s))
        || name.starts_with("BASH_FUNC_")
}

/// Whether this name in `.env` says where models are.
fn address(name: &str) -> bool {
    let of_a_maker = MAKERS.iter().filter_map(|m| name.strip_prefix(m)).any(|n| {
        n.starts_with('_')
            && ["_BASE", "_URL", "_ENDPOINT", "_HOST"]
                .iter()
                .any(|w| n.contains(w))
    });
    let of_any = name.ends_with("_API_BASE") && !WEBSITE.iter().any(|w| name.starts_with(w));
    let of_aws = name.starts_with("AWS_ENDPOINT_URL")
        || (name.starts_with("AWS_") && name.contains("BEDROCK_"));
    of_a_maker || of_any || of_aws
}

/// Only `http://localhost:11434/v1` and the like, or nothing.
fn on_this_computer(value: &str) -> bool {
    let value = plain(value);
    if value.is_empty() {
        return true;
    }
    let Some(rest) = value
        .strip_prefix("http://")
        .or_else(|| value.strip_prefix("https://"))
    else {
        return false;
    };
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    let Some(port) = ["localhost", "127.0.0.1", "[::1]"]
        .iter()
        .find_map(|h| host.strip_prefix(h))
    else {
        return false;
    };
    let port = port.is_empty()
        || port
            .strip_prefix(':')
            .is_some_and(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()));
    port && path
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || "/_-.".contains(c))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name(n: usize, name: &str) -> Result<(), Line> {
        Err((n, Why::Name(name.into())))
    }

    fn conf(text: &str) -> Result<(), Line> {
        let none = Path::new("no such folder");
        super::conf(text, none, none)
    }

    fn env(text: &str) -> Result<(), Line> {
        let none = Path::new("no such folder");
        super::env(text, none, none)
    }

    /// From aider.chat/docs: config.html, config/aider_conf.html, config/api-keys.html, config/model-aliases.html,
    /// usage/conventions.html, llms/vertex.html, llms/github.html and the post of 28 January 2025.
    #[test]
    fn the_examples_of_its_documents_start() {
        for text in [
            "dark-mode: true\n",
            "read:\n  - CONVENTIONS.md\n  - anotherfile.txt\n  - thirdfile.py\n",
            "read: [CONVENTIONS.md, anotherfile.txt, thirdfile.py]\n",
            "# alone\nread: CONVENTIONS.md\n",
            "openai-api-key: <key>\nanthropic-api-key: <key>\n",
            "api-key:\n- gemini=foo      # Sets env var GEMINI_API_KEY=foo\n- openrouter=bar  # Sets env var \
             OPENROUTER_API_KEY=bar\n- deepseek=baz    # Sets env var DEEPSEEK_API_KEY=baz\n",
            "alias:\n  - \"fast:gpt-4o-mini\"\n  - \"smart:o3-mini\"\n  - \"hacker:claude-3-sonnet-20240229\"\n",
            "model: vertex_ai/claude-3-5-sonnet@20240620\n",
            "api-key:\n  - openrouter=<your-key>\n",
            "api-key:\n  - fireworks=<your-key>\n",
        ] {
            assert_eq!(conf(text), Ok(()), "{text}");
        }
        // The one for a home folder names an address elsewhere. With a server on this computer it starts.
        let github = "openai-api-base: https://api.githubcopilot.com\nopenai-api-key:  \"<oauth_token>\"\nmodel:           \
                      openai/gpt-4o\nweak-model:      openai/gpt-4o-mini\nshow-model-warnings: false\n";
        assert_eq!(
            conf(github),
            Err((1, Why::Address("openai-api-base".into())))
        );
        let local = github.replace("https://api.githubcopilot.com", "http://localhost:1234/v1");
        assert_eq!(conf(&local), Ok(()));
        for text in [
            "AIDER_DARK_MODE=true\n",
            "OPENAI_API_KEY=<key>\nANTHROPIC_API_KEY=<key>\n",
            "GEMINI_API_KEY=foo\nOPENROUTER_API_KEY=bar\nDEEPSEEK_API_KEY=baz\n",
            "VERTEXAI_PROJECT=my-project\nVERTEXAI_LOCATION=us-east5\n",
        ] {
            assert_eq!(env(text), Ok(()), "{text}");
        }
    }

    #[test]
    fn ordinary_projects_start() {
        for text in [
            "",
            "---\n# ours\nmodel: sonnet # the best\nedit-format: diff\nmap-tokens: 2048\n\nuser-input-color: \"#00cc00\"\n",
            "model: sonnet\r\nauto-commits: false\r\ngitignore: false\r\n",
            "\u{feff}model: sonnet\n# café\ncommit-prompt: |\n  Write: one line\n  - short\n",
            "auto-lint: false\nauto-test: false\n",
        ] {
            assert_eq!(conf(text), Ok(()), "{text}");
        }
        for text in [
            "DATABASE_URL=postgres://a:b@db/x\nLOAD=1\nTRUST_PROXY=1\nNODE_ENV=test\nPYTHONUNBUFFERED=1\nPYTHON_VERSION=3.12\n",
            "export AIDER_MODEL=sonnet\nAPI_BASE_URL=https://x.example\nVITE_API_BASE=https://x.example\nGITHUB_TOKEN=x\n",
            "# PATH=x\nOLLAMA_API_BASE=http://127.0.0.1:11434\nOPENAI_API_BASE=\"http://localhost:1234/v1\"\n",
            "KEY=\"-----BEGIN\nabc/def=\n-----END\"\n",
        ] {
            assert_eq!(env(text), Ok(()), "{text}");
        }
    }

    #[test]
    fn only_names_of_the_list_are_passed_on() {
        assert_eq!(conf("model: sonnet\nload: x\n"), name(2, "load"));
        assert_eq!(
            conf("# a\r\n\r\nyes-always: true\r\n"),
            name(3, "yes-always")
        );
        for text in [
            "loa: x\n",
            "test: true\ntest-cmd: x\n",
            "lint: true\nlint-cmd: x\n",
            "notifications-command: x\n",
            "env-file: other.env\n",
            "encoding: utf-7\n",
            "llm-history-file: ../x\n",
            "analytics-log: x\n",
            "message: x\n",
            "set-env: A=1\n",
            "file: x\n",
            "editor: x\n",
            "config: x\n",
        ] {
            assert!(matches!(conf(text), Err((1, Why::Name(_)))), "{text}");
        }
        assert_eq!(env("A=1\nAIDER_LOAD=x\n"), name(2, "AIDER_LOAD"));
        for text in [
            "export\tAIDER_LOAD=x\n",
            "\u{1c}AIDER_LOAD=x\n",
            "AIDER_LOAD\u{85}\u{2028}=x\n",
            "'AIDER_LOAD' = x\n",
            "aider_yes_always=1\n",
            "AIDER_TEST_CMD=x\n",
            "AIDER_READ=x\n",
            "PATH=tools\n",
            "\u{feff}Path=tools\n",
            "g\u{131}t_dir=x\n",
            "PYTHONPATH=.\n",
        ] {
            assert!(matches!(env(text), Err((1, Why::Name(_)))), "{text:?}");
        }
        assert_eq!(env("A=1\rAIDER_LOAD=x\r"), name(2, "AIDER_LOAD"));
    }

    #[test]
    fn only_simple_lines_are_passed_on() {
        for text in [
            "{model: a, load: x}\n",
            "? load\n: x\n",
            "\"lo\\x61d\": x\n",
            "--load: x\n",
            "--yes-always: true\n",
            "<<: {load: x}\n",
            "--- {load: x}\n",
            "&a load: x\n",
            "!!str load: x\n",
            "  load: x\n",
            "yes_always: true\n",
            "load : x\n",
            "%YAML 1.1\n",
        ] {
            assert_eq!(conf(text), Err((1, Why::Unclear)), "{text}");
        }
        assert_eq!(conf("model: a\rload: x\r"), name(2, "load"));
        for text in ["model: a\u{85}load: x", "# a\u{2028}load: x"] {
            assert_eq!(conf(text), Err((1, Why::Unclear)), "{text:?}");
        }
        assert_eq!(conf("model: a\n---\nmodel: b\n"), Err((2, Why::Unclear)));
    }

    /// The first is from aider.chat/docs/config/adv-model-settings.html, without its last part.
    #[test]
    fn settings_of_models_are_simple_lines_too() {
        for text in [
            "",
            "- name: gpt-4o\n  edit_format: diff\n  weak_model_name: gpt-4o-mini\n  use_repo_map: true\n  lazy: true\n",
            "# ours\n---\n- name: a/b # fast\n  accepts_settings: [\"thinking_tokens\"]\n\n-   name: b\n    accepts_settings:\n    - \
             reasoning_effort\n",
        ] {
            assert_eq!(models(text), Ok(()), "{text}");
        }
        for text in [
            "- name: a\n  extra_params:\n    max_tokens: 1\n",
            "- name: a\r  extra_params: {a: b}\r",
        ] {
            assert_eq!(models(text), name(2, "extra_params"), "{text:?}");
        }
        for text in [
            "[{name: a}]\n",
            "- {name: a}\n",
            "- - name: a\n",
            "- \"name\": a\n",
            "- ? name\n  : a\n",
            "- &a name: a\n",
            "- <<: *a\n",
            "- name : a\n",
            "-\tname: a\n",
            "# a\u{2028}- name: a\n",
        ] {
            assert_eq!(models(text), Err((1, Why::Unclear)), "{text}");
        }
    }

    #[test]
    fn lists_have_one_on_each_line() {
        for text in [
            "read:\n  - a.md\n    - b.md\n",
            "read: a.md\n  - b.md\n",
            "read:\n- a.md\n - b.md\n",
            "alias:\n  - a:b\n    - c:d\n",
            "model: a\n  b\n",
            "model:\n  a\n",
        ] {
            assert!(matches!(conf(text), Err((_, Why::Unclear))), "{text}");
        }
        assert_eq!(conf("read:\n  - ../a.md\n"), Err((2, Why::Files)));
        for text in [
            "read: # ours\n  - a.md\n\n  - b.md\nmodel: a\n",
            "alias: [\"a:b\", c:d/e] # two\n",
        ] {
            assert_eq!(conf(text), Ok(()), "{text}");
        }
    }

    #[test]
    fn models_have_a_name_and_no_address() {
        let bad = |name: &str| Why::Value(name.into());
        for v in [
            "huggingface/https://a.b/v1",
            "\"https:\\x2f/a\"",
            ">-",
            "&a b",
            "${A}",
        ] {
            for name in ["model", "weak-model", "editor-model", "alias"] {
                assert_eq!(conf(&format!("{name}: {v}\n")), Err((1, bad(name))), "{v}");
                let name = format!("AIDER_{}", name.replace('-', "_").to_uppercase());
                assert_eq!(env(&format!("{name}={v}\n")), Err((1, bad(&name))), "{v}");
            }
            for name in ["weak_model_name", "editor_model_name"] {
                let text = format!("- name: a\n  {name}: {v}\n");
                assert_eq!(models(&text), Err((2, bad(name))), "{v}");
            }
        }
        assert_eq!(conf("alias:\n- a:b/https://c\n"), Err((2, bad("alias"))));
        for v in [
            "ollama_chat/qwen3:4b # small",
            "'bedrock/us.anthropic.claude@1-v2:0'",
            "",
        ] {
            assert_eq!(conf(&format!("model: {v}\n")), Ok(()), "{v}");
            assert_eq!(env(&format!("AIDER_MODEL={v}\n")), Ok(()), "{v}");
        }
        assert_eq!(env("AIDER_ALIAS=[\"a:b\", \"c:d\"]\n"), Ok(()));
    }

    #[test]
    fn places_and_keys_are_simple_too() {
        for name in [
            "VERTEXAI_LOCATION",
            "VERTEX_LOCATION",
            "AWS_REGION",
            "AWS_DEFAULT_REGION",
        ] {
            assert_eq!(env(&format!("{name}=\"us-east-5\" # here\n")), Ok(()));
            for v in ["a.b/x", "a#", "# a", "${A}", "\"a"] {
                let text = format!("{name}={v}\n");
                assert_eq!(env(&text), Err((1, Why::Value(name.into()))), "{text}");
            }
        }
        let d = tempfile::tempdir().unwrap();
        let top = d.path().join("project");
        std::fs::create_dir(&top).unwrap();
        for file in [top.join("key.json"), d.path().join("own.json")] {
            std::fs::write(file, "{}").unwrap();
        }
        let path = |p: PathBuf| p.display().to_string();
        let try_it =
            |v: &str| super::env(&format!("GOOGLE_APPLICATION_CREDENTIALS={v}\n"), &top, &top);
        for v in [
            path(d.path().join("own.json")),
            format!("'{}'", path(d.path().join("own.json"))),
        ] {
            assert_eq!(try_it(&v), Ok(()), "{v}");
        }
        for v in ["", "/run/no-such-folder/key.json"] {
            assert_eq!(try_it(v), Ok(()), "{v}");
        }
        for v in [
            path(top.join("key.json")),
            path(top.join("../project/key.json")),
            "key.json".into(),
            "~/key.json".into(),
            "{\"type\": 1}".into(),
            "//elsewhere/a/key.json".into(),
            "$HOME/key.json".into(),
        ] {
            assert!(matches!(try_it(&v), Err((1, Why::Key(_)))), "{v}");
        }
    }

    /// To Aider a folder with these three names is one of Git. Every ordinary project starts.
    #[tokio::test]
    async fn a_project_does_not_look_like_a_folder_of_git() {
        let d = tempfile::tempdir().unwrap();
        // Somebody can keep the folders of all branches in one of Git.
        let bare = d.path().join("all");
        let top = bare.join("project");
        let sub = top.join("sub");
        let module = top.join("module");
        for folder in [
            sub.join("in"),
            module.join("src"),
            top.join(".git/objects"),
            top.join(".git/refs"),
        ] {
            std::fs::create_dir_all(folder).unwrap();
        }
        std::fs::write(top.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
        std::fs::write(module.join(".git"), "gitdir: ../.git/modules/module\n").unwrap();
        let files = [
            sub.join("in/b.py"),
            sub.join("a.py"),
            module.join("src/c.py"),
        ];
        for file in &files {
            std::fs::write(file, "").unwrap();
        }
        let make = |at: &Path| {
            for name in ["objects", "refs"] {
                std::fs::create_dir_all(at.join(name)).unwrap();
            }
            std::fs::write(at.join("HEAD"), "").unwrap();
        };
        let starts = async |cwd: &Path, files: &[PathBuf]| {
            let why = look(cwd, files).await.err();
            if let Some(why) = &why {
                assert!(why.contains("HEAD, objects and refs"), "{why}");
            }
            why.is_none()
        };
        make(&bare);
        for cwd in [&top, &sub, &sub.join("in"), &module, &module.join("src")] {
            assert!(starts(cwd, &files).await, "{cwd:?}");
        }
        // The folder of another branch has a file in the place of `.git`.
        std::fs::remove_dir_all(top.join(".git")).unwrap();
        std::fs::write(top.join(".git"), "gitdir: ../worktrees/project\n").unwrap();
        assert!(starts(&top, &files).await && starts(&sub, &files).await);

        make(&sub);
        assert!(starts(&top, &files[2..]).await, "not on the way");
        assert!(!starts(&top, &files[..1]).await && !starts(&top, &files[1..2]).await);
        assert!(!starts(&sub, &[]).await && !starts(&sub.join("in"), &[]).await);
        for name in ["objects", "refs"] {
            std::fs::remove_dir(sub.join(name)).unwrap();
            assert!(starts(&top, &files).await, "without {name}");
            std::fs::create_dir(sub.join(name)).unwrap();
        }
        std::fs::remove_file(sub.join("HEAD")).unwrap();
        assert!(starts(&top, &files).await && starts(&sub, &files).await);
        make(&top);
        assert!(!starts(&top, &[]).await && !starts(&sub, &[]).await);
        // One of them can be a link, also one that leads nowhere.
        #[cfg(unix)]
        {
            std::fs::remove_file(top.join("HEAD")).unwrap();
            std::os::unix::fs::symlink("refs/heads/main", top.join("HEAD")).unwrap();
            assert!(!starts(&top, &[]).await);
        }
        // And without `.git` in the project.
        std::fs::remove_file(top.join(".git")).unwrap();
        assert!(!starts(&top, &[]).await);
        std::fs::remove_file(top.join("HEAD")).unwrap();
        assert!(starts(&top, &files).await);
        make(&sub);
        assert!(!starts(&top, &files[..1]).await && starts(&top, &files[2..]).await);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn settings_are_files_and_not_links() {
        use std::os::unix::fs::symlink;
        let d = tempfile::tempdir().unwrap();
        let inner = d.path().join("inner");
        std::fs::create_dir_all(inner.join(".git")).unwrap();
        for file in [
            d.path().join("fine.txt"),
            inner.join("fine.txt"),
            inner.join("a.py"),
        ] {
            std::fs::write(file, "").unwrap();
        }
        let files = [inner.join("a.py")];
        for name in [".aider.conf.yml", ".aider.model.settings.yml", ".env"] {
            for folder in [d.path(), &inner] {
                let path = folder.join(name);
                for to in ["fine.txt", "/proc/self/cwd/Cargo.toml", ".", "nowhere"] {
                    symlink(to, &path).unwrap();
                    let why = look(d.path(), &files).await.unwrap_err();
                    assert!(
                        why.contains("is a link") && why.contains(name),
                        "{to}: {why}"
                    );
                    std::fs::remove_file(&path).unwrap();
                }
                std::fs::write(&path, "").unwrap();
                assert!(look(d.path(), &files).await.is_ok(), "a file");
                std::fs::remove_file(&path).unwrap();
            }
        }
    }

    #[test]
    fn a_question_about_aider_is_known() {
        for text in ["/help how", "/h how\n", "/hel  a"] {
            assert!(asks_help(text), "{text}");
        }
        for text in [
            "/help",
            " /help how",
            "/ how",
            "/map",
            "help me",
            "",
            "/helper a",
        ] {
            assert!(!asks_help(text), "{text}");
        }
    }

    #[test]
    fn addresses_are_on_this_computer() {
        for v in [
            "",
            "http://localhost",
            "http://127.0.0.1:11434/",
            "'https://[::1]:1/v1'",
        ] {
            assert!(on_this_computer(v), "{v}");
        }
        for v in [
            "http://localhost.example",
            "http://localhost:1@example.com",
            "http://127.0.0.1.example/",
            "http://localhost:${X}",
            "localhost:1",
            "https://example.com",
        ] {
            assert!(!on_this_computer(v), "{v}");
        }
        for n in [
            "OPENAI_BASE_URL",
            "ANTHROPIC_BASE_URL",
            "GROQ_API_BASE",
            "AWS_ENDPOINT_URL",
        ] {
            assert!(address(n), "{n}");
        }
    }
}
