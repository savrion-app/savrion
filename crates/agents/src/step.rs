//! Turns a tool call of Claude into a `Step` that a person, or a rule, can judge.

use protocol::{Id, Step, StepKind};
use serde_json::{Value, json};
use std::path::{Component, MAIN_SEPARATOR, Path, PathBuf};

/// Files larger than this aren't read for a diff.
pub const MAX_FILE: u64 = 4 * 1024 * 1024;

/// `root` is the top of the project, `cwd` the folder Claude is in now.
///
/// `file` is only filled when we know which file the tool will use: from the top of the project, or the whole path
/// when it's outside. No file means that we can't tell, and then the engine has to ask. The place says where that file
/// really is, and only that decides.
/// Every input that the title, the reason, the file and the diff don't show is in `more`, so nothing is hidden.
/// Nobody was asked yet, so nothing outside the project may be opened here, not even to look whether it exists.
pub fn translate(
    id: Id,
    name: &str,
    input: &Value,
    root: &Path,
    cwd: &Path,
) -> (Step, crate::Place) {
    let text = |key: &str| input[key].as_str().unwrap_or_default();
    let mut step = Step {
        id,
        kind: StepKind::Tool,
        title: name.into(),
        why: None,
        file: None,
        diff: None,
        more: vec![],
    };
    let mut found = Place::Unknown;
    // Inputs that are shown in another way, or that only change how much of the result the model gets.
    let shown: &[&str] = match name {
        "Read" => {
            step.kind = StepKind::Read;
            found = place(root, cwd, text("file_path"));
            step.title = found.file().unwrap_or_else(|| text("file_path").into());
            &["file_path", "offset", "limit", "pages"]
        }
        "Glob" | "Grep" => {
            step.kind = StepKind::Read;
            let (pattern, glob) = (text("pattern"), text("glob"));
            step.title = if name == "Glob" {
                pattern.into()
            } else {
                format!("\"{pattern}\"")
            };
            if !glob.is_empty() {
                step.title += &format!(" in {glob}");
            }
            // Like Claude: a path that is empty after trimming means the folder it's in.
            let given = text("path");
            let folder = as_claude_reads(given)
                .filter(|p| !p.is_empty())
                .map(|_| given);
            found = place(root, cwd, folder.unwrap_or("."));
            if name == "Glob" && is_whole(pattern) {
                // Then Claude leaves out `path` and begins at the last folder without a wildcard.
                let end = pattern.find(['*', '?', '[', '{']).unwrap_or(pattern.len());
                let end = pattern[..end].rfind(['/', '\\']).map_or(0, |i| i + 1);
                let rest = can_leave(&pattern[end..]);
                found = if rest {
                    Place::Unknown
                } else {
                    place(root, cwd, &pattern[..end])
                };
            } else if (name == "Glob" && can_leave(pattern)) || can_leave(glob) {
                found = Place::Unknown;
            }
            match found.file() {
                Some(f) if f == "." => {}
                Some(f) => step.title += &format!(" in {f}"),
                None => step.title += &folder.map(|f| format!(" in {f}")).unwrap_or_default(),
            }
            // Only what the title shows. Everything else, such as `type` and `-A`, goes in `more`.
            &["pattern", "path", "glob"]
        }
        "Edit" | "Write" | "NotebookEdit" => {
            step.kind = StepKind::Edit;
            let book = name == "NotebookEdit";
            let path = text(if book { "notebook_path" } else { "file_path" });
            found = place(root, cwd, path);
            let file = found.file().unwrap_or_else(|| path.into());
            let now = match &found {
                Place::Inside(_, real) => current(real),
                _ => None,
            };
            step.diff = Some(if book {
                let (diff, more) = notebook(input, &file, now);
                step.more = more;
                diff
            } else {
                diff(name, input, &file, now, matches!(found, Place::Inside(..)))
            });
            step.title = file;
            &[
                "file_path",
                "old_string",
                "new_string",
                "replace_all",
                "content",
                "notebook_path",
                "cell_id",
                "new_source",
                "cell_type",
                "edit_mode",
            ]
        }
        "Bash" | "PowerShell" => {
            step.kind = StepKind::Command;
            step.title = text("command").into();
            step.why = Some(text("description").to_string()).filter(|s| !s.is_empty());
            step.more = command(input, root, cwd);
            // The same words can be another command there.
            if name == "PowerShell" {
                step.more.insert(0, POWERSHELL.into());
            }
            &[
                "command",
                "description",
                "run_in_background",
                "timeout",
                "dangerouslyDisableSandbox",
            ]
        }
        "WebFetch" | "WebSearch" => {
            step.kind = StepKind::Web;
            step.title = if name == "WebFetch" {
                text("url")
            } else {
                text("query")
            }
            .into();
            step.why = Some(text("prompt").to_string()).filter(|s| !s.is_empty());
            for (key, words) in [
                ("allowed_domains", "Only on"),
                ("blocked_domains", "Not on"),
            ] {
                if let Some(sites) = input[key]
                    .as_array()
                    .filter(|s| s.iter().all(Value::is_string))
                {
                    let sites: Vec<&str> = sites.iter().filter_map(Value::as_str).collect();
                    step.more.push(format!("{words}: {}.", sites.join(", ")));
                }
            }
            &[
                "url",
                "prompt",
                "query",
                "allowed_domains",
                "blocked_domains",
            ]
        }
        // Also tools that take a path, such as LSP. They always ask, so they show everything they were given.
        _ => {
            let shown = name
                .strip_prefix("mcp__")
                .map_or(name.to_string(), |n| n.replacen("__", ": ", 1));
            let all = input.as_object().is_none_or(|o| o.is_empty());
            step.title = if all {
                shown
            } else {
                format!("{shown} {input}")
            };
            return (step, crate::Place::Unknown);
        }
    };
    // Also what a next version of Claude adds, or a value we didn't expect, written out as it came.
    for (key, value) in input.as_object().into_iter().flatten() {
        let known = shown.contains(&key.as_str()) && !odd_value(key, value);
        if !known {
            step.more.push(format!("{key}: {value}"));
        }
    }
    step.file = found.file();
    (step, found.kind())
}

/// Claude has a tool for each shell, and the engine has to know which one reads a command.
pub const POWERSHELL: &str = "Uses PowerShell.";

/// What a command does besides running, in our words.
fn command(input: &Value, root: &Path, cwd: &Path) -> Vec<String> {
    let mut more = vec![];
    match find(root, cwd, ".") {
        _ if cwd == root => {}
        Place::Inside(top, _) if top == "." => {}
        found => {
            let folder = found.file().unwrap_or_else(|| cwd.display().to_string());
            more.push(format!("Runs in {folder}."));
        }
    }
    if input["run_in_background"] == true {
        more.push("Goes on in the background.".into());
    }
    if let Some(ms) = input["timeout"].as_u64() {
        more.push(format!("Stops after {} at the latest.", how_long(ms)));
    }
    if input["dangerouslyDisableSandbox"] == true {
        more.push("Asks to run without the sandbox of Claude Code.".into());
    }
    more
}

/// A value that the words above don't cover. Then it's written out as it came.
fn odd_value(key: &str, value: &Value) -> bool {
    match key {
        "run_in_background" | "dangerouslyDisableSandbox" | "replace_all" => !value.is_boolean(),
        "timeout" => value.as_u64().is_none(),
        "edit_mode" => !["replace", "insert", "delete"].contains(&value.as_str().unwrap_or("")),
        "allowed_domains" | "blocked_domains" => !value
            .as_array()
            .is_some_and(|a| a.iter().all(Value::is_string)),
        _ => !(value.is_string() || value.is_number() || value.is_boolean()),
    }
}

fn how_long(ms: u64) -> String {
    let (n, unit) = match ms {
        0..1000 => (ms, "millisecond"),
        _ if ms.is_multiple_of(60_000) => (ms / 60_000, "minute"),
        _ => (ms.div_ceil(1000), "second"),
    };
    format!("{n} {unit}{}", if n == 1 { "" } else { "s" })
}

/// A diff as Git writes it. `file` is the path from the top of the project.
pub fn unified(file: &str, before: &str, after: &str) -> String {
    let (a, b) = (format!("a/{file}"), format!("b/{file}"));
    let from = if before.is_empty() { "/dev/null" } else { &a };
    similar::TextDiff::from_lines(before, after)
        .unified_diff()
        .header(from, &b)
        .to_string()
}

/// The file as it is now. Only for a file inside the project that isn't too large.
pub fn current(real: &Path) -> Option<String> {
    let small = std::fs::symlink_metadata(real).is_ok_and(|m| m.is_file() && m.len() <= MAX_FILE);
    let bytes = std::fs::read(real).ok().filter(|_| small)?;
    Some(String::from_utf8_lossy(&bytes).replace("\r\n", "\n"))
}

/// `now` is the file itself, only when it's inside the project. Otherwise we show what Claude gave us and no more.
fn diff(name: &str, input: &Value, file: &str, now: Option<String>, inside: bool) -> String {
    let text = |v: &Value, key: &str| v[key].as_str().unwrap_or_default().replace("\r\n", "\n");
    if name == "Write" {
        let whole = unified(file, &now.unwrap_or_default(), &text(input, "content"));
        // We don't know whether there is a file already, so don't say that it's new.
        return if inside {
            whole
        } else {
            whole.replacen("/dev/null", &format!("a/{file}"), 1)
        };
    }
    let (old, new) = (text(input, "old_string"), text(input, "new_string"));
    let before = now.unwrap_or_default();
    let after = if old.is_empty() && before.is_empty() {
        new
    } else if old.is_empty() || !before.contains(&old) {
        // Claude finds it in a looser way than we do, or the file is too large. Then only the piece itself.
        let piece = unified(file, &old, &new);
        return if input["replace_all"] == true {
            format!("{piece}Every place where this text is.\n")
        } else {
            piece
        };
    } else if input["replace_all"] == true {
        before.replace(&old, &new)
    } else {
        before.replacen(&old, &new, 1)
    };
    unified(file, &before, &after)
}

/// Does to the notebook what Claude 2.1.206 will do, and shows every cell as a few lines with its kind and id on top.
fn notebook(input: &Value, file: &str, now: Option<String>) -> (String, Vec<String>) {
    let new = input["new_source"]
        .as_str()
        .unwrap_or_default()
        .replace("\r\n", "\n");
    let id = input["cell_id"].as_str().filter(|i| !i.is_empty());
    let kind = input["cell_type"].as_str();
    let mode = input["edit_mode"].as_str().unwrap_or("replace");
    let cell = id.map_or("the first cell".into(), |id| format!("cell {id}"));
    let mut more = vec![match (mode, id) {
        ("delete", _) => format!("Deletes {cell}."),
        ("insert", Some(id)) => format!("Adds a {} cell after cell {id}.", kind.unwrap_or("code")),
        ("insert", None) => format!("Adds a {} cell at the top.", kind.unwrap_or("code")),
        // Claude also does this for a mode it doesn't know.
        _ => format!("Replaces {cell}."),
    }];
    let notebook = now.and_then(|t| serde_json::from_str::<Value>(&t).ok());
    let Some(mut cells) = notebook.and_then(|n| n["cells"].as_array().cloned()) else {
        more.push("Savrion didn't read this notebook, so only the new text is shown.".into());
        let new = if mode == "delete" { "" } else { &new };
        return (unified(file, "", new), more);
    };
    let shown = |cells: &[Value]| -> String {
        let source = |c: &Value| match &c["source"] {
            Value::Array(lines) => lines.iter().filter_map(Value::as_str).collect::<String>(),
            s => s.as_str().unwrap_or_default().into(),
        };
        let name = |i: usize, c: &Value| c["id"].as_str().map_or(format!("cell-{i}"), Into::into);
        let one = |(i, c): (usize, &Value)| {
            let source = source(c).replace("\r\n", "\n");
            let end = if source.ends_with('\n') || source.is_empty() {
                ""
            } else {
                "\n"
            };
            format!(
                "# [{}] {}\n{source}{end}",
                c["cell_type"].as_str().unwrap_or("?"),
                name(i, c)
            )
        };
        cells.iter().enumerate().map(one).collect()
    };
    let before = shown(&cells);
    let at = match id {
        None => Some(0),
        Some(id) => cells
            .iter()
            .position(|c| c["id"] == id)
            .or_else(|| id.strip_prefix("cell-")?.parse().ok())
            .filter(|i| *i < cells.len()),
    };
    let Some(at) = at else {
        more.push("This notebook has no such cell, so Claude Code will refuse it.".into());
        return (String::new(), more);
    };
    match mode {
        "delete" => drop(cells.remove(at)),
        "insert" => {
            let at = if id.is_some() { at + 1 } else { 0 };
            let kind = kind.unwrap_or("code");
            cells.insert(at, json!({ "cell_type": kind, "id": "new", "source": new }));
        }
        _ => {
            let c = &mut cells[at];
            if c["outputs"].as_array().is_some_and(|o| !o.is_empty()) {
                more.push("Its output is cleared.".into());
            }
            c["source"] = new.into();
            if let Some(kind) = kind.filter(|k| c["cell_type"] != *k) {
                more.push(format!("It becomes a {kind} cell."));
                c["cell_type"] = kind.into();
            }
        }
    }
    (unified(file, &before, &shown(&cells)), more)
}

pub enum Place {
    /// From the top of the project with `/`, and the real file. The top itself is `.`.
    Inside(String, PathBuf),
    Outside(PathBuf),
    /// It can mean something else to Claude or Windows than to us.
    Unknown,
}

impl Place {
    pub fn file(&self) -> Option<String> {
        match self {
            Place::Inside(file, _) => Some(file.clone()),
            Place::Outside(path) => Some(path.to_string_lossy().into_owned()),
            Place::Unknown => None,
        }
    }

    /// For the engine. Inside a `.git` folder, or the `.git` file of a worktree, a program can be hidden that runs later.
    pub fn kind(&self) -> crate::Place {
        // `git~1` is the short name that Windows can give `.git`.
        let git =
            |p: &str| p.eq_ignore_ascii_case(".git") || p.to_ascii_lowercase().starts_with("git~");
        match self {
            Place::Inside(file, _) if file.split('/').any(git) => crate::Place::Git,
            Place::Inside(..) => crate::Place::Inside,
            Place::Outside(_) => crate::Place::Outside,
            Place::Unknown => crate::Place::Unknown,
        }
    }
}

/// Where Claude will really look for this path. An empty path means nothing.
fn place(root: &Path, cwd: &Path, path: &str) -> Place {
    as_claude_reads(path)
        .filter(|p| !p.is_empty())
        .map_or(Place::Unknown, |p| find(root, cwd, &p))
}

/// Claude reads its instructions from the project before anybody is asked: `CLAUDE.md`, the rules in `.claude`, and
/// every file they import with `@path`. A link among them that leads out of the copy would give a file of the user to
/// the model. Gives the first such path. An import that is outside by its text alone Claude leaves out by itself.
pub fn leaves(root: &Path) -> Option<String> {
    let first = [
        "CLAUDE.md",
        "CLAUDE.local.md",
        ".claude",
        ".claude/CLAUDE.md",
        ".claude/rules",
    ];
    let mut todo: Vec<String> = first.map(String::from).into();
    let mut seen = std::collections::HashSet::new();
    let real_root = root.canonicalize().map(|r| plain(&r)).ok()?;
    while let Some(file) = todo.pop() {
        if seen.len() > 2000 {
            return Some("more than 2000 files of instructions".into());
        }
        if !seen.insert(file.clone()) {
            continue;
        }
        let Place::Inside(_, real) = find(root, root, &file) else {
            return Some(file);
        };
        // Now it can be opened: there is no link in the way.
        let Ok(meta) = std::fs::metadata(&real) else {
            continue;
        };
        if meta.is_dir() && file.starts_with(".claude/rules") {
            for entry in std::fs::read_dir(&real).into_iter().flatten().flatten() {
                todo.push(format!("{file}/{}", entry.file_name().to_string_lossy()));
            }
        } else if meta.is_file() && meta.len() <= MAX_FILE {
            let text = std::fs::read_to_string(&real).unwrap_or_default();
            let folder = root.join(Path::new(&file).parent().unwrap_or(Path::new("")));
            for import in imports(&text) {
                let lexical = as_claude_reads(&import).and_then(|p| clear(&folder, &p));
                let rest = lexical
                    .and_then(|l| [&real_root, root].into_iter().find_map(|r| inside(r, &l)));
                if let Some(rest) = rest {
                    todo.push(rest.to_string_lossy().replace(MAIN_SEPARATOR, "/"));
                }
            }
        }
    }
    None
}

/// Every `@path` that Claude could take as an import, and some more: also in code, and also without a last `.` or `)`.
fn imports(text: &str) -> Vec<String> {
    // `\ ` is a space in a name.
    let text = text.replace("\\ ", "\u{1}");
    let words = text
        .split(char::is_whitespace)
        .filter_map(|w| w.strip_prefix('@'));
    let mut all = vec![];
    for word in words {
        let word = word
            .split('#')
            .next()
            .unwrap_or_default()
            .replace('\u{1}', " ");
        let short = word.trim_end_matches(['.', ',', ';', ':', '!', '?', ')', ']', '"', '\'', '`']);
        all.extend(
            [word.clone(), short.to_string()]
                .into_iter()
                .filter(|w| !w.is_empty()),
        );
    }
    all
}

/// Where a path leads that an agent uses exactly as it's written.
pub fn find(root: &Path, cwd: &Path, path: &str) -> Place {
    let Some(mut path) = clear(cwd, path) else {
        return Place::Unknown;
    };
    let Ok(real_root) = root.canonicalize().map(|r| plain(&r)) else {
        return Place::Unknown;
    };
    // Every round follows one link. Only links are read, and never what they lead to.
    for _ in 0..20 {
        let inside = [&real_root, root]
            .into_iter()
            .find_map(|r| inside(r, &path));
        let Some(inside) = inside else {
            return Place::Outside(path);
        };
        match first_link(&real_root, &inside) {
            Err(()) => return Place::Unknown,
            Ok(Found::Link(to)) => match to.to_str().and_then(|to| clear(&real_root, to)) {
                Some(to) => path = to,
                None => return Place::Unknown,
            },
            Ok(Found::File(real)) => {
                // Now it's safe to ask Windows for the real name: there is no link in it.
                let Some(name) = self::inside(&real_root, &real) else {
                    return Place::Unknown;
                };
                let name = name.to_string_lossy().replace(MAIN_SEPARATOR, "/");
                return Place::Inside(if name.is_empty() { ".".into() } else { name }, real);
            }
        }
    }
    Place::Unknown
}

enum Found {
    /// The whole path, with the link replaced by what it leads to.
    Link(PathBuf),
    File(PathBuf),
}

/// Walks from the top of the project down, so that nothing is ever opened through a link.
fn first_link(real_root: &Path, inside: &Path) -> Result<Found, ()> {
    let mut at = real_root.to_path_buf();
    let mut parts = inside.components();
    while let Some(part) = parts.next() {
        let next = at.join(part);
        match std::fs::symlink_metadata(&next) {
            Ok(m) if m.is_symlink() => {
                let to = std::fs::read_link(&next).map_err(|_| ())?;
                return Ok(Found::Link(at.join(plain(&to)).join(parts.as_path())));
            }
            Ok(_) => at = next,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let real = at.canonicalize().map_err(|_| ())?;
                return Ok(Found::File(plain(&real).join(part).join(parts.as_path())));
            }
            Err(_) => return Err(()),
        }
    }
    at.canonicalize()
        .map(|real| Found::File(plain(&real)))
        .map_err(|_| ())
}

/// What is left of `path` after `root`. Windows doesn't care about capitals, but for other letters than a to z
/// its rules differ from Rust's: to Rust the Kelvin sign is a k. Then it just counts as outside.
fn inside(root: &Path, path: &Path) -> Option<PathBuf> {
    let same = |a: Component, b: Component| {
        a == b || cfg!(windows) && a.as_os_str().eq_ignore_ascii_case(b.as_os_str())
    };
    let mut rest = path.components();
    root.components()
        .all(|r| rest.next().is_some_and(|p| same(r, p)))
        .then(|| rest.as_path().into())
}

/// Claude 2.1.206 changes every path in the same way before it uses it, and this does exactly the same. Found by
/// reading that version and tried with it.
fn as_claude_reads(path: &str) -> Option<String> {
    // As JavaScript trims, which isn't how Rust does it.
    let path = path.trim_matches(|c: char| c == '\u{feff}' || c.is_whitespace() && c != '\u{85}');
    if path == "~" || path.starts_with("~/") {
        let home = std::env::home_dir()?;
        return Some(
            home.join(path[1..].trim_start_matches('/'))
                .to_str()?
                .into(),
        );
    }
    match path.as_bytes() {
        // How Git Bash writes `C:\`.
        [b'/', drive, b'/', ..] if cfg!(windows) && drive.is_ascii_alphabetic() => {
            Some(format!("{}:{}", *drive as char, &path[2..]))
        }
        _ => Some(path.into()),
    }
}

/// The whole path without `..`. None for anything that Claude, Windows or a next version could read in another way.
/// Only looks at the text: just opening `\\server\x` would send the user's Windows sign-in to that server.
fn clear(cwd: &Path, path: &str) -> Option<PathBuf> {
    let slash = |c: char| c == '/' || c == '\\';
    let whole = is_whole(path);
    let rest = if whole && cfg!(windows) {
        path.get(2..)?
    } else {
        path
    };
    let strange = |c: char| c.is_control() || "*?\"<>|:".contains(c);
    let network = path.chars().take(2).filter(|c| slash(*c)).count() == 2;
    let top_of_some_drive = !whole && path.starts_with(slash);
    if path.starts_with('~')
        || network
        || top_of_some_drive
        || rest.contains(strange)
        || rest.split(slash).any(odd)
    {
        return None;
    }
    // Claude takes `..` away before Windows sees the path, so before links are followed.
    let mut clean = PathBuf::new();
    for part in cwd.join(path).components() {
        match part {
            Component::ParentDir => drop(clean.pop()),
            part => clean.push(part),
        }
    }
    Some(clean)
}

/// A name that Windows reads as another name, or that isn't a file at all.
fn odd(name: &str) -> bool {
    !["", ".", ".."].contains(&name) && (name.ends_with(['.', ' ']) || is_device(name))
}

/// `NUL`, also as `nul.txt` or `COM1`. A name that Windows can make a device of.
pub fn is_device(name: &str) -> bool {
    let stem = name
        .split(['.', ':'])
        .next()
        .unwrap_or_default()
        .trim_matches(|c: char| c.is_whitespace())
        .to_uppercase();
    // Also `COM¹`. Any one sign after it counts, to be sure.
    let port = |p: &str| stem.strip_prefix(p).is_some_and(|n| n.chars().count() == 1);
    let known = ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"].contains(&stem.as_str());
    known || port("COM") || port("LPT")
}

/// Doesn't begin in the folder where Claude is.
fn is_whole(path: &str) -> bool {
    match path.as_bytes() {
        [drive, b':', b'/' | b'\\', ..] if cfg!(windows) => drive.is_ascii_alphabetic(),
        // A glob like /c/* can also mean a Windows drive in a shell.
        [b'/', drive, b'/', ..] if drive.is_ascii_alphabetic() => false,
        [b'/', ..] => cfg!(not(windows)),
        _ => false,
    }
}

/// Today these patterns only choose between files inside the folder. A next version could follow them out of it.
fn can_leave(pattern: &str) -> bool {
    let parts = pattern.split(|c: char| "/\\{},".contains(c) || c.is_whitespace());
    pattern.trim_start().starts_with(['/', '\\', '~'])
        || pattern.contains(':')
        || parts.into_iter().any(|p| p == "..")
}

/// Without the `\\?\` that Windows puts in front of a whole path.
fn plain(path: &Path) -> PathBuf {
    let text = path.to_string_lossy();
    match text.strip_prefix(r"\\?\") {
        Some(rest) if is_whole(rest) => rest.into(),
        _ => path.into(),
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    fn translate(id: Id, name: &str, input: &Value, root: &Path, cwd: &Path) -> Step {
        super::translate(id, name, input, root, cwd).0
    }

    fn project() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("project");
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::create_dir(dir.path().join("secret")).unwrap();
        (dir, root)
    }

    fn file(root: &Path, name: &str, input: Value) -> Option<String> {
        translate("s".into(), name, &input, root, root).file
    }

    fn read(root: &Path, path: &str) -> Option<String> {
        file(root, "Read", json!({ "file_path": path }))
    }

    #[test]
    fn paths_start_at_the_top_of_the_project() {
        let (_dir, root) = project();
        std::fs::write(root.join("src/a.rs"), "").unwrap();
        let whole = root.join("src").join("a.rs").display().to_string();
        let slashes = whole.replace('\\', "/");
        for path in [
            &whole,
            &slashes,
            "src/a.rs",
            " src/a.rs\n",
            "\u{feff}src/a.rs\u{a0}",
            "./src//a.rs",
            "src/../src/a.rs",
        ] {
            assert_eq!(read(&root, path).as_deref(), Some("src/a.rs"), "{path:?}");
        }
        assert_eq!(
            file(&root, "Write", json!({ "file_path": "new/b.rs" })).as_deref(),
            Some("new/b.rs")
        );
        assert_eq!(
            read(&root, "app/[id]/$x #1 (a).tsx").as_deref(),
            Some("app/[id]/$x #1 (a).tsx")
        );
        let step = translate(
            "s".into(),
            "Read",
            &json!({ "file_path": "a.rs" }),
            &root,
            &root.join("src"),
        );
        assert_eq!(step.title, "src/a.rs");
        #[cfg(windows)]
        {
            assert_eq!(
                read(&root, &whole.to_uppercase()).as_deref(),
                Some("src/a.rs")
            );
            let bash = format!("/{}{}", &slashes[..1], &slashes[2..]);
            assert_eq!(read(&root, &bash).as_deref(), Some("src/a.rs"), "{bash}");
        }
        // Searching without a folder is searching the project.
        for (name, input) in [
            ("Grep", json!({ "pattern": "x" })),
            ("Glob", json!({ "pattern": "src/**/[...a]/*.rs" })),
        ] {
            assert_eq!(file(&root, name, input).as_deref(), Some("."));
        }
        let whole = format!("{}/src/*.rs", root.display());
        assert_eq!(
            file(&root, "Glob", json!({ "pattern": whole })).as_deref(),
            Some("src")
        );
        // In another folder it means that folder.
        let out = translate(
            "s".into(),
            "Grep",
            &json!({ "pattern": "x" }),
            &root.join("src"),
            &root,
        );
        assert!(Path::new(&out.file.unwrap()).is_absolute());
    }

    #[test]
    fn a_path_outside_the_project_never_looks_like_one_inside() {
        let (dir, root) = project();
        let whole = |file: Option<String>| file.is_some_and(|f| Path::new(&f).is_absolute());
        let (beside, drive) = (
            format!("{}2/a", root.display()),
            format!("{}/*", dir.path().display()),
        );
        for path in [
            "../secret/key",
            " ../secret/key",
            "\t../secret/key",
            "../secret/key ",
            "\u{feff}../secret/key",
            "\u{a0}\u{feff} ../secret/key",
            "src/../../secret/key",
            "none/../../secret/key",
            "~",
            "~/.ssh/id_rsa",
            " ~/.ssh/id_rsa",
            "..",
            &beside,
        ] {
            assert!(whole(read(&root, path)), "{path:?}");
            for (name, key) in [
                ("Grep", "path"),
                ("Glob", "path"),
                ("Write", "file_path"),
                ("Edit", "file_path"),
                ("NotebookEdit", "notebook_path"),
            ] {
                assert!(
                    whole(file(&root, name, json!({ key: path, "pattern": "x" }))),
                    "{name} {path:?}"
                );
            }
        }
        let kelvin = format!("{}\u{212a}", root.display());
        assert!(
            inside(
                Path::new(&format!("{}k", root.display())),
                Path::new(&kelvin)
            )
            .is_none()
        );
        assert!(whole(file(&root, "Glob", json!({ "pattern": drive }))));
        assert!(whole(file(
            &root,
            "Glob",
            json!({ "pattern": drive, "path": "src" })
        )));
    }

    #[test]
    fn what_we_cannot_place_has_no_file() {
        let (_dir, root) = project();
        for path in [
            "a\0b",
            "a\nb",
            "~root/x",
            "~\\.ssh",
            "\\\\server\\share\\x",
            "//server/share/x",
            " \\\\server\\share\\x",
            "\\/server/x",
            "\\\\?\\C:\\x",
            "\\\\.\\pipe\\x",
            "src/*.rs",
            "src/.. /x",
            "src./x",
            "src/a.txt ./x",
            "nul",
            "src/con.txt",
            "COM1",
            "lpt\u{b9}",
            "CONIN$",
            "src/a.txt::$DATA",
            "src/a.txt:b",
            "file:///C:/x",
            "\u{85}../secret/key",
        ] {
            assert_eq!(read(&root, path), None, "{path:?}");
            assert_eq!(
                file(&root, "Grep", json!({ "pattern": "x", "path": path })),
                None,
                "{path:?}"
            );
        }
        #[cfg(windows)]
        for path in ["C:", "C:x", "/etc/x", "\\x", "C:\\x:y"] {
            assert_eq!(read(&root, path), None, "{path:?}");
        }
        for pattern in [
            "../**",
            "src/../../*",
            "{../../a,b}/*",
            "{C:/Users,x}/*",
            "a/**/..\\..\\*",
            "~/*",
            " ../*",
            "\\\\server\\x\\*",
            "//server/x/*",
            "/c/*",
        ] {
            assert_eq!(
                file(&root, "Glob", json!({ "pattern": pattern })),
                None,
                "{pattern:?}"
            );
            assert_eq!(
                file(&root, "Grep", json!({ "pattern": "x", "glob": pattern })),
                None,
                "{pattern:?}"
            );
        }
        // What the user is asked still shows it.
        let step = translate(
            "s".into(),
            "Grep",
            &json!({ "pattern": "x", "path": "\\\\server\\x" }),
            &root,
            &root,
        );
        assert_eq!(step.title, "\"x\" in \\\\server\\x");
    }

    #[test]
    fn links_are_followed_without_opening_them() {
        let (dir, root) = project();
        let link = |name: &str, to: &Path| assert!(junction(&root.join(name), to), "no junction");
        link("out", &dir.path().join("secret"));
        link("in", &root.join("src"));
        link("twice", &root.join("out"));
        link("round", &root.join("round2"));
        link("round2", &root.join("round"));
        assert_eq!(read(&root, "in/new.rs").as_deref(), Some("src/new.rs"));
        assert_eq!(read(&root, "out/../src/a.rs").as_deref(), Some("src/a.rs"));
        assert_eq!(read(&root, "round/x"), None);
        for _ in 0..2 {
            for path in [
                "out",
                "out/key",
                #[cfg(windows)]
                "OUT\\key",
                "twice/deep/key",
                "in/../out/key",
            ] {
                assert!(
                    read(&root, path).is_some_and(|f| Path::new(&f).is_absolute()),
                    "{path}"
                );
            }
            // And the same when the place it leads to is gone.
            let _ = std::fs::remove_dir(dir.path().join("secret"));
        }
    }

    /// Somebody listens where the path leads. `localhost` goes through the network part of Windows, like any server.
    #[cfg(windows)]
    #[tokio::test]
    async fn nobody_is_contacted_before_the_user_is_asked() {
        use std::time::Duration;
        use tokio::net::windows::named_pipe::ServerOptions;
        let (_dir, root) = project();
        let name = format!("savrion-test-{}", std::process::id());
        let server = ServerOptions::new()
            .reject_remote_clients(false)
            .create(format!(r"\\.\pipe\{name}"))
            .unwrap();
        let mut paths = vec![
            format!(r"\\localhost\pipe\{name}"),
            format!("//localhost/pipe/{name}"),
            format!(r"\\.\pipe\{name}"),
        ];
        // Only works with special rights. Then it's a way out that hides in the project.
        if std::os::windows::fs::symlink_file(&paths[0], root.join("link")).is_ok() {
            paths.push("link".into());
        } else {
            println!("no right to make a symbolic link, so that case wasn't tried");
        }
        let same = paths[0].clone();
        let all = tokio::task::spawn_blocking(move || {
            for path in paths {
                for (tool, key) in [
                    ("Read", "file_path"),
                    ("Write", "file_path"),
                    ("Edit", "file_path"),
                    ("NotebookEdit", "notebook_path"),
                    ("Grep", "path"),
                    ("Grep", "glob"),
                    ("Glob", "path"),
                    ("Glob", "pattern"),
                    ("LSP", "filePath"),
                ] {
                    let step = translate("s".into(), tool, &json!({ key: path }), &root, &root);
                    assert!(step.file.is_none_or(|f| f == "."), "{tool} {path}");
                }
            }
        });
        tokio::select! {
            _ = server.connect() => panic!("a path was opened before anybody was asked"),
            _ = async { all.await.unwrap(); tokio::time::sleep(Duration::from_millis(500)).await } => {}
        }
        // To be sure that this test would notice it.
        tokio::task::spawn_blocking(move || drop(std::fs::File::open(same)));
        tokio::time::timeout(Duration::from_secs(5), server.connect())
            .await
            .unwrap()
            .unwrap();
    }

    #[test]
    fn a_file_outside_is_not_read_for_the_diff() {
        let (dir, root) = project();
        std::fs::write(dir.path().join("secret/key"), "PRIVATE\n").unwrap();
        for (name, input) in [
            (
                "Write",
                json!({ "file_path": "../secret/key", "content": "new\n" }),
            ),
            (
                "Edit",
                json!({ "file_path": " ../secret/key", "old_string": "IVA", "new_string": "new\n" }),
            ),
        ] {
            let diff = translate("s".into(), name, &input, &root, &root)
                .diff
                .unwrap();
            assert!(
                diff.contains("+new") && !diff.contains("PRIVATE") && !diff.contains("/dev/null"),
                "{diff}"
            );
        }
    }

    #[cfg(unix)]
    pub fn junction(link: &Path, to: &Path) -> bool {
        std::os::unix::fs::symlink(to, link).is_ok()
    }

    /// A directory junction works without special rights on Windows.
    #[cfg(windows)]
    pub fn junction(link: &Path, to: &Path) -> bool {
        let make = async {
            let args = [
                "/c",
                "mklink",
                "/J",
                link.to_str().unwrap(),
                to.to_str().unwrap(),
            ];
            crate::job::command("cmd")
                .args(args)
                .output()
                .await
                .is_ok_and(|o| o.status.success())
        };
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(make)
    }

    pub fn remove_junction(link: &Path) {
        #[cfg(windows)]
        std::fs::remove_dir(link).unwrap();
        #[cfg(unix)]
        std::fs::remove_file(link).unwrap();
    }

    #[test]
    fn edits_show_what_changes() {
        let (_dir, root) = project();
        std::fs::write(root.join("a.txt"), "one\r\ntwo\r\nthree\r\ntwo\r\n").unwrap();
        let edit = |input: Value| {
            translate("s".into(), "Edit", &input, &root, &root)
                .diff
                .unwrap()
        };
        let once =
            edit(json!({ "file_path": "a.txt", "old_string": "two\n", "new_string": "2\n" }));
        assert_eq!(
            once,
            "--- a/a.txt\n+++ b/a.txt\n@@ -1,4 +1,4 @@\n one\n-two\n+2\n three\n two\n"
        );
        let all = edit(
            json!({ "file_path": "a.txt", "old_string": "two", "new_string": "2", "replace_all": true }),
        );
        assert_eq!(all.matches("\n+2").count(), 2);
        let loose =
            edit(json!({ "file_path": "a.txt", "old_string": "nowhere\n", "new_string": "x\n" }));
        assert!(loose.contains("-nowhere\n+x\n"), "{loose}");
        let new = translate(
            "s".into(),
            "Write",
            &json!({ "file_path": "b.txt", "content": "hi\n" }),
            &root,
            &root,
        );
        assert!(
            new.diff
                .unwrap()
                .starts_with("--- /dev/null\n+++ b/b.txt\n")
        );
    }

    #[test]
    fn commands_and_tools_are_shown_whole() {
        let root = Path::new(".");
        let long = format!("echo {}", "x".repeat(20_000));
        let step = translate(
            "s".into(),
            "Bash",
            &json!({ "command": long, "description": "why" }),
            root,
            root,
        );
        assert_eq!(
            (step.kind, step.title, step.why),
            (StepKind::Command, long, Some("why".into()))
        );
        let tool = translate(
            "s".into(),
            "mcp__github__delete",
            &json!({ "repo": "mine" }),
            root,
            root,
        );
        assert_eq!(
            (tool.kind, tool.title),
            (StepKind::Tool, "github: delete {\"repo\":\"mine\"}".into())
        );
    }

    #[test]
    fn every_input_of_a_command_is_shown() {
        let (_dir, root) = project();
        let input = json!({ "command": "npm run dev", "description": "Start it", "run_in_background": true,
            "timeout": 90000, "dangerouslyDisableSandbox": true, "newThing": { "a": 1 }, "shell": "zsh" });
        let (step, place) = super::translate("s".into(), "Bash", &input, &root, &root.join("src"));
        assert_eq!(
            (step.title.as_str(), step.why.as_deref(), place),
            ("npm run dev", Some("Start it"), crate::Place::Unknown)
        );
        let more = [
            "Runs in src.",
            "Goes on in the background.",
            "Stops after 90 seconds at the latest.",
            "Asks to run without the sandbox of Claude Code.",
            "newThing: {\"a\":1}",
            "shell: \"zsh\"",
        ];
        assert_eq!(step.more, more);
        let odd = json!({ "command": "x", "run_in_background": "yes", "timeout": -1 });
        let step = translate("s".into(), "PowerShell", &odd, &root, &root);
        assert_eq!(
            step.more,
            [POWERSHELL, "run_in_background: \"yes\"", "timeout: -1"]
        );
        let plain = json!({ "command": "x", "run_in_background": false, "timeout": 60000 });
        let step = translate("s".into(), "Bash", &plain, &root, &root);
        assert_eq!(step.more, ["Stops after 1 minute at the latest."]);
        // Other tools too.
        let read = json!({ "file_path": "a.rs", "offset": 5, "follow": true });
        assert_eq!(
            translate("s".into(), "Read", &read, &root, &root).more,
            ["follow: true"]
        );
        let grep = json!({ "pattern": "x", "type": "--pre=evil", "-A": 3, "head_limit": 9, "glob": "*.rs" });
        let step = translate("s".into(), "Grep", &grep, &root, &root);
        assert_eq!(step.title, "\"x\" in *.rs");
        assert_eq!(
            step.more,
            ["-A: 3", "head_limit: 9", "type: \"--pre=evil\""]
        );
        let search = json!({ "query": "x", "allowed_domains": ["a.com", "b.com"] });
        let step = translate("s".into(), "WebSearch", &search, &root, &root);
        assert_eq!(step.more, ["Only on: a.com, b.com."]);
        let edit = json!({ "file_path": "a.rs", "old_string": "x", "new_string": "y", "replace_all": true });
        let diff = translate("s".into(), "Edit", &edit, &root, &root)
            .diff
            .unwrap();
        assert!(diff.contains("Every place where this text is."), "{diff}");
    }

    #[test]
    fn notebook_cells_show_what_really_happens() {
        let (_dir, root) = project();
        let cells = json!([
            { "cell_type": "code", "id": "keep1", "metadata": {}, "source": ["important = 1"], "outputs": [{ "x": 1 }], "execution_count": 1 },
            { "cell_type": "markdown", "id": "b2", "metadata": {}, "source": "# Title" },
        ]);
        let book = json!({ "cells": cells, "metadata": {}, "nbformat": 4, "nbformat_minor": 5 });
        std::fs::write(root.join("n.ipynb"), book.to_string()).unwrap();
        let edit = |mut input: Value| {
            input["notebook_path"] = "n.ipynb".into();
            let step = translate("s".into(), "NotebookEdit", &input, &root, &root);
            (step.diff.unwrap(), step.more)
        };
        let (diff, more) = edit(
            json!({ "cell_id": "keep1", "new_source": "# tidy comment", "edit_mode": "delete" }),
        );
        assert!(
            diff.contains("-important = 1") && !diff.contains("tidy"),
            "{diff}"
        );
        assert_eq!(more, ["Deletes cell keep1."]);
        let (diff, more) =
            edit(json!({ "cell_id": "cell-1", "new_source": "x = 2", "cell_type": "code" }));
        assert!(
            diff.contains("-# Title") && diff.contains("+x = 2"),
            "{diff}"
        );
        assert_eq!(more, ["Replaces cell cell-1.", "It becomes a code cell."]);
        let (_, more) = edit(json!({ "cell_id": "keep1", "new_source": "y", "edit_mode": "nuke" }));
        let want = [
            "Replaces cell keep1.",
            "Its output is cleared.",
            "edit_mode: \"nuke\"",
        ];
        assert_eq!(more, want);
        let (diff, more) = edit(
            json!({ "cell_id": "keep1", "new_source": "y", "cell_type": "markdown", "edit_mode": "insert" }),
        );
        assert!(
            diff.contains(" important = 1\n+# [markdown] new\n+y\n"),
            "{diff}"
        );
        assert_eq!(more, ["Adds a markdown cell after cell keep1."]);
        let (diff, more) = edit(json!({ "new_source": "z", "edit_mode": "insert" }));
        assert!(
            diff.contains("+# [code] new\n+z\n # [code] keep1"),
            "{diff}"
        );
        assert_eq!(more, ["Adds a code cell at the top."]);
        let (_, more) = edit(json!({ "cell_id": "nope", "new_source": "z" }));
        assert!(more[1].contains("no such cell"));
    }

    #[test]
    fn the_place_says_inside_git_outside_or_unknown() {
        use crate::Place::*;
        let (dir, root) = project();
        std::fs::create_dir(root.join(".git")).unwrap();
        for (path, want) in [
            ("src/a.rs", Inside),
            (".", Inside),
            ("new/file.rs", Inside),
            ("", Unknown),
            ("  ", Unknown),
            (".git/config", Git),
            (".GIT/hooks/x", Git),
            ("git~1/config", Git),
            ("src/../.git", Git),
            ("../secret/x", Outside),
            ("a.txt:hidden", Unknown),
            ("C:x", Unknown),
            ("nul", Unknown),
            ("src/com\u{b9}.txt", Unknown),
            (r"\\server\share\x", Unknown),
            ("~/x", Unknown),
        ] {
            assert_eq!(crate::place(&root, path), want, "{path:?}");
        }
        assert!(junction(&root.join("g"), &root.join(".git")));
        assert!(junction(&root.join("out"), &dir.path().join("secret")));
        assert_eq!(crate::place(&root, "g/config"), Git);
        assert_eq!(crate::place(&root, "out/x"), Outside);
        let whole = root.join("src").display().to_string();
        assert_eq!(crate::place(&root, &whole), Inside);
    }

    #[test]
    fn instructions_that_lead_out_are_found() {
        let (dir, root) = project();
        assert_eq!(leaves(&root), None);
        // Outside by their text: Claude leaves those out by itself.
        std::fs::write(
            root.join("CLAUDE.md"),
            "x @../secret/a.md @~/b.md\n@src/ok.md",
        )
        .unwrap();
        std::fs::write(root.join("src/ok.md"), "see @deep/a.md.").unwrap();
        assert_eq!(leaves(&root), None);
        assert!(junction(
            &root.join("src").join("deep"),
            &dir.path().join("secret")
        ));
        assert!(leaves(&root).is_some_and(|f| f.starts_with("src/deep/a.md")));
        remove_junction(&root.join("src").join("deep"));
        // A link that stays inside is fine.
        std::fs::create_dir_all(root.join(".claude/rules/sub")).unwrap();
        assert!(junction(
            &root.join(".claude").join("rules").join("sub").join("in"),
            &root.join("src")
        ));
        assert_eq!(leaves(&root), None);
        assert!(junction(
            &root.join(".claude").join("rules").join("sub").join("out"),
            &dir.path().join("secret")
        ));
        assert_eq!(leaves(&root).as_deref(), Some(".claude/rules/sub/out"));
    }
}
