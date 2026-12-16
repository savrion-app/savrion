//! The work of a task to a branch on GitHub, and the branch of a pull request to a task. Only ever adds commits: no push
//! here can take away a commit of someone else.
//!
//! What we pushed is kept in `tasks/<task>.sent`. A commit of ours is the work since then, put on the newest commit that
//! the branch has there, as a merge of three sides. So someone else's commit always stays below ours.

use crate::address::Address;
use crate::merge::{blobs, not_seen, same_names, who};
use crate::run::{Hold, Out, Run, patience};
use crate::tree::Tree;
use crate::{Copy, FETCH, Git, State, Task, Tip, is_env, other, problem, text_file};
use protocol::{FileState, Id, LeftOut, Problem, ProblemKind, Project, TheirCommit, Theirs};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};

/// How Git may reach the internet.
#[derive(Debug, Clone, Default)]
pub struct Net {
    /// GitHub's own program. Git asks it for the sign-in when the user's own settings have none. We never see that.
    pub gh: Option<PathBuf>,
    /// Only in tests: the user's settings may lead to a folder on this computer.
    pub files: bool,
}

/// A branch of a pull request, to begin a task from.
pub struct Branch<'a> {
    pub net: &'a Net,
    /// Where pull requests are, and the name of this one there: `refs/pull/5/head`.
    pub url: &'a str,
    pub name: &'a str,
    pub commit: &'a str,
    /// Where it would be pushed to, and the name of the branch there.
    pub push_url: &'a str,
    pub branch: &'a str,
}

pub struct Push<'a> {
    pub net: &'a Net,
    /// As in [`Git::merge`].
    pub from: &'a str,
    pub seen: &'a str,
    /// The repository with the branch, and for a first push the one with `into`.
    pub url: &'a str,
    pub into_url: &'a str,
    pub into: &'a str,
    pub branch: &'a str,
    pub message: &'a str,
    /// Files that stay out.
    pub leave: &'a [String],
    /// The user saw someone else's commits until this one, and wants ours behind them.
    pub after: Option<&'a str>,
    /// There is no pull request yet, so it's also fine when an earlier try already brought all of it there.
    pub first: bool,
}

pub enum Pushed {
    Done {
        commit: String,
        /// False: it was there already.
        new: bool,
    },
    /// Nothing was pushed.
    Theirs(Theirs),
}

#[derive(Serialize, Deserialize, Default, Clone)]
pub(crate) struct Sent {
    /// Which repository, without how to reach it: an address can have a token in it. See [`place`].
    pub url: String,
    pub branch: String,
    pub commit: Option<String>,
    /// A push that began. If the branch has it, it worked.
    pub trying: Option<(String, String)>,
    /// The files as they were in the copy then, without the ones that were left out. For a task in the user's folder: see
    /// `desk/send.rs`.
    pub mine: String,
}

impl Git {
    /// The places the user's repository knows, the name first: `origin`, `https://...`.
    pub fn remotes(&self, project: &Project) -> Result<Vec<(String, String)>, Problem> {
        let settings = self.settings(Path::new(&project.folder))?;
        let url = |(k, v): (&String, &String)| {
            Some((k.strip_prefix("remote.")?.strip_suffix(".url")?.to_string(), v.clone()))
        };
        let mut all: Vec<(String, String)> = settings.iter().filter_map(url).collect();
        // The one GitHub's own program was told to use for pull requests, then the usual names.
        let chosen =
            |n: &str| settings.get(&format!("remote.{n}.gh-resolved")).is_some_and(|v| v == "base" || v.contains('/'));
        let rank = |n: &str| match n {
            n if chosen(n) => 0,
            "upstream" => 1,
            "origin" => 2,
            _ => 3,
        };
        all.sort_by(|a, b| (rank(&a.0), &a.0).cmp(&(rank(&b.0), &b.0)));
        Ok(all)
    }

    /// Like [`Git::copy`], but the task begins at the newest commit of a pull request.
    pub fn copy_of(&self, project: &Project, task: &Id, b: &Branch) -> Result<Copy, Problem> {
        let copy = self.copy_at(project, task, Some(b), None)?;
        if self.sent(task)?.is_none() {
            let t = self.task(task)?;
            let mine = self.snapshots(&t)?[0].1.clean.clone();
            let sent = Sent {
                url: place(b.push_url),
                branch: b.branch.into(),
                commit: Some(b.commit.into()),
                trying: None,
                mine,
            };
            self.save_sent(task, &sent)?;
        }
        Ok(copy)
    }

    /// Brings the commit of a pull request into the mirror.
    pub(crate) fn fetch_branch(&self, p: &Project, b: &Branch, tip: Tip, hold: &Hold) -> Result<Tip, Problem> {
        if !number(b.commit) || !b.name.starts_with("refs/") {
            return Err(other("This isn't a commit.", b.commit));
        }
        let mirror = self.mirror(p);
        let name = format!("refs/savrion/{}", b.name.trim_start_matches("refs/"));
        self.get(&mirror, b.net, b.url, &[format!("+{}:{name}", b.name)], hold)?;
        let ask = ["rev-parse", "--verify", "-q", &format!("{}^{{tree}}", b.commit)];
        let out = self.git.own(&mirror).env("GIT_DIR", &mirror).args(ask).run()?;
        if out.code != 0 {
            let text = "This pull request has newer commits. Look at it again, then open it as a task.";
            return Err(problem(ProblemKind::GithubMoved, text, Some(b.commit.into())));
        }
        Ok(Tip { commit: b.commit.into(), tree: String::from_utf8_lossy(&out.out).trim().into(), ..tip })
    }

    /// Changed files that never go into a commit, because they are or have a key.
    pub fn never(&self, task: &Id, from: &str) -> Result<Vec<LeftOut>, Problem> {
        let t = self.task(task)?;
        let now = self.now(&t)?;
        self.keys(&self.tree(&t), &now.state_of(from)?.clean, &now.state.clean)
    }

    /// One commit with what is new in the copy, on top of what the branch has on GitHub, and then a plain push.
    /// `keys` never go along, whatever `leave` says.
    pub fn push(&self, project: &Project, task: &Id, how: &Push) -> Result<Pushed, Problem> {
        branch_name(how.branch)?;
        branch_name(how.into)?;
        let t = self.task(task)?;
        let settings = self.settings(Path::new(&project.folder))?;
        let who = who(&settings)?;
        let now = self.now(&t)?;
        let from = now.state_of(how.from)?.clean.clone();
        let tree = self.tree(&t);
        if now.state.clean != how.seen {
            return Err(not_seen(&tree, how.seen, &now.state.clean));
        }
        let mirror = self.mirror(project);
        let here = format!("refs/savrion/github/{task}");
        let mut sent = self.sent(task)?.filter(|s| place(&s.url) == place(how.url) && s.branch == how.branch);

        // Where the branch is there, right now.
        let head = self.head(how.net, how.url, how.branch)?;
        let arrived = self.arrived(project, task, how, &mut sent, head.as_deref(), None)?;
        let last = sent.as_ref().and_then(|s| s.commit.clone());
        let (parent, base) = match (&head, &last) {
            (Some(_), None) => {
                let text = format!("GitHub already has a branch named {}. Choose another name.", how.branch);
                return Err(problem(ProblemKind::GithubMoved, &text, None));
            }
            (None, Some(_)) => {
                let text = format!("The branch {} is gone on GitHub. Maybe it was merged.", how.branch);
                return Err(problem(ProblemKind::GithubMoved, &text, None));
            }
            (None, None) => {
                let hold = self.hold("project", &project.id)?;
                self.get(&mirror, how.net, how.into_url, &[format!("+refs/heads/{}:{here}", how.into)], &hold)?;
                (self.commit_at(&tree, &mirror, &here)?, from.clone())
            }
            (Some(head), Some(last)) => {
                let mine = sent.as_ref().map(|s| s.mine.clone()).unwrap_or_default();
                if head != last {
                    let hold = self.hold("project", &project.id)?;
                    self.get(&mirror, how.net, how.url, &[format!("+refs/heads/{}:{here}", how.branch)], &hold)?;
                    if self.commit_at(&tree, &mirror, &here)? != *head || how.after != Some(head) {
                        let mine_now = self.kept(&t, &tree, how, &from, &mine, &now.state.clean)?;
                        if arrived && mine_now == mine {
                            return Ok(Pushed::Done { commit: last.clone(), new: false });
                        }
                        return self.theirs(&t, &tree, last, head, &mine, &mine_now).map(Pushed::Theirs);
                    }
                }
                (head.clone(), mine)
            }
        };

        // The task was put together with the branch that it goes into, so this commit has both as its parents.
        if arrived {
            self.solve_over(task)?;
        }
        let join = self.solving(task)?.and_then(|s| s.join);
        let base = match &join {
            // What stays out is as it would be without this task.
            Some(j) => self.joined_without(&t, &tree, how, &from, j, &now.state.clean)?,
            None => base,
        };
        let mine = self.kept(&t, &tree, how, &from, &base, &now.state.clean)?;
        let base = join.as_ref().map_or(base, |j| j.at.clone());
        let parent_tree = tree.run().args(["rev-parse", &format!("{parent}^{{tree}}")]).text()?;
        let state = |clean: &str| State { raw: String::new(), clean: clean.into() };
        let merged = if parent_tree == base {
            mine.clone()
        } else {
            self.mix(&t, &tree, &state(&base), &state(&mine), &parent)?
        };
        let files = tree.between(&parent_tree, &merged)?;
        self.all_solved(&t, &parent, &merged)?;
        if files.is_empty() && join.is_none() {
            if let Some(commit) = last.filter(|last| (how.first || arrived) && head.as_ref() == Some(last)) {
                return Ok(Pushed::Done { commit, new: false });
            }
            return Err(other("There is nothing new to push.", ""));
        }
        same_names(&tree, &merged, &files)?;
        self.no_filters_in(&t, &parent, &merged, files, &settings)?;

        let with = join.iter().flat_map(|j| ["-p", &j.with]);
        let save = tree.run().args(["commit-tree", &merged, "-p", &parent]).args(with).args(["-F", "-"]);
        let save = who.into_iter().fold(save, |r, (name, value)| r.env(name, value));
        let commit = save.input(how.message).text()?;
        let mut sent = sent.unwrap_or(Sent { url: place(how.url), branch: how.branch.into(), ..Sent::default() });
        sent.trying = Some((commit.clone(), mine.clone()));
        self.save_sent(task, &sent)?;

        self.send_off(&tree.dir, how, &commit)?;
        (sent.commit, sent.trying, sent.mine) = (Some(commit.clone()), None, mine);
        self.save_sent(task, &sent)?;
        // It's on GitHub, so there is nothing to put back anymore.
        self.solve_over(task)?;
        Ok(Pushed::Done { commit, new: true })
    }

    /// If the last push, of which we never heard the end, is on the branch after all. Then it counts, and isn't made again.
    /// Someone else can have pushed after it by now.
    pub(crate) fn arrived(
        &self,
        project: &Project,
        task: &Id,
        how: &Push,
        sent: &mut Option<Sent>,
        head: Option<&str>,
        hold: Option<&Hold>,
    ) -> Result<bool, Problem> {
        let Some(s) = sent else { return Ok(false) };
        let Some((commit, mine)) = s.trying.take() else { return Ok(false) };
        let Some(head) = head else { return Ok(false) };
        if head != commit {
            if s.commit.as_deref() == Some(head) {
                return Ok(false);
            }
            let own = if hold.is_none() { Some(self.hold("project", &project.id)?) } else { None };
            let Some(hold) = hold.or(own.as_ref()) else { return Ok(false) };
            let (mirror, here) = (self.mirror(project), format!("refs/savrion/github/{task}"));
            self.get(&mirror, how.net, how.url, &[format!("+refs/heads/{}:{here}", how.branch)], hold)?;
            let below = ["merge-base", "--is-ancestor", &commit, &here];
            // A commit that isn't there is an error of Git, and means the same.
            if self.git.own(&mirror).env("GIT_DIR", &mirror).args(below).run()?.code != 0 {
                return Ok(false);
            }
        }
        (s.commit, s.mine) = (Some(commit), mine);
        self.save_sent(task, s)?;
        Ok(true)
    }

    /// The push itself, from `dir`. A connection can break after the commit arrived and before anyone says so, and then
    /// the branch knows.
    pub(crate) fn send_off(&self, dir: &Path, how: &Push, commit: &str) -> Result<(), Problem> {
        // Never `--force` and never a `+`: GitHub itself refuses it when the branch has anything that this commit hasn't.
        let push = ["push", "--progress", "--porcelain", "--no-verify", "--no-follow-tags", "--no-signed"];
        let what = format!("{commit}:refs/heads/{}", how.branch);
        let git = self.reach(dir, how.net, how.url, true)?.args(push);
        let why = match git.args(["--recurse-submodules=no", "--", THERE, &what]).run() {
            Ok(out) if out.code == 0 => return Ok(()),
            Ok(out) => refused(&out),
            // It can't be started, or the user stopped it.
            Err(p) if p.kind != ProblemKind::Offline => return Err(p),
            Err(p) => return Err(not_sure(Some(p.text))),
        };
        if !matches!(why.kind, ProblemKind::Offline | ProblemKind::Git) {
            return Err(why);
        }
        match self.head(how.net, how.url, how.branch) {
            Ok(Some(head)) if head == commit => Ok(()),
            Ok(_) => Err(why),
            Err(_) => Err(not_sure(why.detail)),
        }
    }

    // ---------- for this file

    /// Both branches without the work of this task that isn't pushed yet, only right for the files that stay out. A file that
    /// both branches changed can't stay out, because then neither of them is right.
    fn joined_without(
        &self,
        t: &Task,
        tree: &Tree,
        how: &Push,
        from: &str,
        j: &crate::solve::Join,
        now: &str,
    ) -> Result<String, Problem> {
        let mut out: Vec<String> = self.keys(tree, from, now)?.into_iter().map(|k| k.path).collect();
        out.extend(how.leave.iter().cloned());
        let all = |of: &str| crate::solve::entries(tree, of, None);
        let (base, ours, theirs) = (all(&j.base)?, all(&j.at)?, all(&j.with_tree)?);
        let (mut both, mut lines) = (vec![], vec![]);
        for path in out {
            let (b, o, i) = (base.get(&path), ours.get(&path), theirs.get(&path));
            if o != b && i != b && o != i {
                both.push(path);
            } else if o != b
                && let Some((mode, id)) = o
            {
                lines.push(format!("{mode} {id}\t{path}"));
            } else if o != b {
                lines.push(format!("0 {}\t{path}", "0".repeat(j.at.len())));
            }
        }
        if !both.is_empty() {
            let text = "These files are different on both branches, so they can't stay out of this push";
            return Err(crate::merge::named(ProblemKind::Other, text, both));
        }
        let run = || tree.run().env("GIT_INDEX_FILE", t.snaps.join("join.index"));
        run().args(["read-tree", &j.with_tree]).ok()?;
        run().args(["update-index", "--add", "--replace", "-z", "--index-info"]).names(&lines).ok()?;
        run().args(["write-tree"]).text()
    }

    /// The files as the user wants them in the commit: without what stays out, which is then as it was in `base`.
    fn kept(&self, t: &Task, tree: &Tree, how: &Push, from: &str, base: &str, now: &str) -> Result<String, Problem> {
        let changes = tree.changes(from, now)?;
        let mut out: Vec<String> = self.keys(tree, from, now)?.into_iter().map(|k| k.path).collect();
        out.extend(how.leave.iter().filter(|l| changes.iter().any(|c| c.path == **l)).cloned());
        // A file with a new name is one change, so its old name stays too.
        let renamed = changes.iter().filter(|c| c.state == FileState::Renamed && out.contains(&c.path));
        let old: Vec<String> = renamed.filter_map(|c| c.from.clone()).collect();
        out.extend(old);
        out.sort();
        out.dedup();
        if out.is_empty() {
            return Ok(now.to_string());
        }
        let run = || tree.run().env("GIT_INDEX_FILE", t.snaps.join("push.index")).env("GIT_LITERAL_PATHSPECS", "1");
        run().args(["read-tree", now]).ok()?;
        run().args(["update-index", "--force-remove", "-z", "--stdin"]).names(&out).ok()?;
        // The whole list, because hundreds of names are too much for one command line.
        let was = run().args(["ls-tree", "-r", "-z", base]).list()?;
        let names: std::collections::HashSet<&str> = out.iter().map(String::as_str).collect();
        let was = was.into_iter().filter(|l| l.split_once('\t').is_some_and(|(_, n)| names.contains(n)));
        // `<mode> blob <number>\t<name>`
        let was: Vec<String> = was.map(|l| l.replacen(" blob ", " ", 1)).collect();
        run().args(["update-index", "--add", "--replace", "-z", "--index-info"]).names(&was).ok()?;
        run().args(["write-tree"]).text()
    }

    fn keys(&self, tree: &Tree, from: &str, now: &str) -> Result<Vec<LeftOut>, Problem> {
        let changed = tree.between(from, now)?;
        let mut found = HashMap::new();
        let mut look = vec![];
        for e in changed.iter().filter(|e| e.state != 'D') {
            let name = lower_name(&e.path);
            if is_env(&name) || key_file(&name) {
                found.insert(e.path.clone(), "is for keys, stays here");
            } else {
                look.push(e);
            }
        }
        let mut texts: HashMap<String, Vec<String>> = HashMap::new();
        let ids = || look.iter().map(|e| e.new.as_str());
        blobs(tree.run(), ids(), |n, blob| {
            let keys = blob.map(keys_in).transpose()?.unwrap_or_default();
            if !keys.is_empty() {
                texts.insert(look[n].path.clone(), keys);
            }
            Ok(())
        })?;
        // A key that was already in the file before isn't of this task.
        let old: Vec<_> = look.iter().filter(|e| e.state != 'A' && texts.contains_key(&e.path)).collect();
        blobs(tree.run(), old.iter().map(|e| e.old.as_str()), |n, blob| {
            let before = blob.map(keys_in).transpose()?.unwrap_or_default();
            if let Some(keys) = texts.get_mut(&old[n].path) {
                keys.retain(|k| !before.contains(k));
            }
            Ok(())
        })?;
        for (path, keys) in texts {
            if !keys.is_empty() {
                found.insert(path, "has a key in it, stays here");
            }
        }
        let mut found: Vec<LeftOut> = found.into_iter().map(|(path, why)| LeftOut { path, why: why.into() }).collect();
        found.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(found)
    }

    /// What someone else pushed, and which files both changed.
    fn theirs(&self, t: &Task, tree: &Tree, last: &str, head: &str, base: &str, mine: &str) -> Result<Theirs, Problem> {
        let commits = self.commits_between(&|| tree.run(), last, head)?;
        let state = |clean: &str| State { raw: String::new(), clean: clean.into() };
        let clash = match self.mix(t, tree, &state(base), &state(mine), &head.to_string()) {
            Ok(_) => vec![],
            Err(p) if p.kind == ProblemKind::MergeConflict => {
                p.detail.unwrap_or_default().lines().map(String::from).collect()
            }
            Err(p) => return Err(p),
        };
        Ok(Theirs { head: head.into(), commits, clash })
    }

    pub(crate) fn commits_between<'a>(
        &self,
        git: &dyn Fn() -> Run<'a>,
        last: &str,
        head: &str,
    ) -> Result<Vec<TheirCommit>, Problem> {
        let log = ["log", "-z", "-n", "50", "--no-show-signature", "--format=%H%n%an%n%cI%n%s"];
        let log = git().args(log).args([&format!("{last}..{head}")]).run()?;
        let mut commits = vec![];
        for one in String::from_utf8_lossy(&log.out).split('\0').filter(|l| !l.is_empty()) {
            let mut lines = one.lines();
            let mut next = || lines.next().unwrap_or_default().to_string();
            let (commit, by, at, title) = (next(), next(), next(), next());
            let names = ["diff-tree", "-r", "-z", "--no-commit-id", "--name-only", "-m", "--first-parent", &commit];
            let files = git().args(names).list()?;
            commits.push(TheirCommit { commit, by, at, title, files });
        }
        Ok(commits)
    }

    /// The newest commit of a branch there. None: there is no such branch.
    pub(crate) fn head(&self, net: &Net, url: &str, branch: &str) -> Result<Option<String>, Problem> {
        let name = format!("refs/heads/{branch}");
        let out = self.reach(&self.data, net, url, false)?.args(["ls-remote", "--heads", "--", THERE, &name]).run()?;
        if out.code != 0 {
            return Err(refused(&out));
        }
        let said = String::from_utf8_lossy(&out.out).into_owned();
        let found = said.lines().filter_map(|l| l.split_once('\t')).find(|(_, n)| *n == name);
        Ok(found.map(|(c, _)| c.to_string()).filter(|c| number(c)))
    }

    pub(crate) fn get(&self, mirror: &Path, net: &Net, url: &str, what: &[String], hold: &Hold) -> Result<(), Problem> {
        let out = self
            .reach(mirror, net, url, false)?
            .args(FETCH)
            .args(["--progress", "--", THERE])
            .args(what)
            .hold(hold)
            .run()?;
        if out.code == 0 { Ok(()) } else { Err(refused(&out)) }
    }

    fn commit_at(&self, tree: &Tree, mirror: &Path, name: &str) -> Result<String, Problem> {
        let out = self.git.own(mirror).env("GIT_DIR", mirror).args(["rev-parse", "--verify", name]).text()?;
        // The copy reads what's in the mirror too.
        tree.look().args(["cat-file", "-e", &out]).ok().map(|_| out)
    }

    /// Git with the user's own sign-in, in a Git folder of ours, and `url` as [`THERE`]. It can't ask anything, only goes
    /// to the internet, and gives up when nothing comes from there.
    pub(crate) fn reach(&self, dir: &Path, net: &Net, url: &str, pushes: bool) -> Result<Run<'static>, Problem> {
        let settings = self.all_settings(dir)?;
        let own = || settings.iter().rfind(|(k, _)| k == "core.sshcommand").map(|(_, v)| v.clone());
        let own = std::env::var("GIT_SSH_COMMAND").ok().or_else(own);
        let to = Address::of(url, &settings, pushes);
        let mut run = self
            .git
            .user(dir)
            .env("GIT_DIR", dir)
            .env("GIT_PROXY_COMMAND", "")
            // No window of a password manager, and no program that asks.
            .env("GCM_INTERACTIVE", "never")
            .env("GIT_ASKPASS", "")
            .silent(patience())
            .set("http.lowSpeedLimit", "1")
            .set("http.lowSpeedTime", "60")
            .set("protocol.allow", "never")
            .set("protocol.https.allow", "always")
            .set("protocol.ssh.allow", "always")
            .set("protocol.file.allow", if net.files { "always" } else { "never" })
            .set("protocol.ext.allow", "never")
            .set("protocol.fd.allow", "never");
        run = to.tell(run, vec![(format!("remote.{THERE}.url"), to.clean.clone())]);
        if let Some(ssh) = ssh(own.as_deref()) {
            run = run.env("GIT_SSH_COMMAND", ssh);
        }
        if let Some(gh) = &net.gh {
            let gh = gh.to_string_lossy().replace('\\', "/");
            // After the user's own, so it's only asked when those have nothing.
            run = run.set("credential.https://github.com.helper", &format!("!\"{gh}\" auth git-credential"));
        }
        Ok(run)
    }

    fn sent_file(&self, task: &Id) -> PathBuf {
        self.data.join("tasks").join(format!("{task}.sent"))
    }

    pub(crate) fn sent(&self, task: &Id) -> Result<Option<Sent>, Problem> {
        match std::fs::read(self.sent_file(task)) {
            Ok(b) => serde_json::from_slice(&b)
                .map(Some)
                .map_err(|e| other("Savrion's own data of this task is damaged.", e)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(other("Savrion can't read its own data of this task.", e)),
        }
    }

    pub(crate) fn save_sent(&self, task: &Id, sent: &Sent) -> Result<(), Problem> {
        let json = serde_json::to_string(sent).map_err(|e| other("Savrion can't save the task.", e))?;
        text_file(&self.sent_file(task), &json)
    }
}

/// What Git calls the repository it goes to, in each call.
const THERE: &str = "savrion-there";

/// Which repository an address is about: without the sign-in, how to get there, and `.git`.
pub(crate) fn place(url: &str) -> String {
    let (kind, rest) = url.split_once("://").map_or((None, url), |(kind, rest)| (Some(kind), rest));
    // `git@github.com:owner/name`, but not `C:\\folder`.
    let short =
        kind.is_none() && rest.split_once(':').is_some_and(|(host, _)| host.len() > 1 && !host.contains(['/', '\\']));
    if kind.is_none() && !short {
        return rest.into();
    }
    let (host, path) = rest.split_once(if short { ':' } else { '/' }).unwrap_or((rest, ""));
    let host = host.rsplit('@').next().unwrap_or_default().split(':').next().unwrap_or_default().to_lowercase();
    let host = if host == "ssh.github.com" { "github.com".into() } else { host };
    let path = path.trim_matches('/');
    format!("{host}/{}", path.strip_suffix(".git").unwrap_or(path).to_lowercase())
}

/// The user's own ssh, but without questions that nobody can see. None: it's another kind of program, which we leave alone.
pub(crate) fn ssh(own: Option<&str>) -> Option<String> {
    let own = own.map(str::trim).filter(|s| !s.is_empty()).unwrap_or("ssh");
    let first = match own.strip_prefix(['"', '\'']) {
        Some(rest) => rest.split(['"', '\'']).next(),
        None => own.split_whitespace().next(),
    };
    let name = first?.rsplit(['/', '\\']).next()?.to_lowercase();
    let more = "-o BatchMode=yes -o ConnectTimeout=20 -o ServerAliveInterval=15 -o ServerAliveCountMax=4";
    ["ssh", "ssh.exe"].contains(&name.as_str()).then(|| format!("{own} {more}"))
}

/// The name of a branch that GitHub and Git take, and that is never a switch of Git.
pub fn branch_name(name: &str) -> Result<(), Problem> {
    let odd = |c: char| c.is_control() || c.is_whitespace() || "~^:?*[\\".contains(c);
    let part = |p: &str| !p.is_empty() && !p.starts_with('.') && !p.ends_with('.') && !p.ends_with(".lock");
    let bad = name.is_empty()
        || name.len() > 200
        || name.starts_with('-')
        || name == "@"
        || name.contains("..")
        || name.contains("@{")
        || name.chars().any(odd)
        || !name.split('/').all(part);
    if bad {
        let text = "This can't be the name of a branch. Use letters, digits, - and /.";
        return Err(problem(ProblemKind::Other, text, Some(name.into())));
    }
    Ok(())
}

fn number(commit: &str) -> bool {
    commit.len() >= 40 && commit.bytes().all(|b| b.is_ascii_hexdigit())
}

/// The connection broke in the middle of a push.
fn not_sure(detail: Option<String>) -> Problem {
    let text = "GitHub didn't answer, so it isn't sure if your commit arrived. Push again when GitHub can be reached: \
                Savrion then looks first, so it's never there twice.";
    problem(ProblemKind::Offline, text, detail)
}

/// Why Git couldn't reach GitHub, or why that said no.
pub(crate) fn refused(out: &Out) -> Problem {
    let said = format!("{}\n{}", String::from_utf8_lossy(&out.out).trim(), out.err);
    let has = |words: &[&str]| words.iter().any(|w| said.contains(w));
    let (kind, text) = if has(&["fetch first", "non-fast-forward", "cannot lock ref"]) {
        (ProblemKind::GithubMoved, "Someone pushed to this branch just now. Nothing of theirs was changed. Try again.")
    } else if has(&["GH013", "push protection", "Push cannot contain secrets"]) {
        (ProblemKind::GithubNoRights, "GitHub refused it, because it found a key in it.")
    } else if has(&["without `workflow` scope", "`workflow` scope"]) {
        let text =
            "Your sign-in may not change the checks in .github/workflows. Leave those files out, or sign in again.";
        (ProblemKind::GithubNoRights, text)
    } else if has(&["protected branch", "GH006"]) {
        (ProblemKind::GithubNoRights, "GitHub protects this branch, so nobody can push to it like this.")
    } else if has(&["Permission to", "returned error: 403", "Write access to repository not granted"]) {
        (ProblemKind::GithubNoRights, "Your account may not push to this repository.")
    } else if has(&["Authentication failed", "could not read Username", "could not read Password", "publickey"]) {
        (ProblemKind::GithubSignedOut, "Git couldn't sign in to GitHub.")
    } else if has(&["not found", "does not appear to be a git repository"]) {
        (ProblemKind::GithubNoRights, "This repository isn't there, or your account can't see it.")
    } else if has(&["couldn't find remote ref"]) {
        (ProblemKind::GithubMoved, "This branch isn't on GitHub anymore.")
    } else if has(&["Could not resolve host", "unable to access", "Connection", "Failed to connect", "timed out"]) {
        (ProblemKind::Offline, "GitHub can't be reached. Nothing was pushed.")
    } else if has(&["[remote rejected]"]) {
        (ProblemKind::GithubNoRights, "GitHub refused this push.")
    } else {
        (ProblemKind::Git, "Git couldn't do this.")
    };
    problem(kind, text, Some(said.trim().to_string()))
}

fn lower_name(path: &str) -> String {
    path.rsplit('/').next().unwrap_or(path).to_lowercase()
}

/// Files that only exist to hold a key or a sign-in.
pub(crate) fn key_file(name: &str) -> bool {
    let ends = [".key", ".pfx", ".p12", ".jks", ".keystore", ".ppk", ".kdbx", ".kdb"];
    let names = ["id_rsa", "id_dsa", "id_ecdsa", "id_ed25519", ".netrc", "_netrc", ".git-credentials", ".pypirc"];
    ends.iter().any(|e| name.ends_with(e)) || names.contains(&name)
}

/// If there's a key in a file that wasn't in it before.
pub(crate) fn new_key(before: &[u8], after: &[u8]) -> bool {
    let keys = |mut b: &[u8]| keys_in(&mut b).unwrap_or_default();
    let old = keys(before);
    keys(after).iter().any(|k| !old.contains(k))
}

/// The keys in a file, by how the keys of known places begin. Only ones that can't be anything else.
fn keys_in(blob: &mut dyn Read) -> std::io::Result<Vec<String>> {
    let (mut keys, mut rest, mut piece) = (Keys::default(), Vec::new(), vec![0; 1 << 20]);
    loop {
        let n = blob.read(&mut piece)?;
        // PowerShell writes UTF-16, which has a zero next to each plain letter. A key only has plain letters.
        rest.extend(piece[..n].iter().filter(|b| **b != 0));
        let (end, gone) = match rest.iter().rposition(|b| *b == b'\n') {
            _ if n == 0 => (rest.len(), rest.len()),
            Some(end) => (end + 1, end + 1),
            // One line without an end. The next piece begins with its last part, because a key can be cut in two.
            None if rest.len() > 4 << 20 => (rest.len(), rest.len() - LONGEST),
            None => continue,
        };
        String::from_utf8_lossy(&rest[..end]).lines().for_each(|l| keys.line(l));
        rest.drain(..gone);
        if n == 0 {
            return Ok(keys.done());
        }
    }
}

#[cfg(test)]
fn keys_of(text: &str) -> Vec<String> {
    keys_in(&mut text.as_bytes()).unwrap()
}

/// No key of one line is longer.
const LONGEST: usize = 4096;

#[derive(Default)]
struct Keys {
    found: Vec<String>,
    /// A private key that goes on, as far as it was read. All of it says which one it is.
    open: Option<String>,
}

impl Keys {
    fn line(&mut self, line: &str) {
        let found = &mut self.found;
        let header = line.split_once("-----BEGIN ");
        let begins = header.and_then(|(_, l)| l.split_once("PRIVATE KEY"));
        if let Some((_, after)) = begins {
            self.open = Some(String::new());
            self.body(after);
            return;
        }
        if self.open.is_some() {
            self.body(line);
            return;
        }
        if let Some((_, token)) = line.split_once(concat!("_authToken", "="))
            && !token.trim().is_empty()
            && !token.contains('$')
        {
            found.push(token.trim().to_string());
        }
        let word = |c: char| !(c.is_ascii_alphanumeric() || "_-".contains(c));
        found.extend(line.split(word).filter(|w| is_key(w)).map(String::from));
    }

    fn body(&mut self, line: &str) {
        let Some(open) = &mut self.open else { return };
        let (text, ends) = line.split_once("-----END").map_or((line, false), |(text, _)| (text, true));
        open.extend(text.chars().filter(char::is_ascii_alphanumeric));
        if ends || open.len() > 64 << 10 {
            let key = self.open.take().unwrap_or_default();
            self.found.push(format!("private key {key}"));
        }
    }

    fn done(mut self) -> Vec<String> {
        if let Some(key) = self.open.take() {
            self.found.push(format!("private key {key}"));
        }
        self.found
    }
}

fn is_key(word: &str) -> bool {
    // How it begins, and how many letters and digits follow at least.
    const BEGINS: [(&str, usize); 18] = [
        ("github_pat_", 40),
        ("ghp_", 36),
        ("gho_", 36),
        ("ghu_", 36),
        ("ghs_", 36),
        ("ghr_", 36),
        ("glpat-", 20),
        ("sk-ant-", 40),
        ("sk-proj-", 40),
        ("sk_live_", 24),
        ("rk_live_", 24),
        ("whsec_", 32),
        ("xoxb-", 24),
        ("xoxp-", 24),
        ("AIza", 35),
        ("npm_", 36),
        ("hf_", 34),
        ("dop_v1_", 64),
    ];
    let plain = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
    let aws = ["AKIA", "ASIA"].iter().any(|p| {
        word.strip_prefix(p)
            .is_some_and(|r| r.len() == 16 && r.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit()))
    });
    // Ones that only stand for a key, such as `ghp_xxxx`, repeat a few letters.
    let mut letters: Vec<char> = word.chars().collect();
    letters.sort_unstable();
    letters.dedup();
    let real = letters.len() >= 12;
    real && !word.ends_with("EXAMPLE")
        && (aws
            || BEGINS.iter().any(|(b, n)| word.strip_prefix(b).is_some_and(|r| r.len() >= *n && r.chars().all(plain))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn privacy_private_key_files_are_left_out() {
        assert!(key_file("deploy.key"));
        assert!(!key_file("public.pem"));
    }

    #[test]
    fn privacy_punctuation_beside_a_key() {
        let key = format!("ghp_{}", "Ab3dEf6hIj9kLm2nOp5qRs8tUv1wXy4zAb7d");
        for around in [format!("{key}."), format!("before.{key}.after"), format!("({key}),")] {
            assert!(new_key(b"", around.as_bytes()));
            assert!(!new_key(key.as_bytes(), around.as_bytes()));
        }
    }

    #[test]
    fn branch_names() {
        for good in ["fix/double-charge", "main", "a", "Été/12", "x@y", "#12"] {
            branch_name(good).unwrap_or_else(|_| panic!("{good}"));
        }
        for bad in
            ["", "-f", "a b", "a..b", "/a", "a/", "a//b", "a.lock", "a~1", "a^", "a:b", "@", "a\\b", "x@{1}", ".a"]
        {
            assert!(branch_name(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn one_repository_has_many_addresses() {
        for url in [
            "https://github.com/Tide/pool",
            "https://sam:ghp_secret@github.com/tide/pool.git",
            "git@github.com:tide/pool.git",
            "ssh://git@ssh.github.com:443/tide/pool/",
            "github.com/tide/pool",
        ] {
            assert_eq!(place(url), if url.contains("://") || url.contains('@') { "github.com/tide/pool" } else { url });
        }
        assert_eq!(place(r"C:\code\pool.git"), r"C:\code\pool.git");
        assert_ne!(place("https://github.com/tide/pool"), place("https://github.com/tide/pool2"));
    }

    #[test]
    fn ssh_never_asks() {
        assert!(ssh(None).unwrap().starts_with("ssh -o BatchMode=yes"));
        let own = ssh(Some(r#""C:/Program Files/Git/usr/bin/ssh.exe" -i key"#)).unwrap();
        assert!(own.contains("ssh.exe\" -i key -o BatchMode=yes"), "{own}");
        assert_eq!(ssh(Some(r"C:\putty\plink.exe")), None);
    }

    #[test]
    fn keys_in_any_kind_of_file() {
        let key = concat!("ghp_", "Ab3dEf6hIj9kLm2nOp5qRs8tUv1wXy4zAb7d");
        let wide: Vec<u8> = format!("\u{feff}token\r\n{key}\r\n").encode_utf16().flat_map(u16::to_le_bytes).collect();
        assert!(new_key(b"", &wide), "UTF-16, as PowerShell writes it");
        let large = format!("{}\n{key}\n", "a line of words\n".repeat(700_000));
        assert!(new_key(b"", large.as_bytes()), "after the first 8 MB");
        let long = format!("{}{key} {}", "a ".repeat(2_600_000), "b ".repeat(1_000_000));
        assert!(new_key(b"", long.as_bytes()), "in one long line");
        // Another private key in the place of one that was there.
        let header = concat!("-----BEGIN", " PRIVATE KEY-----");
        let pem = |body: &str| format!("{header}\nsame\n{body}\n-----END PRIVATE KEY-----\n");
        assert!(new_key(pem("one").as_bytes(), pem("two").as_bytes()));
        assert!(!new_key(pem("one").as_bytes(), format!("# moved\n{}", pem("one")).as_bytes()));
        assert!(!new_key(pem("one").as_bytes(), pem("one").replace('\n', "\r\n").as_bytes()));
        let json = concat!(r#"{"k": "-----BEGIN"#, r#" PRIVATE KEY-----\nabc\n-----END PRIVATE KEY-----\n"}"#);
        assert!(new_key(b"", json.as_bytes()));
    }

    #[test]
    fn keys_are_found_and_words_about_keys_are_not() {
        let body = "Ab3dEf6hIj9kLm2nOp5qRs8tUv1wXy4zAb7d";
        for key in [
            format!("token = \"ghp_{body}\""),
            format!("github_pat_{body}{body}"),
            format!("AWS=AKIA{}", "2E0A8F3B7C9D1X5Z"),
            format!("const k = 'sk-ant-api03-{body}{body}'"),
            concat!("-----BEGIN", " OPENSSH PRIVATE KEY-----").to_string(),
            concat!("//registry.npmjs.org/:_authToken", "=abcdef").to_string(),
        ] {
            assert!(!keys_of(&key).is_empty(), "{key}");
        }
        for fine in [
            "ghp_xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx",
            "AKIAIOSFODNN7EXAMPLE",
            "//registry.npmjs.org/:_authToken=${NPM_TOKEN}",
            "-----BEGIN PUBLIC KEY-----",
            "the ghp_ in front says what it is",
            "sk-learn-is-a-package",
        ] {
            assert!(keys_of(fine).is_empty(), "{fine}");
        }
        assert!(key_file("id_rsa") && key_file("release.pfx") && !key_file("id_rsa.pub") && !key_file("keys.ts"));
    }
}
