//! A folder that another Windows account owns. Git refuses to work there, so that a folder of somebody else can't start
//! programs with its settings. Only the user can say that it's fine.

use crate::{Git, other, plain_path, run};
use protocol::Problem;
use std::path::Path;

impl Git {
    /// Adds this one folder to the user's own Git settings. Only after their yes. Nothing when Git trusts it already.
    pub fn trust(&self, folder: &Path) -> Result<(), Problem> {
        let folder = plain_path(folder)?;
        let ask = || self.git.user(&folder).args(["rev-parse", "--git-dir"]).run();
        let out = ask()?;
        if out.code == 0 {
            return Ok(());
        }
        let Some(name) = named(&out.err) else { return Err(run::failed(" rev-parse", &out)) };
        self.git.user(&folder).args(["config", "--global", "--add", "safe.directory", &name]).ok()?;
        let after = ask()?;
        match after.code {
            0 => Ok(()),
            _ => Err(other("Git still doesn't trust this folder.", after.err)),
        }
    }
}

/// The folder as Git wants to have it. For a network drive that isn't just its path. Never `*`, which is every folder.
fn named(said: &str) -> Option<String> {
    if !said.contains("dubious ownership") {
        return None;
    }
    let line = said.lines().find_map(|l| l.split_once("--add safe.directory "))?.1.trim();
    let name = line.strip_prefix('\'').and_then(|l| l.strip_suffix('\'')).unwrap_or(line).replace("'\\''", "'");
    (name.contains('/') && !name.contains('*')).then_some(name)
}

#[cfg(test)]
mod tests {
    use super::named;

    #[test]
    fn only_the_one_folder_that_git_names() {
        let said = |f: &str| {
            format!(
                "fatal: detected dubious ownership in repository at 'C:/x'\nTo add an exception for this directory, \
                 call:\n\n\tgit config --global --add safe.directory {f}\n"
            )
        };
        assert_eq!(named(&said("'C:/my files/x'")).as_deref(), Some("C:/my files/x"));
        assert_eq!(named(&said("'%(prefix)///server/share/x'")).as_deref(), Some("%(prefix)///server/share/x"));
        assert_eq!(named(&said("C:/x")).as_deref(), Some("C:/x"));
        assert_eq!(named(&said("'C:/it'\\''s'")).as_deref(), Some("C:/it's"));
        assert_eq!(named(&said("'*'")), None);
        assert_eq!(named(&said("'C:/*'")), None);
        assert_eq!(named("fatal: not a git repository"), None);
    }
}
