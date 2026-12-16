//! Some files of a copy as they were, and the rest as it is.

use crate::{Git, other, within};
use protocol::{FileState, Id, Problem};

impl Git {
    /// Like [`Git::restore`], for only these files. `from`: the start of the task or a snapshot. Save a snapshot first. A file
    /// with a new name gets its old one back.
    pub fn restore_some(&self, task: &Id, from: &str, files: &[String]) -> Result<(), Problem> {
        let t = self.task(task)?;
        let now = self.now(&t)?;
        let goal = now.state_of(from)?;
        let tree = self.tree(&t);
        let mut names = files.to_vec();
        let changes = tree.changes(&goal.raw, &now.state.raw)?;
        let renamed = changes.into_iter().filter(|f| f.state == FileState::Renamed && files.contains(&f.path));
        names.extend(renamed.filter_map(|f| f.from));
        // A tree of now, with only these names from then. Then it's a whole state like any other.
        let list = self.data.join("snaps").join(task).join("some.index");
        let _ = std::fs::remove_file(&list);
        let git = || tree.run().env("GIT_INDEX_FILE", &list);
        let there = tree.run().args(["ls-tree", "-r", "-z", &goal.raw]).list()?;
        let here = tree.run().args(["ls-tree", "-r", "-z", "--name-only", &now.state.raw]).list()?;
        let mine = |n: &str| names.iter().any(|f| f == n);
        let mut lines: Vec<String> = vec![];
        let was: Vec<(&str, &str)> = there.iter().filter_map(|l| l.split_once('\t')).filter(|(_, n)| mine(n)).collect();
        let none = "0".repeat(goal.raw.len());
        // Also a file that is in the way of one that comes back, or the other way around.
        let goes = |n: &&String| mine(n) || was.iter().any(|(_, w)| within(w, n) || within(n, w));
        lines.extend(here.iter().filter(goes).map(|n| format!("0 {none}\t{n}")));
        lines.extend(was.iter().map(|(info, n)| format!("{info}\t{n}")));
        let made = git()
            .args(["read-tree", &now.state.raw])
            .ok()
            .and_then(|_| git().args(["update-index", "--add", "--replace", "-z", "--index-info"]).names(&lines).ok())
            .and_then(|_| git().args(["write-tree"]).text());
        let _ = std::fs::remove_file(&list);
        let goal = made?;
        if goal.is_empty() {
            return Err(other("Savrion can't put these files back.", "no tree"));
        }
        self.put(&t, &now.state, &goal)
    }
}
