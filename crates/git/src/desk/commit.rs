//! One commit of exactly what a task changed, in the user's own repository. Only when they ask for it.
//!
//! What they changed themselves stays in the folder as it is, not committed. What they staged stays staged. No hooks run and
//! nothing is signed, as with a merge.

use super::blend::{There, Want, by_name, conflicts, taken, under_another};
use super::book::Side;
use super::look::outside;
use super::{DAMAGED, Desk, Did, Room};
use crate::merge::who;
use crate::push::{key_file, new_key};
use crate::run::Run;
use crate::{Git, is_env, other, problem};
use protocol::{FileChange, Id, LeftAlone, Lines, Problem, ProblemKind};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// What a commit would be. `did.state` names it.
pub struct Draft {
    pub branch: String,
    pub did: Did,
    pub left: Vec<LeftAlone>,
}

pub struct Committed {
    pub commit: String,
    pub branch: String,
    pub lines: Lines,
}

/// One file of it: what the branch gets, and what the user's list of staged files gets.
struct Part {
    path: String,
    commit: There,
    staged: There,
}

struct Parts {
    head: Option<String>,
    files: Vec<Part>,
    entries: Vec<String>,
}

const MINE: &str = "You have other changes in the same lines that aren't committed.";
const STAGED: &str = "You staged other changes in the same lines.";
const KEYS: &str = "It's for keys or passwords, so it stays out of the commit.";
const OUT: &str = "The project leaves it out (.gitignore), so it stays out of the commit.";
const ELSEWHERE: &str = "It's outside the folder of the project, so it stays out of the commit.";
const INSIDE: &str = "It's in another repository inside this one. Commit it there.";
const PLACE: &str = "The branch has something else where this file goes, and this task didn't take that away.";
const CONFLICT: &str = "Git still has a conflict in this file that you didn't solve.";
const MAYBE: &str = "Savrion isn't sure that this task changed it.";
const CHANGED: &str = "The branch or your staged files changed. Check them and try committing again.";

#[test]
fn a_merge_into_the_users_commit_respects_new_staging_and_head() {
    let dir = tempfile::tempdir().unwrap();
    let top = dir.path().join("shop");
    fs::create_dir(&top).unwrap();
    let git = Git::new(dir.path().join("data")).unwrap();
    let ask = |args: &[&str]| git.git.user(&top).args(args).text().unwrap();
    ask(&["init", "-q", "-b", "main"]);
    ask(&["config", "user.name", "Jan"]);
    ask(&["config", "user.email", "jan@example.invalid"]);
    let file = top.join("file");
    fs::write(&file, "base").unwrap();
    ask(&["add", "file"]);
    ask(&["commit", "-qm", "base"]);
    let desk = Desk { key: "project".into(), top: top.clone() };
    let task = "task".to_string();
    git.sit(&desk, &task).unwrap();
    git.desk_look(&desk, Some(&task)).unwrap();
    let names = ["file".to_string()];
    git.desk_begin(&desk, &task, "edit", &names).unwrap();
    fs::write(&file, "agent").unwrap();
    git.desk_end(&desk, &task, "edit", &names).unwrap();
    let room = git.room(&desk).unwrap();
    let (parts, _) = room.parts(&task, &[]).unwrap();
    let base = ask(&["rev-parse", "HEAD"]);
    fs::write(&file, "mine").unwrap();
    ask(&["add", "file"]);
    fs::write(&file, "agent").unwrap();
    assert!(room.commit("main", &parts, "task").is_err());
    assert_eq!(ask(&["show", ":file"]), "mine");
    assert_eq!(ask(&["rev-parse", "HEAD"]), base);
    ask(&["commit", "-qm", "user"]);
    // The index looks just like it did when parts() read it, but HEAD moved.
    ask(&["reset", "-q", &base, "--", "file"]);
    let user = ask(&["rev-parse", "HEAD"]);
    assert!(room.commit("main", &parts, "task").is_err());
    assert_eq!(ask(&["rev-parse", "HEAD"]), user);
    assert_eq!(ask(&["show", ":file"]), "base");

    // The user's commit wins immediately after the stage changes. Its inverse must not be staged.
    ask(&["update-ref", "HEAD", &base, &user]);
    let first = || drop(ask(&["commit", "-qm", "user first"]));
    assert!(room.commit_with("main", &parts, "task", first).is_err());
    assert_eq!(ask(&["log", "-1", "--format=%s"]), "user first");
    assert_eq!(ask(&["show", ":file"]), "agent");
    assert_eq!(ask(&["status", "--porcelain"]), "");
}

impl Git {
    /// Changes nothing in the folder.
    pub fn desk_draft(&self, desk: &Desk, task: &Id) -> Result<Draft, Problem> {
        let mut room = self.room(desk)?;
        room.look(None)?;
        let branch = room.branch()?;
        let mut did = room.did(task, None)?;
        let (parts, left) = room.parts(task, &[])?;
        let has = |name: &String| parts.files.iter().any(|p| p.path == *name);
        did.files.retain(|f: &FileChange| has(&f.path) || f.from.as_ref().is_some_and(has));
        Ok(Draft { branch, did, left })
    }

    /// `seen`: the state of the draft. `leave`: files that stay out.
    pub fn desk_commit(
        &self,
        desk: &Desk,
        task: &Id,
        seen: &str,
        message: &str,
        leave: &[String],
    ) -> Result<Committed, Problem> {
        let mut room = self.room(desk)?;
        room.look(None)?;
        let branch = room.branch()?;
        let did = room.did(task, None)?;
        if did.state != seen {
            return Err(other("The files changed since you looked. Look again, then commit.", ""));
        }
        let mut out = leave.to_vec();
        out.extend(did.files.iter().filter(|f| leave.contains(&f.path)).filter_map(|f| f.from.clone()));
        let (parts, _) = room.parts(task, &out)?;
        if parts.files.is_empty() {
            return Err(other("There is nothing left to commit: everything this task changed is already there.", ""));
        }
        room.commit(&branch, &parts, message)
    }
}

impl Room<'_> {
    fn user(&self) -> Run<'static> {
        self.git.git.user(&self.top)
    }

    /// The branch that is open. An error when a commit can't be made now.
    fn branch(&self) -> Result<String, Problem> {
        let busy = |text: &str, d: String| problem(ProblemKind::FolderBusy, text, Some(d));
        let dirs = self.user().args(["rev-parse", "--path-format=absolute", "--git-dir"]).run()?;
        if dirs.code != 0 {
            return Err(other("This folder has no Git, so there is nothing to commit to.", dirs.err));
        }
        let dot = PathBuf::from(String::from_utf8_lossy(&dirs.out).trim());
        let there = ["MERGE_HEAD", "CHERRY_PICK_HEAD", "REVERT_HEAD", "rebase-merge", "rebase-apply", "index.lock"];
        if let Some(b) = there.iter().find(|b| dot.join(b).exists()) {
            let text = "Git is in the middle of something in your folder. Finish that first, then commit again.";
            return Err(busy(text, dot.join(b).display().to_string()));
        }
        let head = self.user().args(["symbolic-ref", "-q", "--short", "HEAD"]).run()?;
        if head.code != 0 {
            return Err(busy("No branch is open in your folder. Open one first, then commit again.", head.err));
        }
        Ok(String::from_utf8_lossy(&head.out).trim().to_string())
    }

    /// Where this folder is in its repository, such as `packages/web/`. Empty: it's the top.
    pub fn above(&self) -> Result<String, Problem> {
        match crate::above::around(&self.top) {
            Some(_) => self.user().args(["rev-parse", "--show-prefix"]).text(),
            None => Ok(String::new()),
        }
    }

    fn head(&self) -> Result<Option<String>, Problem> {
        let head = self.user().args(["rev-parse", "-q", "--verify", "HEAD"]).run()?;
        Ok((head.code == 0).then(|| String::from_utf8_lossy(&head.out).trim().to_string()))
    }

    /// What would go into a commit, and what can't.
    fn parts(&self, task: &Id, leave: &[String]) -> Result<(Parts, Vec<LeftAlone>), Problem> {
        let (mut sides, mut left) = self.own_sides(task, leave)?;
        let mut parts = Parts { head: self.head()?, files: vec![], entries: vec![] };
        if sides.is_empty() {
            return Ok((parts, left));
        }
        // Use the same commit when blending, building the tree and advancing the branch.
        let heads = match &parts.head {
            Some(h) => self.user().args(["ls-tree", "-r", "-z", h]).list()?,
            None => vec![],
        };
        parts.entries = self.user().args(["ls-files", "-s", "-z"]).list()?;
        let open = conflicts(&parts.entries);
        let (heads, staged) = (by_name(&heads), by_name(&parts.entries));
        sides.retain(|s| {
            let why = match () {
                // Our line for it would tell Git that it's solved.
                () if open.contains(s.0.as_str()) => CONFLICT,
                () if [&heads, &staged].iter().any(|on| under_another(on, &s.0)) => INSIDE,
                () => return true,
            };
            left.push(LeftAlone { path: s.0.clone(), why: why.into() });
            false
        });
        // Git would take away what is in the place of a new file. That is only right for what this task took away itself.
        let goes: HashSet<String> = sides.iter().filter(|s| s.2 == Side::Gone).map(|s| s.0.clone()).collect();
        for on in [&heads, &staged] {
            let taken = taken(on, &goes, sides.iter().filter(|s| s.2 != Side::Gone).map(|s| s.0.as_str()));
            left.extend(taken.iter().map(|p| LeftAlone { path: p.clone(), why: PLACE.into() }));
            sides.retain(|s| !taken.contains(&s.0));
        }
        let there = |on: &HashMap<&str, There>| -> Vec<There> {
            sides.iter().map(|s| on.get(s.0.as_str()).cloned().flatten()).collect()
        };
        let (heads, staged) = (there(&heads), there(&staged));
        let want = |(side, on): (&'_ (String, Side, Side), &There)| {
            (side.0.clone(), on.clone(), side.1.clone(), side.2.clone())
        };
        let blend = |on: &[There]| {
            let all: Vec<_> = sides.iter().zip(on).map(want).collect();
            let wants: Vec<Want> = all
                .iter()
                .map(|(p, on, a, b)| Want { path: p, on: on.clone(), before: a.clone(), after: b.clone() })
                .collect();
            self.blend(&|| self.user(), &wants)
        };
        let commits = blend(&heads)?;
        // When nothing of it was staged, the list has what the branch has, and keeps having that.
        let lists = if staged == heads { commits.clone() } else { blend(&staged)? };
        let all = sides.iter().zip(heads.into_iter().zip(staged)).zip(commits.into_iter().zip(lists));
        for (((path, ..), (head, was_staged)), (commit, list)) in all {
            let mut no = |why: &str| left.push(LeftAlone { path: path.clone(), why: why.into() });
            let Some(commit) = commit else {
                no(MINE);
                continue;
            };
            if commit == head {
                continue;
            }
            let Some(staged) = (if was_staged == head { Some(commit.clone()) } else { list }) else {
                no(STAGED);
                continue;
            };
            parts.files.push(Part { path: path.clone(), commit, staged });
        }
        Ok((parts, left))
    }

    /// The files this task changed, as they were without it and as it left them. And the ones that may never go into a
    /// commit, with why.
    #[allow(clippy::type_complexity)]
    pub fn own_sides(
        &self,
        task: &Id,
        leave: &[String],
    ) -> Result<(Vec<(String, Side, Side)>, Vec<LeftAlone>), Problem> {
        let nets = self.nets(task, 0);
        let (mut left, mut sides) = (vec![], vec![]);
        for (path, net) in nets.iter().filter(|(p, _)| !leave.contains(p)) {
            let name = path.rsplit('/').next().unwrap_or(path).to_lowercase();
            let why = match net.lost() {
                _ if outside(path) => Some(ELSEWHERE),
                _ if self.in_another(path) => Some(INSIDE),
                _ if is_env(&name) || key_file(&name) => Some(KEYS),
                _ if net.out => Some(OUT),
                Some(why) => Some(why.words()),
                None if self.has_damage(net) => Some(DAMAGED),
                None => net.maybe.then_some(MAYBE),
            };
            if let Some(why) = why {
                left.push(LeftAlone { path: path.clone(), why: why.into() });
                continue;
            }
            let (before, after) = self.ends(net)?;
            if before != after {
                sides.push((path.clone(), before, after));
            }
        }
        // All of them in one go, a few hundred at a time: a file can be 100 MB.
        let mut keys = vec![];
        for some in sides.chunks(200) {
            let ids = |s: &Side| if let Side::Blob(id) = s { Some(id.clone()) } else { None };
            let of: Vec<(Option<String>, Option<String>)> = some.iter().map(|s| (ids(&s.1), ids(&s.2))).collect();
            let all: Vec<&str> = of.iter().flat_map(|(a, b)| [a, b]).flatten().map(String::as_str).collect();
            let mut bytes = self.bytes(&all)?.into_iter();
            for ((path, ..), (a, b)) in some.iter().zip(&of) {
                let was = a.as_ref().and_then(|_| bytes.next()).unwrap_or_default();
                let is = b.as_ref().and_then(|_| bytes.next()).unwrap_or_default();
                if new_key(&was, &is) {
                    keys.push(path.clone());
                }
            }
        }
        sides.retain(|s| !keys.contains(&s.0));
        let why = "It has a key in it, so it stays out of the commit.";
        left.extend(keys.into_iter().map(|path| LeftAlone { path, why: why.into() }));
        Ok((sides, left))
    }

    /// If there's a repository of its own between this folder and the file, also one that the project doesn't know of.
    fn in_another(&self, path: &str) -> bool {
        path.match_indices('/').any(|(i, _)| std::fs::symlink_metadata(self.top.join(&path[..i]).join(".git")).is_ok())
    }

    fn commit(&self, branch: &str, plan: &Parts, message: &str) -> Result<Committed, Problem> {
        self.commit_with(branch, plan, message, || {})
    }

    fn commit_with(
        &self,
        branch: &str,
        plan: &Parts,
        message: &str,
        after_staging: impl FnOnce(),
    ) -> Result<Committed, Problem> {
        let who = who(&self.git.settings(&self.top)?)?;
        let (head, parts) = (&plan.head, &plan.files);
        let put = ["update-index", "--add", "--replace", "-z", "--index-info"];
        // A list of our own, so nothing the user staged comes along.
        let list = self.dir.join("commit.index");
        let _ = std::fs::remove_file(&list);
        let ours = || self.user().env("GIT_INDEX_FILE", &list);
        let nothing = ours().args(["read-tree", "--empty"]).ok().and_then(|_| ours().args(["write-tree"]).text())?;
        if let Some(h) = head {
            ours().args(["read-tree", h]).ok()?;
        }
        let none = "0".repeat(nothing.len());
        let above = self.above()?;
        let line =
            |path: &String, what: &There| format!("{}\t{above}{path}", what.clone().unwrap_or(format!("0 {none}")));
        ours().args(put).names(parts.iter().map(|p| line(&p.path, &p.commit))).ok()?;
        let tree = ours().args(["write-tree"]).text()?;
        fs::remove_file(&list).map_err(index_error)?;

        // A tree cannot represent unresolved conflicts. Update a copy of this worktree's real
        // index instead, letting Git preserve unrelated entries, including their conflict stages.
        let ask = ["rev-parse", "--path-format=absolute", "--git-path", "index"];
        let index = PathBuf::from(self.user().args(ask).text()?);
        let expected = read_index(&index).map_err(index_error)?;
        if let Some(bytes) = &expected {
            fs::write(&list, bytes).map_err(index_error)?;
        }
        if ours().args(["ls-files", "-s", "-z"]).list()? != plan.entries {
            return Err(problem(ProblemKind::FolderBusy, CHANGED, None));
        }
        ours().args(put).names(parts.iter().map(|p| line(&p.path, &p.staged))).ok()?;
        let target = fs::read(&list).map_err(index_error)?;
        let _ = fs::remove_file(&list);
        let git =
            if self.git.programs_allowed(&self.top) { self.user() } else { self.user().set("commit.gpgSign", "false") };
        let save = git.args(["commit-tree", &tree]).args(head.iter().flat_map(|h| ["-p", h])).args(["-F", "-"]);
        let commit = who.into_iter().fold(save, |r, (n, v)| r.env(n, v)).input(message).text()?;

        // The list first. If the computer stops in between, the user sees the work as staged, and nothing is gone.
        let same_branch = || Ok::<_, Problem>(self.branch()? == branch && self.head()? == *head);
        if !same_branch()? {
            return Err(problem(ProblemKind::FolderBusy, CHANGED, None));
        }
        replace_index(&index, expected.as_deref(), Some(&target))?;
        after_staging();
        let name = format!("refs/heads/{branch}");
        let why = format!("commit: {}", message.lines().next().unwrap_or_default());
        // Only when the branch is still where we think it is.
        let point = ["update-ref", "-m", &why, &name, &commit, head.as_deref().unwrap_or(&none)];
        if let Err(p) = self.user().args(point).ok() {
            // Someone else may already have committed these staged files.
            if same_branch()? {
                replace_index(&index, Some(&target), expected.as_deref())?;
            }
            return Err(p);
        }
        let mut lines = Lines::default();
        let before = head.as_deref().unwrap_or(&nothing);
        let count = ["diff-tree", "-r", "-z", "--no-renames", "--numstat", before, &commit];
        for c in self.user().args(count).list()? {
            let mut n = c.split('\t').map(|n| n.parse().unwrap_or(0));
            lines.files += 1;
            lines.added += n.next().unwrap_or(0);
            lines.removed += n.next().unwrap_or(0);
        }
        Ok(Committed { commit, branch: branch.into(), lines })
    }
}

fn index_error(e: io::Error) -> Problem {
    problem(ProblemKind::FolderBusy, "Git couldn't update the staged files. Try again.", Some(e.to_string()))
}

fn read_index(path: &Path) -> io::Result<Option<Vec<u8>>> {
    match fs::symlink_metadata(path) {
        Ok(m) if m.is_file() => fs::read(path).map(Some),
        Ok(_) => Err(io::Error::other("The Git index isn't a regular file.")),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// Take Git's lock only for the comparison and atomic rename. On rollback an absent original
/// index (a new repository) becomes absent again only if nobody has staged anything since.
fn replace_index(path: &Path, expected: Option<&[u8]>, target: Option<&[u8]>) -> Result<(), Problem> {
    let lock = path.with_extension("lock");
    let mut file = fs::File::create_new(&lock).map_err(index_error)?;
    let result = (|| {
        if read_index(path).map_err(index_error)?.as_deref() != expected {
            return Err(problem(ProblemKind::FolderBusy, CHANGED, None));
        }
        let Some(bytes) = target else {
            return fs::remove_file(path).map_err(index_error);
        };
        file.write_all(bytes).and_then(|()| file.sync_all()).map_err(index_error)?;
        drop(file);
        computer::rename(&lock, path).map_err(index_error)
    })();
    if result.is_err() || target.is_none() {
        fs::remove_file(lock).map_err(index_error)?;
    }
    result
}
