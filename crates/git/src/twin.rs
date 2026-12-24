//! A second copy beside the one of a task, with the files as they were at some moment.

use crate::{Copy, Git, other};
use protocol::{Id, Problem, Project};

/// How far back we look for the commit that a copy began with. Those above it are of the agent itself.
const FAR: &str = "2000";

impl Git {
    /// A copy for the task `new` that begins at the same commit as the one of `task`, with the files as they were at the
    /// snapshot `at`. None: as they are now. The other copy stays as it is.
    pub fn twin(&self, project: &Project, task: &Id, at: Option<&str>, new: &Id) -> Result<Copy, Problem> {
        let at = match at {
            Some(at) => at.to_string(),
            None => self.snapshot(task)?,
        };
        let (start, from) = {
            let t = self.task(task)?;
            let all = self.git.own(&t.copy).hold(&t.hold).args(["rev-list", "-n", FAR, "HEAD"]).text()?;
            let mirror = self.mirror(project);
            let ask = self.git.own(&mirror).env("GIT_DIR", &mirror).args(["cat-file", "--batch-check"]);
            let there = ask.input(all.clone() + "\n").run()?;
            let there = String::from_utf8_lossy(&there.out).into_owned();
            let known = there.lines().find_map(|l| l.split_once(" commit ").map(|(id, _)| id.to_string()));
            (t.info.start.clone(), known.ok_or_else(|| other("Savrion can't find where this copy began.", all))?)
        };
        // First what it has to become. When that moment is gone, nothing has been made yet.
        let (puts, left) = self.take_until(task, &start, Some(&at))?;
        let made = (|| {
            let mut copy = self.copy_at(project, new, None, Some(&from))?;
            let stays = self.give(new, puts, false)?;
            copy.notes.extend(left.iter().chain(&stays).map(|l| format!("{} didn't come along. {}", l.path, l.why)));
            Ok(copy)
        })();
        if made.is_err() {
            let _ = self.drop_copy(new);
        }
        made
    }
}
