//! The lock files that a Git leaves behind when it's ended halfway. As long as one is there, no Git works in that
//! repository, also not the user's own. Only locks that a command of ours made go away, and only while no other Git is
//! busy there. In doubt they stay, and the user hears which file it is.

use crate::others;
use protocol::Problem;
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::{Duration, Instant, SystemTime};

/// How long another Git gets to end, such as the one an editor starts every few seconds.
const MOMENT: Duration = Duration::from_secs(5);

/// How long the disk gets to say which locks there are.
const LOOK: Duration = Duration::from_secs(3);

#[derive(Clone, Copy, PartialEq)]
pub struct Stamp(Option<SystemTime>, Option<SystemTime>, u64);

impl Stamp {
    pub fn of(m: &fs::Metadata) -> Stamp {
        Stamp(m.created().ok(), m.modified().ok(), m.len())
    }
}

type Found = BTreeMap<PathBuf, Stamp>;

/// Where a command can leave locks, and which were there before it began.
pub struct Before {
    place: Place,
    /// None: the disk didn't say in time. Then nothing of it is ever removed.
    had: Option<HashSet<PathBuf>>,
}

#[derive(Clone)]
struct Place {
    cwd: PathBuf,
    git_dir: Option<PathBuf>,
    index: Option<PathBuf>,
    /// It works in the repositories inside this one too.
    inside: bool,
    /// The settings of the user, when it writes those.
    settings: Vec<PathBuf>,
}

/// If this command can write in a repository. One that isn't named here counts as yes.
pub fn writes(what: &str) -> bool {
    const READ: &str = " version rev-parse rev-list ls-files ls-tree ls-remote cat-file diff diff-tree diff-index \
        diff-files status check-ignore check-attr check-ref-format for-each-ref show-ref merge-base show log \
        hash-object commit-tree mktree var count-objects ";
    let mut words = what.split_whitespace();
    match words.clone().find(|w| !w.starts_with('-')) {
        None => false,
        Some("config") => !words.any(|w| w.starts_with("--get") || w == "--list"),
        Some("symbolic-ref") => !words.any(|w| w == "-q"),
        Some("worktree") => !words.any(|w| w == "list"),
        Some(word) => !READ.contains(&format!(" {word} ")),
    }
}

impl Before {
    pub fn new(what: &str, cwd: &Path, env: impl Fn(&str) -> Option<PathBuf>) -> Before {
        let word = what.split_whitespace().find(|w| !w.starts_with('-'));
        let mut settings = vec![];
        if word == Some("config") && what.contains(" --global") {
            let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from);
            match std::env::var_os("GIT_CONFIG_GLOBAL") {
                Some(own) => settings.push(own.into()),
                None => settings.extend(home.iter().flat_map(|h| [h.join(".gitconfig"), h.join(".config/git/config")])),
            }
        }
        let place = Place {
            cwd: cwd.into(),
            git_dir: env("GIT_DIR").map(|d| cwd.join(d)),
            index: env("GIT_INDEX_FILE").map(|f| cwd.join(f)),
            inside: matches!(word, Some("submodule" | "lfs")),
            settings,
        };
        let at = place.clone();
        Before { had: in_time(LOOK, move || at.locks().into_keys().collect()), place }
    }

    /// After our command was ended: takes its locks away. Gives `why`, with the file in it when one has to stay.
    pub fn tidy(self, why: Problem) -> Problem {
        let Some(had) = self.had else { return unknown(why) };
        let left = in_time(LOOK + MOMENT * 2, move || {
            let began = Instant::now();
            let mut all = self.place.locks();
            all.retain(|f, _| !had.contains(f));
            // Any Git, wherever it works, can be writing the settings of the user.
            let here = self.place.dirs().filter(|_| self.place.settings.is_empty()).map(|d| d.1);
            if all.is_empty() {
                return Some(vec![]);
            }
            // So late that a lock can be of something that began after it.
            (began.elapsed() < LOOK).then(|| remove(all, here))
        });
        let Some(left) = left.flatten() else { return unknown(why) };
        let Some(file) = left.first() else { return why };
        let text = format!(
            "{} Git left a lock in this folder, and another Git may still be busy there, so Savrion doesn't touch it. Wait \
             until that is done. If Git still says then that the folder is busy, delete this file: {}",
            why.text,
            file.display()
        );
        let all: Vec<String> = left.iter().map(|f| f.display().to_string()).collect();
        Problem { text, detail: Some(all.join("\n")), ..why }
    }
}

/// The disk didn't answer.
fn unknown(why: Problem) -> Problem {
    let text = format!(
        "{} The disk answers too slowly to see if Git left a lock. If Git says later that this folder is busy while \
         nothing uses it, delete the file that it names.",
        why.text
    );
    Problem { detail: Some(text.clone()), text, ..why }
}

/// None: the disk doesn't answer.
fn in_time<T: Send + 'static>(time: Duration, work: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || tx.send(work()));
    rx.recv_timeout(time).ok()
}

/// Its own folder, and the one it shares with other worktrees: two with the same one are in the same repository.
fn dirs(dir: &Path) -> Option<(PathBuf, PathBuf)> {
    let is = |d: &Path| d.join("HEAD").is_file() && (d.join("objects").is_dir() || d.join("commondir").is_file());
    let dot = dir.ancestors().find_map(|d| {
        let dot = d.join(".git");
        if dot.is_dir() {
            return Some(dot);
        }
        match fs::read_to_string(&dot) {
            Ok(text) => text.strip_prefix("gitdir:").map(|to| d.join(to.trim())),
            Err(_) => is(d).then(|| d.to_path_buf()),
        }
    })?;
    shared(dot)
}

fn shared(dot: PathBuf) -> Option<(PathBuf, PathBuf)> {
    let common = fs::read_to_string(dot.join("commondir")).map_or(dot.clone(), |to| dot.join(to.trim()));
    Some((dot, fs::canonicalize(common).ok()?))
}

impl Place {
    fn dirs(&self) -> Option<(PathBuf, PathBuf)> {
        match &self.git_dir {
            Some(d) => shared(d.clone()),
            None => dirs(&self.cwd),
        }
    }

    /// Every lock that a Git can have here.
    fn locks(&self) -> Found {
        let mut all = Found::new();
        for file in self.index.iter().chain(&self.settings) {
            let mut name = file.as_os_str().to_os_string();
            name.push(".lock");
            if let Ok(m) = fs::symlink_metadata(&name) {
                all.insert(name.into(), Stamp::of(&m));
            }
        }
        let Some((dot, common)) = self.dirs() else { return all };
        let flat = |dir: &Path, all: &mut Found| look(dir, all, &|_| false);
        // The folder of a worktree has a few of its own.
        if fs::canonicalize(&dot).ok().as_ref() != Some(&common) {
            flat(&dot, &mut all);
            look(&dot.join("refs"), &mut all, &|_| true);
        }
        flat(&common, &mut all);
        look(&common.join("refs"), &mut all, &|_| true);
        for more in ["reftable", "objects/info", "objects/info/commit-graphs"] {
            flat(&common.join(more), &mut all);
        }
        if self.inside {
            look(&common.join("modules"), &mut all, &|name| name != "objects" && name != "logs");
        }
        all
    }
}

/// The locks in this folder, and in the folders inside it for which `into` says yes.
fn look(dir: &Path, all: &mut Found, into: &dyn Fn(&str) -> bool) {
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let (name, Ok(kind)) = (e.file_name().to_string_lossy().into_owned(), e.file_type()) else { continue };
        if kind.is_dir() && into(&name) {
            look(&e.path(), all, into);
        } else if kind.is_file()
            && name.ends_with(".lock")
            && let Ok(m) = fs::symlink_metadata(e.path())
        {
            all.insert(e.path(), Stamp::of(&m));
        }
    }
}

/// Removes these locks as soon as no other Git is busy in this repository. Gives those that have to stay. One that
/// changed or went away in the meantime is of someone else, and isn't touched.
pub fn remove(mut all: Found, repository: Option<PathBuf>) -> Vec<PathBuf> {
    let began = Instant::now();
    // Also in a repository inside it. None: any Git counts.
    let same = |dir: &Path| repository.as_ref().is_none_or(|r| dirs(dir).is_some_and(|d| d.1.starts_with(r)));
    loop {
        all.retain(|f, s| fs::symlink_metadata(f).is_ok_and(|m| Stamp::of(&m) == *s));
        if !all.is_empty() && !others::busy(same) {
            all.retain(|f, s| !crate::sys::remove_alone(f, |m| Stamp::of(m) == *s));
        }
        if all.is_empty() || began.elapsed() > MOMENT {
            return all.into_keys().collect();
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[cfg(test)]
mod tests {
    use super::writes;

    #[test]
    fn what_only_reads_needs_no_look() {
        for w in [" rev-parse --git-dir", " config --get a.b", " config --list -z", " symbolic-ref -q HEAD", " version"]
        {
            assert!(!writes(w), "{w}");
        }
        for w in [" add .", " update-ref -m x y", " config --global --add a b", " -q fetch", " something-new"] {
            assert!(writes(w), "{w}");
        }
    }
}
