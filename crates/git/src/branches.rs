//! The branches of the user's own repository: which there are, opening another one in their folder, and making one.
//!
//! Work is never lost. All checks come first, and Git itself does the change, without force. A file with a change that isn't
//! committed is never written over, also not one that `.gitignore` leaves out. When Git stops halfway, the files that it had
//! changed go back. Nothing is put in a stash and no branch is ever removed.
//!
//! Names come from other people's repositories, so a name is only used when Git says that branch is there, and always behind
//! `--` or as a whole `refs/...`.

use crate::merge::{link_before, lower, named, not_open, patient, remove_empty, taken};
use crate::planted::Planted;
use crate::run::{self, Hold, Out};
use crate::scan::Mode;
use crate::tree::{Entry, within};
use crate::{Git, branch_name, plain_path, problem};
use protocol::{BranchInfo, BranchOpened, BranchRef, Branches, Id, Problem, ProblemKind, Project};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

/// What the user chose.
pub enum Open<'a> {
    There(&'a BranchRef),
    New(&'a str),
}

/// What is known before the branches are compared.
struct Seen {
    /// None: a commit is open, and no branch.
    open: Option<String>,
    all: Vec<BranchInfo>,
    /// The one that is meant, and its newest commit.
    branch: Option<BranchInfo>,
    to: Option<String>,
    /// The commit that is open.
    at: Option<String>,
    /// Files with work that isn't committed.
    changed: HashSet<String>,
    planted: Planted,
}

/// Up to so many files it's quicker to ask Git about these than about all: each name costs a look through the whole list.
const FEW: usize = 10;

const HEADS: &str = "refs/heads/";
const REMOTES: &str = "refs/remotes/";

/// What Git leaves in its folder while it's halfway, and what that is called.
const HALF: [(&str, &str); 7] = [
    ("MERGE_HEAD", "A merge"),
    ("rebase-merge", "A rebase"),
    ("rebase-apply", "A rebase"),
    ("CHERRY_PICK_HEAD", "A cherry-pick"),
    ("REVERT_HEAD", "A revert"),
    ("sequencer", "A cherry-pick or revert"),
    ("BISECT_LOG", "A bisect"),
];

impl Git {
    /// Only reads, and asks nothing of the internet. A name that isn't text is left out: nobody could choose it here.
    pub fn branches(&self, project: &Project) -> Result<Branches, Problem> {
        if project.base.is_none() {
            return Ok(Branches { open: None, list: vec![] });
        }
        let top = plain_path(Path::new(&project.folder))?;
        Ok(Branches { open: self.open_head(project)?, list: self.all_branches(project, &top)? })
    }

    fn all_branches(&self, project: &Project, top: &Path) -> Result<Vec<BranchInfo>, Problem> {
        Ok(self.open_and_all(project, top)?.1)
    }

    /// The branch that is open, and all of them.
    fn open_and_all(&self, project: &Project, top: &Path) -> Result<(Option<String>, Vec<BranchInfo>), Problem> {
        let open = self.open_ref(top)?;
        let format = "--format=%(refname)%00%(upstream)%00%(symref)%00%(worktreepath)%00";
        let ask = ["for-each-ref", "--sort=-committerdate", format, HEADS, REMOTES];
        let said = self.git.user(top).args(ask).ok()?;
        let said: Vec<&[u8]> = said.split(|b| *b == 0).collect();
        let text = |b: &[u8]| std::str::from_utf8(b).ok().map(|s| s.trim_start_matches('\n').to_string());
        let (mut here, mut there) = (vec![], vec![]);
        for one in said.chunks_exact(4) {
            let (Some(name), Some(upstream)) = (text(one[0]), text(one[1])) else { continue };
            // Such as `origin/HEAD`, which only says which one is the main one.
            if !one[2].is_empty() {
                continue;
            }
            match name.strip_prefix(HEADS) {
                Some(short) => {
                    let at = String::from_utf8_lossy(one[3]).into_owned();
                    let elsewhere = Some(at).filter(|a| !a.is_empty() && open.as_deref() != Some(short));
                    here.push((BranchInfo { name: short.into(), remote: None, elsewhere }, upstream, there.len()));
                }
                None => there.push((name, here.len())),
            }
        }
        // The name of a remote can have a `/` in it, so only the settings say where it ends.
        let mut remotes: Vec<String> = self.remotes(project)?.into_iter().map(|(n, _)| n).collect();
        remotes.sort_by_key(|r| std::cmp::Reverse(r.len()));
        let known: HashSet<&str> = here.iter().map(|(_, up, _)| up.as_str()).collect();
        let loose: HashSet<&str> = here.iter().filter(|h| h.1.is_empty()).map(|h| h.0.name.as_str()).collect();
        let only = |full: &str| {
            let short = full.strip_prefix(REMOTES)?;
            let (remote, name) =
                remotes.iter().find_map(|r| Some((r, short.strip_prefix(r.as_str())?.strip_prefix('/')?)))?;
            // It's here as well, also when it was pushed without telling Git to remember that.
            let same = known.contains(full) || loose.contains(name);
            (!same).then(|| BranchInfo { name: name.into(), remote: Some(remote.clone()), elsewhere: None })
        };
        // `for-each-ref` sorts both kinds together, and that order stays.
        let mut all: Vec<((usize, usize), BranchInfo)> =
            there.iter().enumerate().filter_map(|(i, (name, before))| Some(((*before, i), only(name)?))).collect();
        all.extend(here.iter().enumerate().map(|(i, (b, _, before))| ((i, *before), b.clone())));
        all.sort_by_key(|((here, there), _)| here + there);
        Ok((open, all.into_iter().map(|(_, b)| b).collect()))
    }

    /// The branch that is open, by its whole name. Not with `--short`: when a tag has the same name, Git makes that longer.
    pub(crate) fn open_ref(&self, top: &Path) -> Result<Option<String>, Problem> {
        let head = self.git.user(top).args(["symbolic-ref", "-q", "HEAD"]).run()?;
        if head.code > 1 {
            return Err(run::failed(" symbolic-ref", &head));
        }
        let name = String::from_utf8_lossy(&head.out);
        Ok(name.trim_end_matches(['\n', '\r']).strip_prefix(HEADS).map(String::from))
    }

    /// Where a new task begins. One that is only on a remote becomes a branch here too, because the work has to go back to
    /// something. No file of the user changes. Gives its name.
    pub fn begin_at(&self, project: &Project, branch: &BranchRef) -> Result<String, Problem> {
        if project.base.is_none() {
            return Err(no_branches());
        }
        let hold = self.hold("project", &project.id)?;
        let top = plain_path(Path::new(&project.folder))?;
        let all = self.all_branches(project, &top)?;
        self.here(&all, &top, self.find(&all, &top, branch)?, &hold)?;
        Ok(branch.name.clone())
    }

    /// The one that is meant, only when it's there. One of a remote can have come here since the user saw the list, also by
    /// another task that began there at the same moment: then it's that one.
    fn find(&self, all: &[BranchInfo], top: &Path, branch: &BranchRef) -> Result<BranchInfo, Problem> {
        let same = |remote: &Option<String>| all.iter().find(|b| b.name == branch.name && b.remote == *remote).cloned();
        if let Some(found) = same(&branch.remote) {
            return Ok(found);
        }
        if let (Some(remote), Some(found)) = (&branch.remote, same(&None)) {
            let ask = ["for-each-ref", "--format=%(upstream)", &format!("{HEADS}{}", branch.name)];
            if self.git.user(top).args(ask).text()? == format!("{REMOTES}{remote}/{}", branch.name) {
                return Ok(found);
            }
        }
        Err(gone(&branch.name))
    }

    /// Makes sure that this branch is on this computer. Another folder can have it open.
    fn here(&self, all: &[BranchInfo], top: &Path, found: BranchInfo, hold: &Hold) -> Result<BranchInfo, Problem> {
        let Some(remote) = &found.remote else { return Ok(found) };
        if branch_name(&found.name).is_err() {
            let text = format!(
                "Git can't make a branch with the name {} on this computer. Ask whoever made it for another name.",
                found.name
            );
            return Err(problem(ProblemKind::Git, &text, None));
        }
        self.free_name(all, &found.name)?;
        let from = format!("{REMOTES}{remote}/{}", found.name);
        let make = self.git.user(top).args(["branch", "-q", "--track", "--", &found.name, &from]).hold(hold).run()?;
        if make.code != 0 {
            return Err(run::failed(" branch", &make));
        }
        Ok(BranchInfo { remote: None, ..found })
    }

    /// Git can't have two branches where one is a folder of the other, and on Windows also not two that differ in capitals.
    fn free_name(&self, all: &[BranchInfo], name: &str) -> Result<(), Problem> {
        let new = lower(name);
        for b in all.iter().filter(|b| b.remote.is_none()) {
            let old = lower(&b.name);
            let text = if old == new {
                format!("You already have a branch called {}. Open that one, or choose another name.", b.name)
            } else if within(&old, &new) || within(&new, &old) {
                format!(
                    "You have a branch called {}, and Git can't have {name} next to it. Choose another name.",
                    b.name
                )
            } else {
                continue;
            };
            return Err(problem(ProblemKind::Taken, &text, None));
        }
        Ok(())
    }

    /// Opens a branch in the user's folder, or makes one there.
    ///
    /// `desks`: the logs of the projects that work in this folder. No message of a task goes to its agent while we have
    /// those. `free` says if a task works there already, and is asked when none can begin anymore.
    pub fn open_branch(
        &self,
        project: &Project,
        what: Open,
        desks: &[Id],
        free: impl Fn() -> Result<(), Problem>,
    ) -> Result<BranchOpened, Problem> {
        if project.base.is_none() {
            return Err(no_branches());
        }
        // In the same order as `desk/send.rs`: first these, then the project.
        let mut desks: Vec<&Id> = desks.iter().collect();
        desks.sort();
        desks.dedup();
        let _desks = desks.into_iter().map(|d| self.hold("desk", d)).collect::<Result<Vec<_>, _>>()?;
        let hold = self.hold("project", &project.id)?;
        free()?;
        self.repair_held(project, &hold)?;
        let top = plain_path(Path::new(&project.folder))?;
        let seen = self.see(project, &top, &what)?;
        self.open_seen(project, &top, what, seen, &hold)
    }

    /// The rest of [`Git::open_branch`], once this is known.
    fn open_seen(
        &self,
        project: &Project,
        top: &Path,
        what: Open,
        seen: Seen,
        hold: &Hold,
    ) -> Result<BranchOpened, Problem> {
        let Seen { open, all, branch, to, at, changed, planted } = seen;
        let done = |branch: &str, stuck: Vec<String>| BranchOpened {
            branch: branch.into(),
            along: changed.len() as u32,
            stuck,
        };
        let branch = match (what, branch) {
            (Open::New(name), _) => {
                self.free_name(&all, name)?;
                let make = self.git.user(top).args(["switch", "-q", "--no-track", "-c", name]);
                // Without a commit yet there is nothing to begin at.
                let out = make.args(&at).hold(hold).run()?;
                if self.open_ref(top)?.as_deref() != Some(name) {
                    return Err(as_it_was("make", &out));
                }
                return Ok(done(name, vec![]));
            }
            (Open::There(branch), None) => return Err(gone(&branch.name)),
            (_, Some(branch)) => branch,
        };
        if branch.remote.is_none() && open.as_deref() == Some(&*branch.name) {
            return Ok(done(&branch.name, vec![]));
        }
        // For Git `-` is the branch before this one, and `@` the one that is open, also after `--`.
        if matches!(&*branch.name, "-" | "@") {
            let text = format!(
                "Git can't open a branch with the name {0}, because {0} means something else to it. Give it another name with Git first.",
                branch.name
            );
            return Err(problem(ProblemKind::Git, &text, None));
        }
        let Some(at) = at else {
            let text = "The branch that is open has no commit yet. Commit what you have first, then open another one.";
            return Err(problem(ProblemKind::Git, text, None));
        };
        if open.is_none() {
            self.nothing_loose(top, &at)?;
        }

        let to = to.ok_or_else(|| gone(&branch.name))?;
        let ask = ["diff-tree", "-r", "-z", "--no-renames", "--raw", &at, &to];
        // This one only compares two commits, and opens no file of the folder.
        let files = self.git.user(top).knowing(planted).args(ask).list()?;
        let files: Vec<Entry> = files.chunks_exact(2).filter_map(|c| Entry::new(&c[0], &c[1])).collect();
        run::both(
            || self.nothing_lost(top, &branch.name, &files, &changed),
            || self.all_here(top, &branch.name, &files),
        )?;
        // A file that isn't there has nobody that holds it: with a sparse checkout Git leaves many out.
        let there: Vec<Entry> = files.iter().filter(|e| is_there(top, &e.path)).cloned().collect();
        not_open(top, &there)?;
        let found = self.no_planted(top, &files, Some(&to), hold)?;

        // Only now, so a refusal leaves nothing behind.
        open_elsewhere(&branch)?;
        let info = self.here(&all, top, branch, hold)?;
        let out = self.switch(top, &info.name, found, hold)?;
        if self.open_ref(top)?.as_deref() == Some(&*info.name) {
            // Git also goes on when another program holds a file.
            let stuck = self.catch_up(top, &files, hold)?;
            return Ok(done(&info.name, stuck));
        }
        // Git looks at the files too, and someone can have saved one just now.
        let refused = out.err.contains("would be overwritten") || out.err.contains("would be removed");
        if refused {
            let names = out.err.lines().filter_map(|l| l.strip_prefix('\t')).map(|l| l.trim().to_string()).collect();
            return Err(would_lose(&info.name, names, vec![]).unwrap_or_else(|| as_it_was("open", &out)));
        }
        let stuck = self.put_back(top, &files, hold)?;
        if stuck.is_empty() {
            // Another folder can have opened it since the look, and then Git says no by itself.
            let now = self.all_branches(project, top).unwrap_or_default();
            now.iter().filter(|b| b.name == info.name && b.remote.is_none()).try_for_each(open_elsewhere)?;
            return Err(as_it_was("open", &out));
        }
        let text = format!(
            "Git stopped halfway, so {} isn't open. These files couldn't go back to how they were, so look at them",
            info.name
        );
        let p = named(ProblemKind::FolderBusy, &text, stuck);
        Err(Problem { detail: p.detail.map(|d| format!("{d}\n{}", out.err)), ..p })
    }

    fn switch(&self, top: &Path, name: &str, found: Planted, hold: &Hold) -> Result<Out, Problem> {
        // Without `--no-overwrite-ignore` Git writes over a file that `.gitignore` leaves out, such as `.env`, and says
        // nothing. `--no-guess`: only this branch, and never one that Git makes up.
        let how = ["switch", "-q", "--no-guess", "--no-overwrite-ignore", "--", name];
        self.git.user(top).knowing(found).args(how).hold(hold).run()
    }

    // ---------- what has to be right first

    /// All that has to be known before the two branches are compared. These only read, so they go beside each other: the look
    /// at all files takes longer than the rest together. It begins after the look for programs that only this repository
    /// names, as each `status` of ours does. That one makes no lock (`GIT_OPTIONAL_LOCKS`), or `not_halfway` could take it for
    /// a Git of somebody else.
    fn see(&self, project: &Project, top: &Path, what: &Open) -> Result<Seen, Problem> {
        if let Open::New(name) = what {
            branch_name(name)?;
        }
        let files = || {
            let planted = self.git.planted(top)?;
            Ok((self.changed_with(top, Some(planted.clone()), &[])?, planted))
        };
        let names = || {
            let (open, all) = self.open_and_all(project, top)?;
            let Open::There(branch) = what else { return Ok((open, all, None, None)) };
            let found = self.find(&all, top, branch)?;
            let from = match &found.remote {
                Some(remote) => format!("{REMOTES}{remote}/{}", found.name),
                None => format!("{HEADS}{}", found.name),
            };
            let to = self.commit_of(top, &from)?;
            Ok((open, all, Some(found), to))
        };
        let here = || {
            self.not_halfway(top)?;
            self.commit_of(top, "HEAD")
        };
        // When more than one of them says no, the first one here is told.
        let (at, ((changed, planted), (open, all, branch, to))) = run::both(here, || run::both(files, names))?;
        Ok(Seen { open, all, branch, to, at, changed, planted })
    }

    fn not_halfway(&self, top: &Path) -> Result<(), Problem> {
        let dot = self.git.user(top).args(["rev-parse", "--path-format=absolute", "--git-dir"]).text()?;
        let dot = PathBuf::from(dot);
        let busy = |text: &str, d: String| Err(problem(ProblemKind::FolderBusy, text, Some(d)));
        if let Some((file, what)) = HALF.iter().find(|(f, _)| dot.join(f).exists()) {
            let text = format!(
                "{what} is half done in this folder. Finish it or call it off first, with Git itself or by asking an agent."
            );
            return busy(&text, dot.join(file).display().to_string());
        }
        if dot.join("index.lock").exists() {
            let text = "Git is busy in this folder. Try again in a moment.";
            return busy(text, dot.join("index.lock").display().to_string());
        }
        // Such as after `git stash pop`, which leaves no other sign.
        let clash = self.git.user(top).args(["ls-files", "-u", "-z"]).list()?;
        let mut clash: Vec<String> = clash.iter().filter_map(|l| Some(l.split_once('\t')?.1.to_string())).collect();
        clash.dedup();
        if !clash.is_empty() {
            let text = "Two versions still have to come together in these files. Solve that first, or ask an agent to";
            return Err(named(ProblemKind::FolderBusy, text, clash));
        }
        Ok(())
    }

    /// Commits that no branch has could never be found back once another one is open.
    fn nothing_loose(&self, top: &Path, at: &str) -> Result<(), Problem> {
        let ask = ["rev-list", "--count", at, "--not", "--branches", "--tags", "--remotes"];
        let n = self.git.user(top).args(ask).text()?;
        let what = match n.as_str() {
            "0" => return Ok(()),
            "1" => "1 commit here isn't".to_string(),
            n => format!("{n} commits here aren't"),
        };
        let text = format!("{what} on a branch yet. Make a new branch first, so that you can find them back.");
        Err(problem(ProblemKind::Git, &text, None))
    }

    /// Files with changes that aren't committed, staged or not. Without new files that Git doesn't know.
    fn changed(&self, top: &Path) -> Result<HashSet<String>, Problem> {
        self.changed_with(top, None, &[])
    }

    /// Which of these files, that are in both branches, have changes. With a few, Git looks at no other one.
    fn changed_of(&self, top: &Path, files: &[Entry]) -> Result<HashSet<String>, Problem> {
        let only: Vec<&str> = files.iter().filter(|e| !matches!(e.state, 'A' | 'D')).map(|e| e.path.as_str()).collect();
        // Without a name, Git would look at all of them.
        if only.is_empty() {
            return Ok(HashSet::new());
        }
        // Windows takes about 32,000 letters in one command.
        let few = only.len() <= FEW && only.iter().map(|n| n.len()).sum::<usize>() < 20_000;
        self.changed_with(top, None, if few { &only } else { &[] })
    }

    /// `only`: these files. Empty: all of them.
    fn changed_with(&self, top: &Path, planted: Option<Planted>, only: &[&str]) -> Result<HashSet<String>, Problem> {
        let ask = ["status", "--porcelain=v1", "-z", "--no-renames", "--untracked-files=no", "--ignore-submodules=all"];
        let ask = self.git.user(top).env("GIT_LITERAL_PATHSPECS", "1").args(ask).arg(Path::new("--")).args(only);
        let ask = match planted {
            Some(p) => ask.knowing(p),
            None => ask,
        };
        Ok(ask.list()?.iter().filter_map(|l| l.get(3..)).map(lower).collect())
    }

    fn nothing_lost(&self, top: &Path, to: &str, files: &[Entry], changed: &HashSet<String>) -> Result<(), Problem> {
        let mine = files.iter().filter(|e| changed.contains(&lower(&e.path))).map(|e| e.path.clone()).collect();
        would_lose(to, mine, taken(top, files).into_iter().collect()).map_or(Ok(()), Err)
    }

    /// A clone can leave files out until they are needed (`--filter=blob:none`), and Savrion doesn't download anything here.
    /// Git would then open the branch, take the old files away and leave these out. It does the same in a damaged repository,
    /// and in one that borrows files from a folder that lost them, so this looks everywhere. Stops at the first one: with many it takes
    /// long to look for all, and the chats in this folder wait.
    fn all_here(&self, top: &Path, branch: &str, files: &[Entry]) -> Result<(), Problem> {
        let git = || self.git.user(top);
        let keys = r"^(core\.sparsecheckout|extensions\.partialclone|remote\..*\.promisor)$";
        let set = git().args(["config", "-z", "--get-regexp", keys]).run()?;
        let set = String::from_utf8_lossy(&set.out);
        let set: Vec<(&str, &str)> =
            set.split_terminator('\0').map(|l| l.split_once('\n').unwrap_or((l, "true"))).collect();
        let off = |v: &str| matches!(v.to_ascii_lowercase().as_str(), "" | "false" | "no" | "off" | "0");
        let partial = set.iter().any(|(k, v)| *k != "core.sparsecheckout" && !off(v));
        let mut comes: Vec<&Entry> = files.iter().filter(|e| e.state != 'D' && e.new_mode != "160000").collect();
        // Of a sparse checkout most files are never written. Those that are here now surely are.
        if set.iter().rfind(|(k, _)| *k == "core.sparsecheckout").is_some_and(|(_, v)| !off(v)) {
            comes.retain(|e| is_there(top, &e.path));
        }
        if comes.is_empty() {
            return Ok(());
        }
        let ids: String = comes.iter().map(|e| format!("{}\n", e.new)).collect();
        let mut away = None;
        let ask = git().args(["cat-file", "--batch-check=%(objectname)"]).input(ids);
        let (code, err) = ask.stream(|out| {
            for (line, e) in std::io::BufRead::lines(std::io::BufReader::new(out)).zip(&comes) {
                if line?.ends_with(" missing") {
                    away = Some(*e);
                    break;
                }
            }
            Ok(())
        })?;
        if away.is_none() && code != 0 {
            // Some versions before 2.45 stop at that file, and name it.
            away = comes.iter().find(|e| err.contains(&format!("could not fetch {}", e.new))).copied();
            if away.is_none() {
                return Err(run::failed(" cat-file", &Out { code, out: vec![], err }));
            }
        }
        let Some(e) = away else { return Ok(()) };
        Err(problem(ProblemKind::Git, &not_here(branch, partial), Some(e.path.clone())))
    }

    fn commit_of(&self, top: &Path, name: &str) -> Result<Option<String>, Problem> {
        let out = self.git.user(top).args(["rev-parse", "-q", "--verify", &format!("{name}^{{commit}}")]).run()?;
        let id = String::from_utf8_lossy(&out.out).trim().to_string();
        Ok((out.code == 0).then_some(id))
    }

    // ---------- when not all of it went well

    /// What these files are now, as Git would save them. One that can't be read isn't in it.
    fn now_in(&self, top: &Path, files: &[&Entry]) -> HashMap<String, String> {
        let plain = |e: &&&Entry| {
            !e.path.contains('\n')
                && fs::symlink_metadata(top.join(&e.path)).is_ok_and(|m| m.is_file())
                && link_before(top, &e.path).is_none()
        };
        let names: Vec<&str> = files.iter().filter(plain).map(|e| e.path.as_str()).collect();
        if names.is_empty() {
            return HashMap::new();
        }
        let text: String = names.iter().map(|n| format!("{n}\n")).collect();
        let ids = self.git.user(top).args(["hash-object", "--stdin-paths"]).input(text).text().unwrap_or_default();
        names.into_iter().map(String::from).zip(ids.lines().map(String::from)).collect()
    }

    /// The branch is open, and some files can still be those of the one before. Gives those that stay so.
    fn catch_up(&self, top: &Path, files: &[Entry], hold: &Hold) -> Result<Vec<String>, Problem> {
        let behind = |files: &[Entry]| -> Result<Vec<Entry>, Problem> {
            let changed = self.changed_of(top, files)?;
            let loose = self.left_over(top, files, 'D')?;
            let maybe = |e: &&Entry| match e.state {
                'A' => false,
                'D' => loose.contains(&e.path),
                _ => changed.contains(&lower(&e.path)),
            };
            let maybe: Vec<&Entry> = files.iter().filter(maybe).collect();
            // Anything else is of the user, who saved it just now.
            let now = self.now_in(top, &maybe);
            Ok(maybe.into_iter().filter(|e| now.get(&e.path) == Some(&e.old)).cloned().collect())
        };
        let mut left = behind(files)?;
        for _ in 0..5 {
            if left.is_empty() {
                break;
            }
            let (gone, old): (Vec<&Entry>, Vec<&Entry>) = left.iter().partition(|e| e.state == 'D');
            for e in gone {
                // Someone can have put a link there since the look.
                if link_before(top, &e.path).is_none() && fs::remove_file(top.join(&e.path)).is_ok() {
                    remove_empty(top, &e.path);
                }
            }
            let _ = self.write_from_list(top, &old, hold);
            left = behind(&left)?;
            if !left.is_empty() {
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
        }
        Ok(left.into_iter().map(|e| e.path).collect())
    }

    /// The branch isn't open, and some files can be those of it already. They weren't changed before, so each that is now
    /// exactly as in that branch goes back. Gives those that can't.
    fn put_back(&self, top: &Path, files: &[Entry], hold: &Hold) -> Result<Vec<String>, Problem> {
        // Where the branch that stays open has the same name in other capitals, a new file is that one. It never goes, and
        // what the other branch had there is known by its other name.
        let loose = self.left_over(top, files, 'A')?;
        let theirs: HashMap<String, &Entry> =
            files.iter().filter(|e| e.state == 'A').map(|e| (lower(&e.path), e)).collect();
        let changed = self.changed(top)?;
        let maybe = |e: &&Entry| match e.state {
            'A' => loose.contains(&e.path),
            _ => changed.contains(&lower(&e.path)),
        };
        let maybe: Vec<&Entry> = files.iter().filter(maybe).collect();
        let now = self.now_in(top, &maybe);
        // A link has nothing of the user in it, and a file that is gone neither.
        let ours = |e: &Entry| {
            let new = if e.state == 'D' { theirs.get(&lower(&e.path)).copied().unwrap_or(e) } else { e };
            let is_link = |e: &Entry| Mode::of(&e.new_mode) == Mode::Link;
            match (link_before(top, &e.path), fs::symlink_metadata(top.join(&e.path))) {
                // Only behind a link that the other branch has there. That one goes first.
                (Some(link), _) => theirs.get(&lower(link)).is_some_and(|l| is_link(l)),
                (None, Err(_)) => true,
                // A folder that the other branch has there. It goes with the last file in it.
                (None, Ok(m)) if m.is_dir() => files.iter().any(|f| f.state == 'A' && within(&f.path, &e.path)),
                (None, Ok(m)) => now.get(&e.path) == Some(&new.new) || (is_link(new) && m.is_symlink()),
            }
        };
        let (ours, mut stuck): (Vec<&Entry>, Vec<&Entry>) = maybe.into_iter().partition(|e| ours(e));
        let (new, old): (Vec<&Entry>, Vec<&Entry>) = ours.into_iter().partition(|e| e.state == 'A');
        for e in new {
            match patient(|| remove_one(&top.join(&e.path))) {
                Ok(()) => remove_empty(top, &e.path),
                Err(_) => stuck.push(e),
            }
        }
        // Git can also have made only the folders, or taken its files out of them again. Then there was no file above to go.
        for e in &old {
            empty_out(top, &e.path, files);
        }
        // A link that couldn't go would lead these somewhere else, and Git would delete a folder that still has files in it.
        let free = |e: &&Entry| {
            link_before(top, &e.path).is_none() && !fs::symlink_metadata(top.join(&e.path)).is_ok_and(|m| m.is_dir())
        };
        let (old, taken): (Vec<&Entry>, Vec<&Entry>) = old.into_iter().partition(free);
        stuck.extend(taken);
        let _ = patient(|| self.write_from_list(top, &old, hold).map_err(|p| std::io::Error::other(p.text)));
        for e in files.iter().filter(|e| e.state == 'D' && theirs.contains_key(&lower(&e.path))) {
            if link_before(top, &e.path).is_none() {
                own_name(top, &e.path);
            }
        }
        let changed = self.changed(top)?;
        stuck.extend(old.into_iter().filter(|e| changed.contains(&lower(&e.path))));
        Ok(stuck.into_iter().map(|e| e.path.clone()).collect())
    }

    /// Which of these are on the disk while the branch that is open doesn't have them. Git says it, because it knows when two
    /// names are one file: `Readme.md` and `README.md` on Windows, or the two ways to write é on a Mac. It doesn't look
    /// behind a link. Mostly none of them is there, and then nothing is asked.
    fn left_over(&self, top: &Path, files: &[Entry], state: char) -> Result<HashSet<String>, Problem> {
        let there = |e: &&Entry| e.state == state && is_there(top, &e.path) && link_before(top, &e.path).is_none();
        let names: Vec<&str> = files.iter().filter(there).map(|e| e.path.as_str()).collect();
        let mut loose = HashSet::new();
        // Windows takes about 32,000 letters in one command.
        for part in names.chunks(50) {
            let ask = self.git.user(top).env("GIT_LITERAL_PATHSPECS", "1").args(["ls-files", "-o", "-z", "--"]);
            let found: HashSet<String> = ask.args(part).list()?.iter().map(lower).collect();
            loose.extend(part.iter().filter(|n| found.contains(&lower(n))).map(|n| n.to_string()));
        }
        Ok(loose)
    }

    /// These files as they are in Git's list of the branch that is open.
    fn write_from_list(&self, top: &Path, files: &[&Entry], hold: &Hold) -> Result<(), Problem> {
        if files.is_empty() {
            return Ok(());
        }
        let how = ["checkout-index", "-q", "-f", "-u", "-z", "--stdin"];
        self.git.user(top).args(how).names(files.iter().map(|e| &e.path)).hold(hold).ok().map(drop)
    }
}

fn open_elsewhere(branch: &BranchInfo) -> Result<(), Problem> {
    let Some(folder) = &branch.elsewhere else { return Ok(()) };
    let text = match Path::new(folder).is_dir() {
        true => format!(
            "{} is open in another folder: {folder}. Work on it there, or open another branch there first.",
            branch.name
        ),
        false => format!(
            "Git still has {} open in a folder that is gone: {folder}. Run \"git worktree prune\" here, then try again.",
            branch.name
        ),
    };
    Err(problem(ProblemKind::FolderBusy, &text, None))
}

/// People copy the command, so it's only there for a name that means nothing else in a terminal.
fn not_here(branch: &str, partial: bool) -> String {
    if !partial {
        return format!(
            "Files of {branch} are missing from this repository, so it can't open here. \"git fsck\" in a terminal says more. If the repository borrows from another folder, look if that one is still whole."
        );
    }
    let plain = |c: char| c.is_ascii_alphanumeric() || "._/-".contains(c);
    let how = match branch.chars().all(plain) && !branch.starts_with('-') {
        true => format!("Open it once in a terminal with internet, with \"git switch {branch}\"."),
        false => "Open it once with Git in a terminal with internet.".to_string(),
    };
    format!("Git hasn't downloaded all files of {branch} yet. {how} After that Savrion can open it too.")
}

fn is_there(top: &Path, path: &str) -> bool {
    fs::symlink_metadata(top.join(path)).is_ok()
}

/// Where the other branch has a folder in the place of this file: takes that away with the folders in it, as far as they're
/// empty. One with anything in it stays, and so does a link.
fn empty_out(top: &Path, path: &str, files: &[Entry]) {
    let new = files.iter().filter(|f| f.state == 'A' && f.path != path && within(&f.path, path));
    let folders = new.flat_map(|f| f.path.match_indices('/').map(|(i, _)| &f.path[..i]).filter(|d| within(d, path)));
    let mut folders: Vec<&str> = folders.collect::<HashSet<_>>().into_iter().collect();
    // What is inside goes first.
    folders.sort_by_key(|d| std::cmp::Reverse(d.len()));
    for d in folders {
        let real = fs::symlink_metadata(top.join(d)).is_ok_and(|m| m.is_dir());
        if real && link_before(top, d).is_none() {
            let _ = patient(|| match fs::remove_dir(top.join(d)) {
                // Waiting doesn't help.
                Err(e) if e.kind() == std::io::ErrorKind::DirectoryNotEmpty => Ok(()),
                done => done,
            });
        }
    }
}

/// Windows takes away a link to a folder in another way than a file. Never what it leads to.
fn remove_one(path: &Path) -> std::io::Result<()> {
    let link = fs::symlink_metadata(path)?.is_symlink();
    fs::remove_file(path).or_else(|e| if cfg!(windows) && link { fs::remove_dir(path) } else { Err(e) })
}

/// Gives a file and its folders the capitals that this path has, where the disk has others.
fn own_name(top: &Path, path: &str) {
    let ends = path.match_indices('/').map(|(i, _)| i).chain([path.len()]);
    for end in ends {
        let (folder, name) = path[..end].rsplit_once('/').unwrap_or(("", &path[..end]));
        let folder = top.join(folder);
        let names = fs::read_dir(&folder).into_iter().flatten().flatten().map(|e| e.file_name());
        let same: Vec<_> = names.filter(|n| lower(n.to_string_lossy()) == lower(name)).collect();
        if let [other] = &same[..]
            && other != name
        {
            let _ = patient(|| fs::rename(folder.join(other), folder.join(name)));
        }
    }
}

fn no_branches() -> Problem {
    problem(ProblemKind::Git, "This folder has no branches: it has no Git of its own, or no commit yet.", None)
}

fn gone(name: &str) -> Problem {
    problem(ProblemKind::Git, &format!("The branch {name} is gone. Choose another one."), None)
}

/// `changed`: files that Git knows. `own`: what stands where the branch has a file. None: nothing would be lost.
fn would_lose(to: &str, changed: Vec<String>, own: Vec<String>) -> Option<Problem> {
    let copy = format!("Or start a task in its own copy from {to}: that leaves your folder alone.");
    let (names, text, way) = match (changed.is_empty(), own.is_empty()) {
        (true, true) => return None,
        (false, _) => (
            changed,
            format!("Opening {to} would write over changes that you didn't commit"),
            format!("Commit or undo them first. {copy}"),
        ),
        _ => (
            own,
            format!("Opening {to} would write over files of yours that Git doesn't keep"),
            format!("Move or rename them first. {copy}"),
        ),
    };
    let p = named(ProblemKind::FolderBusy, &text, names);
    Some(Problem { text: format!("{} {way}", p.text), ..p })
}

fn as_it_was(what: &str, out: &Out) -> Problem {
    let p = run::failed(" switch", out);
    let text = match p.kind {
        ProblemKind::Git => format!("Git couldn't {what} this branch."),
        _ => p.text.clone(),
    };
    Problem { text: format!("{text} Your folder is as it was."), ..p }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Shop {
        dir: tempfile::TempDir,
        top: PathBuf,
        git: Git,
    }

    impl Shop {
        /// `main` is open, and `release` has other lines in each of these files.
        fn new(files: usize) -> Shop {
            let dir = tempfile::tempdir().unwrap();
            let top = dir.path().join("shop");
            fs::create_dir(&top).unwrap();
            let git = Git::new(dir.path().join("data")).unwrap();
            let s = Shop { top: plain_path(&top).unwrap(), dir, git };
            s.users(&["init", "-q", "-b", "main"]);
            s.users(&["config", "core.autocrlf", "false"]);
            for branch in ["main", "release"] {
                if branch == "release" {
                    s.users(&["switch", "-qc", branch]);
                }
                for i in 0..files {
                    s.write(i, &format!("{i} of {branch}\n"));
                }
                s.users(&["add", "-A"]);
                s.users(&["commit", "-qm", branch]);
            }
            s.users(&["switch", "-q", "main"]);
            s
        }

        /// Git as the user runs it.
        fn users(&self, args: &[&str]) -> String {
            let who = ["-c", "user.name=Jan", "-c", "user.email=jan@example.invalid"];
            let mut c = crate::sys::command(Path::new("git"));
            let o = c.current_dir(&self.top).args(who).args(args).output().unwrap();
            assert!(o.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&o.stderr));
            String::from_utf8(o.stdout).unwrap()
        }

        fn differ(&self, from: &str, to: &str) -> Vec<Entry> {
            let ask = ["diff-tree", "-r", "-z", "--no-renames", "--raw", from, to];
            let all = self.git.git.user(&self.top).args(ask).list().unwrap();
            all.chunks_exact(2).filter_map(|c| Entry::new(&c[0], &c[1])).collect()
        }

        fn write(&self, i: usize, text: &str) {
            fs::write(self.top.join(format!("{i}.txt")), text).unwrap();
        }

        fn read(&self, i: usize) -> String {
            fs::read_to_string(self.top.join(format!("{i}.txt"))).unwrap()
        }
    }

    #[test]
    fn a_branch_that_another_folder_opens_after_the_look() {
        let s = Shop::new(1);
        let project = Project {
            id: "p".into(),
            name: "P".into(),
            folder: s.top.to_string_lossy().into_owned(),
            base: Some("main".into()),
            tasks: 0,
            used: String::new(),
            works: None,
        };
        let hold = s.git.hold("project", &project.id).unwrap();
        let branch = BranchRef { name: "release".into(), remote: None };
        let seen = s.git.see(&project, &s.top, &Open::There(&branch)).unwrap();
        assert!(seen.branch.as_ref().unwrap().elsewhere.is_none());
        let other = s.dir.path().join("other folder");
        s.users(&["worktree", "add", "-q", &other.to_string_lossy(), "release"]);
        let p = s.git.open_seen(&project, &s.top, Open::There(&branch), seen, &hold).unwrap_err();
        assert_eq!(p.kind, ProblemKind::FolderBusy, "{p:?}");
        assert!(p.text.contains("open in another folder") && p.text.contains("other folder"), "{p:?}");
        assert_eq!(s.read(0), "0 of main\n");
        assert_eq!(s.users(&["symbolic-ref", "HEAD"]).trim(), "refs/heads/main");
        assert_eq!(s.users(&["status", "--porcelain"]), "");
    }

    /// Once Git wrote the files, one is what it was, as when another program held it, and the user saved another one. Both
    /// are seen, whether the look is at a few files or at all of them.
    #[test]
    fn files_that_change_while_a_branch_opens() {
        for files in [3, FEW, FEW + 1] {
            let s = Shop::new(files);
            let all = s.differ("main", "release");
            assert_eq!(all.len(), files);
            s.users(&["switch", "-q", "release"]);
            s.write(0, "0 of main\n");
            s.write(files - 1, "of the user\n");
            let changed = s.git.changed_of(&s.top, &all).unwrap();
            assert_eq!(changed, HashSet::from(["0.txt".to_string(), format!("{}.txt", files - 1)]));
            let hold = s.git.hold("project", &"p".to_string()).unwrap();
            assert_eq!(s.git.catch_up(&s.top, &all, &hold).unwrap(), Vec::<String>::new());
            assert_eq!((s.read(0), s.read(files - 1)), ("0 of release\n".into(), "of the user\n".into()));
        }
    }

    /// No file is in both branches then, so there is nothing to ask about changes.
    #[test]
    fn a_file_that_stayed_behind_goes_when_the_other_branch_only_has_fewer() {
        let s = Shop::new(2);
        s.users(&["switch", "-qc", "fewer"]);
        s.users(&["rm", "-q", "0.txt"]);
        s.users(&["commit", "-qm", "fewer"]);
        s.write(0, "0 of main\n");
        let all = s.differ("main", "fewer");
        assert_eq!(all.iter().map(|e| e.state).collect::<Vec<_>>(), ['D']);
        let hold = s.git.hold("project", &"p".to_string()).unwrap();
        assert_eq!(s.git.catch_up(&s.top, &all, &hold).unwrap(), Vec::<String>::new());
        assert!(!s.top.join("0.txt").exists());
        // One that the user made there since stays.
        s.write(0, "of the user\n");
        s.git.catch_up(&s.top, &all, &hold).unwrap();
        assert_eq!(s.read(0), "of the user\n");
        // A change in another file isn't looked at.
        s.write(1, "of the user\n");
        assert_eq!(s.git.changed_of(&s.top, &all).unwrap(), HashSet::new());
    }

    #[test]
    fn only_empty_folders_make_room() {
        let tmp = tempfile::tempdir().unwrap();
        let top = tmp.path();
        let new = |path: &str| Entry {
            path: path.into(),
            state: 'A',
            old_mode: "000000".into(),
            new_mode: "100644".into(),
            old: String::new(),
            new: String::new(),
        };
        // Git didn't come to `notes/none`. `notesbook` only begins with the same letters.
        let files = ["notes/a.md", "notes/deep/b.md", "notes/none/c.md", "notesbook/d.md"].map(new);
        let make = |path: &str| fs::create_dir_all(top.join(path)).unwrap();
        make("notes/deep");
        make("notesbook");
        empty_out(top, "notes", &files);
        assert!(!is_there(top, "notes") && is_there(top, "notesbook"));

        // What the user has there stays, also an empty folder that no branch has.
        make("notes/deep");
        make("notes/own");
        empty_out(top, "notes", &files);
        assert!(!is_there(top, "notes/deep") && is_there(top, "notes/own"));
        make("notes/deep");
        fs::write(top.join("notes/deep/mine.txt"), "mine").unwrap();
        empty_out(top, "notes", &files);
        assert_eq!(fs::read_to_string(top.join("notes/deep/mine.txt")).unwrap(), "mine");
    }
}
