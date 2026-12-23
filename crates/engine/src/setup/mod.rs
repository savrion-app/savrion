//! What gets a new copy of a project ready: the list the user confirmed, and what the project's own files suggest for it.
//! The list is in our data and never in the project or the copy, so an agent can't change it. Nothing here runs a
//! command: `task/ready.rs` does.

mod found;
mod own;
mod runs;
pub mod spare;
#[cfg(test)]
pub mod tests;

pub use own::{count as count_values, values_of};
pub use runs::{in_folder, installs_packages};

use crate::engine::{Engine, disk};
use crate::problem;
use agents::Place;
use protocol::*;
use runs::{Runs, runs};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Files of the project that are read for a suggestion. No one writes larger settings.
const LARGEST: u64 = 1 << 20;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Saved {
    pub list: SetupList,
    /// For each step, what the user said yes to. The whole text, so nothing else can pass for it.
    allowed: BTreeMap<String, Runs>,
}

fn file(data: &Path, project: &Id) -> Option<PathBuf> {
    let plain = !project.is_empty() && project.chars().all(|c| c.is_ascii_alphanumeric());
    plain.then(|| data.join("setup").join(format!("{project}.json")))
}

/// None: the user never answered for this project.
pub fn saved(data: &Path, project: &Id) -> Option<Saved> {
    computer::load(&file(data, project)?)
}

pub fn save(data: &Path, project: &Id, saved: &Saved) -> Result<(), Problem> {
    let path = file(data, project).ok_or_else(|| problem("This project is gone.", None))?;
    let text = serde_json::to_string(saved).map_err(disk)?;
    computer::save(&path, text.as_bytes()).map_err(disk)
}

/// A yes to this list, as the user confirmed it, with what its steps run of the code in `top` now. `folder`: the user's.
pub fn allow(folder: &Path, top: &Path, list: &SetupList) -> Result<Saved, Problem> {
    let list = checked(folder, list)?;
    let allowed = list.steps.iter().map(|s| (s.clone(), runs(top, s)));
    Ok(Saved {
        allowed: allowed.collect(),
        list,
    })
}

/// The list without doubles, if each step can run as one command and each file can be in a copy.
fn checked(top: &Path, list: &SetupList) -> Result<SetupList, Problem> {
    let mut steps: Vec<String> = vec![];
    for s in list.steps.iter().map(|s| s.trim()) {
        if s.is_empty() {
            return Err(problem("A step needs a command.", None));
        }
        if s.chars().any(char::is_control) {
            let text = "A step is one line. Put several commands in one with &&.";
            return Err(problem(text, Some(s.into())));
        }
        if !steps.iter().any(|o| o == s) {
            steps.push(s.into());
        }
    }
    let mut files: Vec<String> = vec![];
    for f in &list.files {
        let name = f.trim().replace('\\', "/");
        let name = name.trim_start_matches("./");
        if !plain_name(name) || agents::place(top, name) != Place::Inside {
            let text = "Only a file in the project's own folder can go to a new copy.";
            return Err(problem(text, Some(f.clone())));
        }
        if !files.iter().any(|o| o.eq_ignore_ascii_case(name)) {
            files.push(name.into());
        }
    }
    Ok(SetupList { files, steps })
}

/// From the top, with nothing in it that leads somewhere else.
pub fn plain_name(name: &str) -> bool {
    let part = |p: &str| !p.is_empty() && p != "." && p != ".." && !p.contains(':');
    name.split('/').all(part) && !name.chars().any(char::is_control)
}

/// `name` in the folder `dir`, where "" is the top.
fn within(dir: &str, name: &str) -> String {
    match dir {
        "" => name.into(),
        dir => format!("{dir}/{name}"),
    }
}

/// A small file of the project itself. None for anything else, and for a link that leads out of it.
fn read(top: &Path, name: &str) -> Option<String> {
    if !plain_name(name) || agents::place(top, name) != Place::Inside {
        return None;
    }
    let path = top.join(name);
    let m = std::fs::metadata(&path).ok()?;
    let small = m.is_file() && m.len() <= LARGEST;
    let bytes = small.then(|| std::fs::read(&path).ok()).flatten()?;
    Some(crate::files::decode(&bytes))
}

impl Saved {
    /// The steps that would run something else of the project than what the user said yes to. `top`: where they'd run.
    pub fn changed(&self, top: &Path) -> Vec<SetupChanged> {
        let steps = self.list.steps.iter();
        steps.filter_map(|s| self.change(top, s)).collect()
    }

    fn change(&self, top: &Path, step: &str) -> Option<SetupChanged> {
        let none = Runs::new();
        let (was, now) = (self.allowed.get(step).unwrap_or(&none), runs(top, step));
        // A file that isn't here can't run. A command can also name one that it makes itself, such as a log.
        let mut scripts = now.keys().filter(|n| was.get(*n) != now.get(*n)).peekable();
        scripts.peek()?;
        let script = |n: &String| SetupScript {
            path: n.clone(),
            text: now.get(n).cloned().unwrap_or_default(),
        };
        Some(SetupChanged {
            command: step.into(),
            scripts: scripts.map(script).collect(),
        })
    }
}

/// What the window shows of a project. Reads its files, and runs nothing but Git, which only looks.
pub fn look(e: &Engine, project: &Project) -> Result<ProjectSetup, Problem> {
    // It says which programs are missing.
    computer::refresh();
    computer::settle();
    let top = Path::new(&project.folder);
    let saved = saved(&e.data, &project.id);
    // What a copy will have, wherever the last task worked.
    let mut copied = project.clone();
    copied.works = Some(WorksIn::Copy);
    let names = e.git.names_at_start(&copied, None)?;
    let names = names.unwrap_or_default().all;
    Ok(ProjectSetup {
        found: found::found(top, &names),
        files: own::files(top, e.git.loose(project)?),
        changed: saved.as_ref().map_or(vec![], |s| {
            let mut all = s.changed(top);
            // What isn't in Git doesn't get into a copy by itself, so nothing of it runs there.
            all.iter_mut()
                .for_each(|c| c.scripts.retain(|f| names.contains(&f.path)));
            all.retain(|c| !c.scripts.is_empty());
            all
        }),
        saved: saved.map(|s| s.list),
    })
}

/// What Savrion would choose, when the user has no list yet.
pub fn suggested(s: &ProjectSetup) -> SetupList {
    let files = s.files.iter().filter(|f| f.suggest);
    let steps = s.found.iter().filter(|f| f.suggest && f.missing.is_none());
    SetupList {
        files: files.map(|f| f.path.clone()).collect(),
        steps: steps.map(|f| f.command.clone()).collect(),
    }
}

/// Nothing of it runs or waits anymore, because the task stopped or Savrion was closed.
pub fn halt(task: &mut Task) {
    if let Some(s) = &mut task.setup {
        (s.running, s.waits, s.ask) = (false, false, None);
    }
}

/// The user answered for the whole project, so the other new tasks of it that ask the same go on with that.
pub fn answered(e: &Arc<Engine>, project: &Id, but: &str) {
    for t in e.hub.tasks_of(project).into_iter().filter(|t| t.id != but) {
        if let Some(ask) = t.setup.and_then(|s| s.ask).filter(|a| a.pull.is_none()) {
            let given = vec![Given {
                answers: vec!["saved".into()],
                text: None,
            }];
            let call = Call::TaskAnswer {
                task: t.id,
                question: ask.question,
                given,
            };
            e.call(call, crate::engine::nobody());
        }
    }
}

/// The program of a step that installs packages, if it isn't on this computer.
pub fn missing(step: &str) -> Option<String> {
    let program = in_folder(step).1.split_whitespace().next()?;
    (installs_packages(step) && on_path(program).is_none()).then(|| program.into())
}

/// Where a program is, as the shell would find it, without looking in the folder it runs in.
pub fn on_path(program: &str) -> Option<PathBuf> {
    let ends: Vec<String> = if cfg!(windows) {
        let all = std::env::var("PATHEXT").unwrap_or_else(|_| ".EXE;.CMD;.BAT".into());
        all.split(';').map(str::to_lowercase).collect()
    } else {
        vec![String::new()]
    };
    let file = |d: PathBuf| {
        let names = ends.iter().map(|e| d.join(format!("{program}{e}")));
        names
            .into_iter()
            .find(|f| computer::runs(f) && computer::allowed(f))
    };
    computer::folders().into_iter().find_map(file)
}
