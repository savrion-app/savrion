//! Brings the work of a task into the user's own folder, all of it or nothing. The only file that writes there.
//!
//! First come all checks, which only read. Then the journal is saved: what we're going to do, with the bytes of every file
//! that changes. Then the files change, and last the branch. The journal goes when that's done. An engine that finds a
//! journal at its start puts every file back, unless the branch already moved: then everything was done.

use crate::planted::{self, Planted};
use crate::run::{Hold, Run, both};
use crate::scan::Mode;
use crate::tree::{Entry, Tree, point, within};
use crate::{
    FOLDER, Git, Merged, Repaired, Settings, State, Task, Tip, between, file_name, other, plain_path, problem, run,
    sys, text_file,
};
use protocol::{Id, Lines, Problem, ProblemKind, Project};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, BufWriter, Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

const MERGE: &str = "refs/savrion/merge";
const CASE: bool = !cfg!(any(windows, target_os = "macos"));

struct Plan {
    /// The user's last commit, or for a folder without Git our commit of how it is now.
    tip: String,
    /// What it will look like.
    tree: String,
    files: Vec<Entry>,
    /// The user has this branch open, so their files change too.
    here: bool,
}

/// What the last merge of a task was going to be.
#[derive(Serialize, Deserialize)]
pub(crate) struct Goal {
    #[serde(flatten)]
    pub merged: Merged,
    /// What the copy was then. Not there in a merge of an older version.
    #[serde(default)]
    pub seen: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct Journal {
    /// None: a folder without Git.
    branch: Option<String>,
    tip: String,
    commit: String,
    files: Vec<Saved>,
    /// Folders that didn't exist yet.
    made: Vec<String>,
}

#[derive(Serialize, Deserialize)]
struct Saved {
    path: String,
    /// None: there was no such file. Otherwise that many bytes follow after the journal itself, in this order.
    size: Option<u64>,
    time: Option<SystemTime>,
    /// The number of what Git or we write there.
    new: Option<String>,
    /// It had the mark of a program, on a Mac and Linux. A journal of an older Savrion doesn't say it.
    #[serde(default)]
    program: bool,
}

impl Git {
    /// Looks if [`Git::merge`] would work right now. Changes nothing in the user's folder. Call it before every merge:
    /// [`Git::repair`] then no longer speaks of an earlier one.
    ///
    /// `seen` comes from [`Git::files`]. When a file changed since then, for example by a program that the agent left
    /// running, the answer is no.
    pub fn can_merge(&self, project: &Project, task: &Id, from: &str, seen: &str) -> Result<(), Problem> {
        let t = self.task(task)?;
        let hold = self.hold("project", &project.id)?;
        match fs::remove_file(self.goal(task)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(other("Savrion can't use its own folder.", e)),
            _ => {}
        }
        let settings = self.settings(Path::new(&project.folder))?;
        let plan = self.plan(project, &t, from, seen, &hold, &settings)?;
        if t.info.plain {
            self.open_all(&self.folder_tree(project, &settings, &hold)?, &plan).map(drop)
        } else {
            who(&settings).map(drop)
        }
    }

    /// One commit on the base branch of the user's folder, with their name and address. For a folder without Git: the
    /// changed files, byte for byte. All or nothing.
    pub fn merge(
        &self,
        project: &Project,
        task: &Id,
        from: &str,
        seen: &str,
        message: &str,
    ) -> Result<Merged, Problem> {
        let t = self.task(task)?;
        let hold = self.hold("project", &project.id)?;
        let settings = self.settings(Path::new(&project.folder))?;
        let plan = self.plan(project, &t, from, seen, &hold, &settings)?;
        let tree = self.tree(&t);
        let mut lines = Lines::default();
        for c in tree.changes(&plan.tip, &plan.tree)? {
            lines.files += 1;
            lines.added += c.added;
            lines.removed += c.removed;
        }
        let save = tree.run().args(["commit-tree", &plan.tree, "-p", &plan.tip, "-F", "-"]);
        // Saved before anything changes, so that `repair` can tell what became of it.
        let save_goal = |commit: String, into: String| {
            let goal = Goal { merged: Merged { commit, into, lines }, seen: Some(seen.into()) };
            let json = serde_json::to_string(&goal).map_err(|e| other("Savrion can't save the merge.", e))?;
            text_file(&self.goal(task), &json).map(|()| goal.merged)
        };
        let merged = match &project.base {
            Some(base) if !t.info.plain => {
                let save = who(&settings)?.into_iter().fold(save, |r, (name, value)| r.env(name, value));
                let commit = save.input(message).text()?;
                point(&tree.dir, MERGE, &commit)?;
                let goal = save_goal(commit, base.clone())?;
                self.commit_in_repository(project, base, &tree, &plan, &goal.commit, &hold)?;
                goal
            }
            _ => {
                let commit = save.input(format!("merge\n\n{message}")).text()?;
                point(&tree.dir, MERGE, &commit)?;
                let name = Path::new(&project.folder).file_name();
                let into = name.map_or(project.folder.clone(), |n| n.to_string_lossy().into_owned());
                let goal = save_goal(commit, into)?;
                self.write_in_folder(project, &tree, &plan, &goal.commit, &hold, &settings)?;
                goal
            }
        };
        Ok(merged)
    }

    /// After a crash: puts back a merge that was half done, and says what became of the last merge of this task. Call it
    /// when the engine starts, for every task that was merging. Every other function that needs the project also puts
    /// back, and the answer stays the same.
    ///
    /// A file that the user changed after the crash is left alone. Then this gives a Problem that names it, once.
    pub fn repair(&self, project: &Project, task: &Id) -> Result<Repaired, Problem> {
        file_name(task)?;
        let hold = self.hold("project", &project.id)?;
        self.repair_held(project, &hold)?;
        let Ok(goal) = fs::read(self.goal(task)) else {
            return Ok(Repaired::PutBack);
        };
        let goal: Merged =
            serde_json::from_slice(&goal).map_err(|e| other("Savrion's own data of this task is damaged.", e))?;
        // The journal can't say it: that goes when a merge is done, and a branch that isn't open needs none.
        let plain = self.info(task)?.map_or(project.base.is_none(), |i| i.plain);
        let (git, branch) = match &project.base {
            Some(base) if !plain => {
                (self.git.user(&plain_path(Path::new(&project.folder))?), format!("refs/heads/{base}"))
            }
            _ => {
                let mirror = self.mirror(project);
                (self.git.own(&mirror).env("GIT_DIR", &mirror), FOLDER.to_string())
            }
        };
        let there = git.args(["merge-base", "--is-ancestor", &goal.commit, &branch]).hold(&hold).run()?;
        Ok(if there.code == 0 { Repaired::Finished(goal) } else { Repaired::PutBack })
    }

    pub(crate) fn last_goal(&self, task: &Id) -> Option<Goal> {
        serde_json::from_slice(&fs::read(self.goal(task)).ok()?).ok()
    }

    fn goal(&self, task: &Id) -> PathBuf {
        self.data.join("tasks").join(format!("{task}.merge"))
    }

    // ---------- checks

    fn plan(
        &self,
        p: &Project,
        t: &Task,
        from: &str,
        seen: &str,
        hold: &Hold,
        settings: &Settings,
    ) -> Result<Plan, Problem> {
        self.repair_held(p, hold)?;
        let tree = self.tree(t);
        // From here on only this state counts, whatever happens in the copy meanwhile.
        let (now, tip) = both(
            || self.now(t),
            || match (&p.base, t.info.plain) {
                (_, true) => self.look_at_folder(p, settings, hold),
                (Some(base), false) => self.fetch(p, base, hold),
                (None, false) => Err(problem(ProblemKind::Git, "This project has no branch to merge into.", None)),
            },
        )?;
        if now.state.clean == seen {
            // What is merged can be found again, also when the copy is cleaned up later.
            self.save_now(t, &now)?;
        }
        let (from, now) = (now.state_of(from)?, &now.state);
        if now.clean != seen {
            return Err(not_seen(&tree, seen, &now.clean));
        }
        if now.clean == from.clean {
            return Err(other("This task changed nothing, so there is nothing to merge.", ""));
        }
        let Tip { commit: tip, tree: theirs, .. } = tip;
        if t.info.plain {
            self.not_changed_by_user(p, &tree, from, now, &tip, hold)?;
        }

        // Nearly always nothing happened in the project since the task began.
        let merged = if theirs == from.clean { now.clean.clone() } else { self.mix(t, &tree, from, now, &tip)? };
        self.all_solved(t, &tip, &merged)?;
        let mut files = tree.between(&tip, &merged)?;
        // New files first. Putting back starts with taking those away, or `a.txt` would take `A.txt` along.
        files.sort_by_key(|e| e.state != 'A');
        if files.is_empty() {
            return Err(other("Everything this task changed is already there.", ""));
        }
        let special = |m: &str| Mode::of(m) != Mode::File;
        let cant = files.iter().filter(|e| special(&e.old_mode) || special(&e.new_mode) || e.path.contains('\u{fffd}'));
        let cant: Vec<String> = cant.map(|e| e.path.clone()).collect();
        if !cant.is_empty() {
            return Err(named(
                ProblemKind::Git,
                "Savrion can't merge links or repositories inside a project yet",
                cant,
            ));
        }
        same_names(&tree, &merged, &files)?;

        let mut plan = Plan { tip, tree: merged, files, here: true };
        let top = plain_path(Path::new(&p.folder))?;
        if let (Some(base), false) = (&p.base, t.info.plain) {
            // Only questions, so all at once.
            let ((), (here, unsaved)) = both(
                || self.no_filters(t, &plan, settings),
                || both(|| self.branch_is_free(&top, base), || Ok(self.no_unsaved_work(&top, &plan.files))),
            )?;
            plan.here = here;
            if plan.here {
                unsaved?;
                self.no_planted(&top, &plan.files, None, hold)?;
                places_are_free(&top, &plan.files)?;
                not_open(&top, &plan.files)?;
            }
        } else {
            places_are_free(&top, &plan.files)?;
        }
        Ok(plan)
    }

    /// The work of the task together with what happened in the project since it began, as a tree.
    pub(crate) fn mix(
        &self,
        t: &Task,
        tree: &Tree,
        from: &State,
        now: &State,
        tip: &String,
    ) -> Result<String, Problem> {
        let base = tree.commit(&from.clean, None, "before")?;
        let theirs = tree.commit(&now.clean, Some(&base), "after")?;
        // The rules for merging come from the user's branch, not from the agent.
        let merge = if t.info.plain { tree.run() } else { self.clean(t).env("GIT_ATTR_SOURCE", tip) };
        let merge = merge.args(["merge-tree", "--write-tree", "-z", "--name-only", "--no-messages"]);
        let out = merge.args([&format!("--merge-base={base}"), tip, &theirs]).run()?;
        if out.code != 0 && out.code != 1 {
            return Err(run::failed(" merge-tree", &out));
        }
        let mut names = run::split(&out.out).into_iter();
        let merged = names.next().unwrap_or_default();
        if out.code == 1 {
            // For a file in the place of a folder, Git makes up a name with the number of the commit behind it.
            let real = |n: String| {
                [tip, &theirs]
                    .iter()
                    .find_map(|c| Some(n.strip_suffix(*c)?.strip_suffix('~')?.to_string()))
                    .unwrap_or(n)
            };
            return Err(conflict(names.map(real).collect::<HashSet<_>>().into_iter().collect()));
        }
        Ok(merged)
    }

    /// In a folder without Git there are no commits that say what the user finished. So a file that the user changed since
    /// the task began isn't mixed with what the task made of it. Files that another task changed are.
    pub(crate) fn not_changed_by_user(
        &self,
        p: &Project,
        tree: &Tree,
        from: &State,
        now: &State,
        tip: &str,
        hold: &Hold,
    ) -> Result<(), Problem> {
        let ours = tree.between(&from.clean, &now.clean)?;
        let theirs = tree.between(&from.clean, tip)?;
        let mirror = self.mirror(p);
        let mut busy = Vec::new();
        for t in &theirs {
            let same = ours.iter().find(|o| same_name(&o.path, &t.path));
            if same.is_none_or(|o| (&o.new, &o.path) == (&t.new, &t.path)) {
                continue;
            }
            let last = ["log", "-1", "--format=%s", tip, "--", &t.path];
            let log = self.git.own(&mirror).env("GIT_DIR", &mirror).env("GIT_LITERAL_PATHSPECS", "1").hold(hold);
            if log.args(last).text()? != "merge" {
                busy.push(t.path.clone());
            }
        }
        if busy.is_empty() {
            return Ok(());
        }
        Err(named(ProblemKind::FolderBusy, "You changed the same files while the task was running", busy))
    }

    /// If the user has the branch open here. An error when Git is in the middle of something, or another folder has it.
    fn branch_is_free(&self, top: &Path, base: &str) -> Result<bool, Problem> {
        let ask = ["rev-parse", "--path-format=absolute", "--git-dir"];
        let dot = PathBuf::from(self.git.user(top).args(ask).text()?);
        let branch = format!("refs/heads/{base}");
        let head = self.git.user(top).args(["symbolic-ref", "-q", "HEAD"]).run()?;
        if String::from_utf8_lossy(&head.out).trim() != branch {
            let list = self.git.user(top).args(["worktree", "list", "--porcelain", "-z"]).list()?;
            if list.iter().any(|l| l.strip_prefix("branch ") == Some(&branch)) {
                let text = format!("The branch {base} is open in another folder, so Savrion can't change it here.");
                return Err(problem(ProblemKind::FolderBusy, &text, None));
            }
            return Ok(false);
        }
        let busy = ["MERGE_HEAD", "CHERRY_PICK_HEAD", "REVERT_HEAD", "rebase-merge", "rebase-apply", "index.lock"];
        if let Some(b) = busy.iter().find(|b| dot.join(b).exists()) {
            let text = "Git is in the middle of something in your folder. Finish that first, then merge again.";
            return Err(problem(ProblemKind::FolderBusy, text, Some(dot.join(b).display().to_string())));
        }
        Ok(true)
    }

    fn no_unsaved_work(&self, top: &Path, files: &[Entry]) -> Result<(), Problem> {
        let status =
            ["status", "--porcelain=v1", "-z", "--no-renames", "--untracked-files=no", "--ignore-submodules=all"];
        let hidden = || self.git.user(top).args(["ls-files", "-v", "-z"]).list();
        let (changed, hidden) = both(|| self.git.user(top).args(status).list(), hidden)?;
        let changed: HashSet<String> = changed.iter().filter_map(|l| l.get(3..)).map(lower).collect();
        // Files that Git was told not to look at. A small letter, or an S, in front of the name.
        let hidden = hidden.iter().filter(|l| l.starts_with(|c: char| c.is_ascii_lowercase() || c == 'S'));
        let hidden: HashSet<String> = hidden.filter_map(|l| l.get(2..)).map(lower).collect();
        let hit = |e: &&Entry| changed.contains(&lower(&e.path)) || hidden.contains(&lower(&e.path));
        let hit: Vec<String> = files.iter().filter(hit).map(|e| e.path.clone()).collect();
        if hit.is_empty() {
            return Ok(());
        }
        Err(named(ProblemKind::FolderBusy, "You have changes you didn't commit yet in the same files", hit))
    }

    /// Files that the project keeps in another form, such as with Git LFS. Without their program we would store the wrong
    /// bytes, and that program is never run on files of an agent.
    fn no_filters(&self, t: &Task, plan: &Plan, settings: &Settings) -> Result<(), Problem> {
        let ask = self.clean(t).env("GIT_ATTR_SOURCE", &plan.tree).args(["check-attr", "-z", "--stdin", "filter"]);
        let out = ask.names(plan.files.iter().filter(|e| e.state != 'D').map(|e| &e.path)).list()?;
        let has = |name: &str| settings.keys().any(|k| k.starts_with(&format!("filter.{name}.")));
        let cant: Vec<String> = out.chunks_exact(3).filter(|c| has(&c[2])).map(|c| c[0].clone()).collect();
        if cant.is_empty() {
            return Ok(());
        }
        Err(named(ProblemKind::Git, "Savrion can't merge files of Git LFS or another filter yet", cant))
    }

    /// Files that a filter of the repository's own settings would have to write in the user's folder. We don't start that
    /// one, so nothing is written then. Looks at the rules of the commit, at those in the folder, and at those outside both.
    pub(crate) fn no_planted(
        &self,
        top: &Path,
        files: &[Entry],
        commit: Option<&str>,
        hold: &Hold,
    ) -> Result<Planted, Problem> {
        let found = self.git.planted(top)?;
        let names: Vec<&String> = files.iter().filter(|e| e.state != 'D').map(|e| &e.path).collect();
        if found.filters.is_empty() || names.is_empty() {
            return Ok(found);
        }
        let ask = || self.git.user(top).hold(hold).args(["check-attr", "-z", "--stdin", "filter"]).names(&names);
        let new = commit.map(|c| ask().env("GIT_ATTR_SOURCE", c).list()).transpose()?;
        for said in [new.unwrap_or_default(), ask().list()?] {
            let hit: Vec<&[String]> = said.chunks_exact(3).filter(|c| found.filters.contains(&c[2])).collect();
            if let Some(first) = hit.first() {
                let files: Vec<String> = hit.iter().filter(|c| c[2] == first[2]).map(|c| c[0].clone()).collect();
                return Err(planted::stopped(&first[2], &files));
            }
        }
        Ok(found)
    }

    /// The same for a commit that goes to GitHub.
    pub(crate) fn no_filters_in(
        &self,
        t: &Task,
        tip: &str,
        tree: &str,
        files: Vec<Entry>,
        settings: &Settings,
    ) -> Result<(), Problem> {
        let plan = Plan { tip: tip.into(), tree: tree.into(), files, here: false };
        self.no_filters(t, &plan, settings)
    }

    // ---------- the merge itself

    /// Moves the branch that is open in the user's folder on to this commit, with the files. For what came from GitHub: the
    /// checks of a merge, without those that are about a task. Gives how many files changed.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn bring_in(
        &self,
        p: &Project,
        branch: &str,
        tree: &Tree,
        tip: &str,
        merged: &str,
        commit: &str,
        hold: &Hold,
    ) -> Result<usize, Problem> {
        let mut files = tree.between(tip, merged)?;
        files.sort_by_key(|e| e.state != 'A');
        let special = |m: &str| Mode::of(m) != Mode::File;
        let cant = files.iter().filter(|e| special(&e.old_mode) || special(&e.new_mode) || e.path.contains('\u{fffd}'));
        let cant: Vec<String> = cant.map(|e| e.path.clone()).collect();
        if !cant.is_empty() {
            let text =
                "Links or repositories inside this one changed, and Savrion can't change those yet. Use Git itself";
            return Err(named(ProblemKind::Git, text, cant));
        }
        same_names(tree, merged, &files)?;
        let top = plain_path(Path::new(&p.folder))?;
        if !self.branch_is_free(&top, branch)? {
            return Err(problem(ProblemKind::FolderBusy, "You opened another branch just now. Try again.", None));
        }
        self.no_unsaved_work(&top, &files)?;
        places_are_free(&top, &files)?;
        not_open(&top, &files)?;
        let plan = Plan { tip: tip.into(), tree: merged.into(), files, here: true };
        point(&tree.dir, MERGE, commit)?;
        self.commit_in_repository(p, branch, tree, &plan, commit, hold)?;
        Ok(plan.files.len())
    }

    fn commit_in_repository(
        &self,
        p: &Project,
        base: &str,
        tree: &Tree,
        plan: &Plan,
        commit: &str,
        hold: &Hold,
    ) -> Result<(), Problem> {
        let top = plain_path(Path::new(&p.folder))?;
        let git = || self.git.user(&top).env("GIT_REFLOG_ACTION", "Savrion").hold(hold);
        // Adds objects that nothing points to yet.
        between(git(), &tree.dir, &[], MERGE).ok()?;
        let branch = format!("refs/heads/{base}");
        if !plan.here {
            // One step that works or doesn't, and only when the branch is still where we think it is.
            return git().args(["update-ref", "-m", "Savrion: merge", &branch, commit, &plan.tip]).ok().map(drop);
        }
        self.no_planted(&top, &plan.files, Some(commit), hold)?;
        let mut files = Vec::new();
        for e in &plan.files {
            files.push(match e.state {
                'A' => None,
                _ => Some(File::open(top.join(&e.path)).map_err(|x| cant_read(&e.path, &x))?),
            });
        }
        self.write_journal(p, &top, Some(base), plan, commit, &mut files)?;
        drop(files);
        // Reserve HEAD and its branch before checkout reads the index. A concurrent commit must either
        // finish first or wait until checkout has written the index and the branch has moved.
        let mut started = false;
        let moved = git().advance(&plan.tip, commit, || {
            let head = git().args(["symbolic-ref", "-q", "HEAD"]).run()?;
            if head.code != 0 || text(&head.out) != branch {
                return Err(problem(ProblemKind::FolderBusy, "You opened another branch just now. Try again.", None));
            }
            let busy = |out: run::Out| {
                let text = "Git couldn't update these files. Check your changes and try merging again.";
                problem(ProblemKind::FolderBusy, text, Some(out.err))
            };
            let refresh = git().args(["update-index", "-q", "--refresh"]).run()?;
            if refresh.code != 0 {
                return Err(busy(refresh));
            }
            let found = self.no_planted(&top, &plan.files, Some(commit), hold)?;
            // Once more, right before Git writes.
            room_is_free(&top, &plan.files)?;
            started = true;
            let out = git().knowing(found).args(["read-tree", "-m", "-u", &plan.tip, commit]).run()?;
            if out.code != 0 {
                // These refusals come before Git updates any files.
                started = !(out.err.contains("would be overwritten")
                    || out.err.contains("would be removed")
                    || out.err.contains("not uptodate")
                    || out.err.contains("index.lock"));
                return Err(busy(out));
            }
            Ok(())
        });
        if !started {
            // A refused reservation changed no files. The index and any lock belong to the user.
            patient(|| fs::remove_file(self.journal(p))).map_err(|e| other("Savrion can't remove the backup.", e))?;
            return moved;
        }
        if self.finish(p, hold, true)? { Ok(()) } else { moved }
    }

    fn write_in_folder(
        &self,
        p: &Project,
        from: &Tree,
        plan: &Plan,
        commit: &str,
        hold: &Hold,
        settings: &Settings,
    ) -> Result<(), Problem> {
        let tree = self.folder_tree(p, settings, hold)?;
        between(tree.run(), &from.dir, &[], MERGE).ok()?;
        // From here until the end no other program can write in these files.
        let mut files = self.open_all(&tree, plan)?;
        self.write_journal(p, &tree.top, None, plan, commit, &mut files)?;
        let mut at = String::new();
        let wrote = self.write_files(&tree, plan, &mut files, &mut at);
        let moved = match &wrote {
            Ok(()) => tree.run().args(["update-ref", FOLDER, commit, &plan.tip]).ok().map(drop),
            Err(_) => Ok(()),
        };
        drop(files);
        self.finish(p, hold, true)?;
        match wrote {
            Ok(()) => moved,
            Err(e) => {
                let detail = Some(format!("{at}: {e}"));
                let text = format!("{at} can't be written, so nothing was changed. Is it open in another program?");
                Err(problem(ProblemKind::FolderBusy, &text, detail))
            }
        }
    }

    fn write_files(&self, tree: &Tree, plan: &Plan, files: &mut [Option<File>], at: &mut String) -> io::Result<()> {
        // Deleting comes first, because a new file can have the same name in other capitals.
        for e in plan.files.iter().filter(|e| e.state == 'D') {
            at.clone_from(&e.path);
            fs::remove_file(tree.top.join(&e.path))?;
            remove_empty(&tree.top, &e.path);
        }
        let new: Vec<(usize, &Entry)> = plan.files.iter().enumerate().filter(|(_, e)| e.state != 'D').collect();
        blobs(tree.run(), new.iter().map(|(_, e)| e.new.as_str()), |n, blob| {
            let (i, e) = new[n];
            at.clone_from(&e.path);
            let path = tree.top.join(&e.path);
            let file = match &mut files[i] {
                Some(f) => f,
                none => {
                    fs::create_dir_all(path.parent().unwrap_or(&path))?;
                    none.insert(File::create_new(&path)?)
                }
            };
            file.set_len(0)?;
            file.rewind()?;
            io::copy(&mut blob.ok_or(io::ErrorKind::NotFound)?, file)?;
            if e.new_mode != e.old_mode {
                sys::set_program(file, e.new_mode == "100755")?;
            }
            file.sync_all()
        })
        .map_err(|p| io::Error::other(p.detail.unwrap_or(p.text)))
    }

    /// Opens every file that will change so that no other program can write in it, and sees that it's still what we think.
    fn open_all(&self, tree: &Tree, plan: &Plan) -> Result<Vec<Option<File>>, Problem> {
        let (mut files, mut held, mut why) = (Vec::new(), Vec::new(), String::new());
        for e in &plan.files {
            let open = || patient(|| sys::open_alone(&tree.top.join(&e.path)));
            match if e.state == 'A' { Ok(None) } else { open().map(Some) } {
                Ok(f) => files.push(f),
                Err(x) => {
                    held.push(e.path.clone());
                    why = x.to_string();
                }
            }
        }
        if !held.is_empty() {
            return Err(open_elsewhere(held, &why));
        }
        let old: Vec<&Entry> = plan.files.iter().filter(|e| e.state != 'A').collect();
        let names: String = old.iter().map(|e| format!("{}\n", e.path)).collect();
        let hash = tree.run().args(["hash-object", "--no-filters", "--stdin-paths"]).input(names).text()?;
        let hash: Vec<&str> = hash.lines().collect();
        let differs = old.iter().enumerate().filter(|(i, e)| hash.get(*i) != Some(&e.old.as_str()));
        let differs: Vec<String> = differs.map(|(_, e)| e.path.clone()).collect();
        if !differs.is_empty() {
            return Err(named(ProblemKind::FolderBusy, "You changed the same files just now", differs));
        }
        Ok(files)
    }

    // ---------- the journal

    fn journal(&self, p: &Project) -> PathBuf {
        self.data.join("journal").join(&p.id)
    }

    /// On disk for real before the first file of the user changes.
    fn write_journal(
        &self,
        p: &Project,
        top: &Path,
        branch: Option<&str>,
        plan: &Plan,
        commit: &str,
        old: &mut [Option<File>],
    ) -> Result<(), Problem> {
        let failed = |e: io::Error| other("Savrion can't save a backup of your files, so nothing was changed.", e);
        let mut files = Vec::new();
        let mut made = Vec::new();
        for (e, f) in plan.files.iter().zip(old.iter()) {
            let meta = f.as_ref().map(File::metadata).transpose().map_err(failed)?;
            let new = (e.state != 'D').then(|| e.new.clone());
            let time = meta.as_ref().and_then(|m| m.modified().ok());
            let program = meta.as_ref().is_some_and(sys::is_program);
            files.push(Saved { path: e.path.clone(), size: meta.map(|m| m.len()), time, new, program });
            for (i, _) in e.path.match_indices('/') {
                let folder = &e.path[..i];
                if !made.iter().any(|m| m == folder) && !top.join(folder).is_dir() {
                    made.push(folder.to_string());
                }
            }
        }
        let sizes: Vec<u64> = files.iter().filter_map(|f| f.size).collect();
        let j = Journal { branch: branch.map(String::from), tip: plan.tip.clone(), commit: commit.into(), files, made };
        let (path, new) = (self.journal(p), self.journal(p).with_extension("new"));
        let write = || {
            let mut out = BufWriter::new(File::create(&new)?);
            serde_json::to_writer(&mut out, &j)?;
            out.write_all(b"\n")?;
            for (f, size) in old.iter_mut().flatten().zip(sizes) {
                if io::copy(&mut f.take(size), &mut out)? != size {
                    return Err(io::Error::other("a file changed just now"));
                }
            }
            out.into_inner()?.sync_all()?;
            computer::rename(&new, &path)
        };
        write().map_err(failed)
    }

    pub(crate) fn repair_held(&self, p: &Project, hold: &Hold) -> Result<(), Problem> {
        self.finish(p, hold, false).map(drop)
    }

    /// Takes the journal away if the merge is done, or else puts everything back. `alive`: the merge ended by itself just
    /// now. Then Git left no locks behind, and a lock that's there is of the user. True: the merge is done.
    fn finish(&self, p: &Project, hold: &Hold, alive: bool) -> Result<bool, Problem> {
        let path = self.journal(p);
        let failed = |e: io::Error| other("Savrion can't read the backup of a merge.", e);
        let file = match File::open(&path) {
            Ok(file) => file,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
            Err(e) => return Err(failed(e)),
        };
        let began = file.metadata().and_then(|m| m.modified()).map_err(failed)?;
        let mut saved = BufReader::new(file);
        let mut line = Vec::new();
        saved.read_until(b'\n', &mut line).map_err(failed)?;
        let j: Journal = serde_json::from_slice(&line).map_err(|e| failed(e.into()))?;
        let top = plain_path(Path::new(&p.folder))?;
        if !top.is_dir() {
            return Err(crate::gone("The folder of this project is gone, and a merge in it isn't finished.", &top));
        }
        let mirror = self.mirror(p);
        let git = || match j.branch {
            Some(_) => self.git.user(&top).hold(hold),
            None => self.git.own(&top).env("GIT_DIR", &mirror).env("GIT_WORK_TREE", &top).hold(hold),
        };
        let branch = j.branch.as_ref().map_or(FOLDER.to_string(), |b| format!("refs/heads/{b}"));
        let there = git().args(["merge-base", "--is-ancestor", &j.commit, &branch]).run()?;
        match there.code {
            0 => {
                drop(saved);
                // Git can be killed after it moved the branch but before it let go of HEAD.lock.
                if j.branch.is_some() && !alive {
                    self.stale_locks(&top, &branch, began)?;
                }
                return patient(|| fs::remove_file(&path)).map_err(failed).map(|()| true);
            }
            1 => {}
            _ => return Err(run::failed(" merge-base", &there)),
        }

        // Between a crash and recovery a parent folder can have become a link into another project.
        // Check before changing either the index or anything below it, including empty folders.
        let mut checked = HashSet::new();
        for file in &j.files {
            for (end, _) in file.path.match_indices('/') {
                let folder = &file.path[..end];
                if !checked.insert(folder) {
                    continue;
                }
                match fs::symlink_metadata(top.join(folder)) {
                    Ok(m) if m.is_symlink() => {
                        let text = "A folder changed into a link. Restore the original folder to finish recovery";
                        return Err(named(ProblemKind::FolderBusy, text, vec![folder.into()]));
                    }
                    Ok(_) => {}
                    Err(e) if matches!(e.kind(), io::ErrorKind::NotFound | io::ErrorKind::NotADirectory) => {}
                    Err(e) => return Err(cant_read(folder, &e)),
                }
            }
        }

        if j.branch.is_some() && !alive {
            self.stale_locks(&top, &branch, began)?;
        }
        let keep = |text: &str, names: Vec<String>| {
            // The bytes from before the merge stay, in case the user misses something.
            let when = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default().as_nanos();
            let kept = path.with_extension(format!("kept-{when}"));
            computer::rename(&path, &kept).map_err(failed)?;
            let mut p = named(ProblemKind::FolderBusy, text, names);
            p.detail = p.detail.map(|d| format!("{d}\nThe files from before the merge: {}", kept.display()));
            Err(p)
        };
        if j.branch.is_some() {
            let head = git().args(["symbolic-ref", "-q", "HEAD"]).run()?;
            let tip = git().args(["rev-parse", "-q", "--verify", &branch]).run()?;
            if (text(&head.out), text(&tip.out)) != (branch.clone(), j.tip.clone()) {
                drop(saved);
                // Often a commit of the user came just before ours, and then Git never began.
                let status = ["status", "--porcelain=v1", "-z", "--no-renames", "-uall", "--ignore-submodules=all"];
                let changed = git().args(status).list()?;
                let changed: HashSet<&str> = changed.iter().filter_map(|l| l.get(3..)).collect();
                let names: Vec<String> = j.files.into_iter().map(|f| f.path).collect();
                if !names.iter().any(|n| changed.contains(n.as_str())) {
                    return patient(|| fs::remove_file(&path)).map_err(failed).map(|()| false);
                }
                return keep("A merge was cut off and you went on working. Look at these files", names);
            }
            // A checkout writes its index in one step. If a staged entry matches neither end, leave
            // both the index and the working files as we found them, with the original backup.
            let staged = |tree: &str| {
                git().args(["diff-index", "--cached", "--no-renames", "--name-only", "-z", tree, "--"]).list()
            };
            let before: HashSet<_> = staged(&j.tip)?.into_iter().collect();
            if j.files.iter().any(|f| before.contains(&f.path)) {
                let after: HashSet<_> = staged(&j.commit)?.into_iter().collect();
                let changed = j.files.iter().filter(|f| before.contains(&f.path) && after.contains(&f.path));
                let names: Vec<_> = changed.map(|f| f.path.clone()).collect();
                if !names.is_empty() {
                    drop(saved);
                    return keep("A merge was cut off and you staged changes. Check these files", names);
                }
                // A two-tree merge checks the index again under Git's own lock. An ordinary reset
                // could lose staging done between our check above and taking that lock.
                git().args(["read-tree", "-i", "-m", &j.commit, &j.tip]).ok()?;
            }
        }

        let (mut strange, mut stuck, mut why) = (Vec::new(), Vec::new(), String::new());
        let mut made = j.made.clone();
        let old_names: HashSet<String> = j.files.iter().filter(|f| f.size.is_some()).map(|f| lower(&f.path)).collect();
        let mut one = |f: &Saved, new: Option<Vec<u8>>| -> io::Result<()> {
            let mut old = None;
            if f.size.is_some() {
                // All new files are gone now. Their folders go before a file comes back with the same name.
                made.drain(..).rev().for_each(|d| drop(fs::remove_dir(top.join(d))));
            }
            if let Some(size) = f.size {
                let bytes = old.insert(Vec::new());
                if (&mut saved).take(size).read_to_end(bytes)? as u64 != size {
                    return Err(io::ErrorKind::UnexpectedEof.into());
                }
            }
            let full = top.join(&f.path);
            let save = |bytes: &[u8]| self.keep_interrupted(&full, bytes);
            match put_back(&full, old.as_deref(), new.as_deref(), f.time, f.program, save) {
                Ok(Back::Same | Back::Done) => {}
                // `a.txt` is new and `A.txt` goes: on Windows that's one file, and the turn of the old name decides.
                Ok(Back::Strange) if f.size.is_none() && old_names.contains(&lower(&f.path)) => {}
                Ok(Back::Strange) => strange.push(f.path.clone()),
                Err(e) => {
                    stuck.push(f.path.clone());
                    why = e.to_string();
                }
            }
            Ok(())
        };
        let mut next = j.files.iter();
        blobs(git(), j.files.iter().filter_map(|f| f.new.as_deref()), |_, mut blob| {
            for f in next.by_ref() {
                if f.new.is_none() {
                    one(f, None)?;
                    continue;
                }
                let mut new = Vec::new();
                if let Some(b) = &mut blob {
                    b.read_to_end(&mut new)?;
                }
                return one(f, blob.is_some().then_some(new));
            }
            Ok(())
        })?;
        next.try_for_each(|f| one(f, None)).map_err(failed)?;
        drop(saved);
        if !stuck.is_empty() {
            // The journal stays, so the next try can do it.
            return Err(open_elsewhere(stuck, &why));
        }
        made.drain(..).rev().for_each(|d| drop(fs::remove_dir(top.join(d))));
        if strange.is_empty() {
            return patient(|| fs::remove_file(&path)).map_err(failed).map(|()| false);
        }
        keep("A merge was cut off and put back, except for files you changed since", strange)
    }

    /// A `git` that was killed leaves its locks behind, and then nothing works in the user's folder any more.
    fn stale_locks(&self, top: &Path, branch: &str, began: SystemTime) -> Result<(), Problem> {
        let ask = ["rev-parse", "--path-format=absolute", "--git-dir", "--git-common-dir"];
        let dirs = self.git.user(top).args(ask).text()?;
        let mut dirs = dirs.lines().map(PathBuf::from);
        let dot = dirs.next().unwrap_or_default();
        let common = dirs.next().unwrap_or_default();
        let locks = ["index.lock", "HEAD.lock", "ORIG_HEAD.lock"].map(|l| dot.join(l));
        for lock in locks.into_iter().chain([common.join(format!("{branch}.lock"))]) {
            // It can also be of a program of the user that is busy right now.
            for _ in 0..40 {
                if !lock.exists() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            let Ok(m) = fs::metadata(&lock) else { continue };
            let Ok(made) = m.modified() else { continue };
            // A lock older than the journal cannot belong to this merge.
            if !made.duration_since(began).is_ok_and(|d| d <= Duration::from_secs(60)) {
                let text = "Git is busy in your folder, and a merge there isn't finished yet. Try again in a moment.";
                return Err(problem(ProblemKind::FolderBusy, text, Some(lock.display().to_string())));
            }
            let found = [(lock, crate::locks::Stamp::of(&m))].into();
            if let Some(left) = crate::locks::remove(found, fs::canonicalize(&common).ok()).first() {
                let text = format!(
                    "A merge in your folder isn't finished yet, and Git left a lock there that another Git may still use. \
                     Wait until that is done, and try again. If it doesn't help, delete this file: {}",
                    left.display()
                );
                return Err(problem(ProblemKind::FolderBusy, &text, Some(left.display().to_string())));
            }
        }
        Ok(())
    }
}

pub(crate) enum Back {
    Same,
    Done,
    /// It has bytes that are neither from before nor from the merge, so the user changed it and we leave it.
    Strange,
}

pub(crate) fn put_back(
    path: &Path,
    old: Option<&[u8]>,
    new: Option<&[u8]>,
    time: Option<SystemTime>,
    program: bool,
    save: impl FnOnce(&[u8]) -> io::Result<()>,
) -> io::Result<Back> {
    let mut file = match fs::symlink_metadata(path) {
        Ok(m) if m.is_file() => Some(patient(|| sys::open_alone(path))?),
        Ok(_) => return Ok(Back::Strange),
        Err(e) if matches!(e.kind(), io::ErrorKind::NotFound | io::ErrorKind::NotADirectory) => None,
        Err(e) => return Err(e),
    };
    if let Some(file) = &mut file {
        let mut now = Vec::new();
        file.read_to_end(&mut now)?;
        let now = now.as_slice();
        if Some(now) == old {
            // A previous repair could stop between write_all and set_modified.
            if let Some(t) = time
                && file.metadata()?.modified()? != t
            {
                file.set_modified(t)?;
                file.sync_all()?;
            }
            return Ok(Back::Same);
        }
        // Git can write other line endings than it stores.
        let bare = |b: &[u8]| b.iter().copied().filter(|b| *b != b'\r').collect::<Vec<u8>>();
        let part =
            old.is_some_and(|o| begins(now, o)) || new.is_some_and(|n| begins(now, n) || begins(&bare(now), &bare(n)));
        if !part {
            return Ok(Back::Strange);
        }
        if Some(now) != new {
            save(now)?;
        }
    } else if old.is_none() {
        return Ok(Back::Same);
    }
    match old {
        None => patient(|| fs::remove_file(path))?,
        Some(old) => {
            fs::create_dir_all(path.parent().unwrap_or(path))?;
            let mut f = match file {
                Some(mut f) => {
                    f.rewind()?;
                    f.set_len(0)?;
                    f
                }
                None => File::create_new(path)?,
            };
            f.write_all(old)?;
            if program {
                sys::set_program(&f, true)?;
            }
            if let Some(t) = time {
                f.set_modified(t)?;
            }
            f.sync_all()?;
        }
    }
    Ok(Back::Done)
}

/// If `now` is how far someone got with writing `whole`. After a power cut the rest can be zeros.
fn begins(now: &[u8], whole: &[u8]) -> bool {
    let same = now.iter().zip(whole).take_while(|(a, b)| a == b).count();
    now.len() <= whole.len() && now[same..].iter().all(|b| *b == 0)
}

/// Gives the contents of many objects to `each`, one at a time, from one `git`. None: Git doesn't have it.
pub(crate) fn blobs<'b>(
    run: Run<'_>,
    ids: impl Iterator<Item = &'b str>,
    mut each: impl FnMut(usize, Option<&mut dyn Read>) -> io::Result<()>,
) -> Result<(), Problem> {
    let ids: Vec<&str> = ids.collect();
    if ids.is_empty() {
        return Ok(());
    }
    let (code, err) = run.args(["cat-file", "--batch"]).input(ids.join("\n") + "\n").stream(|out| {
        let mut out = BufReader::with_capacity(1 << 16, out);
        for i in 0..ids.len() {
            let mut line = String::new();
            out.read_line(&mut line)?;
            let mut words = line.split_whitespace().skip(1);
            let (kind, size) = (words.next(), words.next().and_then(|s| s.parse::<u64>().ok()));
            let (Some("blob"), Some(size)) = (kind, size) else {
                if kind != Some("missing") {
                    return Err(io::Error::other(format!("git said {line:?}")));
                }
                each(i, None)?;
                continue;
            };
            let mut blob = (&mut out).take(size);
            each(i, Some(&mut blob))?;
            if blob.limit() > 0 {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
            out.read_exact(&mut [0])?;
        }
        Ok(())
    })?;
    if code == 0 { Ok(()) } else { Err(problem(ProblemKind::Git, "Git couldn't read the files.", Some(err))) }
}

/// Files that come new may not stand where the user already has something, also not something that Git ignores.
fn places_are_free(top: &Path, files: &[Entry]) -> Result<(), Problem> {
    let taken = taken(top, files);
    if taken.is_empty() {
        return Ok(());
    }
    let text = "You already have something of your own where the task has a new file";
    Err(named(ProblemKind::FolderBusy, text, taken.into_iter().collect()))
}

/// The same, only for folders that make room for a file. Quick, also with many new files.
fn room_is_free(top: &Path, files: &[Entry]) -> Result<(), Problem> {
    let mut folders = HashSet::new();
    for e in files.iter().filter(|e| e.state == 'D') {
        for (i, _) in e.path.rmatch_indices('/') {
            if !folders.insert(lower(&e.path[..i])) {
                break;
            }
        }
    }
    let comes = |e: &Entry| e.state == 'A' && folders.contains(&lower(&e.path));
    if folders.is_empty() || !files.iter().any(comes) {
        return Ok(());
    }
    let some: Vec<Entry> = files.iter().filter(|e| e.state == 'D' || comes(e)).cloned().collect();
    places_are_free(top, &some)
}

/// Where the user has something of their own in the place of a new file, or a link in the place of a folder.
pub(crate) fn taken(top: &Path, files: &[Entry]) -> HashSet<String> {
    let gone: HashSet<String> = files.iter().filter(|e| e.state == 'D').map(|e| lower(&e.path)).collect();
    let sub = |mode: &str| Mode::of(mode) == Mode::Submodule;
    // Without submodules.
    let goes: HashSet<&str> =
        files.iter().filter(|e| e.state == 'D' && !sub(&e.old_mode)).map(|e| e.path.as_str()).collect();
    let subs: HashSet<String> =
        files.iter().filter(|e| e.state == 'D' && sub(&e.old_mode)).map(|e| lower(&e.path)).collect();
    let mut taken = HashSet::new();
    // Each folder once: what is there, if it isn't a folder. True: a link.
    let mut seen: HashMap<&str, Option<bool>> = HashMap::new();
    for e in files {
        let mut behind = false;
        for (i, _) in e.path.match_indices('/') {
            let folder = &e.path[..i];
            let is = *seen.entry(folder).or_insert_with(|| {
                fs::symlink_metadata(top.join(folder)).ok().filter(|m| !m.is_dir()).map(|m| m.is_symlink())
            });
            behind |= is == Some(true);
            // An old file behind a link is a file of another place. Git for Windows would go through it.
            // A file in the place of a submodule is of the user.
            let goes = gone.contains(&lower(folder)) && !subs.contains(&lower(folder));
            if (is == Some(true) || (is.is_some() && e.state != 'D')) && !goes {
                taken.insert(folder.to_string());
            }
        }
        // What is behind a link that goes isn't in the way.
        if e.state == 'A'
            && !behind
            && let Ok(m) = fs::symlink_metadata(top.join(&e.path))
        {
            let path = lower(&e.path);
            // A folder whose files all go may become a file, when nothing else is in it.
            let room = || {
                // Git leaves the folder of a submodule as it is.
                let stays = sub(&e.new_mode);
                let goes = || {
                    gone.iter().any(|g| within(g, &path))
                        && !crate::swap::holds_more(&top.join(&e.path), &e.path, &goes)
                };
                m.is_dir() && (stays || goes())
            };
            if !gone.contains(&path) && !room() {
                taken.insert(e.path.clone());
            }
        }
        // What is in a submodule, or in its place, stays.
        if e.state != 'D'
            && !behind
            && (sub(&e.old_mode) || subs.contains(&lower(&e.path)))
            && let Ok(m) = fs::symlink_metadata(top.join(&e.path))
        {
            let empty = || !crate::swap::holds_more(&top.join(&e.path), &e.path, &goes);
            if !m.is_dir() || !(sub(&e.new_mode) || empty()) {
                taken.insert(e.path.clone());
            }
        }
    }
    taken
}

/// The first folder on the way to this file that is a link. What is behind it is somewhere else, even outside the project.
pub(crate) fn link_before<'p>(top: &Path, path: &'p str) -> Option<&'p str> {
    let link = |folder: &&str| fs::symlink_metadata(top.join(folder)).is_ok_and(|m| m.is_symlink());
    path.match_indices('/').map(|(i, _)| &path[..i]).find(link)
}

pub(crate) fn not_open(top: &Path, files: &[Entry]) -> Result<(), Problem> {
    let held = |e: &&Entry| {
        let look = || {
            if sys::is_held(&top.join(&e.path)) { Err(io::ErrorKind::ResourceBusy.into()) } else { Ok(()) }
        };
        // Nobody has a link itself open, only what it leads to. And the folder of a submodule isn't a file: Windows would
        // always say that it's in use.
        let other = fs::symlink_metadata(top.join(&e.path)).is_ok_and(|m| m.is_symlink() || m.is_dir());
        e.state != 'A' && !other && patient(look).is_err()
    };
    let held: Vec<String> = files.iter().filter(held).map(|e| e.path.clone()).collect();
    if held.is_empty() { Ok(()) } else { Err(open_elsewhere(held, "another program doesn't share it")) }
}

/// Two new files whose names differ only in capitals are one file on Windows, and then one of them would be lost.
pub(crate) fn same_names(tree: &Tree, merged: &str, files: &[Entry]) -> Result<(), Problem> {
    let added: HashSet<String> = files.iter().filter(|e| e.state == 'A').map(|e| lower(&e.path)).collect();
    if CASE || added.is_empty() {
        return Ok(());
    }
    let mut seen = HashSet::new();
    let all = tree.run().args(["ls-tree", "-r", "-z", "--name-only", merged]).list()?;
    let twice: Vec<String> = all.into_iter().filter(|n| added.contains(&lower(n)) && !seen.insert(lower(n))).collect();
    if twice.is_empty() { Ok(()) } else { Err(conflict(twice)) }
}

/// Once Git took away a file it also takes away its folder, if nothing else is in there. Never a link to a folder, which on
/// Windows goes the same way.
pub(crate) fn remove_empty(top: &Path, file: &str) {
    let mut folder = file;
    while let Some((up, _)) = folder.rsplit_once('/') {
        if link_before(top, folder).is_some() || fs::remove_dir(top.join(up)).is_err() {
            return;
        }
        folder = up;
    }
}

/// The name and address for the commit, as `git commit` would use them.
pub(crate) fn who(settings: &Settings) -> Result<[(&'static str, String); 4], Problem> {
    let find = |who: &str, what: &str| {
        let own = settings.get(&format!("{who}.{what}")).filter(|v| !v.is_empty());
        own.or_else(|| settings.get(&format!("user.{what}")).filter(|v| !v.trim().is_empty())).cloned().ok_or_else(
            || {
                let text = "Git doesn't know your name and email address yet. Every commit needs them.";
                let detail =
                    "git config --global user.name \"Your Name\"\ngit config --global user.email \"you@example.com\"";
                problem(ProblemKind::GitName, text, Some(detail.into()))
            },
        )
    };
    Ok([
        ("GIT_AUTHOR_NAME", find("author", "name")?),
        ("GIT_AUTHOR_EMAIL", find("author", "email")?),
        ("GIT_COMMITTER_NAME", find("committer", "name")?),
        ("GIT_COMMITTER_EMAIL", find("committer", "email")?),
    ])
}

/// Tries for half a second: a virus scanner or the search of Windows often has a file open for a moment.
pub(crate) fn patient<T>(mut f: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    for _ in 0..5 {
        match f() {
            Err(e) if e.kind() != io::ErrorKind::NotFound => std::thread::sleep(Duration::from_millis(100)),
            done => return done,
        }
    }
    f()
}

// ---------- words

pub(crate) fn named(kind: ProblemKind, text: &str, mut names: Vec<String>) -> Problem {
    names.sort();
    let more = if names.len() > 3 { format!(" and {} more", names.len() - 3) } else { String::new() };
    let short: Vec<&str> = names.iter().take(3).map(String::as_str).collect();
    problem(kind, &format!("{text}: {}{more}.", short.join(", ")), Some(names.join("\n")))
}

pub(crate) fn not_seen(tree: &Tree, seen: &str, now: &str) -> Problem {
    // `seen` went through the window, so it can be anything.
    let known = seen.len() >= 40 && seen.bytes().all(|b| b.is_ascii_hexdigit());
    let files = if known { tree.between(seen, now).unwrap_or_default() } else { vec![] };
    let what = match files.len() {
        0 => "The files changed".to_string(),
        1 => "1 file changed".to_string(),
        n => format!("{n} files changed"),
    };
    let names: Vec<String> = files.into_iter().map(|f| f.path).collect();
    let text = format!("{what} since you looked. Look at the changes again, then merge.");
    problem(ProblemKind::Other, &text, Some(names.join("\n")).filter(|n| !n.is_empty()))
}

fn conflict(names: Vec<String>) -> Problem {
    named(ProblemKind::MergeConflict, "The task and your project changed the same lines or files", names)
}

fn open_elsewhere(names: Vec<String>, why: &str) -> Problem {
    let mut p = named(ProblemKind::FolderBusy, "These files are open in another program or can't be changed", names);
    p.detail = p.detail.map(|d| format!("{d}\n{why}"));
    p
}

fn cant_read(name: &str, e: &io::Error) -> Problem {
    open_elsewhere(vec![name.to_string()], &e.to_string())
}

pub(crate) fn lower(name: impl AsRef<str>) -> String {
    if CASE { name.as_ref().to_string() } else { name.as_ref().to_lowercase() }
}

fn same_name(a: &str, b: &str) -> bool {
    lower(a) == lower(b)
}

fn text(out: &[u8]) -> String {
    String::from_utf8_lossy(out).trim().to_string()
}
