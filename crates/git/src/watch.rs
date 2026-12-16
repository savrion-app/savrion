//! The files of the user's own folder, for an automation that starts when they change. Only reads.

use crate::{Git, plain_path, run};
use protocol::{Problem, Project};
use std::path::Path;

impl Git {
    /// The names from the top, with `/`, without what `.gitignore` leaves out. Files that are gone can still be in it.
    pub fn listed(&self, project: &Project) -> Result<Vec<String>, Problem> {
        let top = plain_path(Path::new(&project.folder))?;
        let ask = ["ls-files", "-z", "--cached", "--others", "--exclude-standard", "--deduplicate"];
        let out = self.git.user(&top).set("core.fsmonitor", "false").args(ask).run()?;
        if out.code == 0 {
            return Ok(run::split(&out.out));
        }
        // A folder without Git.
        if out.err.contains("not a git repository") {
            let mut found = vec![];
            walk(&top, "", &mut found);
            return Ok(found);
        }
        Err(run::failed(" ls-files", &out))
    }
}

/// Never through a link, and without packages and what Office and Windows put there for a moment.
fn walk(dir: &Path, rel: &str, found: &mut Vec<String>) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let Ok(name) = e.file_name().into_string() else { continue };
        let left_out = ["Thumbs.db", "desktop.ini", ".DS_Store", "node_modules", ".git"].contains(&name.as_str())
            || name.starts_with("~$")
            || name.starts_with(".~lock.");
        let Ok(kind) = e.file_type() else { continue };
        if left_out || kind.is_symlink() {
            continue;
        }
        let rel = format!("{rel}{name}");
        if kind.is_dir() {
            walk(&e.path(), &format!("{rel}/"), found);
        } else {
            found.push(rel);
        }
    }
}
