//! Copies, snapshots, diffs and merging. See docs/PARTS.md.
//!
//! In the folder of the engine:
//! - `mirrors/<project>.git`: the base branch of a project, or the history of a folder without Git.
//! - `copies/<task>`: where the agent works. It can do with the `.git` in there what it wants: we never use it again.
//! - `snaps/<task>/raw.git`: snapshots with exact bytes, for going back.
//! - `snaps/<task>/clean.git`: the same files with the line endings the project wants, for diffs and merging.
//! - `tasks/<task>.json`: made last and removed first, so a copy that was half made is never used.
//! - `tasks/<task>.merge`: what its last merge was going to be. Only the branch says if that happened.
//! - `tasks/<task>.solve`: its work is being put together with newer code. See `solve.rs`.
//! - `desks`: what tasks did that work in the user's own folder. See `desk/mod.rs`.
//! - `trash`: copies and snapshots of tasks that were removed, until they're deleted.
//! - `journal`: a merge that is busy, with the bytes of every file it changes.
//!
//! The copy starts from the last commit. Work the user hasn't committed is NOT in it, and neither are `.env` files: see
//! [`Git::env_files`]. Files of a submodule and of Git LFS aren't in it either.

pub use again::Renewed;
pub use branches::Open;
pub use bring::Brought;
pub use desk::{Committed, Desk, Did, Draft, Put};
pub use desk::{Held, Rescued, held_delete_in, held_in, matching};
pub use push::{Branch, Net, Push, Pushed, branch_name};
pub use ready::Loose;
pub use scan::{can_save, is_env, slashes};
pub use shift::only_online;
pub use solve::{Fitted, Judged, Onto, SIDES, made_again_with};
pub use start::{progress, source};
pub use swap::Swap;

mod above;
mod address;
mod again;
mod branches;
mod bring;
#[cfg(test)]
mod busy_tests;
mod called;
mod desk;
mod extras;
#[cfg(test)]
mod lock_tests;
mod marks;
mod merge;
mod names;
pub use names::Names;
mod folder_programs;
mod locks;
mod oldmerge;
mod others;
mod planted;
mod points;
mod push;
mod ready;
mod run;
mod scan;
mod sheet;
mod shift;
mod solve;
mod some;
mod stand;
mod start;
mod swap;
mod sys;
/// Gives this thread the lowest priority, for the disk too. For work that nobody waits for.
pub use sys::after_others;
mod tree;
mod trust;
mod twin;
mod wait;
mod watch;

#[cfg(windows)]
pub use others::ask_to_end;
pub use others::end_gently_with;
pub use wait::{Work, during};

use protocol::{FileChange, Id, Lines, Problem, ProblemKind, Project};
use run::{Hold, Programs, Run, both};
use scan::{Mode, Scan};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{BufRead, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, SystemTime};
use tree::{EXACT, Entry, Tree, within};

/// `data` is the engine's own folder. Mirrors, copies and snapshots live there, never in the user's project.
pub struct Git {
    data: PathBuf,
    git: Programs,
    /// The changes that were read last.
    sheets: std::sync::Arc<sheet::Sheets>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    /// The chosen folder, with separators of this system. Use it as `Project::folder`.
    pub folder: PathBuf,
    /// Use it as `Project::base`. None: no Git, or no commit yet. Then merging writes files into the folder.
    pub base: Option<String>,
    /// There is a repository, maybe without a commit.
    pub git: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Copy {
    pub folder: PathBuf,
    pub start: String,
    /// What a task of this project can't do, in plain words. Show it before the work begins.
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Merged {
    /// In the user's repository. For a folder without Git: in our own history of it.
    pub commit: String,
    /// The branch, or the name of the folder.
    pub into: String,
    pub lines: Lines,
}

/// What became of the last merge of a task.
#[derive(Debug, Clone, PartialEq)]
pub enum Repaired {
    /// All of it is in the user's project.
    Finished(Merged),
    /// Nothing of it is.
    PutBack,
}

#[derive(Serialize, Deserialize)]
struct Info {
    start: String,
    /// A folder without Git.
    plain: bool,
    excludes: Option<String>,
    /// `core.autocrlf` and `core.eol` of the user, for `clean.git`.
    line_ends: Vec<(String, String)>,
    odd: Vec<String>,
    #[serde(default)]
    notes: Vec<String>,
    /// Files of the user that Git doesn't have. See [`Git::keep_out`].
    #[serde(default)]
    out: Vec<String>,
}

struct Task {
    id: Id,
    info: Info,
    hold: Hold,
    copy: PathBuf,
    snaps: PathBuf,
}

/// The same moment twice: two Git trees.
#[derive(Clone, PartialEq)]
struct State {
    raw: String,
    clean: String,
}

struct Now {
    state: State,
    /// The commit and what's in it. The newest first, and there is always one.
    snapshots: Vec<(String, State)>,
}

impl Now {
    /// The commit comes from the window in the end, so it has to be one of our snapshots of this task.
    fn state_of(&self, commit: &str) -> Result<&State, Problem> {
        let found = self.snapshots.iter().find(|(c, _)| c == commit);
        found.map(|(_, s)| s).ok_or_else(|| other("This snapshot doesn't exist.", commit))
    }
}

/// Where a project is now.
#[derive(Clone)]
struct Tip {
    commit: String,
    tree: String,
    /// The Git folder of the user. Empty for a folder without Git.
    common: PathBuf,
    /// In a folder without Git: links to other places.
    links: usize,
}

/// The settings of the user that count in a folder.
type Settings = HashMap<String, String>;

const LAST: &str = "refs/savrion/last";
/// The history of a folder without Git, in its mirror.
const FOLDER: &str = "refs/savrion/folder";

impl Git {
    pub fn new(data: PathBuf) -> Result<Git, Problem> {
        let data = plain_path(&data)?;
        for d in ["mirrors", "copies", "snaps", "tasks", "journal", "holds", "trash", "desks"] {
            fs::create_dir_all(data.join(d)).map_err(|e| other("Savrion can't use its own folder.", e))?;
        }
        // What an earlier engine didn't get to.
        let old = fs::read_dir(data.join("trash")).into_iter().flatten().flatten();
        delete_later(old.map(|e| e.path()).collect());
        half_journals(&data.join("journal"));
        let empty = data.join("empty.gitconfig");
        text_file(&empty, "")?;
        // No program in a copy is ever one of ours.
        computer::keep_out(&data.join("copies"));
        Ok(Git { git: Programs::new(empty), data, sheets: Default::default() })
    }

    /// If there is a Git to work with. Looks again each time there was none.
    pub fn ready(&self) -> Result<(), Problem> {
        self.git.ready()
    }

    /// Only looks. Changes nothing in the folder. It's always the folder that was chosen: see `points.rs`.
    pub fn look(&self, folder: &Path) -> Result<Found, Problem> {
        match self.points(&plain_path(folder)?)? {
            Some(p) => Err(points::elsewhere(p)),
            None => self.look_here(folder),
        }
    }

    /// The branch to merge in, for a project that had no commit yet. Here a setting that names another folder is no reason
    /// to stop: [`Git::points_note`] tells it.
    pub fn base_now(&self, folder: &Path) -> Result<Option<String>, Problem> {
        Ok(self.look_here(folder)?.base)
    }

    fn look_here(&self, folder: &Path) -> Result<Found, Problem> {
        let folder = plain_path(folder)?;
        if !folder.is_dir() {
            return Err(other("This folder doesn't exist.", folder.display()));
        }
        let plain = Found { folder: folder.clone(), base: None, git: false };
        let ask = ["rev-parse", "--show-toplevel"];
        let out = self.git.as_set(&folder).args(ask).run()?;
        if out.code != 0 {
            if out.err.contains("not a git repository") {
                return Ok(plain);
            }
            if out.err.contains("must be run in a work tree") {
                let text = "This is the inside of a Git repository. Choose the folder with your files.";
                return Err(other(text, out.err));
            }
            return Err(run::failed(" rev-parse", &out));
        }
        // A part of a repository, such as a folder with letters in a home folder that is itself a repository. Nobody asked
        // for all of that, so the project is the folder that was chosen. It has no branch of its own: a copy has only this
        // folder, and a merge puts the files back in it. `above.rs` has the rest.
        if above::around(&folder).is_some() {
            return Ok(plain);
        }
        let mut top = points::top(&out.out)?;
        // Mostly the same folder in other words, such as other capitals. But next to a `.git` that isn't one, Git goes on to
        // a folder above it. And a folder can be the inside of a repository itself, which then names any folder.
        if top != folder {
            let own = self.git.user(&folder).args(ask).run()?;
            if own.code != 0 {
                return Ok(plain);
            }
            top = points::top(&own.out)?;
            if !above::has(&folder) && !self.is_above(&top, &folder) {
                let to = top.display().to_string();
                return Err(points::elsewhere(points::Points { to, set: "core.worktree".into() }));
            }
        }
        let has_commit = |b: &str| {
            let name = format!("refs/heads/{b}^{{commit}}");
            self.git.user(&top).args(["rev-parse", "-q", "--verify", &name]).run().is_ok_and(|r| r.code == 0)
        };
        let here = self.open_ref(&top)?.unwrap_or_default();
        let names = [here.as_str(), "main", "master"];
        let base = match names.into_iter().find(|n| !n.is_empty() && has_commit(n)) {
            Some(b) => Some(b.to_string()),
            // Not on a branch: the one that was used last.
            None => {
                let sort = ["for-each-ref", "--sort=-committerdate", "--count=1"];
                let last = self.git.user(&top).args(sort).args(["--format=%(refname:lstrip=2)", "refs/heads"]);
                Some(last.text()?).filter(|b| !b.is_empty())
            }
        };
        Ok(Found { folder: top, base, git: true })
    }

    /// Makes the folder the agent works in, from the last commit of the base branch, or from a folder without Git as it
    /// is now. Called again for the same task it gives back the same copy.
    ///
    /// Work the user hasn't committed is not in the copy of a Git project: tell them.
    pub fn copy(&self, project: &Project, task: &Id) -> Result<Copy, Problem> {
        self.copy_at(project, task, None, None)
    }

    /// `at`: begin at a pull request instead of the base branch. `like`: begin at this older commit, which is in the mirror.
    fn copy_at(&self, project: &Project, task: &Id, at: Option<&Branch>, like: Option<&str>) -> Result<Copy, Problem> {
        file_name(&project.id)?;
        let hold = self.hold("task", task)?;
        let copy = self.data.join("copies").join(task);
        let snaps = self.data.join("snaps").join(task);
        if let Some(info) = self.info(task)? {
            return Ok(Copy { folder: copy, start: info.start, notes: info.notes });
        }
        // Half made by an engine that was killed. No agent has worked in it.
        delete(&copy)?;
        delete(&snaps)?;

        let settings = self.settings(Path::new(&project.folder))?;
        let mirror = self.mirror(project);
        let (mut tip, mut branch, format);
        {
            let hold = self.hold("project", &project.id)?;
            self.repair_held(project, &hold)?;
            format = self.prepare_mirror(project)?;
            (tip, branch) = match &project.base {
                Some(base) => (self.fetch(project, base, &hold)?, base.as_str()),
                None => (self.look_at_folder(project, &settings, &hold)?, "main"),
            };
            if let Some(at) = at {
                tip = self.fetch_branch(project, at, tip, &hold)?;
                branch = at.branch;
            }
            if let Some(like) = like {
                let ask = self.git.own(&mirror).env("GIT_DIR", &mirror);
                tip.tree = ask.args(["rev-parse", &format!("{like}^{{tree}}")]).text()?.trim().into();
                tip.commit = like.into();
            }
        }

        self.own_git(&copy, &hold, project, branch, &tip, &format)?;
        let at = |e: std::io::Error| other("Savrion can't make a copy of the project.", e);
        let dot = copy.join(".git");
        let rules = dot.join("info");
        let own = || self.git.own(&copy).hold(&hold);
        own()
            .set("core.autocrlf", "input")
            .set("core.symlinks", symlinks())
            .args(["read-tree", "-m", "-u", "HEAD"])
            .ok()?;

        // The Git folders for snapshots.
        let (raw, clean) = (snaps.join("raw.git"), snaps.join("clean.git"));
        tree::new_dir(&raw, &format, Some(&mirror))?;
        tree::new_dir(&clean, &format, None)?;
        for (name, dirs) in [("exclude", vec![&raw, &clean]), ("attributes", vec![&clean])] {
            for dir in dirs.into_iter().filter(|_| rules.join(name).is_file()) {
                fs::create_dir_all(dir.join("info")).map_err(at)?;
                fs::copy(rules.join(name), dir.join("info").join(name)).map_err(at)?;
            }
        }
        text_file(&raw.join("info").join("attributes"), EXACT)?;

        let line_ends = ["core.autocrlf", "core.eol"].into_iter();
        let line_ends = line_ends.filter_map(|k| Some((k.to_string(), settings.get(k)?.clone()))).collect();
        let excludes = settings.get("core.excludesfile").cloned();
        let plain = project.base.is_none();
        let info = Info { start: String::new(), plain, excludes, line_ends, odd: vec![], notes: vec![], out: vec![] };
        let mut t = Task { id: task.clone(), info, hold, copy: copy.clone(), snaps };
        // The copy has just been made and nobody has worked in it. So its list of files, with the time and size of each, is
        // also right for us, and Git doesn't have to read all files again.
        fs::copy(dot.join("index"), t.snaps.join("raw.git").join("index")).map_err(at)?;
        let tree = self.tree(&t);
        let tracked = tree.tracked()?;
        let found = tree.scan(&tracked)?;
        t.info.odd = tree.renamed(&tracked, &found);
        let tree = self.tree(&t);
        // Except for files that Git wrote with other bytes than it has.
        if !plain && has_word(&t, &found.rules, &["eol=crlf", "ident", "encoding"]) {
            let ask = ["check-attr", "--cached", "-z", "--stdin", "eol", "ident", "working-tree-encoding"];
            let says = self.git.own(&t.copy).hold(&t.hold).args(ask).names(tracked.names.keys()).list()?;
            let other = says.chunks_exact(3).filter(|c| !["unspecified", "unset", "lf"].contains(&c[2].as_str()));
            let mut other: Vec<String> = other.map(|c| c[0].clone()).collect();
            other.dedup();
            // Git only reads a file again that it doesn't know. By name, because `add` skips what is ignored now.
            tree.forget(&other)?;
            tree.run().args(["update-index", "--add", "--replace", "-z", "--stdin"]).names(&other).ok()?;
        }
        let raw = tree.take(&tracked, &found)?;
        t.info.notes = notes(&t, &tracked, &found, tip.links);
        let clean = if plain { raw.clone() } else { tip.tree };
        t.info.start = self.save(&t, &State { raw, clean }, None)?;
        let json = serde_json::to_string(&t.info).map_err(|e| other("Savrion can't save the task.", e))?;
        text_file(&self.info_file(task), &json)?;
        Ok(Copy { folder: copy, start: t.info.start, notes: t.info.notes })
    }

    /// The Git folder of a copy, with one branch that points to the newest commit.
    fn own_git(
        &self,
        copy: &Path,
        hold: &Hold,
        project: &Project,
        branch: &str,
        tip: &Tip,
        format: &str,
    ) -> Result<(), Problem> {
        // What `git clone --shared` does, without ever having an `origin`.
        let own = || self.git.own(copy).hold(hold);
        let at = |e: std::io::Error| other("Savrion can't make a copy of the project.", e);
        fs::create_dir_all(copy).map_err(at)?;
        // Git doesn't begin with every name that a branch of someone else can have, such as one with a `-` in front.
        let branch = if branch_name(branch).is_ok() { branch } else { "work" };
        own().args(["init", "-q", "--template=", "-b", branch, &format!("--object-format={format}")]).ok()?;
        let commit = &tip.commit;
        let dot = copy.join(".git");
        tree::share(&dot.join("objects"), &self.mirror(project))?;
        // Line endings as the repository has them, unless the project itself says otherwise. Windows line endings in all
        // files would make every copy and snapshot slower, and agents write files without them. When the work goes back,
        // Git gives the user's files the line endings the user chose.
        let mut config = String::from("[core]\n\tautocrlf = input\n\tlongpaths = true\n");
        if cfg!(windows) {
            config += "\tsymlinks = false\n";
        }
        let mut f = fs::OpenOptions::new().append(true).open(dot.join("config")).map_err(at)?;
        f.write_all(config.as_bytes()).map_err(at)?;
        drop(f);

        // Rules of the user that aren't in the project itself.
        let rules = dot.join("info");
        fs::create_dir_all(&rules).map_err(at)?;
        if project.base.is_some() {
            let users = tip.common.join("info");
            for name in ["attributes", "exclude"] {
                if users.join(name).is_file() {
                    fs::copy(users.join(name), rules.join(name)).map_err(at)?;
                }
            }
        } else {
            text_file(&rules.join("attributes"), EXACT)?;
            text_file(&rules.join("exclude"), &self.left_out(project)?)?;
        }
        tree::point(&dot, &format!("refs/heads/{branch}"), commit)?;
        Ok(())
    }

    /// The `.env` files of the user's folder, as names from its top. They are never in a copy, a snapshot or a merge,
    /// unless Git already tracks them. The engine decides if it puts them in the copy.
    pub fn env_files(&self, project: &Project) -> Result<Vec<String>, Problem> {
        let mut found = Vec::new();
        scan::env_files(&plain_path(Path::new(&project.folder))?, "", &mut found);
        found.sort();
        Ok(found)
    }

    /// Which of these names in the copy (from its top, with `/`) the snapshots leave out, as `.gitignore` says.
    /// Only reads, and doesn't wait for other work on the task, so a folder opens at once also during a long snapshot.
    pub fn ignored(&self, task: &Id, names: &[String]) -> Result<HashSet<String>, Problem> {
        if names.is_empty() {
            return Ok(HashSet::new());
        }
        file_name(task)?;
        if let Some(desk) = self.desk(task) {
            let (dir, top, excludes, known) = self.desk_names(&desk);
            let ask: Vec<&String> = names.iter().filter(|n| !known.contains(*n)).collect();
            let git = tree::look(&self.git, &dir, &top, excludes.as_deref());
            // Before the first message there is nothing yet that can answer.
            return Ok(if dir.is_dir() { tree::ignored(git, &ask)?.into_iter().collect() } else { HashSet::new() });
        }
        let info = self.info(task)?.ok_or_else(|| other("This task has no copy of the project.", task))?;
        let (dir, top) = (self.data.join("snaps").join(task).join("raw.git"), self.data.join("copies").join(task));
        let git = tree::look(&self.git, &dir, &top, info.excludes.as_deref());
        Ok(tree::ignored(git, names)?.into_iter().collect())
    }

    /// The exact bytes of every file in the copy that isn't ignored. The agent must stand still. When nothing changed
    /// since the last snapshot, it gives back that one.
    pub fn snapshot(&self, task: &Id) -> Result<String, Problem> {
        let t = self.task(task)?;
        let now = self.now(&t)?;
        self.save_now(&t, &now)
    }

    /// Puts all files back as they were in that snapshot. Saves a snapshot first, so a restore can be restored. Files
    /// that were ignored at the time of the snapshot stay as they are now.
    pub fn restore(&self, task: &Id, commit: &str) -> Result<(), Problem> {
        let t = self.task(task)?;
        let now = self.now(&t)?;
        let goal = now.state_of(commit)?;
        self.save_now(&t, &now)?;
        fs::create_dir_all(&t.copy).map_err(|e| other("Savrion can't make a copy of the project.", e))?;
        self.put(&t, &now.state, &goal.raw)
    }

    /// Makes the files in the copy what they are in the tree `goal`. They are now as `now` says.
    fn put(&self, t: &Task, now: &State, goal: &str) -> Result<(), Problem> {
        self.put_surely(t, now, goal, &HashSet::new())
    }

    /// `goes`: these are removed, also when the `.gitignore` of `goal` leaves them out.
    fn put_surely(&self, t: &Task, now: &State, goal: &str, goes: &HashSet<String>) -> Result<(), Problem> {
        let tree = self.tree(t);
        let gone = tree.between(&now.raw, goal)?.into_iter().filter(|e| e.state == 'D').map(|e| e.path);
        let gone: Vec<String> = gone.filter(|p| !goes.contains(p)).collect();
        if !gone.is_empty() {
            // What isn't in the list of Git stays.
            tree.forget(&self.ignored_then(t, goal, &gone)?)?;
        }
        // Git would write through a link into the folder behind it. Only the link itself goes.
        let links = tree.scan(&tree.tracked()?)?.links;
        if !links.is_empty() {
            let names = tree.run().args(["ls-tree", "-r", "-z", "--name-only", goal]).list()?;
            for l in links.iter().filter(|l| names.iter().any(|n| within(n, l))) {
                let link = t.copy.join(l);
                let gone = fs::remove_dir(&link).or_else(|_| fs::remove_file(&link));
                gone.map_err(|e| other("A link can't be removed.", e))?;
            }
        }
        tree.run().args(["read-tree", "-u", "--reset", goal]).ok().map(drop)
    }

    /// What changed since `from`: the start of the task or a snapshot. And the number of the state that this is about:
    /// [`Git::merge`] wants it back, so that it never takes something along that the user didn't see.
    pub fn files(&self, task: &Id, from: &str) -> Result<(Vec<FileChange>, String), Problem> {
        let t = self.task(task)?;
        let now = self.now(&t)?;
        let began = std::time::Instant::now();
        let files = self.tree(&t).changes(&now.state_of(from)?.clean, &now.state.clean)?;
        let key = sheet::Key { of: format!("task {task}"), from: from.into(), to: now.state.clean.clone() };
        self.sheets.know(key, &files, began.elapsed());
        Ok((files, now.state.clean))
    }

    /// The change of one file as `git diff` shows it. Empty when there is none.
    pub fn diff(&self, task: &Id, from: &str, file: &str) -> Result<String, Problem> {
        let t = self.task(task)?;
        let now = self.now(&t)?;
        self.diff_of(&t, &now.state_of(from)?.clean, &now.state.clean, file)
    }

    /// Like [`Git::diff`], but for `state`, the one that [`Git::files`] gave. It doesn't look at the copy again, so it's
    /// quick, and the answer for the same values never changes.
    pub fn diff_in(&self, task: &Id, from: &str, state: &str, file: &str) -> Result<String, Problem> {
        // It comes from the window in the end, so it may only name an object, never be an option of Git.
        if state.is_empty() || !state.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(other("This state of the copy doesn't exist.", state));
        }
        if !self.sheets.off.load(std::sync::atomic::Ordering::Relaxed) && !sheet::no_name(file) {
            let key = sheet::Key { of: format!("task {task}"), from: from.into(), to: state.into() };
            let (alone, quick) = self.sheets.plan(&key, file);
            let there = self.sheets.find(&key);
            let text = match there {
                _ if alone => None,
                Some(sheet) => {
                    file_name(task)?;
                    self.info(task)?.ok_or_else(|| other("This task has no copy of the project.", task))?;
                    sheet.wait(file, quick)?
                }
                None => {
                    let t = self.task(task)?;
                    // Someone else can have asked while we waited for our turn.
                    let (sheet, patient) = match self.sheets.find(&key) {
                        Some(sheet) => (sheet, quick),
                        None => {
                            let from = self.clean_of(&t, from)?;
                            // Not in the copy, or on Windows nobody can delete that folder now.
                            let git = self.tree(&t).look().cwd(&t.snaps.join("raw.git"));
                            (self.sheets.begin(key, git, &from, file), true)
                        }
                    };
                    drop(t);
                    sheet.wait(file, patient)?
                }
            };
            self.sheets.count(text.is_some());
            if let Some(text) = text {
                return Ok(text);
            }
        }
        let t = self.task(task)?;
        self.diff_of(&t, &self.clean_of(&t, from)?, state, file)
    }

    fn clean_of(&self, t: &Task, from: &str) -> Result<String, Problem> {
        let now = Now { state: State { raw: String::new(), clean: String::new() }, snapshots: self.snapshots(t)? };
        Ok(now.state_of(from)?.clean.clone())
    }

    /// For tests: false asks Git per file, as before.
    #[doc(hidden)]
    pub fn all_at_once(&self, on: bool) {
        self.sheets.off.store(!on, std::sync::atomic::Ordering::Relaxed);
        self.sheets.clear();
    }

    /// For tests: how many changes came from the one Git, and how many from a Git of their own.
    #[doc(hidden)]
    pub fn came(&self) -> (usize, usize) {
        self.sheets.came()
    }

    /// For tests: how many bytes of changes are kept, once no Git reads any longer.
    #[doc(hidden)]
    pub fn bytes_kept(&self) -> usize {
        self.sheets.kept()
    }

    fn diff_of(&self, t: &Task, from: &str, now: &str, file: &str) -> Result<String, Problem> {
        let tree = self.tree(t);
        let renamed = ["diff-tree", "-r", "-z", "-M", "--diff-filter=R", "--raw", from, now];
        // Of each one: what happened, the old name, the new name.
        let renamed = tree.look().args(renamed).list()?;
        let old = renamed.chunks_exact(3).find(|c| c[2] == file).map(|c| c[1].clone());
        let names = std::iter::once(file.to_string()).chain(old);
        let show = ["diff-tree", "-p", "-r", "-M", "--no-color", "--no-ext-diff", "--no-textconv", from, now, "--"];
        let run = tree.run().env("GIT_LITERAL_PATHSPECS", "1").set("core.quotePath", "false");
        Ok(String::from_utf8_lossy(&run.args(show).args(names).ok()?).into_owned())
    }

    /// The copy and all its snapshots, for good. Returns at once: they are only moved away, and deleted behind the scenes,
    /// also after a restart. For a task that was deleted long enough ago. A Problem means that a file is still open in
    /// another program: try again another day.
    ///
    /// Links in the copy are removed, not what they lead to.
    pub fn remove(&self, task: &Id) -> Result<(), Problem> {
        let _hold = self.hold("task", task)?;
        // What it moved away stays. See `desk/aside.rs`.
        self.leave_desk(task)?;
        self.gone(task)
    }

    fn gone(&self, task: &Id) -> Result<(), Problem> {
        self.sheets.forget(&format!("task {task}"));
        let info = self.info_file(task);
        for file in [info.with_extension("merge"), info.with_extension("sent"), info.with_extension("solve"), info] {
            match fs::remove_file(&file) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                    return Err(other("The task can't be removed.", e));
                }
                _ => {}
            }
        }
        let trash = self.data.join("trash");
        let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default().as_nanos();
        let mut old = vec![];
        for kind in ["copies", "snaps"] {
            let (from, to) = (self.data.join(kind).join(task), trash.join(format!("{kind}-{task}-{now}")));
            if let Err(e) = computer::rename(&from, &to)
                && fs::symlink_metadata(&from).is_ok()
            {
                return Err(still_open(&from, &e));
            }
            old.push(to);
        }
        delete_later(old);
        Ok(())
    }

    // ---------- for this crate

    fn hold(&self, kind: &str, id: &Id) -> Result<Hold, Problem> {
        file_name(id)?;
        Hold::wait(&self.data.join("holds").join(format!("{kind}-{id}")))
    }

    fn info_file(&self, task: &Id) -> PathBuf {
        self.data.join("tasks").join(format!("{task}.json"))
    }

    fn info(&self, task: &Id) -> Result<Option<Info>, Problem> {
        let damaged = |e: String| other("Savrion's own data of this task is damaged.", e);
        match fs::read(self.info_file(task)) {
            Ok(b) => serde_json::from_slice(&b).map(Some).map_err(|e| damaged(e.to_string())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(damaged(e.to_string())),
        }
    }

    fn task(&self, task: &Id) -> Result<Task, Problem> {
        let hold = self.hold("task", task)?;
        let info = self.info(task)?.ok_or_else(|| other("This task has no copy of the project.", task))?;
        let snaps = self.data.join("snaps").join(task);
        tree::unlock(&snaps.join("raw.git"));
        tree::unlock(&snaps.join("clean.git"));
        Ok(Task { id: task.clone(), info, hold, copy: self.data.join("copies").join(task), snaps })
    }

    fn tree<'a>(&'a self, t: &'a Task) -> Tree<'a> {
        Tree {
            git: &self.git,
            hold: &t.hold,
            dir: t.snaps.join("raw.git"),
            top: t.copy.clone(),
            excludes: t.info.excludes.clone(),
            odd: t.info.odd.clone(),
            out: t.info.out.clone(),
        }
    }

    /// Git with the line endings and other rules of the project, but without any program of it.
    fn clean<'a>(&'a self, t: &'a Task) -> run::Run<'a> {
        let run = self.git.own(&t.copy).env("GIT_DIR", t.snaps.join("clean.git")).env("GIT_WORK_TREE", &t.copy);
        let run = run.env("GIT_OBJECT_DIRECTORY", t.snaps.join("raw.git").join("objects")).hold(&t.hold);
        t.info.line_ends.iter().fold(run.set("core.symlinks", symlinks()), |r, (name, value)| r.set(name, value))
    }

    /// All snapshots of a task, the newest first. There is always one.
    fn snapshots(&self, t: &Task) -> Result<Vec<(String, State)>, Problem> {
        let log = ["log", "--first-parent", "--format=%H %T %s", LAST];
        let log = self.tree(t).look().args(log).text()?;
        let known = |line: &str| {
            let (commit, rest) = line.split_once(' ')?;
            let (raw, clean) = rest.split_once(" clean ")?;
            Some((commit.to_string(), State { raw: raw.into(), clean: clean.into() }))
        };
        let snapshots: Option<Vec<_>> = log.lines().map(known).collect();
        let damaged = || other("Savrion's own data of this task is damaged.", &log);
        snapshots.filter(|s| !s.is_empty()).ok_or_else(damaged)
    }

    /// The files as they are now, and all snapshots.
    fn now(&self, t: &Task) -> Result<Now, Problem> {
        let tree = self.tree(t);
        let (tracked, snapshots) = both(|| tree.tracked(), || self.snapshots(t))?;
        // Somebody cleaned the copy up after its merge. What it was is in the last snapshot.
        if fs::symlink_metadata(&t.copy).is_err() {
            let last = &snapshots[0].1;
            if self.last_goal(&t.id).is_some_and(|g| g.seen.as_ref() == Some(&last.clean)) {
                return Ok(Now { state: last.clone(), snapshots });
            }
        }
        let before = &snapshots[0].1;

        let found = tree.scan(&tracked)?;
        let raw = tree.take(&tracked, &found)?;
        let clean = if raw == before.raw {
            before.clean.clone()
        } else if t.info.plain {
            raw.clone()
        } else {
            self.to_clean(t, before, &raw, &found)?
        };
        Ok(Now { state: State { raw, clean }, snapshots })
    }

    /// The same files with the line endings that the project wants.
    fn to_clean(&self, t: &Task, before: &State, raw: &str, found: &Scan) -> Result<String, Problem> {
        let (gone, there): (Vec<_>, Vec<_>) =
            self.tree(t).between(&before.raw, raw)?.into_iter().partition(|e| e.state == 'D');
        // Without a carriage return there's nothing to change in a file, unless the project has a rare rule. So nearly
        // always we already have the result, and don't read every file once more.
        let all = has_word(t, &found.rules, &["ident", "encoding"]);
        let files: Vec<&Entry> = there.iter().filter(|e| Mode::of(&e.new_mode) == Mode::File).collect();
        let returns = if all { HashSet::new() } else { self.with_returns(t, &files)? };
        let (other, same): (Vec<_>, Vec<_>) =
            there.iter().partition(|e| all || (Mode::of(&e.new_mode) == Mode::File && returns.contains(&e.new)));
        if other.is_empty() && before.clean == before.raw {
            return Ok(raw.to_string());
        }
        let dir = t.snaps.join("clean.git");
        if tree::known_tree(&dir).as_ref() != Some(&before.clean) {
            self.clean(t).args(["read-tree", &before.clean]).ok()?;
        }
        let none = "0".repeat(raw.len());
        let lines = gone.iter().map(|e| format!("0 {none}\t{}", e.path));
        let lines = lines.chain(same.iter().map(|e| format!("{} {}\t{}", e.new_mode, e.new, e.path)));
        self.clean(t).args(["update-index", "--replace", "-z", "--index-info"]).names(lines).ok()?;
        if !other.is_empty() {
            let add = self.clean(t).args(["update-index", "--add", "--replace", "-z", "--stdin"]);
            add.names(other.iter().map(|e| &e.path)).ok()?;
        }
        tree::write_tree(&dir, self.clean(t))
    }

    /// The objects of these files that have a carriage return in them. Git has the same bytes as the files, and reading
    /// them from Git is much faster: Windows looks at each file again that was written just now.
    fn with_returns(&self, t: &Task, files: &[&Entry]) -> Result<HashSet<String>, Problem> {
        let mut found = HashSet::new();
        if files.is_empty() {
            return Ok(found);
        }
        let ids: String = files.iter().map(|e| format!("{}\n", e.new)).collect();
        let ask = self.tree(t).look().args(["cat-file", "--batch"]).input(ids);
        let (code, err) = ask.stream(|out| {
            let mut out = std::io::BufReader::with_capacity(1 << 16, out);
            let mut head = Vec::new();
            loop {
                head.clear();
                if out.read_until(b'\n', &mut head)? == 0 {
                    return Ok(());
                }
                // `<object> blob <size>`, then the bytes and a new line.
                let text = String::from_utf8_lossy(&head).into_owned();
                let parts: Vec<&str> = text.split_whitespace().collect();
                let Some(size) = parts.get(2).and_then(|s| s.parse::<u64>().ok()) else {
                    return Err(std::io::Error::other(text));
                };
                let mut bytes = (&mut out).take(size + 1);
                let mut has = false;
                loop {
                    let part = bytes.fill_buf()?;
                    if part.is_empty() {
                        break;
                    }
                    has |= part.contains(&b'\r');
                    let n = part.len();
                    bytes.consume(n);
                }
                if has {
                    found.insert(parts[0].to_string());
                }
            }
        })?;
        if code != 0 {
            return Err(problem(ProblemKind::Git, "Git can't read the saved files of this task.", Some(err)));
        }
        Ok(found)
    }

    /// A snapshot, or the last one when nothing changed since.
    fn save_now(&self, t: &Task, now: &Now) -> Result<String, Problem> {
        let (last, before) = &now.snapshots[0];
        if now.state == *before { Ok(last.clone()) } else { self.save(t, &now.state, Some(last)) }
    }

    /// All snapshots are one row, also after a restore. So none of them ever gets lost.
    fn save(&self, t: &Task, s: &State, parent: Option<&str>) -> Result<String, Problem> {
        let tree = self.tree(t);
        let commit = tree.commit(&s.raw, parent, &format!("clean {}\n", s.clean))?;
        tree::point(&tree.dir, LAST, &commit)?;
        Ok(commit)
    }

    /// Which of these names were ignored by the `.gitignore` files in that tree.
    fn ignored_then(&self, t: &Task, tree: &str, names: &[String]) -> Result<Vec<String>, Problem> {
        let scratch = t.snaps.join("ignore");
        delete(&scratch)?;
        fs::create_dir_all(&scratch).map_err(|e| other("Savrion can't use its own folder.", e))?;
        let git = self.tree(t);
        for f in git.run().args(["ls-tree", "-r", "-z", "--name-only", tree]).list()? {
            if f == ".gitignore" || f.ends_with("/.gitignore") {
                let text = git.run().args(["cat-file", "blob", &format!("{tree}:{f}")]).ok()?;
                text_file(&scratch.join(&f), &String::from_utf8_lossy(&text))?;
            }
        }
        let ask = git.run().cwd(&scratch).env("GIT_WORK_TREE", &scratch);
        let ignored = tree::check_ignore(ask, &["--no-index"], names);
        delete(&scratch)?;
        ignored
    }

    fn mirror(&self, p: &Project) -> PathBuf {
        self.data.join("mirrors").join(format!("{}.git", p.id))
    }

    /// The rules for what a project without a branch leaves out, besides those in the folder itself.
    fn left_out(&self, p: &Project) -> Result<String, Problem> {
        Ok(format!("{FOR_A_MOMENT}{}", self.rules_above(&plain_path(Path::new(&p.folder))?)))
    }

    /// Gives back the kind of numbers the repository uses: nearly always sha1.
    fn prepare_mirror(&self, p: &Project) -> Result<String, Problem> {
        let mirror = self.mirror(p);
        let done = mirror.join("savrion");
        if !done.exists() {
            let ask = ["rev-parse", "--show-object-format"];
            let format = match p.base {
                Some(_) => self.git.user(Path::new(&p.folder)).args(ask).text()?,
                None => "sha1".to_string(),
            };
            tree::new_dir(&mirror, &format, None)?;
            text_file(&mirror.join("info").join("attributes"), EXACT)?;
            text_file(&mirror.join("info").join("exclude"), FOR_A_MOMENT)?;
            text_file(&done, &format)?;
        }
        if p.base.is_none() {
            text_file(&mirror.join("info").join("exclude"), &self.left_out(p)?)?;
        }
        tree::unlock(&mirror);
        fs::read_to_string(done).map_err(|e| other("Savrion can't read its own data of this project.", e))
    }

    /// Brings the base branch into the mirror. Only that branch: an agent has no business with the others. Old commits
    /// are never cleaned up, because copies need them.
    fn fetch(&self, p: &Project, base: &str, hold: &Hold) -> Result<Tip, Problem> {
        let mirror = self.mirror(p);
        let name = format!("refs/heads/{base}");
        let tree = format!("{name}^{{tree}}");
        // With the user's settings, because only they can say that a folder of another account is fine.
        let ask = ["rev-parse", "--path-format=absolute", "--git-common-dir", &name, &tree];
        let out = self.git.user(Path::new(&p.folder)).args(ask).run()?;
        if out.err.contains("unknown revision") {
            return Err(problem(ProblemKind::Git, &format!("The branch {base} is gone."), Some(out.err)));
        }
        if out.code != 0 {
            return Err(run::failed(" rev-parse", &out));
        }
        let said = String::from_utf8_lossy(&out.out).into_owned();
        let mut said = said.lines().map(String::from);
        let mut next = || said.next().unwrap_or_default();
        let (common, commit, of) = (PathBuf::from(next()), next(), next());
        if fs::read_to_string(mirror.join(&name)).is_ok_and(|c| c.trim() == commit) {
            return Ok(Tip { commit, tree: of, common, links: 0 });
        }
        self.make_room(&mirror, base, hold)?;
        let get = self.git.user(&mirror).env("GIT_DIR", &mirror);
        between(get, Path::new(&p.folder), &["--update-shallow"], &format!("+{name}:{name}")).hold(hold).ok()?;
        // The user can have made a commit in between.
        let ask = self.git.own(&mirror).env("GIT_DIR", &mirror).args(["rev-parse", &name, &tree]).text()?;
        let (commit, of) = ask.split_once('\n').unwrap_or((&ask, ""));
        Ok(Tip { commit: commit.trim().into(), tree: of.trim().into(), common, links: 0 })
    }

    /// A mirror can have a branch of long ago whose name is now a folder of others, such as `login` and `login/new`. Git
    /// can't have both. Only the name goes: its commits stay, because copies need them.
    fn make_room(&self, mirror: &Path, base: &str, hold: &Hold) -> Result<(), Problem> {
        let git = || self.git.own(mirror).env("GIT_DIR", mirror);
        let had = git().args(["for-each-ref", "--format=%(refname)", "refs/heads"]).text()?;
        let new = merge::lower(format!("refs/heads/{base}"));
        for old in had.lines() {
            let name = merge::lower(old);
            if old != format!("refs/heads/{base}") && (within(&name, &new) || within(&new, &name)) {
                git().args(["update-ref", "-d", old]).hold(hold).ok()?;
            }
        }
        Ok(())
    }

    fn folder_tree<'a>(&'a self, p: &Project, settings: &Settings, hold: &'a Hold) -> Result<Tree<'a>, Problem> {
        let top = plain_path(Path::new(&p.folder))?;
        let excludes = settings.get("core.excludesfile").cloned();
        Ok(Tree { git: &self.git, hold, dir: self.mirror(p), top, excludes, odd: vec![], out: vec![] })
    }

    /// A folder without Git: saves how it is now in our own history of it. Only reads in the folder.
    fn look_at_folder(&self, p: &Project, settings: &Settings, hold: &Hold) -> Result<Tip, Problem> {
        let tree = self.folder_tree(p, settings, hold)?;
        if self.data.starts_with(&tree.top) {
            let text = "Savrion keeps its own files somewhere in this folder. Choose a smaller folder.";
            return Err(other(text, self.data.display()));
        }
        let log = ["log", "-1", "--format=%H %T", FOLDER];
        let (tracked, last) = both(|| tree.tracked(), || tree.look().args(log).run())?;
        let found = tree.scan(&tracked)?;
        let now = tree.take(&tracked, &found)?;
        let last = String::from_utf8_lossy(&last.out).trim().to_string();
        let last = last.split_once(' ');
        let commit = match last {
            Some((commit, of)) if of == now => commit.to_string(),
            _ => {
                let commit = tree.commit(&now, last.map(|l| l.0), "Your folder\n")?;
                tree.run().args(["update-ref", FOLDER, &commit]).ok()?;
                commit
            }
        };
        Ok(Tip { commit, tree: now, common: PathBuf::new(), links: found.links.len() })
    }

    fn settings(&self, folder: &Path) -> Result<Settings, Problem> {
        Ok(self.all_settings(folder)?.into_iter().collect())
    }

    /// Also each one that is there more than once, in the order of Git: the last one counts.
    fn all_settings(&self, folder: &Path) -> Result<Vec<(String, String)>, Problem> {
        if !folder.is_dir() {
            return Err(gone("The folder of this project is gone.", folder));
        }
        let list = self.git.user(folder).args(["config", "--list", "-z"]).list()?;
        Ok(list.iter().filter_map(|l| l.split_once('\n')).map(|(k, v)| (k.into(), v.into())).collect())
    }
}

/// Files that Office and Windows put next to yours for a while. Only left out in folders without Git.
const FOR_A_MOMENT: &str = "~$*\n.~lock.*#\nThumbs.db\ndesktop.ini\n.DS_Store\n";

/// Only objects, and nothing else that a fetch does on the side.
const FETCH: [&str; 6] =
    ["fetch", "-q", "--no-tags", "--no-write-fetch-head", "--no-recurse-submodules", "--no-auto-maintenance"];

/// Gets objects from another Git folder on this computer. It reads exactly that folder, with the program that Git has for it,
/// also when settings have another address or program for this path. Git gets a name that is new for each call, and only our
/// own rule says which path it stands for. As variables: a path can have an `=` in it.
fn between<'a>(git: Run<'a>, from: &Path, more: &[&str], what: &str) -> Run<'a> {
    let name = format!("savrion-{:016x}", std::hash::BuildHasher::hash_one(&std::hash::RandomState::new(), 0));
    let mut rule = std::ffi::OsString::from("url.");
    rule.push(from);
    rule.push(".insteadOf");
    let git = git.env("GIT_ALLOW_PROTOCOL", "file").env("GIT_CONFIG_COUNT", "1");
    let git = git.env("GIT_CONFIG_KEY_0", rule).env("GIT_CONFIG_VALUE_0", &name);
    git.args(FETCH).args(["--upload-pack", "git-upload-pack"]).args(more).args([name.as_str(), what])
}

/// Windows only lets administrators make links, so there they are small files with the target in it.
fn symlinks() -> &'static str {
    if cfg!(windows) { "false" } else { "true" }
}

/// What the user should know before a task begins.
fn notes(t: &Task, tracked: &scan::Tracked, found: &Scan, links: usize) -> Vec<String> {
    let count = |mode| tracked.names.values().filter(|m| **m == mode).count();
    let many = |n: usize, one: &str| if n == 1 { format!("1 {one}") } else { format!("{n} {one}s") };
    let mut notes = Vec::new();
    if count(Mode::Link) > 0 {
        let n = many(count(Mode::Link), "link");
        notes.push(format!(
            "This project has {n}. The task sees each as a small text file, and can't merge changes to them."
        ));
    }
    if count(Mode::Submodule) > 0 {
        let n = many(count(Mode::Submodule), "submodule");
        notes.push(format!(
            "This project has {n}. Their files aren't in the task's copy, and changes to them can't be merged."
        ));
    }
    if has_word(t, &found.rules, &["filter="]) {
        notes.push(
            "Some files are kept by Git LFS or another filter. The task only sees a short placeholder for them, \
                    and can't merge changes to them."
                .into(),
        );
    }
    if links > 0 {
        let n = many(links, "link");
        notes.push(format!(
            "This folder has {n} to other places. The task doesn't see what's behind them, and can't write there."
        ));
    }
    notes
}

/// If one of these words is in a file with rules for Git, in the copy or of the user.
fn has_word(t: &Task, rules: &[String], words: &[&str]) -> bool {
    let files = rules.iter().map(|r| t.copy.join(r)).chain([t.snaps.join("clean.git").join("info").join("attributes")]);
    files.into_iter().any(|f| match computer::read_plain(&f) {
        Ok(text) => words.iter().any(|w| String::from_utf8_lossy(&text).contains(w)),
        Err(e) => e.kind() != std::io::ErrorKind::NotFound,
    })
}

// ---------- small things

fn problem(kind: ProblemKind, text: &str, detail: Option<String>) -> Problem {
    Problem { kind, text: text.into(), detail }
}

/// The window offers to find it then.
fn gone(text: &str, folder: &Path) -> Problem {
    problem(ProblemKind::FolderGone, text, Some(folder.display().to_string()))
}

fn other(text: &str, detail: impl ToString) -> Problem {
    problem(ProblemKind::Other, text, Some(detail.to_string()))
}

/// Ids become names of folders, so nothing in them may lead somewhere else.
fn file_name(id: &str) -> Result<(), Problem> {
    let fine = |b: u8| b.is_ascii_alphanumeric() || b == b'-' || b == b'_';
    if id.is_empty() || id.len() > 64 || !id.bytes().all(fine) {
        return Err(other("This isn't a valid id.", format!("{id:?}")));
    }
    Ok(())
}

/// A whole path with the separators of this system, and without `\\?\` in front, which Git doesn't know.
fn plain_path(p: &Path) -> Result<PathBuf, Problem> {
    let p = p.to_string_lossy();
    let p = match p.strip_prefix(r"\\?\UNC\") {
        Some(rest) => format!(r"\\{rest}"),
        None => p.strip_prefix(r"\\?\").unwrap_or(&p).to_string(),
    };
    std::path::absolute(p).map_err(|e| other("This isn't a valid folder.", e))
}

/// Writes a small file of ours, whole or not at all.
fn text_file(path: &Path, text: &str) -> Result<(), Problem> {
    let failed =
        |e: std::io::Error| other("Savrion can't write in its own folder.", format!("{}: {e}", path.display()));
    if fs::read(path).is_ok_and(|b| b == text.as_bytes()) {
        return Ok(());
    }
    computer::save(path, text.as_bytes()).map_err(failed)
}

/// A folder of ours. Never follows a link in it.
fn delete(folder: &Path) -> Result<(), Problem> {
    let mut tries = 0;
    loop {
        let gone = match fs::symlink_metadata(folder) {
            Err(_) => return Ok(()),
            Ok(m) if m.is_dir() => fs::remove_dir_all(folder),
            Ok(_) => fs::remove_dir(folder).or_else(|_| fs::remove_file(folder)),
        };
        tries += 1;
        match gone {
            Ok(()) => return Ok(()),
            Err(e) if tries == 10 => {
                return Err(still_open(folder, &e));
            }
            Err(_) => std::thread::sleep(Duration::from_millis(100)),
        }
    }
}

fn still_open(folder: &Path, e: &std::io::Error) -> Problem {
    let text = "Files of this task are still open in another program. Close it and try again.";
    problem(ProblemKind::FolderBusy, text, Some(format!("{}: {e}", folder.display())))
}

/// A journal is written as `<id>.new` and then renamed. A `.new` that is still there was cut off while being written, so
/// its merge never changed a file: it can go. Only one engine runs, so no merge is writing one now.
fn half_journals(journal: &Path) {
    for e in fs::read_dir(journal).into_iter().flatten().flatten() {
        let path = e.path();
        let plain = e.file_type().is_ok_and(|t| t.is_file());
        if plain && path.extension().is_some_and(|x| x == "new") {
            let _ = fs::remove_file(&path);
        }
    }
}

/// Deletes these from the trash, one at a time and after everything else the computer has to do. What doesn't work now, works
/// after the next start. Only these: something else in there can still be in use.
fn delete_later(old: Vec<PathBuf>) {
    static ONE: Mutex<()> = Mutex::new(());
    std::thread::spawn(move || {
        let _one = ONE.lock();
        sys::after_others();
        for folder in old {
            let _ = delete(&folder);
        }
    });
}
