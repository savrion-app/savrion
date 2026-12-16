//! A first text for a pull request. Made of what really happened, without AI, and each sentence names where it's from.

use super::{Pulls, gone};
use crate::engine::{Engine, disk};
use crate::hub::lock;
use crate::problem;
use agents::one_line;
use protocol::*;
use std::path::Path;

impl Pulls {
    pub fn draft(&self, e: &Engine, id: &Id) -> Result<PullDraft, Problem> {
        let task = e
            .hub
            .task(id)
            .ok_or_else(|| problem("This task is gone.", None))?;
        let project = e.hub.project(&task.project).ok_or_else(gone)?;
        let extra = lock(&e.extras).get(id).cloned().ok_or_else(gone)?;
        if extra.start.is_empty() {
            return Err(problem("This task has no files yet.", None));
        }
        let place = self.place(e, &project)?;
        let on = task.github.clone().filter(|g| !g.merged);
        let (events, _) = e.store.read(&task.chat, None, u32::MAX).map_err(disk)?;
        let ground = crate::ground::Ground::of(&task, &extra);
        let files = ground.files(e, id, &extra.start)?.files;
        let copy = Path::new(&extra.copy);
        let taken = |name: &str| {
            let other = |t: &Task| {
                t.id != *id
                    && t.github
                        .as_ref()
                        .is_some_and(|g| g.branch.as_deref() == Some(name))
            };
            e.hub.tasks_of(&project.id).iter().any(other)
        };
        let branch = match on.as_ref().and_then(|g| g.branch.clone()) {
            Some(branch) => branch,
            None => {
                let name = slug(&task.title);
                let free = (2..).map(|n| format!("{name}-{n}"));
                std::iter::once(name.clone())
                    .chain(free)
                    .find(|n| !taken(n))
                    .unwrap_or(name)
            }
        };
        Ok(PullDraft {
            repo: place.repo.name().into(),
            branch_repo: on
                .as_ref()
                .and_then(|g| g.branch_repo.clone())
                .unwrap_or_else(|| place.push.name().into()),
            branch,
            into: project.base.clone().unwrap_or_else(|| "main".into()),
            title: one_line(task.title.trim_end_matches('…')),
            text: text(&task, &events, &files),
            template: template(copy),
            never: match ground.desk() {
                Some(desk) => e.git.desk_never(desk, id)?,
                None => e.git.never(id, &extra.start)?,
            },
            // Without internet the rest still works.
            people: self.hub.people(&place.repo).unwrap_or_default(),
            has_ci: ["yml", "yaml"].iter().any(|end| {
                let files = std::fs::read_dir(copy.join(".github/workflows"))
                    .into_iter()
                    .flatten()
                    .flatten();
                files
                    .map(|f| f.path())
                    .any(|f| f.extension().is_some_and(|x| x == *end))
            }),
        })
    }
}

/// `Fix the login page!` as `fix-the-login-page`.
fn slug(title: &str) -> String {
    let mut name = String::new();
    for c in title.chars() {
        // Letters of other languages work in a branch too.
        if c.is_alphanumeric() {
            name.extend(c.to_lowercase());
        } else if !name.is_empty() && !name.ends_with('-') {
            name.push('-');
        }
        if name.len() >= 48 && name.ends_with('-') {
            break;
        }
    }
    let name = name.trim_matches('-');
    if name.is_empty() {
        "savrion".into()
    } else {
        name.chars().take(80).collect()
    }
}

fn text(task: &Task, events: &[Event], files: &[FileChange]) -> Vec<Sourced> {
    let mut all: Vec<Sourced> = vec![];
    let mut add = |text: String, from: &str| {
        all.push(Sourced {
            text,
            from: from.into(),
        })
    };
    let asked = events.iter().find_map(|e| match &e.body {
        Body::User { text, .. } if !text.trim().is_empty() => Some(text.trim().to_string()),
        _ => None,
    });
    if let Some(asked) = asked {
        add(asked, "your first message");
    }
    let whys = whys(events);
    for f in files {
        if let Some(why) = whys.get(f.path.as_str()).filter(|w| !w.is_empty()) {
            add(format!("- {}: {why}", f.path), "what the agent said");
        }
    }
    let rest = files.iter().filter(|f| !whys.contains_key(f.path.as_str()));
    let rest: Vec<String> = rest.map(|f| format!("- {}", f.path)).collect();
    if !rest.is_empty() {
        add(
            format!("Also changed:\n{}", rest.join("\n")),
            "the changed files",
        );
    }
    let passed: Vec<String> = task
        .checks
        .iter()
        .filter(|c| c.ok && !c.edited_after)
        .map(|c| one_line(&c.command))
        .collect();
    if !passed.is_empty() {
        add(
            format!("Passed on my computer: {}.", passed.join(", ")),
            "the checks of this task",
        );
    }
    if let Some(n) = task.github.as_ref().and_then(|g| g.issue) {
        add(format!("Closes #{n}."), "the issue this task began from");
    }
    all
}

/// A first text for a commit in the user's own folder: what they asked since the last one, and what the agent said about each
/// file.
pub fn commit_message(task: &Task, events: &[Event], files: &[FileChange]) -> String {
    let last = events
        .iter()
        .rposition(|e| matches!(e.body, Body::Committed { .. }));
    let since = &events[last.map_or(0, |i| i + 1)..];
    let asked = since.iter().find_map(|e| match &e.body {
        Body::User { text, .. } => text.lines().map(one_line).find(|l| !l.is_empty()),
        _ => None,
    });
    let title = match last {
        // The title is about the beginning of the chat.
        Some(_) => asked.unwrap_or_else(|| one_line(&task.title)),
        None => one_line(&task.title),
    };
    let mut title = title.trim_end_matches(['…', '.']).to_string();
    if title.chars().count() > 72 {
        let short: String = title.chars().take(72).collect();
        title = short
            .rsplit_once(' ')
            .map_or(short.clone(), |(s, _)| s.to_string());
    }
    let whys = whys(since);
    let lines = files.iter().filter_map(|f| {
        let why = whys.get(f.path.as_str()).filter(|w| !w.is_empty())?;
        Some(format!("- {}: {why}", f.path))
    });
    let lines: Vec<String> = lines.collect();
    if lines.is_empty() {
        title
    } else {
        format!("{title}\n\n{}", lines.join("\n"))
    }
}

/// Why each file changed, as the agent said it with its last edit.
fn whys(events: &[Event]) -> std::collections::HashMap<&str, String> {
    let mut whys = std::collections::HashMap::new();
    for e in events {
        if let Body::StepStarted { step } = &e.body
            && let (StepKind::Edit, Some(file), Some(why)) = (step.kind, &step.file, &step.why)
        {
            whys.insert(file.as_str(), one_line(why));
        }
    }
    whys
}

/// The project's own template, at the places where GitHub looks.
fn template(copy: &Path) -> Option<String> {
    for dir in [".github", "", "docs"] {
        for file in std::fs::read_dir(copy.join(dir))
            .into_iter()
            .flatten()
            .flatten()
        {
            let name = file.file_name().to_string_lossy().to_lowercase();
            if matches!(
                name.as_str(),
                "pull_request_template.md" | "pull_request_template.txt"
            ) {
                let path = if dir.is_empty() {
                    name
                } else {
                    format!("{dir}/{}", file.file_name().to_string_lossy())
                };
                // Only a real file of the copy.
                let text = crate::files::read_text(copy, &path).ok();
                return text.filter(|t| !t.trim().is_empty());
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_for_branches() {
        for (title, name) in [
            ("Fix the login page!", "fix-the-login-page"),
            ("  ../evil ~ ", "evil"),
            ("…", "savrion"),
            ("Grüße an alle", "grüße-an-alle"),
        ] {
            assert_eq!(slug(title), name);
            assert!(git::branch_name(&slug(title)).is_ok());
        }
        let long = slug(&"word ".repeat(40));
        assert!(long.len() < 60 && git::branch_name(&long).is_ok());
    }
}
