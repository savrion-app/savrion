//! A task whose work doesn't fit on the newest code anymore. Both are put together in the copy of the task, with both
//! versions of what clashes in the file itself, so that an agent can make one of them. The user's folder isn't touched.
//!
//! First a snapshot: that is the way back. `tasks/<task>.solve` says what is being solved, and is there before the first
//! file changes, so after a crash `solve_back` knows what to put back. From then on the task counts from the newest code,
//! and while one file still has both versions in it, nothing of the task can be merged or pushed.

use crate::marks::unsolved;
use crate::merge::{blobs, lower, moved, named};
use crate::oldmerge::{self, Three};
use crate::push::{Net, Sent};
use crate::run::{self, Hold, Run};
use crate::tree::{Entry, Tree, within};
use crate::{Git, State, Task, Tip, delete, other, plain_path, problem, text_file};
use protocol::{ClashCommit, ClashFile, ClashKind, Id, Kept, Problem, ProblemKind, Project};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

/// The lists that package managers make, and what makes each again, without installing anything where that exists.
const LOCKS: [(&str, &str); 21] = [
    ("package-lock.json", "npm install --package-lock-only"),
    ("npm-shrinkwrap.json", "npm install --package-lock-only"),
    ("yarn.lock", "yarn install"),
    ("pnpm-lock.yaml", "pnpm install --lockfile-only"),
    ("bun.lock", "bun install --lockfile-only"),
    ("bun.lockb", "bun install"),
    ("deno.lock", "deno install"),
    ("cargo.lock", "cargo metadata --format-version 1"),
    ("composer.lock", "composer update --lock"),
    ("gemfile.lock", "bundle lock"),
    ("poetry.lock", "poetry lock"),
    ("uv.lock", "uv lock"),
    ("pdm.lock", "pdm lock"),
    ("pipfile.lock", "pipenv lock"),
    ("go.sum", "go mod tidy"),
    ("flake.lock", "nix flake lock"),
    ("packages.lock.json", "dotnet restore"),
    ("pubspec.lock", "dart pub get"),
    ("podfile.lock", "pod install"),
    ("mix.lock", "mix deps.get"),
    ("gradle.lockfile", "gradle dependencies --write-locks"),
];

/// The command that makes this list again. None: no package manager makes it.
pub fn made_again_with(path: &str) -> Option<&'static str> {
    let name = path.rsplit('/').next().unwrap_or(path).to_lowercase();
    LOCKS.iter().find(|(n, _)| *n == name).map(|(_, how)| *how)
}

/// In the copy: both versions of every file that clashes (`project` and `task`), and what it was `before`.
pub const SIDES: &str = ".git/savrion";

/// With what the work has to fit.
pub enum Onto<'a> {
    /// The branch or folder that the task merges into.
    Base,
    /// The branch that its pull request goes into, as it is on GitHub. The next push then joins both.
    Into { net: &'a Net, url: &'a str, branch: &'a str, into_url: &'a str, into: &'a str },
    /// What someone else pushed to the branch of the task.
    Theirs { net: &'a Net, url: &'a str, branch: &'a str },
}

/// Both are in the copy now.
#[derive(Debug, Clone)]
pub struct Fitted {
    /// The new beginning of the task: the newest code, without its work.
    pub start: String,
    /// Empty: it fits by itself, and nothing changed.
    pub files: Vec<ClashFile>,
    pub commits: Vec<ClashCommit>,
}

#[derive(Debug, Clone)]
pub struct Judged {
    pub files: Vec<ClashFile>,
    /// The project changed again in the meantime, and these clash with it now.
    pub again: Vec<ClashFile>,
}

#[derive(Serialize, Deserialize, Clone)]
pub(crate) struct Solving {
    /// False: the copy was being changed. After a crash it goes back.
    ready: bool,
    /// The snapshot and the beginning of before.
    before: String,
    start: String,
    /// `tasks/<task>.sent` of before, when that changes (`resent`).
    sent: Option<Sent>,
    resent: bool,
    /// The agent's own Git folder of before is in `git-before`.
    kept_git: bool,
    /// The tree of the newest code, and the one of the task's own work.
    pub tip_tree: String,
    pub task_tree: String,
    /// The numbers behind our marks, and behind names that we made up: of the project, the task, and before both.
    pub numbers: Vec<String>,
    pub files: Vec<ClashFile>,
    /// What the next push joins.
    pub join: Option<Join>,
    /// The project changed again after an earlier one.
    prev: Option<Box<Solving>>,
}

#[derive(Serialize, Deserialize, Clone)]
pub(crate) struct Join {
    /// The commit of the other branch, and its tree.
    pub with: String,
    pub with_tree: String,
    /// The tree our branch had then, and the one where both began.
    pub at: String,
    pub base: String,
}

/// Two sides in one tree, with both versions where they clash.
struct Fit {
    tree: String,
    /// False: something clashes, also when there is no file to name.
    clean: bool,
    files: Vec<ClashFile>,
    numbers: Vec<String>,
}

/// Trees of where both began and of the task, and the newest code.
struct Sides<'a> {
    base: &'a str,
    tip: &'a Tip,
    task: &'a str,
}

/// The kind and the number of a file.
pub(crate) type Place = (String, String);

impl Git {
    /// The files that clash when this task would be merged now, with the commits on the other side that changed them. Only
    /// reads. Empty: it fits, or there is nothing to merge.
    pub fn clashes(
        &self,
        project: &Project,
        task: &Id,
        from: &str,
    ) -> Result<(Vec<ClashFile>, Vec<ClashCommit>), Problem> {
        let t = self.task(task)?;
        let now = self.now(&t)?;
        let from = now.state_of(from)?;
        if now.state.clean == from.clean {
            return Ok((vec![], vec![]));
        }
        let hold = self.hold("project", &project.id)?;
        let tip = self.tip(project, &t, &hold)?;
        if tip.tree == from.clean {
            return Ok((vec![], vec![]));
        }
        let files = self.clash(project, &t, from, &now.state, &tip, &hold)?.files;
        let commits = self.why(&t, &from.clean, &tip, &files);
        Ok((files, commits))
    }

    /// The newest commit of the project. Empty for a folder without Git: only a look at all of it could tell.
    pub fn newest_commit(&self, project: &Project) -> Result<String, Problem> {
        let Some(base) = &project.base else { return Ok(String::new()) };
        self.git.user(Path::new(&project.folder)).args(["rev-parse", "--verify", &format!("refs/heads/{base}")]).text()
    }

    /// The names of all files that a task changed, also the old ones. On Windows in small letters.
    pub fn touched(&self, task: &Id, from: &str) -> Result<Vec<String>, Problem> {
        let t = self.task(task)?;
        let now = self.now(&t)?;
        let all = self.tree(&t).between(&now.state_of(from)?.clean, &now.state.clean)?;
        Ok(all.into_iter().map(|e| lower(&e.path)).collect())
    }

    /// The files in which the work of `second` doesn't fit after the one of `first`. Both can still be at work. Empty also
    /// when one of them already clashes with the project: that has to be solved first.
    pub fn clash_of_two(
        &self,
        project: &Project,
        first: (&Id, &str),
        second: (&Id, &str),
    ) -> Result<Vec<String>, Problem> {
        if first.0 == second.0 {
            return Ok(vec![]);
        }
        // Always in the same order, or two of these could wait for each other.
        let (a, b) = if first.0 < second.0 {
            let a = self.task(first.0)?;
            (a, self.task(second.0)?)
        } else {
            let b = self.task(second.0)?;
            (self.task(first.0)?, b)
        };
        let (one, two) = (self.now(&a)?, self.now(&b)?);
        let (from_a, from_b) = (&one.state_of(first.1)?.clean, &two.state_of(second.1)?.clean);
        let (tree_a, tree_b) = (self.tree(&a), self.tree(&b));
        // Nearly always they don't even touch the same files.
        let names = |l: Vec<Entry>| l.into_iter().map(|e| lower(&e.path)).collect::<HashSet<_>>();
        let ours = names(tree_a.between(from_a, &one.state.clean)?);
        let theirs = names(tree_b.between(from_b, &two.state.clean)?);
        let same = |x: &String| theirs.contains(x) || theirs.iter().any(|y| within(x, y) || within(y, x));
        let gives_way = |t: &Tree, from: &str, now: &str| -> Result<bool, Problem> {
            // A file with a new name on one side is another name on the other.
            Ok(t.changes(from, now)?.iter().any(|c| c.from.is_some()))
        };
        if !ours.iter().any(same)
            && !gives_way(&tree_a, from_a, &one.state.clean)?
            && !gives_way(&tree_b, from_b, &two.state.clean)?
        {
            return Ok(vec![]);
        }
        let hold = self.hold("project", &project.id)?;
        let tip = self.tip(project, &a, &hold)?;
        let merged = self.fit(&a, &Sides { base: from_a, tip: &tip, task: &one.state.clean }, None)?;
        let alone = self.fit(&b, &Sides { base: from_b, tip: &tip, task: &two.state.clean }, None)?;
        if !merged.files.is_empty() || !alone.files.is_empty() {
            return Ok(vec![]);
        }
        let commit = tree_a.commit(&merged.tree, Some(&tip.commit), "after the first")?;
        let after = Tip { commit, tree: merged.tree, ..tip };
        let more = a.snaps.join("raw.git").join("objects");
        let files = self.fit(&b, &Sides { base: from_b, tip: &after, task: &two.state.clean }, Some(&more))?.files;
        Ok(files.into_iter().map(|f| f.path).collect())
    }

    /// Puts the newest code and the work of the task together in its copy, after a snapshot. The agent must stand still.
    pub fn solve(&self, project: &Project, task: &Id, from: &str, onto: &Onto) -> Result<Fitted, Problem> {
        if self.solving(task)?.is_some_and(|s| !s.ready) {
            self.solve_back(task)?;
        }
        let mut t = self.task(task)?;
        let prev = self.solving(task)?;
        let now = self.now(&t)?;
        let hold = self.hold("project", &project.id)?;
        let begin = now.state_of(from)?.clean.clone();
        let none = Fitted { start: from.into(), files: vec![], commits: vec![] };
        let state = |clean: &str| State { raw: String::new(), clean: clean.into() };

        let sent = self.sent(task)?;
        let (mut resent, mut join) = (None, None);
        let (base, tip, work) = match onto {
            Onto::Base => (begin, self.tip(project, &t, &hold)?, now.state.clean.clone()),
            Onto::Theirs { net, url, branch } => {
                let sent = sent.clone().ok_or_else(not_pushed)?;
                let tip = self.there(project, task, net, url, branch, &hold)?;
                let base = sent.mine.clone();
                resent = Some(Sent { commit: Some(tip.commit.clone()), mine: tip.tree.clone(), trying: None, ..sent });
                (base, tip, now.state.clean.clone())
            }
            Onto::Into { net, url, branch, into_url, into } => {
                let sent = sent.clone().ok_or_else(not_pushed)?;
                let head = self.there(project, task, net, url, branch, &hold)?;
                let tip = self.there(project, &format!("{task}-into"), net, into_url, into, &hold)?;
                let tree = self.tree(&t);
                // The whole branch, with what the task has that isn't pushed yet.
                let work = match head.tree == sent.mine {
                    true => now.state.clean.clone(),
                    false => self.mix(&t, &tree, &state(&sent.mine), &now.state, &head.commit).map_err(|p| {
                        if p.kind != ProblemKind::MergeConflict {
                            return p;
                        }
                        let text =
                            "Someone else pushed to this branch, at the same lines. Press Push first, and solve that.";
                        problem(ProblemKind::GithubMoved, text, p.detail)
                    })?,
                };
                let began = tree.look().args(["merge-base", &head.commit, &tip.commit]).run()?;
                let began = String::from_utf8_lossy(&began.out).trim().to_string();
                if began.is_empty() {
                    let text = format!("This branch and {into} have nothing in common, so they can't be put together.");
                    return Err(problem(ProblemKind::Git, &text, None));
                }
                if began == tip.commit {
                    return Ok(none);
                }
                let base = tree.look().args(["rev-parse", &format!("{began}^{{tree}}")]).text()?;
                join = Some(Join {
                    with: tip.commit.clone(),
                    with_tree: tip.tree.clone(),
                    at: head.tree.clone(),
                    base: base.clone(),
                });
                resent = Some(Sent { commit: Some(head.commit), mine: head.tree, trying: None, ..sent });
                (base, tip, work)
            }
        };
        let fit = self.clash(project, &t, &state(&base), &state(&work), &tip, &hold)?;
        if fit.files.is_empty() {
            if !fit.clean {
                return Err(moved("The task and your project"));
            }
            return Ok(none);
        }
        let commits = self.why(&t, &base, &tip, &fit.files);

        // The way back, before anything changes.
        let before = self.save_now(&t, &now)?;
        let raw = self.raw_of(&t, &now.state, &fit.tree)?;
        let start = State { raw: self.raw_of(&t, &now.state, &tip.tree)?, clean: tip.tree.clone() };
        let mut solving = Solving {
            ready: false,
            before,
            start: from.into(),
            sent,
            resent: resent.is_some(),
            kept_git: true,
            tip_tree: tip.tree.clone(),
            task_tree: work,
            numbers: fit.numbers,
            files: fit.files,
            join,
            prev: prev.map(|mut p| {
                // Only the newest one is kept.
                p.kept_git = false;
                Box::new(p)
            }),
        };
        let old = t.snaps.join("git-before");
        delete(&old)?;
        self.save_solving(task, &solving)?;
        let mut put = || -> Result<String, Problem> {
            self.put(&t, &now.state, &raw)?;
            if !self.new_history(project, &t, &tip, Some(&old))? {
                let text = "Another program has the Git folder of this task open. Close it, and try again.";
                return Err(problem(ProblemKind::FolderBusy, text, None));
            }
            self.new_names(&mut t)?;
            self.put_sides(&t, &solving)?;
            let start = self.save(&t, &start, Some(&solving.before))?;
            if let Some(sent) = &resent {
                self.save_sent(task, sent)?;
            }
            Ok(start)
        };
        let start = match put() {
            Ok(start) => start,
            Err(p) => {
                drop((hold, t));
                self.solve_back(task)?;
                return Err(p);
            }
        };
        solving.ready = true;
        self.save_solving(task, &solving)?;
        Ok(Fitted { start, files: solving.files, commits })
    }

    /// The copy as it was before [`Git::solve`], and the beginning of the task then. What it is now becomes a snapshot.
    /// None: nothing is being solved. After a crash, calling it again finishes it.
    pub fn solve_back(&self, task: &Id) -> Result<Option<String>, Problem> {
        let Some(s) = self.solving(task)? else { return Ok(None) };
        let t = self.task(task)?;
        let now = self.now(&t)?;
        let goal = now.state_of(&s.before)?;
        self.save_now(&t, &now)?;
        self.put(&t, &now.state, &goal.raw)?;
        let old = t.snaps.join("git-before");
        if s.kept_git && old.is_dir() {
            let (dot, gone) = (plain_path(&t.copy)?.join(".git"), t.snaps.join("old"));
            delete(&gone)?;
            let busy = |e| crate::still_open(&dot, &e);
            if std::fs::symlink_metadata(&dot).is_ok() {
                computer::rename(&dot, &gone).map_err(busy)?;
            }
            computer::rename(&old, &dot).map_err(busy)?;
            let _ = delete(&gone);
        }
        if s.resent
            && let Some(sent) = &s.sent
        {
            self.save_sent(task, sent)?;
        }
        match &s.prev {
            Some(prev) => self.save_solving(task, prev)?,
            None => self.solve_over(task)?,
        }
        Ok(Some(s.start))
    }

    /// If this moment of the task is from before its work was put on newer code. Going back to it has to take that back too,
    /// or everything that is new in the project would count as taken out by the task.
    pub fn before_solving(&self, task: &Id, commit: &str) -> Result<bool, Problem> {
        let Some(s) = self.solving(task)? else { return Ok(false) };
        let t = self.task(task)?;
        let all = self.snapshots(&t)?;
        let at = |c: &str| all.iter().position(|(s, _)| s == c);
        Ok(matches!((at(commit), at(&s.before)), (Some(this), Some(before)) if this >= before))
    }

    /// If [`Git::solve_back`] has something to put back.
    pub fn can_solve_back(&self, task: &Id) -> Result<bool, Problem> {
        Ok(self.solving(task)?.is_some())
    }

    /// If a [`Git::solve`] of a task with this beginning began, and nobody heard how it ended.
    pub fn solve_began(&self, task: &Id, start: &str) -> Result<bool, Problem> {
        Ok(self.solving(task)?.is_some_and(|s| s.start == start))
    }

    /// The work is merged or pushed, so there is no way back to before anymore.
    pub fn solve_over(&self, task: &Id) -> Result<(), Problem> {
        match std::fs::remove_file(self.solving_file(task)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(other("Savrion can't use its own folder.", e)),
            _ => Ok(()),
        }
    }

    /// What became of every file that clashed, and if the project went on meanwhile. None: nothing is being solved.
    pub fn judge(&self, project: &Project, task: &Id, from: &str) -> Result<Option<Judged>, Problem> {
        let Some(s) = self.solving(task)? else { return Ok(None) };
        let t = self.task(task)?;
        let tree = self.tree(&t);
        let now = self.now(&t)?;
        let left = unsolved(&tree, &s, &now.state.clean)?;
        let mut files = s.files.clone();
        let here = entries(&tree, &now.state.clean, None)?;
        let (theirs, ours) = (entries(&tree, &s.tip_tree, None)?, entries(&tree, &s.task_tree, None)?);
        for f in &mut files {
            let at = here.get(&f.path);
            f.kept = Some(match () {
                () if at.is_none() => Kept::Gone,
                () if at == theirs.get(&f.path) => Kept::Project,
                () if at == ours.get(&f.path) => Kept::Task,
                () => Kept::Both,
            });
        }
        for (path, why) in left {
            match files.iter_mut().find(|f| f.path == path) {
                Some(f) => f.left = Some(why),
                // It didn't clash, and has marks in it all the same.
                None => {
                    files.push(ClashFile { kept: Some(Kept::Both), left: Some(why), ..file(&path, ClashKind::Lines) })
                }
            }
        }
        let mut again = vec![];
        if !s.resent && files.iter().all(|f| f.left.is_none()) {
            let hold = self.hold("project", &project.id)?;
            let tip = self.tip(project, &t, &hold)?;
            if tip.tree != s.tip_tree {
                again = self.clash(project, &t, now.state_of(from)?, &now.state, &tip, &hold)?.files;
            }
        }
        Ok(Some(Judged { files, again }))
    }

    /// Nothing with both versions still in it goes into a commit. For a merge and for a push.
    pub(crate) fn all_solved(&self, t: &Task, tip: &str, now: &str) -> Result<(), Problem> {
        let tree = self.tree(t);
        let mut names: Vec<String> = match self.solving(&t.id)? {
            Some(s) if !s.ready => {
                let text = "Savrion stopped while it put this task and the newest code together. Put it back first.";
                return Err(problem(ProblemKind::MergeConflict, text, None));
            }
            Some(s) => unsolved(&tree, &s, now)?.into_iter().map(|(p, _)| p).collect(),
            None => vec![],
        };
        if names.is_empty() {
            names = crate::marks::unfinished(&tree, tip, now)?;
        }
        match names.is_empty() {
            true => Ok(()),
            false => Err(named(ProblemKind::MergeConflict, "Both versions are still in these files", names)),
        }
    }

    // ---------- for this crate

    fn solving_file(&self, task: &Id) -> PathBuf {
        self.data.join("tasks").join(format!("{task}.solve"))
    }

    pub(crate) fn solving(&self, task: &Id) -> Result<Option<Solving>, Problem> {
        match std::fs::read(self.solving_file(task)) {
            Ok(b) => serde_json::from_slice(&b)
                .map(Some)
                .map_err(|e| other("Savrion's own data of this task is damaged.", e)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(other("Savrion can't read its own data of this task.", e)),
        }
    }

    fn save_solving(&self, task: &Id, s: &Solving) -> Result<(), Problem> {
        let json = serde_json::to_string(s).map_err(|e| other("Savrion can't save the task.", e))?;
        text_file(&self.solving_file(task), &json)
    }

    /// Where the project is now.
    fn tip(&self, p: &Project, t: &Task, hold: &Hold) -> Result<Tip, Problem> {
        self.repair_held(p, hold)?;
        match &p.base {
            Some(base) if !t.info.plain => self.fetch(p, base, hold),
            None if !t.info.plain => Err(problem(ProblemKind::Git, "This project has no branch to merge into.", None)),
            _ => self.look_at_folder(p, &self.settings(Path::new(&p.folder))?, hold),
        }
    }

    /// The newest commit of a branch on GitHub, in the mirror.
    fn there(&self, p: &Project, name: &str, net: &Net, url: &str, branch: &str, hold: &Hold) -> Result<Tip, Problem> {
        crate::branch_name(branch)?;
        let mirror = self.mirror(p);
        let here = format!("refs/savrion/github/{name}");
        self.get(&mirror, net, url, &[format!("+refs/heads/{branch}:{here}")], hold)?;
        let ask = ["rev-parse", &here, &format!("{here}^{{tree}}")];
        let said = self.git.own(&mirror).env("GIT_DIR", &mirror).args(ask).text()?;
        let (commit, tree) = said.split_once('\n').unwrap_or((&said, ""));
        Ok(Tip { commit: commit.trim().into(), tree: tree.trim().into(), common: PathBuf::new(), links: 0 })
    }

    /// Both sides in one tree. In a folder without Git nobody said what the user finished, so there every file that they and
    /// the task changed counts as a clash, also when the lines are apart.
    fn clash(&self, p: &Project, t: &Task, from: &State, now: &State, tip: &Tip, hold: &Hold) -> Result<Fit, Problem> {
        let mut fit = self.fit(t, &Sides { base: &from.clean, tip, task: &now.clean }, None)?;
        if t.info.plain
            && let Err(p) = self.not_changed_by_user(p, &self.tree(t), from, now, &tip.commit, hold)
        {
            if p.kind != ProblemKind::FolderBusy {
                return Err(p);
            }
            for path in p.detail.unwrap_or_default().lines() {
                if !fit.files.iter().any(|f| f.path == path) {
                    fit.files.push(file(path, ClashKind::Lines));
                }
            }
            fit.files.sort_by(|a, b| a.path.cmp(&b.path));
        }
        Ok(fit)
    }

    /// `more`: a folder with objects of another task.
    fn fit(&self, t: &Task, s: &Sides, more: Option<&Path>) -> Result<Fit, Problem> {
        let tree = self.tree(t);
        let git = || also(tree.run(), more);
        let tip = &s.tip.commit;
        let base = tree.commit(s.base, None, "before")?;
        let task = tree.commit(s.task, Some(&base), "after")?;
        let (clean, (merged, places, words)) = if oldmerge::wanted(&tree) {
            let three = Three { base: Some(&base), ours: tip, theirs: &task };
            let m = oldmerge::merge(&tree, &three, &self.merge_rules(t, &tree), true, more)?;
            (m.clean, (m.tree, m.places, m.words))
        } else {
            // The rules for merging come from the user's branch, not from the agent.
            let merge = if t.info.plain { tree.run() } else { self.clean(t).env("GIT_ATTR_SOURCE", tip) };
            let merge = also(merge, more).set("merge.conflictStyle", "diff3");
            // Other line ends alone are no reason for a clash.
            let merge = merge.args(["merge-tree", "--write-tree", "-z", "-X", "ignore-cr-at-eol"]);
            let out = merge.args([&format!("--merge-base={base}"), tip, &task]).run()?;
            if out.code != 0 && out.code != 1 {
                return Err(run::failed(" merge-tree", &out));
            }
            (out.code == 0, read_merge(&out.out))
        };
        let numbers = vec![tip.clone(), task.clone(), base];
        let mut files = files_of(&numbers, &places, &words);

        // What Git mixes by itself and shouldn't, or what can't be in a folder.
        let changed = |a: &str, b: &str| -> Result<HashMap<String, Entry>, Problem> {
            let out = git().args(["diff-tree", "-r", "-z", "--no-renames", "--raw", a, b]).list()?;
            let all = out.chunks_exact(2).filter_map(|c| Entry::new(&c[0], &c[1]));
            Ok(all.map(|e| (e.path.clone(), e)).collect())
        };
        let (there, here) = (changed(s.base, &s.tip.tree)?, changed(s.base, s.task)?);
        let mut put: BTreeMap<String, Option<Place>> = BTreeMap::new();
        let side = |e: Option<&Entry>| e.filter(|e| e.state != 'D').map(|e| (e.new_mode.clone(), e.new.clone()));
        let clashes = !files.is_empty();
        for (path, e) in &there {
            let both = here.get(path).is_some_and(|h| (&h.new, h.state) != (&e.new, e.state));
            let lock = clashes && both && made_again_with(path).is_some();
            if lock {
                files.insert(path.clone(), file(path, ClashKind::Lock));
                // The list of the project, or of the task when the project took it away.
                put.insert(path.clone(), side(Some(e)).or_else(|| side(here.get(path))));
            } else if files.get(path).is_some_and(|f| f.kind == ClashKind::Submodule) {
                put.insert(path.clone(), side(Some(e)));
            }
        }
        if cfg!(any(windows, target_os = "macos")) {
            let twins = twins(&entries(&tree, &merged, more)?, &here);
            for (ours, theirs, place) in twins {
                put.insert(ours.clone(), None);
                put.insert(format!("{ours}~{task}"), Some(place));
                files.insert(ours.clone(), ClashFile { from: Some(theirs), ..file(&ours, ClashKind::Names) });
            }
        }
        for (path, f) in &files {
            if matches!(f.kind, ClashKind::Lines | ClashKind::BothNew)
                && let Some(end) = there.get(path).and_then(|e| line_end(&git, &e.new))
                && let Some((mode, text)) = text_at(&git, &merged, path)
            {
                let one = one_line_end(&text, end);
                if one != text {
                    let id = git().args(["hash-object", "-w", "--stdin", "--no-filters"]).input(one).text()?;
                    put.insert(path.clone(), Some((mode, id)));
                }
            }
        }
        let tree = if put.is_empty() { merged } else { with_these(&t.snaps.join("solve.index"), &git, &merged, &put)? };
        Ok(Fit { tree, clean, files: files.into_values().collect(), numbers })
    }

    /// The commits after `from` that changed these files, with what their makers said about it.
    fn why(&self, t: &Task, from: &str, tip: &Tip, files: &[ClashFile]) -> Vec<ClashCommit> {
        if files.is_empty() || t.info.plain {
            return vec![];
        }
        let tree = self.tree(t);
        let log = tree.look().args(["log", "-n", "5000", "--format=%H %T", &tip.commit]).text().unwrap_or_default();
        let began = log.lines().filter_map(|l| l.split_once(' ')).find(|(_, of)| *of == from).map(|(c, _)| c);
        let range = began.map_or(tip.commit.clone(), |c| format!("{c}..{}", tip.commit));
        let most = if began.is_some() { "20" } else { "3" };
        let show = ["log", "-z", "-n", most, "--no-merges", "--no-show-signature"];
        let names = files.iter().flat_map(|f| f.from.iter().chain([&f.path])).take(100);
        let log = tree.look().env("GIT_LITERAL_PATHSPECS", "1").args(show);
        let Ok(log) = log.args(["--format=%H%n%an%n%cI%n%s%n%b", &range, "--"]).args(names).run() else {
            return vec![];
        };
        let mut commits = vec![];
        for one in String::from_utf8_lossy(&log.out).split('\0').filter(|l| !l.trim().is_empty()) {
            let mut lines = one.splitn(5, '\n');
            let mut next = || lines.next().unwrap_or_default().trim().to_string();
            let (commit, by, at, title, text) = (next(), next(), next(), next(), next());
            let names = ["diff-tree", "-r", "-z", "--no-commit-id", "--name-only", "--root", &commit];
            let mut of = tree.look().args(names).list().unwrap_or_default();
            of.retain(|n| files.iter().any(|f| f.path == *n || f.from.as_ref() == Some(n)));
            commits.push(ClashCommit { commit, by, at, title, text, files: of });
        }
        commits
    }

    /// Both versions of each file, and what it was before, where the agent can read them and Git doesn't count them.
    fn put_sides(&self, t: &Task, s: &Solving) -> Result<(), Problem> {
        let tree = self.tree(t);
        let top = plain_path(&t.copy)?.join(SIDES);
        let base = tree.look().args(["rev-parse", &format!("{}^{{tree}}", s.numbers[2])]).text()?;
        for (name, of) in [("before", &base), ("project", &s.tip_tree), ("task", &s.task_tree)] {
            let all = entries(&tree, of, None)?;
            let names: HashSet<&String> = s.files.iter().flat_map(|f| f.from.iter().chain([&f.path])).collect();
            let there: Vec<(&String, &Place)> =
                all.iter().filter(|(n, (mode, _))| names.contains(n) && mode != "160000").collect();
            blobs(tree.run(), there.iter().map(|(_, (_, id))| id.as_str()), |n, blob| {
                let path = top.join(name).join(there[n].0);
                std::fs::create_dir_all(path.parent().unwrap_or(&path))?;
                let mut to = std::fs::File::create(&path)?;
                blob.map_or(Ok(0), |b| std::io::copy(b, &mut to)).map(drop)
            })?;
        }
        Ok(())
    }
}

fn not_pushed() -> Problem {
    problem(ProblemKind::Other, "This task has no branch on GitHub yet.", None)
}

fn file(path: &str, kind: ClashKind) -> ClashFile {
    ClashFile { path: path.into(), kind, from: None, kept: None, said: None, left: None }
}

pub(crate) fn also<'a>(run: Run<'a>, more: Option<&Path>) -> Run<'a> {
    match more {
        Some(m) => run.env("GIT_ALTERNATE_OBJECT_DIRECTORIES", m),
        None => run,
    }
}

/// What Git says about some paths: the kind of clash.
pub(crate) type Words = (Vec<String>, String);
/// The sides that a name has: 1 is before, 2 the project, 3 the task.
pub(crate) type Places = BTreeMap<String, HashMap<char, Place>>;

/// `merge-tree --write-tree -z`: the tree, the sides of each file that clashes, and the words.
fn read_merge(out: &[u8]) -> (String, Places, Vec<Words>) {
    let text = String::from_utf8_lossy(out);
    let mut parts = text.split('\0');
    let tree = parts.next().unwrap_or_default().trim().to_string();
    let mut places = Places::new();
    for line in parts.by_ref().take_while(|l| !l.is_empty()) {
        let Some((info, path)) = line.split_once('\t') else { continue };
        let mut info = info.split(' ');
        let (mode, id, n) = (info.next(), info.next(), info.next().and_then(|n| n.chars().next()));
        if let (Some(mode), Some(id), Some(n)) = (mode, id, n) {
            places.entry(path.into()).or_default().insert(n, (mode.into(), id.into()));
        }
    }
    let mut words = vec![];
    while let Some(n) = parts.next().and_then(|n| n.trim().parse::<usize>().ok()) {
        let paths: Vec<String> = parts.by_ref().take(n).map(String::from).collect();
        let kind = parts.next().unwrap_or_default().to_string();
        let _ = parts.next();
        words.push((paths, kind));
    }
    (tree, places, words)
}

fn files_of(numbers: &[String], places: &Places, words: &[Words]) -> BTreeMap<String, ClashFile> {
    // For a file in the place of a folder, Git makes up a name with the number of the commit behind it.
    let real = |n: &str| {
        let cut = |c: &String| n.strip_suffix(c.as_str())?.strip_suffix('~');
        numbers.iter().find_map(cut).unwrap_or(n).to_string()
    };
    let mut files = BTreeMap::new();
    for (path, sides) in places {
        let has = |n: char| sides.contains_key(&n);
        let name = real(path);
        let of = |kind: &str| words.iter().find(|w| w.1.contains(kind) && w.0.iter().any(|p| real(p) == name));
        let renamed = of("(rename/").filter(|w| w.0.len() > 1);
        // The old name of a file that both gave another one.
        if has('1') && !has('2') && !has('3') {
            continue;
        }
        let kind = match () {
            () if sides.values().any(|(mode, _)| mode == "160000") => ClashKind::Submodule,
            () if made_again_with(&name).is_some() => ClashKind::Lock,
            () if of("(binary)").is_some() => ClashKind::Binary,
            () if has('1') && !has('3') => ClashKind::GoneHere,
            () if has('1') && !has('2') => ClashKind::GoneThere,
            () if has('1') => ClashKind::Lines,
            () if has('2') && has('3') => ClashKind::BothNew,
            () => ClashKind::Names,
        };
        let from = renamed.and_then(|w| match w.1.contains("rename/rename") {
            true => w.0.first().map(|p| real(p)).filter(|p| *p != name),
            false => w.0.iter().map(|p| real(p)).find(|p| *p != name),
        });
        files.insert(name.clone(), ClashFile { from, ..file(&name, kind) });
    }
    files
}

/// Two names that differ only in capitals are one file on this computer, and then one of them would be gone. The name that
/// the task has, the other one, and the file.
fn twins(all: &HashMap<String, Place>, here: &HashMap<String, Entry>) -> Vec<(String, String, Place)> {
    let mut names: Vec<&String> = all.keys().collect();
    names.sort();
    let (mut seen, mut found): (HashMap<String, &String>, Vec<_>) = (HashMap::new(), vec![]);
    for name in names {
        if let Some(first) = seen.insert(lower(name), name) {
            let (ours, theirs) = if here.contains_key(name) { (name, first) } else { (first, name) };
            found.push((ours.clone(), theirs.clone(), all[ours].clone()));
        }
    }
    found
}

/// The same tree with these files in it. None: without it.
pub(crate) fn with_these<'a>(
    list: &Path,
    git: &dyn Fn() -> Run<'a>,
    tree: &str,
    put: &BTreeMap<String, Option<Place>>,
) -> Result<String, Problem> {
    let _ = std::fs::remove_file(list);
    let index = || git().env("GIT_INDEX_FILE", list);
    index().args(["read-tree", tree]).ok()?;
    let none = "0".repeat(tree.len());
    let mut lines: Vec<String> = put
        .iter()
        .map(|(path, to)| match to {
            None => format!("0 {none}\t{path}"),
            Some((mode, id)) => format!("{mode} {id}\t{path}"),
        })
        .collect();
    lines.sort_by_key(|l| !l.starts_with("0 "));
    index().args(["update-index", "--add", "--replace", "-z", "--index-info"]).names(&lines).ok()?;
    let tree = index().args(["write-tree"]).text();
    let _ = std::fs::remove_file(list);
    tree
}

/// Every file in a tree, with its kind and number.
pub(crate) fn entries(tree: &Tree, of: &str, more: Option<&Path>) -> Result<HashMap<String, Place>, Problem> {
    let one = |l: String| {
        let (info, path) = l.split_once('\t')?;
        let mut info = info.split(' ');
        Some((path.to_string(), (info.next()?.to_string(), info.nth(1)?.to_string())))
    };
    Ok(also(tree.look(), more).args(["ls-tree", "-r", "-z", of]).list()?.into_iter().filter_map(one).collect())
}

pub(crate) fn place_at<'a>(git: &dyn Fn() -> Run<'a>, tree: &str, path: &str) -> Option<Place> {
    let ask = ["ls-tree", "-z", tree, "--", path];
    let line = git().env("GIT_LITERAL_PATHSPECS", "1").args(ask).list().ok()?.into_iter().next()?;
    let mut info = line.split_once('\t')?.0.split(' ');
    Some((info.next()?.to_string(), info.nth(1)?.to_string()))
}

fn text_at<'a>(git: &dyn Fn() -> Run<'a>, tree: &str, path: &str) -> Option<(String, Vec<u8>)> {
    let (mode, id) = place_at(git, tree, path)?;
    Some((mode, git().args(["cat-file", "blob", &id]).ok().ok()?))
}

/// The line end of the whole file. None: it has both, or none at all.
fn line_end<'a>(git: &dyn Fn() -> Run<'a>, id: &str) -> Option<&'static [u8]> {
    let text = git().args(["cat-file", "blob", id]).ok().ok()?;
    let lines = text.iter().filter(|b| **b == b'\n').count();
    let windows = text.windows(2).filter(|w| w == b"\r\n").count();
    match (lines, windows) {
        (0, _) => None,
        (_, 0) => Some(b"\n"),
        (a, b) if a == b => Some(b"\r\n"),
        _ => None,
    }
}

fn one_line_end(text: &[u8], end: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len());
    for line in text.split_inclusive(|b| *b == b'\n') {
        match line.strip_suffix(b"\n") {
            Some(l) => {
                out.extend(l.strip_suffix(b"\r").unwrap_or(l));
                out.extend(end);
            }
            None => out.extend(line),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_kind_of_line_end() {
        assert_eq!(one_line_end(b"a\r\nb\nc", b"\r\n"), b"a\r\nb\r\nc");
        assert_eq!(one_line_end(b"a\r\nb\n", b"\n"), b"a\nb\n");
    }

    #[test]
    fn lists_of_package_managers() {
        assert_eq!(made_again_with("web/package-lock.json"), Some("npm install --package-lock-only"));
        assert!(made_again_with("Cargo.lock").is_some() && made_again_with("src/clock.ts").is_none());
    }
}
