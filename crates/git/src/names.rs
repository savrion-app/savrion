//! The names behind `@` in the message box: the files an agent finds in its copy. Only names. No file is opened, and a
//! link is never followed, not even to look what's behind it.

use crate::tree::{ignored, look};
use crate::{Git, file_name, is_env, other, plain_path};
use protocol::{Id, Problem, Project, WorksIn};
use std::collections::HashSet;
use std::path::Path;
use std::time::{Duration, SystemTime};

#[derive(Default, Debug)]
pub struct Names {
    pub all: Vec<String>,
    /// What was written last, the newest first. Also what isn't committed yet. Not what came all at once, as a checkout does.
    pub latest: Vec<String>,
    /// The commit they are from.
    pub commit: Option<String>,
}

type Found = Vec<(String, Option<SystemTime>)>;

impl Git {
    /// The files that are in the copy now, also new ones, without what `.gitignore` leaves out. From its top, with `/`, in
    /// no special order. Only reads, and doesn't wait for other work on the task.
    pub fn names(&self, task: &Id) -> Result<Names, Problem> {
        file_name(task)?;
        if let Some(desk) = self.desk(task) {
            let (dir, top, excludes, known) = self.desk_names(&desk);
            return walk(&top, &known, |names| match dir.is_dir() {
                true => ignored(look(&self.git, &dir, &top, excludes.as_deref()), names),
                false => Ok(vec![]),
            });
        }
        let info = self.info(task)?.ok_or_else(|| other("This task has no copy of the project.", task))?;
        let (dir, top) = (self.data.join("snaps").join(task).join("raw.git"), self.data.join("copies").join(task));
        let git = || look(&self.git, &dir, &top, info.excludes.as_deref());
        let known = git().args(["ls-files", "-z"]).list()?.into_iter().collect();
        walk(&top, &known, |names| ignored(git(), names))
    }

    /// What a new task will have. In its own copy: the files of the last commit, and the commit; the same commit as `had`
    /// gives None: nothing changed. Directly in the folder, or without a commit: the folder as it is now, also what isn't
    /// committed yet.
    pub fn names_at_start(&self, project: &Project, had: Option<&str>) -> Result<Option<Names>, Problem> {
        let top = plain_path(Path::new(&project.folder))?;
        let git = || self.git.user(&top);
        if let (Some(base), Some(WorksIn::Copy)) = (&project.base, project.works) {
            let name = format!("refs/heads/{base}^{{commit}}");
            let commit = git().args(["rev-parse", "-q", "--verify", &name]).text()?;
            if had == Some(commit.as_str()) {
                return Ok(None);
            }
            let all = git().args(["ls-tree", "-r", "-z", "--full-tree", &commit]).list()?;
            // Neither links nor submodules: a task has no files of those.
            let file = |line: &String| Some(line.strip_prefix("100")?.split_once('\t')?.1.to_string());
            return Ok(Some(Names {
                all: all.iter().filter_map(file).collect(),
                latest: vec![],
                commit: Some(commit),
            }));
        }
        let repository = git().args(["rev-parse", "--git-dir"]).run()?.code == 0;
        // With the list of Git, only what is new has to be held against `.gitignore`.
        let known = match repository {
            true => git().args(["ls-files", "-z"]).list()?.into_iter().collect(),
            false => HashSet::new(),
        };
        let names = walk(&top, &known, |names| match repository {
            true => ignored(git(), names),
            false => Ok(vec![]),
        })?;
        Ok(Some(names))
    }
}

/// `known`: what Git has. Of the rest, `ignored` says which ones don't count. It's asked twice at most, and what is in a
/// folder that doesn't count is never read.
fn walk(
    top: &Path,
    known: &HashSet<String>,
    ignored: impl Fn(&[String]) -> Result<Vec<String>, Problem>,
) -> Result<Names, Problem> {
    // Also when the folder itself became a link to another place.
    if !std::fs::symlink_metadata(top).is_ok_and(|m| m.is_dir()) {
        return Err(crate::gone("The folder is gone.", top));
    }
    let mut folders = HashSet::new();
    for name in known {
        let mut rest = name.as_str();
        while let Some((folder, _)) = rest.rsplit_once('/') {
            if !folders.insert(folder) {
                break;
            }
            rest = folder;
        }
    }
    let (mut found, mut new, mut doubt): (Found, Found, Found) = (vec![], vec![], vec![]);
    let mut to_read = vec![String::new()];
    while let Some(folder) = to_read.pop() {
        read(top, &folder, |path, is_folder, time| match is_folder {
            true if folders.contains(path.as_str()) => to_read.push(path),
            true => doubt.push((path, None)),
            false if known.contains(&path) => found.push((path, time)),
            false => new.push((path, time)),
        });
    }
    let out = |names: &mut Found| -> Result<(), Problem> {
        if !names.is_empty() {
            let ask: Vec<String> = names.iter().map(|n| n.0.clone()).collect();
            let skip: HashSet<String> = ignored(&ask)?.into_iter().collect();
            names.retain(|n| !skip.contains(&n.0));
        }
        Ok(())
    };
    let first = new.len();
    new.append(&mut doubt);
    let (files, folders) = new.split_at(first);
    let (files, folders): (Found, Vec<String>) = (files.to_vec(), folders.iter().map(|f| f.0.clone()).collect());
    out(&mut new)?;
    let kept: HashSet<String> = new.into_iter().map(|n| n.0).collect();
    found.extend(files.into_iter().filter(|f| kept.contains(&f.0)));
    let (mut to_read, mut new): (_, Found) = (folders, vec![]);
    to_read.retain(|f| kept.contains(f));
    while let Some(folder) = to_read.pop() {
        read(top, &folder, |path, is_folder, time| if is_folder { to_read.push(path) } else { new.push((path, time)) });
    }
    out(&mut new)?;
    found.extend(new);
    let latest = latest(&found, SystemTime::now());
    Ok(Names { all: found.into_iter().map(|f| f.0).collect(), latest, commit: None })
}

/// At most 30 of the last two weeks. Where more than 40 files have almost the same time, a program wrote them all: a clone, a
/// new copy or another branch. Those and what is older say nothing about where somebody works.
fn latest(all: &Found, now: SystemTime) -> Vec<String> {
    let since = now - Duration::from_secs(14 * 24 * 3600);
    let mut new: Vec<_> = all.iter().filter_map(|(n, t)| t.filter(|t| *t > since).map(|t| (t, n))).collect();
    new.sort_unstable_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(b.1)));
    let one = |i: usize| {
        let at_once = new.get(i + 40).is_some_and(|x| new[i].0.duration_since(x.0).is_ok_and(|d| d.as_secs() < 10));
        (!at_once).then(|| new[i].1.clone())
    };
    (0..new.len().min(30)).map_while(one).collect()
}

fn read(top: &Path, folder: &str, mut each: impl FnMut(String, bool, Option<SystemTime>)) {
    // Gone in the meantime is no problem.
    for e in std::fs::read_dir(top.join(folder)).into_iter().flatten().flatten() {
        // A name that isn't text can't be written in a message.
        let Ok(name) = e.file_name().into_string() else { continue };
        let Ok(kind) = e.file_type() else { continue };
        let packages = kind.is_dir() && name == "node_modules";
        if kind.is_symlink() || packages || name.eq_ignore_ascii_case(".git") || is_env(&name) {
            continue;
        }
        // Windows gives the time along with the name, so this asks the disk nothing more.
        let time = e.metadata().and_then(|m| m.modified()).ok();
        each(if folder.is_empty() { name } else { format!("{folder}/{name}") }, kind.is_dir(), time);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_written_last() {
        let now = SystemTime::now();
        let ago = |name: String, s: u64| (name, Some(now - Duration::from_secs(s)));
        // A clone of a day ago, then two files by hand. What is older than two weeks doesn't count either.
        let mut all: Found = (0..100).map(|i| ago(format!("cloned/{i}.ts"), 86_400 + i % 3)).collect();
        all.extend([ago("b.ts".into(), 60), ago("a.ts".into(), 5), ago("old.ts".into(), 30 * 86_400)]);
        assert_eq!(latest(&all, now), ["a.ts", "b.ts"]);
        assert!(latest(&all[..100].to_vec(), now).is_empty());
        assert_eq!(latest(&(0..35).map(|i| ago(format!("{i}"), i)).collect(), now).len(), 30);
    }
}
