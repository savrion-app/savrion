//! Turns a tool call as ACP has it into steps that a person, or a rule, can judge. An agent says what it wants in its own
//! words, so what we can't read is written out as it came.

use crate::step::{POWERSHELL, Place, current, find, unified};
use crate::{new_id, one_line};
use protocol::{Step, StepKind};
use serde_json::{Map, Value, json};
use std::path::Path;

pub struct Read {
    pub step: Step,
    pub place: crate::Place,
    /// The whole text of the file after this edit. None: we can't tell.
    pub after: Option<String>,
}

pub fn text(v: &Value) -> &str {
    v.as_str().unwrap_or_default()
}

/// The first of these inputs that is a text. Agents have other names for the same.
fn input<'a>(call: &'a Value, names: &[&str]) -> Option<&'a str> {
    names
        .iter()
        .find_map(|n| call["rawInput"][n].as_str())
        .filter(|t| !t.trim().is_empty())
}

const PATH: [&str; 8] = [
    "filePath",
    "file_path",
    "filepath",
    "path",
    "absolute_path",
    "abs_path",
    "target_file",
    "file",
];

fn step(kind: StepKind, title: String) -> Step {
    Step {
        id: new_id(),
        kind,
        title,
        why: None,
        file: None,
        diff: None,
        more: vec![],
    }
}

fn alone(step: Step, place: crate::Place) -> Vec<Read> {
    vec![Read {
        step,
        place,
        after: None,
    }]
}

/// `shell`: this agent reads its commands with PowerShell. Nobody was asked yet, so nothing outside `root` is opened.
pub fn read(call: &Value, root: &Path, shell: bool) -> Vec<Read> {
    let why = input(call, &["description", "explanation", "reason"]).map(one_line);
    let line = command_line(call);
    let kind = match text(&call["kind"]) {
        // Whatever it calls itself: what has a command runs something.
        "execute" | "other" | "" if line.is_some() => "execute",
        kind => kind,
    };
    let diffs = || {
        call["content"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|c| c["type"] == "diff")
    };
    if kind != "execute" && diffs().next().is_some() {
        return edits(diffs(), root);
    }
    let mut paths: Vec<String> = call["locations"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|l| l["path"].as_str().map(Into::into))
        .collect();
    match kind {
        "execute" => {
            let mut step = step(StepKind::Command, String::new());
            step.why = why;
            match line {
                Some(line) => step.title = line,
                None => {
                    step.title = text(&call["title"]).trim().trim_matches('`').into();
                    step.more.push("The agent gives no more than these words, so it can do more than they say.".into());
                }
            }
            if shell {
                step.more.insert(0, POWERSHELL.into());
            }
            if let Some(program) = ["command", "cmd"].iter().find_map(|k| {
                let v = &call["rawInput"][*k];
                v.as_str().or_else(|| v[0].as_str())
            }) {
                step.more.extend(explicit_shell(program));
            }
            if let Some(folder) = input(
                call,
                &[
                    "workdir",
                    "cwd",
                    "directory",
                    "working_directory",
                    "dir_path",
                ],
            ) {
                step.more.extend(runs_in(root, folder));
            }
            let known = [
                "command",
                "cmd",
                "args",
                "description",
                "explanation",
                "reason",
                "workdir",
                "cwd",
                "directory",
                "working_directory",
                "dir_path",
                "timeout",
                "directories",
                "patterns",
            ];
            if let Some(ms) = call["rawInput"]["timeout"].as_u64() {
                step.more
                    .push(format!("Stops after {ms} ms at the latest."));
            }
            step.more.extend(others(call, &known));
            alone(step, crate::Place::Unknown)
        }
        "edit" | "delete" | "move" => {
            paths.extend(
                PATH.iter()
                    .filter_map(|n| call["rawInput"][n].as_str().map(Into::into)),
            );
            let mut all: Vec<Read> = vec![];
            for path in &paths {
                let found = find(root, root, path);
                let file = found.file().unwrap_or_else(|| path.clone());
                if all.iter().any(|r| r.step.title == file) {
                    continue;
                }
                let mut s = step(StepKind::Edit, file.clone());
                s.file = found.file();
                s.why = why.clone();
                match kind {
                    "delete" => {
                        s.more.push("Deletes this file.".into());
                        if let Place::Inside(_, real) = &found {
                            s.diff = current(real).map(|now| unified(&file, &now, ""));
                        }
                    }
                    "move" => s.more.push("Moves or renames a file.".into()),
                    _ => {
                        // OpenCode gives a diff as Git writes it.
                        s.diff = input(call, &["diff", "patch"])
                            .filter(|_| paths.len() == 1 || all.is_empty())
                            .map(Into::into);
                    }
                }
                all.push(Read {
                    step: s,
                    place: found.kind(),
                    after: None,
                });
            }
            if all.is_empty() {
                return tool(call);
            }
            let first = &mut all[0].step;
            if first.diff.is_none() {
                first.more.extend(others(call, &PATH));
            }
            all
        }
        "read" => {
            let path = input(call, &PATH)
                .map(String::from)
                .or_else(|| paths.into_iter().next());
            let found = path
                .as_deref()
                .map_or(Place::Unknown, |p| find(root, root, p));
            let title = found
                .file()
                .or(path)
                .unwrap_or_else(|| text(&call["title"]).into());
            let mut s = step(StepKind::Read, title);
            s.file = found.file();
            alone(s, found.kind())
        }
        "search" => {
            let pattern = input(call, &["pattern", "query", "glob_pattern", "regex"]);
            let folder = input(call, &["path", "dir_path", "directory"])
                .map(String::from)
                .or_else(|| paths.into_iter().next());
            let found = find(root, root, folder.as_deref().unwrap_or("."));
            let mut title =
                pattern.map_or_else(|| text(&call["title"]).into(), |p| format!("\"{p}\""));
            match found.file() {
                Some(f) if f == "." => {}
                Some(f) => title += &format!(" in {f}"),
                None => title += &folder.map(|f| format!(" in {f}")).unwrap_or_default(),
            }
            let mut s = step(StepKind::Read, title);
            s.file = found.file();
            // Such as `../../*.txt`: then the folder doesn't say where it looks.
            let names = [pattern, input(call, &["include", "glob"])];
            let leaves =
                |p: &str| p.contains("..") || p.contains(':') || p.starts_with(['/', '\\', '~']);
            let odd = input(call, &["query", "regex"]).is_none()
                && names.into_iter().flatten().any(leaves);
            let text_search =
                call["rawInput"]["include"].is_string() || text(&call["title"]).contains("grep");
            let place = if odd && !text_search {
                crate::Place::Unknown
            } else {
                found.kind()
            };
            alone(s, place)
        }
        "fetch" => {
            let what = input(call, &["url", "query", "prompt"]).unwrap_or(text(&call["title"]));
            let mut s = step(StepKind::Web, what.trim().into());
            s.more.extend(others(
                call,
                &["url", "query", "prompt", "format", "timeout", "description"],
            ));
            alone(s, crate::Place::Unknown)
        }
        _ => tool(call),
    }
}

/// Any other tool. It always asks, so it shows everything it was given.
fn tool(call: &Value) -> Vec<Read> {
    let name = match text(&call["title"]).trim() {
        "" => "A step without a name",
        name => name,
    };
    let given = &call["rawInput"];
    let none = given.is_null() || given.as_object().is_some_and(Map::is_empty);
    let title = if none {
        name.to_string()
    } else {
        format!("{name} {given}")
    };
    alone(step(StepKind::Tool, title), crate::Place::Unknown)
}

/// What the words above don't show.
fn others(call: &Value, known: &[&str]) -> Vec<String> {
    let all = call["rawInput"].as_object().into_iter().flatten();
    all.filter(|(k, v)| !known.contains(&k.as_str()) && !v.is_null())
        .map(|(k, v)| match k.as_str() {
            "env" => "The agent sets environment variables. Values are hidden.".into(),
            _ => format!("{k}: {v}"),
        })
        .collect()
}

pub fn runs_in(root: &Path, folder: &str) -> Option<String> {
    let found = find(root, root, folder);
    match &found {
        Place::Inside(top, _) if top == "." => None,
        _ => Some(format!(
            "Runs in {}.",
            found.file().unwrap_or_else(|| folder.into())
        )),
    }
}

/// The command in its inputs, as one line.
pub fn command_line(call: &Value) -> Option<String> {
    let given = &call["rawInput"];
    let first = [&given["command"], &given["cmd"]]
        .into_iter()
        .find(|v| !v.is_null())?;
    let words = |v: &Value| -> Vec<String> {
        v.as_array()
            .into_iter()
            .flatten()
            .filter_map(|w| w.as_str().map(Into::into))
            .collect()
    };
    let line = match first {
        Value::String(line) => {
            let args = words(&given["args"]);
            if args.is_empty() {
                line.trim().to_string()
            } else {
                joined(line, &args)
            }
        }
        all => {
            let all = words(all);
            joined(all.first()?, &all[1..])
        }
    };
    (!line.is_empty()).then_some(line)
}

/// A shell's options matter even if its final argument looks like a familiar command.
pub fn explicit_shell(program: &str) -> Option<String> {
    let name = Path::new(program.trim())
        .file_stem()?
        .to_string_lossy()
        .to_lowercase();
    matches!(
        name.as_str(),
        "bash" | "sh" | "zsh" | "dash" | "ksh" | "fish" | "powershell" | "pwsh" | "cmd"
    )
    .then(|| "The agent chooses the shell and its options.".into())
}

/// A program and what goes along, as PowerShell would read it.
pub fn joined(program: &str, args: &[String]) -> String {
    let plain = |w: &str| {
        !w.is_empty()
            && w.chars()
                .all(|c| c.is_ascii_alphanumeric() || "_./\\:=+-".contains(c))
    };
    let one = |w: &str| {
        if plain(w) {
            w.to_string()
        } else {
            format!("'{}'", w.replace('\'', "''"))
        }
    };
    let first = if plain(program) {
        program.to_string()
    } else {
        format!("& {}", one(program))
    };
    std::iter::once(first)
        .chain(args.iter().map(|a| one(a)))
        .collect::<Vec<_>>()
        .join(" ")
}

/// One step for each file, however many pieces of it change.
fn edits<'a>(diffs: impl Iterator<Item = &'a Value>, root: &Path) -> Vec<Read> {
    let mut files: Vec<(&str, Vec<&Value>)> = vec![];
    for d in diffs {
        let path = text(&d["path"]);
        match files.iter_mut().find(|(p, _)| *p == path) {
            Some((_, all)) => all.push(d),
            None => files.push((path, vec![d])),
        }
    }
    let one = |(path, pieces): (&str, Vec<&Value>)| {
        let found = find(root, root, path);
        let file = found.file().unwrap_or_else(|| path.into());
        let lf = |v: &Value| text(v).replace("\r\n", "\n");
        let inside = matches!(found, Place::Inside(..));
        let before = match &found {
            Place::Inside(_, real) => current(real).unwrap_or_default(),
            _ => String::new(),
        };
        let mut after = Some(before.clone());
        for piece in &pieces {
            let (old, new) = (lf(&piece["oldText"]), lf(&piece["newText"]));
            after = match after {
                _ if old.is_empty() => Some(new),
                Some(now) if now.contains(&old) => Some(now.replacen(&old, &new, 1)),
                _ => None,
            };
        }
        let diff = match &after {
            Some(after) if inside => unified(&file, &before, after),
            // Outside we looked at nothing, so we don't say that it's new.
            _ => pieces
                .iter()
                .map(|p| {
                    unified(&file, &lf(&p["oldText"]), &lf(&p["newText"])).replacen(
                        "/dev/null",
                        &format!("a/{file}"),
                        1,
                    )
                })
                .collect(),
        };
        let mut s = step(StepKind::Edit, file);
        s.file = found.file();
        s.diff = Some(diff);
        Read {
            step: s,
            place: found.kind(),
            after: after.filter(|_| inside),
        }
    };
    files.into_iter().map(one).collect()
}

/// A file that the agent asks us to write.
pub fn write(root: &Path, path: &str, content: &str) -> Option<Read> {
    let diff = json!({ "path": path, "newText": content });
    edits(std::iter::once(&diff), root).pop()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(call: Value, root: &Path) -> (Step, crate::Place) {
        let mut all = read(&call, root, false);
        assert_eq!(all.len(), 1, "{call}");
        let r = all.remove(0);
        (r.step, r.place)
    }

    #[test]
    fn a_step_says_what_it_does_and_where() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::write(root.join("a.txt"), "one\r\ntwo\r\n").unwrap();
        let whole = root.join("a.txt").display().to_string();

        let diff = json!({ "type": "diff", "path": whole, "oldText": "two", "newText": "three" });
        let all = read(&json!({ "kind": "edit", "content": [diff] }), root, false);
        assert_eq!(
            (all[0].step.file.as_deref(), all[0].place),
            (Some("a.txt"), crate::Place::Inside)
        );
        assert!(
            all[0]
                .step
                .diff
                .as_deref()
                .unwrap()
                .contains(" one\n-two\n+three")
        );
        assert_eq!(all[0].after.as_deref(), Some("one\nthree\n"));

        let (s, place) = one(
            json!({ "kind": "edit", "content": [{ "type": "diff", "path": "../b.txt", "newText": "x" }] }),
            root,
        );
        assert_eq!(place, crate::Place::Outside);
        assert!(!s.diff.unwrap().contains("/dev/null"));

        let (s, _) = one(
            json!({ "kind": "execute", "title": "x", "rawInput": { "command": ["git", "commit", "-m", "it's"], "odd": 1 } }),
            root,
        );
        assert_eq!(
            (s.title.as_str(), s.more),
            ("git commit -m 'it''s'", vec!["odd: 1".to_string()])
        );
        // A name of its own doesn't hide a command.
        let (s, _) = one(
            json!({ "kind": "other", "title": "helper", "rawInput": { "command": "rm -rf x" } }),
            root,
        );
        assert_eq!((s.kind, s.title.as_str()), (StepKind::Command, "rm -rf x"));
        let (s, _) = one(json!({ "kind": "execute", "title": "`npm test`" }), root);
        assert!(s.title == "npm test" && s.more.len() == 1);

        let (s, place) = one(
            json!({ "kind": "delete", "locations": [{ "path": whole }] }),
            root,
        );
        assert!(place == crate::Place::Inside && s.diff.unwrap().contains("-one"));
        let (s, place) = one(json!({ "kind": "read", "title": "read" }), root);
        assert_eq!((s.file, place), (None, crate::Place::Unknown));
        let (s, place) = one(
            json!({ "kind": "search", "title": "glob", "rawInput": { "pattern": "../*.env" } }),
            root,
        );
        assert_eq!((s.kind, place), (StepKind::Read, crate::Place::Unknown));
        let (s, _) = one(
            json!({ "title": "deploy", "rawInput": { "to": "live" } }),
            root,
        );
        assert_eq!(
            (s.kind, s.title.as_str()),
            (StepKind::Tool, "deploy {\"to\":\"live\"}")
        );
    }
}
