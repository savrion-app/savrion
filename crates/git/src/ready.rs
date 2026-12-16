//! Files that a project needs to run and that Git doesn't have, such as `.env`. A copy starts without them. The engine can
//! put them in, after the user agreed, and from then on they stay out of every snapshot, diff and merge of that task.

use crate::{Git, file_name, is_env, other, plain_path, text_file};
use protocol::{Id, Problem, Project};
use std::path::Path;

#[derive(Debug, Clone, PartialEq)]
pub struct Loose {
    /// From the top of the project, with `/`.
    pub path: String,
    pub size: u64,
}

impl Git {
    /// The files of the user's folder that no copy gets: the ignored ones, and every `.env`. Only names and sizes. What is
    /// in a folder that is ignored as a whole, such as `node_modules`, isn't looked at, and a link is never one of them.
    pub fn loose(&self, project: &Project) -> Result<Vec<Loose>, Problem> {
        let top = plain_path(Path::new(&project.folder))?;
        let list = |more: &[&str]| {
            let ask = ["ls-files", "-z", "--others", "--exclude-standard"];
            self.git.user(&top).args(ask).args(more).list()
        };
        let repository = self.git.user(&top).args(["rev-parse", "--git-dir"]).run()?.code == 0;
        let mut names = match repository {
            true => {
                let mut names = list(&["--ignored", "--directory"])?;
                names.retain(|n| !n.ends_with('/'));
                let new = list(&[])?;
                names.extend(new.into_iter().filter(|n| is_env(n.rsplit('/').next().unwrap_or(n))));
                names
            }
            false => self.env_files(project)?,
        };
        names.retain(|n| !n.split('/').any(|part| part == "node_modules"));
        names.sort();
        names.dedup();
        let file = |path: String| {
            let m = std::fs::symlink_metadata(top.join(&path)).ok().filter(|m| m.is_file())?;
            Some(Loose { path, size: m.len() })
        };
        Ok(names.into_iter().filter_map(file).collect())
    }

    /// These files of the copy are the user's own, from outside Git. From now on they are in no snapshot, diff or merge of
    /// the task, whatever the agent makes of `.gitignore`. Call it before they're in the copy.
    pub fn keep_out(&self, task: &Id, names: &[String]) -> Result<(), Problem> {
        file_name(task)?;
        let _hold = self.hold("task", task)?;
        let mut info = self.info(task)?.ok_or_else(|| other("This task has no copy of the project.", task))?;
        for name in names {
            if !info.out.contains(name) {
                info.out.push(name.clone());
            }
        }
        let json = serde_json::to_string(&info).map_err(|e| other("Savrion can't save the task.", e))?;
        text_file(&self.info_file(task), &json)
    }

    /// The names that `keep_out` was told of.
    pub fn kept_out(&self, task: &Id) -> Result<Vec<String>, Problem> {
        file_name(task)?;
        Ok(self.info(task)?.map(|i| i.out).unwrap_or_default())
    }
}
