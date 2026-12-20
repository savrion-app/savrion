//! Where things stand, for the screen: the branch that is open in the user's folder, and how many commits of the project a
//! copy doesn't have yet. Only reads, never waits for a hold and never writes, also not in the user's repository: it's
//! asked again and again while the window is open.

use crate::{Git, plain_path};
use protocol::{Head, Id, Problem, Project};
use std::collections::HashMap;
use std::path::Path;

/// How far back the project's history is searched for the commit a copy began from. Older than that: not known.
const FAR: &str = "5000";

impl Git {
    /// What is open in the user's folder now. None: the project has no Git of its own (also when it's a part of a larger
    /// repository), or the folder isn't a repository any more.
    pub fn open_head(&self, project: &Project) -> Result<Option<Head>, Problem> {
        if project.base.is_none() {
            return Ok(None);
        }
        let top = plain_path(Path::new(&project.folder))?;
        let named = self.git.user(&top).args(["symbolic-ref", "-q", "--short", "HEAD"]).run()?;
        match named.code {
            0 => {
                let branch = String::from_utf8_lossy(&named.out).trim().to_string();
                return Ok(Some(Head { branch: Some(branch).filter(|b| !b.is_empty()), commit: None }));
            }
            // Not a branch: a commit.
            1 => {}
            _ => return Ok(None),
        }
        let at = self.git.user(&top).args(["rev-parse", "-q", "--verify", "--short", "HEAD"]).run()?;
        let commit = String::from_utf8_lossy(&at.out).trim().to_string();
        Ok((at.code == 0).then_some(Head { branch: None, commit: Some(commit).filter(|c| !c.is_empty()) }))
    }

    /// The tree of the project that a task's copy began from, or was last brought up to with a solve or after a merge:
    /// the `clean` side of its snapshot `start`. The same `start` gives the same answer for good. None: a folder without Git,
    /// or a task without a copy.
    pub fn began_with(&self, task: &Id, start: &str) -> Result<Option<String>, Problem> {
        let Some(info) = self.info(task)? else { return Ok(None) };
        if info.plain || start.is_empty() {
            return Ok(None);
        }
        let raw = self.data.join("snaps").join(task).join("raw.git");
        let ask = ["log", "-1", "--no-show-signature", "--format=%s", start];
        let said = self.git.own(&raw).env("GIT_DIR", &raw).args(ask).text()?;
        Ok(said.strip_prefix("clean ").map(|t| t.trim().to_string()).filter(|t| !t.is_empty()))
    }

    /// For each tree from [`Git::began_with`]: how many commits `tip` of the project's branch has after the newest commit
    /// with that tree. 0: up to date. None: that tree isn't in the last 5,000 commits, such as for a copy of a pull request.
    /// One look at the history for all of them, and one count for each that is behind.
    pub fn behind(&self, project: &Project, tip: &str, trees: &[String]) -> Result<Vec<Option<u32>>, Problem> {
        if project.base.is_none() || tip.is_empty() || trees.is_empty() {
            return Ok(vec![None; trees.len()]);
        }
        let top = plain_path(Path::new(&project.folder))?;
        // `rev-list` and not `log`: the user's settings for `log` can add lines.
        let ask = ["rev-list", "-n", FAR, "--format=%T", tip, "--"];
        let said = self.git.user(&top).args(ask).text()?;
        // The newest commit with each tree. A tree can come back when someone took changes back.
        let mut first: HashMap<&str, &str> = HashMap::new();
        let mut lines = said.lines();
        while let (Some(commit), Some(tree)) = (lines.next(), lines.next()) {
            let commit = commit.strip_prefix("commit ").unwrap_or(commit).trim();
            first.entry(tree.trim()).or_insert(commit);
        }
        let mut counts = HashMap::new();
        let mut all = vec![];
        for tree in trees {
            let Some(&from) = first.get(tree.as_str()) else {
                all.push(None);
                continue;
            };
            if from == tip {
                all.push(Some(0));
                continue;
            }
            if let Some(n) = counts.get(from) {
                all.push(Some(*n));
                continue;
            }
            let range = format!("{from}..{tip}");
            let n = self.git.user(&top).args(["rev-list", "--count", &range, "--"]).text()?.parse().ok();
            if let Some(n) = n {
                counts.insert(from, n);
            }
            all.push(n);
        }
        Ok(all)
    }
}
