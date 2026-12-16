//! A pull request from a task that works in the user's own folder: only its own changes, on a branch of its own, made in our
//! Git folder of the project. The user's branch, history and list of staged files don't even hear of it.
//!
//! `tasks/<task>.sent` has for each file how the task had it at the last push. So the next push is what came after.

use super::blend::{There, Want, by_name, elsewhere, taken, under_another};
use super::book::Side;
use super::{Desk, Room};
use crate::merge::who;
use crate::push::{Push, Pushed, Sent, branch_name, place};
use crate::{Git, other, problem};
use protocol::{Id, LeftOut, Problem, ProblemKind, Project, Theirs};
use std::collections::{BTreeMap, HashSet};

const FILTER: &str =
    "The project keeps this file outside Git (LFS), and Savrion can't send those from your folder yet.";

/// How the task had each file. None: it was gone.
type Mine = BTreeMap<String, Option<String>>;

impl Git {
    /// What never goes along from this task, with why.
    pub fn desk_never(&self, desk: &Desk, task: &Id) -> Result<Vec<LeftOut>, Problem> {
        let mut room = self.room(desk)?;
        room.look(None)?;
        let (_, left) = room.sendable(task, &[])?;
        Ok(left)
    }

    /// Like [`Git::push`], for a task in the user's folder.
    pub fn desk_push(&self, desk: &Desk, project: &Project, task: &Id, how: &Push) -> Result<Pushed, Problem> {
        branch_name(how.branch)?;
        branch_name(how.into)?;
        let mut room = self.room(desk)?;
        room.look(None)?;
        room.has_git()?;
        if room.did(task, None)?.state != how.seen {
            return Err(other("The files changed since you looked. Look again, then push.", ""));
        }
        let who = who(&self.settings(&room.top)?)?;
        let hold = self.hold("project", &project.id)?;
        self.prepare_mirror(project)?;
        let mirror = self.mirror(project);
        if let Some(base) = &project.base {
            // Most of what comes from GitHub is here already.
            let _ = self.fetch(project, base, &hold);
        }
        let in_mirror = || self.git.own(&mirror).env("GIT_DIR", &mirror);
        let here = format!("refs/savrion/github/{task}");

        let mut sent = self.sent(task)?.filter(|s| place(&s.url) == place(how.url) && s.branch == how.branch);
        let head = self.head(how.net, how.url, how.branch)?;
        let arrived = self.arrived(project, task, how, &mut sent, head.as_deref(), Some(&hold))?;
        let last = sent.as_ref().and_then(|s| s.commit.clone());
        let mut theirs = None;
        let parent = match (&head, &last) {
            (Some(_), None) => {
                let text = format!("GitHub already has a branch named {}. Choose another name.", how.branch);
                return Err(problem(ProblemKind::GithubMoved, &text, None));
            }
            (None, Some(_)) => {
                let text = format!("The branch {} is gone on GitHub. Maybe it was merged.", how.branch);
                return Err(problem(ProblemKind::GithubMoved, &text, None));
            }
            (None, None) => {
                self.get(&mirror, how.net, how.into_url, &[format!("+refs/heads/{}:{here}", how.into)], &hold)?;
                in_mirror().args(["rev-parse", "--verify", &here]).text()?
            }
            (Some(head), Some(last)) => {
                if head != last {
                    self.get(&mirror, how.net, how.url, &[format!("+refs/heads/{}:{here}", how.branch)], &hold)?;
                    if in_mirror().args(["rev-parse", "--verify", &here]).text()? != *head || how.after != Some(head) {
                        theirs = Some((last.clone(), head.clone()));
                    }
                }
                head.clone()
            }
        };

        // What changed since the last push, or since the task began.
        let pushed: Mine = match &sent {
            Some(s) if !s.mine.is_empty() => {
                serde_json::from_str(&s.mine).map_err(|e| other("Savrion's own data of this task is damaged.", e))?
            }
            _ => Mine::new(),
        };
        let (sides, left) = room.sendable(task, how.leave)?;
        let side = |m: &Option<String>| m.clone().map_or(Side::Gone, Side::Blob);
        let mut changes: BTreeMap<String, (Side, Side)> = BTreeMap::new();
        for (path, (before, after)) in &sides {
            let before = pushed.get(path).map_or(before.clone(), side);
            changes.insert(path.clone(), (before, after.clone()));
        }
        let stays = |p: &String| sides.contains_key(p) || how.leave.contains(p) || left.iter().any(|l| l.path == *p);
        for (path, was) in pushed.iter().filter(|(p, _)| !stays(p)) {
            // An Undo took it out of the folder, so it goes off the branch too.
            changes.insert(path.clone(), (side(was), room.now(path)));
        }
        changes.retain(|_, (a, b)| a != b);
        if let Some(commit) = last.clone().filter(|_| arrived && changes.is_empty()) {
            return Ok(Pushed::Done { commit, new: false });
        }

        // The user's own Git, for the line ends. What it writes goes into our folder.
        let objects = mirror.join("objects");
        let git = || self.git.user(&room.top).env("GIT_OBJECT_DIRECTORY", &objects);
        let above = room.above()?;
        let list = in_mirror().args(["ls-tree", "-r", "-z", "--full-tree", &parent]).list()?;
        let on = by_name(&list);
        // The same as in `commit.rs`. What can't go there stays here, and the push says so.
        let full = |p: &String| format!("{above}{p}");
        let goes: HashSet<String> = changes.iter().filter(|c| c.1.1 == Side::Gone).map(|c| full(c.0)).collect();
        let new: Vec<String> = changes.iter().filter(|c| c.1.1 != Side::Gone).map(|c| full(c.0)).collect();
        let mut no = taken(&on, &goes, new.iter().map(String::as_str));
        no.extend(changes.keys().map(full).filter(|p| under_another(&on, p)));
        if !no.is_empty() {
            let mut no: Vec<String> = no.into_iter().collect();
            no.sort();
            let text =
                format!("GitHub has something else where these files go: {}. Nothing was pushed.", no.join(", "));
            return Err(problem(ProblemKind::MergeConflict, &text, Some(no.join("\n"))));
        }
        let want = |(path, (before, after)): (&'_ String, &(Side, Side))| {
            (path.clone(), on.get(format!("{above}{path}").as_str()).cloned().flatten(), before.clone(), after.clone())
        };
        let wants: Vec<(String, There, Side, Side)> = changes.iter().map(want).collect();
        let wants: Vec<Want> = wants
            .iter()
            .map(|(path, on, before, after)| Want {
                path,
                on: on.clone(),
                before: before.clone(),
                after: after.clone(),
            })
            .collect();
        let goals = room.blend(&git, &wants)?;
        let both = wants.iter().zip(&goals);
        let clash: Vec<String> = both.clone().filter(|(_, g)| g.is_none()).map(|(w, _)| w.path.to_string()).collect();
        if let Some((last, head)) = theirs {
            let commits = self.commits_between(&in_mirror, &last, &head)?;
            return Ok(Pushed::Theirs(Theirs { head, commits, clash }));
        }
        if !clash.is_empty() {
            let text = format!("The same lines are different on GitHub, in {}. Nothing was pushed.", clash.join(", "));
            return Err(problem(ProblemKind::MergeConflict, &text, Some(clash.join("\n"))));
        }
        let put: Vec<(&Want, &There)> =
            both.filter_map(|(w, g)| Some((w, g.as_ref()?))).filter(|(w, g)| w.on != **g).collect();
        if put.is_empty() {
            if let Some(commit) = last.filter(|last| how.first && head.as_ref() == Some(last)) {
                return Ok(Pushed::Done { commit, new: false });
            }
            return Err(other("There is nothing new to push.", ""));
        }

        let list = room.dir.join("push.index");
        let _ = std::fs::remove_file(&list);
        let index = || in_mirror().env("GIT_INDEX_FILE", &list);
        index().args(["read-tree", &parent]).ok()?;
        let none = "0".repeat(parent.len());
        let gone = format!("0 {none}");
        let lines = put.iter().map(|(w, g)| format!("{}\t{above}{}", g.as_deref().unwrap_or(&gone), w.path));
        index().args(["update-index", "--add", "--replace", "-z", "--index-info"]).names(lines).ok()?;
        let tree = index().args(["write-tree"]).text()?;
        let _ = std::fs::remove_file(&list);
        let save = in_mirror().args(["commit-tree", &tree, "-p", &parent, "-F", "-"]);
        let commit = who.into_iter().fold(save, |r, (n, v)| r.env(n, v)).input(how.message).text()?;
        // So Git keeps it for the next push.
        in_mirror().args(["update-ref", &here, &commit]).ok()?;

        let mut mine = pushed;
        for (path, (_, after)) in &changes {
            let id = if let Side::Blob(id) = after { Some(id.clone()) } else { None };
            mine.insert(path.clone(), id);
        }
        let mine = serde_json::to_string(&mine).map_err(|e| other("Savrion can't save the task.", e))?;
        let mut sent = sent.unwrap_or(Sent { url: place(how.url), branch: how.branch.into(), ..Sent::default() });
        sent.trying = Some((commit.clone(), mine.clone()));
        self.save_sent(task, &sent)?;
        self.send_off(&mirror, how, &commit)?;
        (sent.commit, sent.trying, sent.mine) = (Some(commit.clone()), None, mine);
        self.save_sent(task, &sent)?;
        Ok(Pushed::Done { commit, new: true })
    }
}

impl Room<'_> {
    /// The changes of this task that may leave this computer, and the ones that never do.
    #[allow(clippy::type_complexity)]
    fn sendable(&self, task: &Id, leave: &[String]) -> Result<(BTreeMap<String, (Side, Side)>, Vec<LeftOut>), Problem> {
        let (sides, left) = self.own_sides(task, leave)?;
        let names: Vec<&str> = sides.iter().map(|s| s.0.as_str()).collect();
        let git = || self.git.git.user(&self.top);
        let outside = elsewhere(&git, &names)?;
        let mut out: Vec<LeftOut> = left.into_iter().map(|l| LeftOut { path: l.path, why: l.why }).collect();
        let mut all = BTreeMap::new();
        for (path, before, after) in sides {
            match outside.contains(&path) {
                true => out.push(LeftOut { path, why: FILTER.into() }),
                false => drop(all.insert(path, (before, after))),
            }
        }
        Ok((all, out))
    }

    /// An error when this folder has no Git. Which branch is open doesn't matter here.
    fn has_git(&self) -> Result<(), Problem> {
        let out = self.git.git.user(&self.top).args(["rev-parse", "--git-dir"]).run()?;
        match out.code {
            0 => Ok(()),
            _ => Err(other("This folder has no Git, so there is no pull request to make.", out.err)),
        }
    }
}
