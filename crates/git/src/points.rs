//! A repository can say that its files are in another folder (`core.worktree`). Savrion works in the folder that was chosen,
//! and nowhere else: every call of ours there gets that folder from [`crate::run::Programs::user`]. What Git does without us
//! is only asked here, to tell the person. A submodule and a linked worktree name the chosen folder itself.

use crate::{Git, above, other};
use protocol::{Problem, Project};
use std::path::{Path, PathBuf};

/// The other folder, and where the settings say it.
pub struct Points {
    pub to: String,
    pub set: String,
}

/// If the settings say something about the place of the files. Only reads them, so it costs nothing in most folders.
fn says(folder: &Path) -> bool {
    let dot = folder.join(".git");
    // A file in a submodule or a linked worktree.
    let dir = match std::fs::read_to_string(&dot) {
        Ok(text) => folder.join(text.trim().trim_start_matches("gitdir:").trim()),
        Err(_) => dot,
    };
    ["config", "config.worktree"].iter().any(|f| {
        let text = std::fs::read(dir.join(f)).unwrap_or_default();
        text.to_ascii_lowercase().windows(8).any(|w| w == b"worktree")
    })
}

/// Without `..`, for a path that isn't there. Only to show it.
fn whole(path: &Path) -> PathBuf {
    let mut all = PathBuf::new();
    for part in path.components() {
        match part {
            std::path::Component::ParentDir => drop(all.pop()),
            part => all.push(part),
        }
    }
    all
}

/// Git's answer without its line end. Other white space can be a part of the name.
pub(crate) fn line(out: &[u8]) -> Result<&str, Problem> {
    let text = std::str::from_utf8(out).map_err(|e| other("Git returned an unreadable folder name.", e))?;
    let text = text.strip_suffix('\n').unwrap_or(text);
    Ok(if cfg!(windows) { text.strip_suffix('\r').unwrap_or(text) } else { text })
}

impl Git {
    /// Where the settings of this folder send Git. None: here, however they write it.
    pub fn points(&self, folder: &Path) -> Result<Option<Points>, Problem> {
        if !says(folder) {
            return Ok(None);
        }
        let ask = ["rev-parse", "--show-toplevel"];
        let (here, there) =
            crate::run::both(|| self.git.user(folder).args(ask).run(), || self.git.as_set(folder).args(ask).run())?;
        if here.code != 0 || there.err.contains("must be run in a work tree") {
            return Ok(None);
        }
        // Not as it's set: for a folder that isn't there, Git then can't even read its settings.
        // And not from an included file: Git doesn't take this one from there.
        let ask = ["config", "--no-includes", "--show-origin", "--get", "core.worktree"];
        let set = self.git.user(folder).args(ask).run()?;
        let set = line(&set.out)?.to_string();
        // It can also be a folder that Git can't go to.
        let to = match there.code {
            0 => line(&there.out)?.to_string(),
            _ => match set.split_once('\t') {
                Some((_, to)) => {
                    // It counts from the folder of the repository, and nobody can see that.
                    let git = self.git.user(folder).args(["rev-parse", "--absolute-git-dir"]).text()?;
                    whole(&Path::new(&git).join(to)).display().to_string()
                }
                None => return Ok(None),
            },
        };
        let real = |f: &str| std::fs::canonicalize(f).ok();
        let here = line(&here.out)?;
        let same = || match (real(here), real(&to)) {
            (Some(a), Some(b)) => a == b || crate::sys::same_folder(&a, &b),
            _ => false,
        };
        if here == to || same() {
            return Ok(None);
        }
        Ok(Some(Points { to, set: format!("core.worktree\n{set}") }))
    }

    /// If this is the top of the repository that the folder is a part of, such as for a link to a folder deep in one.
    pub(crate) fn is_above(&self, top: &Path, folder: &Path) -> bool {
        let real = |f: &Path| std::fs::canonicalize(f).unwrap_or_else(|_| f.into());
        let git = |at: &Path| {
            let said = self.git.as_set(at).args(["rev-parse", "--absolute-git-dir"]).text().ok()?;
            Some(real(Path::new(&said)))
        };
        // The top can also be a repository of its own that has nothing to do with this folder.
        real(folder).starts_with(real(top)) && git(folder).is_some_and(|g| git(top) == Some(g))
    }

    /// What the person has to know before a new task works in this project. It isn't an error: the project was added before,
    /// and nothing of it may get lost.
    pub fn points_note(&self, project: &Project) -> Option<String> {
        let folder = Path::new(&project.folder);
        if let Some(p) = self.points(folder).ok().flatten() {
            return Some(format!(
                "This folder's Git settings point to another folder: {}. Savrion keeps working in {}. Git commands that an agent or you run yourself can change files in the other folder.",
                p.to, project.folder
            ));
        }
        // The base says that there was Git when the project was added.
        let git = above::has(folder) || above::around(folder).is_some();
        (project.base.is_some() && !git && folder.is_dir()).then(|| {
            format!(
                "This project had Git when you added it, but {} has no Git of its own. Is this the folder that you chose? If not, add the right folder as a new project.",
                project.folder
            )
        })
    }
}

/// For a folder that isn't a project yet.
pub(crate) fn elsewhere(p: Points) -> Problem {
    let text = format!(
        "This folder's Git settings point to another folder: {}. Savrion only works in the folder you choose. Choose that folder instead, or take the setting out of this one first.",
        p.to
    );
    other(&text, p.set)
}

/// The top of this repository, when Git answers with it.
pub(crate) fn top(out: &[u8]) -> Result<PathBuf, Problem> {
    crate::plain_path(Path::new(line(out)?))
}
