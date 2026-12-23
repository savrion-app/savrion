//! A task goes on after its work was merged: its copy becomes the newest code of the project, and what changes is counted
//! from there. Nothing of it is lost: what was in the copy is saved as a snapshot first.

use crate::oldmerge::{self, Rules, Three};
use crate::run::Hold;
use crate::{Copy, Git, Now, State, Task, Tip, delete, other, plain_path, text_file};
use protocol::{Id, Problem, Project};
use std::fs;
use std::path::Path;

/// What became of the copy when the task went on.
#[derive(Debug, Clone, PartialEq)]
pub struct Renewed {
    /// With a new `start`.
    pub copy: Copy,
    /// The copy is now the newest code of the project. False when that can't be, for example because the branch is gone or
    /// the user took the merge back. Then the copy stays as it was.
    pub newest: bool,
    /// So many files are different in the project from what the agent last had, by others.
    pub files: usize,
}

impl Git {
    /// For a task that was merged, before its next message. The agent must stand still. Also when the copy was cleaned up:
    /// then it's made again. After a crash halfway, calling it again finishes it.
    pub fn renew(&self, project: &Project, task: &Id) -> Result<Renewed, Problem> {
        let snaps = self.data.join("snaps").join(task);
        if self.info(task)?.is_none() || !snaps.join("raw.git").join("HEAD").is_file() {
            self.remove(task)?;
            return Ok(Renewed { copy: self.copy(project, task)?, newest: true, files: 0 });
        }
        let mut t = self.task(task)?;
        let now = self.now(&t)?;
        let last = self.save_now(&t, &now)?;
        let hold = self.hold("project", &project.id)?;
        let Some((tip, seen, goal)) = self.newest(project, &t, &now, &hold) else {
            if !t.copy.exists() {
                fs::create_dir_all(&t.copy).map_err(|e| other("Savrion can't make a copy of the project.", e))?;
                self.put(&t, &now.state, &now.state.raw)?;
            }
            let copy = Copy { folder: t.copy.clone(), start: last, notes: vec![] };
            return Ok(Renewed { copy, newest: false, files: 0 });
        };
        let files = self.tree(&t).between(&seen, &tip.tree)?.len();
        let start = State { raw: self.raw_of(&t, &now.state, &tip.tree)?, clean: tip.tree.clone() };
        let raw = if goal == tip.tree { start.raw.clone() } else { self.raw_of(&t, &now.state, &goal)? };
        fs::create_dir_all(&t.copy).map_err(|e| other("Savrion can't make a copy of the project.", e))?;
        self.put(&t, &now.state, &raw)?;
        self.new_history(project, &t, &tip, None)?;
        // The work of before is in the project now.
        self.solve_over(task)?;
        if files > 0 {
            self.new_names(&mut t)?;
        }
        let start = if start == now.state { last } else { self.save(&t, &start, Some(&last))? };
        Ok(Renewed { copy: Copy { folder: t.copy.clone(), start, notes: vec![] }, newest: true, files })
    }

    /// The newest code of the project, the state that was merged, and what the copy must become: the newest code, with what
    /// changed in the copy after the merge on top. None: it can't be that, and the copy has to stay.
    fn newest(&self, p: &Project, t: &Task, now: &Now, hold: &Hold) -> Option<(Tip, String, String)> {
        self.repair_held(p, hold).ok()?;
        let goal = self.last_goal(&t.id)?;
        let seen = goal.seen?;
        let tip = match &p.base {
            Some(base) if !t.info.plain => self.fetch(p, base, hold).ok()?,
            None if !t.info.plain => return None,
            _ => self.look_at_folder(p, &self.settings(Path::new(&p.folder)).ok()?, hold).ok()?,
        };
        let tree = self.tree(t);
        let commit = &goal.merged.commit;
        let there = tree.look().args(["merge-base", "--is-ancestor", commit, &tip.commit]).run().ok()?;
        if there.code != 0 {
            // Maybe the user only moved or rewrote that commit, as `git pull --rebase` does. Then putting it on top once more
            // changes nothing. If they took it back, the copy is the only place that still has the work.
            let (clean, tree) = if oldmerge::wanted(&tree) {
                let three = Three { base: Some(&format!("{commit}^")), ours: &tip.commit, theirs: commit };
                let rules = Rules { outside: tree.dir.clone(), ours: false };
                let m = oldmerge::merge(&tree, &three, &rules, false, None).ok()?;
                (m.places.is_empty(), m.tree)
            } else {
                let before = format!("--merge-base={commit}^");
                let again = ["merge-tree", "--write-tree", "--no-messages", &before, &tip.commit, commit];
                let again = tree.run().args(again).run().ok()?;
                let tree = String::from_utf8_lossy(&again.out).lines().next().unwrap_or_default().to_string();
                (again.code == 0, tree)
            };
            if !clean || tree != tip.tree {
                return None;
            }
        }
        if now.state.clean == seen {
            let goal = tip.tree.clone();
            return Some((tip, seen, goal));
        }
        let from = State { raw: String::new(), clean: seen.clone() };
        let goal = self.mix(t, &tree, &from, &now.state, &tip.commit).ok()?;
        Some((tip, seen, goal))
    }

    /// The files that give this clean tree, as bytes. What doesn't change keeps the bytes it has in the copy.
    pub(crate) fn raw_of(&self, t: &Task, now: &State, clean: &str) -> Result<String, Problem> {
        if now.raw == now.clean {
            return Ok(clean.to_string());
        }
        let tree = self.tree(t);
        let changed = tree.between(&now.clean, clean)?;
        let none = "0".repeat(clean.len());
        let lines = changed.iter().map(|e| match e.state {
            'D' => format!("0 {none}\t{}", e.path),
            _ => format!("{} {}\t{}", e.new_mode, e.new, e.path),
        });
        // First what goes, or a file can't take the place of a folder.
        let mut lines: Vec<String> = lines.collect();
        lines.sort_by_key(|l| !l.starts_with("0 "));
        let list = t.snaps.join("renew.index");
        let _ = fs::remove_file(&list);
        let git = || tree.run().env("GIT_INDEX_FILE", &list);
        git().args(["read-tree", &now.raw]).ok()?;
        git().args(["update-index", "--add", "--replace", "-z", "--index-info"]).names(&lines).ok()?;
        let raw = git().args(["write-tree"]).text();
        let _ = fs::remove_file(&list);
        raw
    }

    /// The agent's own Git folder starts again at the newest commit, so that `git status` there is right. The old one is
    /// never used, because an agent can do with it what it wants.
    /// `keep`: where the old one goes instead. False: another program has it open, and it stays.
    pub(crate) fn new_history(&self, p: &Project, t: &Task, tip: &Tip, keep: Option<&Path>) -> Result<bool, Problem> {
        let (fresh, trash) = (t.snaps.join("fresh"), t.snaps.join("old"));
        delete(&fresh)?;
        delete(&trash)?;
        let old = keep.unwrap_or(&trash);
        let format = self.prepare_mirror(p)?;
        self.own_git(&fresh, &t.hold, p, p.base.as_deref().unwrap_or("main"), tip, &format)?;
        // With our list Git knows at once which files didn't change.
        let failed = |e| other("Savrion can't make a copy of the project.", e);
        fs::copy(t.snaps.join("raw.git").join("index"), fresh.join(".git").join("index")).map_err(failed)?;
        self.git.own(&fresh).hold(&t.hold).args(["read-tree", "-m", &tip.commit]).ok()?;
        let dot = plain_path(&t.copy)?.join(".git");
        if fs::symlink_metadata(&dot).is_ok() && computer::rename(&dot, old).is_err() {
            // Another program has it open. Then the agent sees the merged work as not committed, as it did before.
            return Ok(false);
        }
        computer::rename(fresh.join(".git"), &dot).map_err(failed)?;
        let _ = (delete(&trash), delete(&fresh));
        Ok(true)
    }

    /// After newer code came into the copy: the names whose capitals differ from the disk.
    pub(crate) fn new_names(&self, t: &mut Task) -> Result<(), Problem> {
        let tree = self.tree(t);
        let tracked = tree.tracked()?;
        let odd = tree.renamed(&tracked, &tree.scan(&tracked)?);
        if odd.is_empty() {
            return Ok(());
        }
        t.info.odd.extend(odd);
        let json = serde_json::to_string(&t.info).map_err(|e| other("Savrion can't save the task.", e))?;
        text_file(&self.info_file(&t.id), &json)
    }
}
