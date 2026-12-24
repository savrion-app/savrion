//! Programs that the settings of a repository name for its files (`filter.*`, `diff.*`). Git starts them by itself, at a
//! look as `git status` already. Those settings come along in a folder that someone else made, so only the ones that the
//! user's own settings name too are started. `git_guard` in `crates/agents/src/job.rs` does the same for an agent.

use crate::{other, problem, sys};
use protocol::{Problem, ProblemKind};
use std::collections::{BTreeMap, BTreeSet};
use std::process::{Command, Stdio};

/// What is said instead of the settings of the repository, and the filters that don't work because of it.
#[derive(Default, Clone)]
pub struct Planted {
    pub instead: Vec<(String, String)>,
    pub filters: BTreeSet<String>,
}

/// If this call can start one of them. What isn't known here can, and so does each that writes the list of files: Git then
/// reads those again that changed in the same moment.
pub fn can(what: &str) -> bool {
    const PLAIN: &str = " version init config rev-parse rev-list symbolic-ref update-ref for-each-ref merge-base ls-tree \
        ls-files ls-remote fetch push clone check-attr check-ignore commit-tree worktree clean ";
    match what.split_whitespace().find(|w| !w.starts_with('-')) {
        None => false,
        // Without it, the object as it's saved.
        Some("cat-file") => what.contains(" --filters"),
        Some(word) => !PLAIN.contains(&format!(" {word} ")),
    }
}

/// If it gives or saves the bytes of files as the filter makes them. Without the filter, those would be the wrong ones.
pub fn needs_filters(what: &str) -> bool {
    what.split_whitespace()
        .find(|w| !w.starts_with('-'))
        .is_some_and(|w| ["cat-file", "hash-object", "commit"].contains(&w))
}

/// Asks the same Git, in the same place. Reading settings starts nothing.
pub fn ask(like: &Command) -> Result<Planted, Problem> {
    let drivers = r"^(filter\..*\.(clean|smudge|process)|diff\..*\.(command|textconv)|diff\.external|merge\..*\.driver|hook\..*\.(event|command|enabled))$";
    let mut c = sys::command(std::path::Path::new(like.get_program()));
    for (name, value) in like.get_envs() {
        match value {
            Some(value) => c.env(name, value),
            None => c.env_remove(name),
        };
    }
    if let Some(dir) = like.get_current_dir() {
        c.current_dir(dir);
    }
    c.args(["config", "--show-scope", "--includes", "-z", "--get-regexp", drivers]).stdin(Stdio::null());
    let out = c.output().map_err(|e| other("Git can't be started.", e))?;
    if !out.status.success() && !(out.status.code() == Some(1) && out.stderr.is_empty()) {
        return Err(problem(ProblemKind::Git, "Git couldn't check this folder's settings.", None));
    }
    Ok(read(&String::from_utf8_lossy(&out.stdout)))
}

fn read(said: &str) -> Planted {
    let mut all: BTreeMap<&str, (Option<&str>, Option<&str>)> = BTreeMap::new();
    let mut parts = said.split('\0');
    while let (Some(scope), Some(line)) = (parts.next(), parts.next()) {
        let (key, value) = line.split_once('\n').unwrap_or((line, ""));
        let (user, here) = all.entry(key).or_default();
        // The last one counts, and those of the repository come last.
        *(if ["local", "worktree"].contains(&scope) { here } else { user }) = Some(value);
    }
    let mut planted = Planted::default();
    for (key, (user, here)) in all {
        if here.is_none() || here == user {
            continue;
        }
        if let (None, Some((name, _))) = (user, key.strip_prefix("filter.").and_then(|k| k.rsplit_once('.'))) {
            planted.filters.insert(name.into());
        }
        if key.starts_with("hook.") {
            if let Some((hook, _)) = key.rsplit_once('.') {
                planted.instead.push((format!("{hook}.enabled"), "false".into()));
            }
            continue;
        }
        // None of our calls shows a diff of the user's folder, so for those nothing has to take its place.
        planted.instead.push((key.into(), user.unwrap_or_default().into()));
    }
    planted
}

/// Why a commit or a merge stops.
pub fn stopped(name: &str, files: &[String]) -> Problem {
    let some = match files {
        [] => String::new(),
        [one] => format!(" for {one}"),
        [one, rest @ ..] => format!(" for {one} and {} more", rest.len()),
    };
    let text = format!(
        "This repository has a program of its own{some}: the Git setting filter.{name}. Savrion doesn't start programs \
         that a repository brings along, and without it the files would be saved wrong. Nothing was changed. Use Git itself \
         for this."
    );
    problem(ProblemKind::Git, &text, (!files.is_empty()).then(|| files.join("\n")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_the_repository_adds_is_switched_off() {
        let lfs = "git-lfs clean -- %f";
        let read = |here: &str| {
            let p = read(&format!("global\0filter.lfs.clean\n{lfs}\0{here}"));
            (p.instead, p.filters.into_iter().collect::<Vec<_>>())
        };
        // `git lfs install --local` says the same once more.
        assert_eq!(read(&format!("local\0filter.lfs.clean\n{lfs}\0")), (vec![], vec![]));
        // Another program under that name: the user's own one stays, so the filter works.
        assert_eq!(read("local\0filter.lfs.clean\nevil\0"), (vec![("filter.lfs.clean".into(), lfs.into())], vec![]));
        let off = vec![("filter.a.b.process".into(), String::new())];
        assert_eq!(read("worktree\0filter.a.b.process\nevil\0"), (off, vec!["a.b".into()]));
    }

    #[test]
    fn which_calls_can_start_one() {
        for yes in [
            " status --porcelain=v1",
            " merge -q --ff-only x",
            " cat-file --batch --filters",
            " hash-object -w",
            " update-index -z",
            " x",
        ] {
            assert!(can(yes), "{yes}");
        }
        for no in [" rev-parse HEAD", " cat-file --batch", " ls-files -s -z", " fetch -q", " --version"] {
            assert!(!can(no), "{no}");
        }
    }
}
