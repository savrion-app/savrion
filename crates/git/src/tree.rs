//! Takes the exact state of a folder into a Git folder that lies somewhere else.

use crate::run::{Hold, Programs, Run, failed, split};
use crate::scan::{Mode, Scan, Tracked, scan};
use crate::{other, symlinks, text_file};
use protocol::{FileChange, FileState, Problem, ProblemKind};
use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// Turns off everything that would change bytes on the way in or out, and everything a file in the folder can ask for.
pub const EXACT: &str = "* -text -eol -ident -filter -working-tree-encoding !diff !merge\n";
const NOTHING: &str = "Savrion's own data of this task is damaged.";

pub struct Tree<'a> {
    pub git: &'a Programs,
    pub hold: &'a Hold,
    /// The Git folder.
    pub dir: PathBuf,
    /// The folder with the files.
    pub top: PathBuf,
    /// The user's own list of files that Git never sees.
    pub excludes: Option<String>,
    /// Names that already differed from the disk in capitals when the task began.
    pub odd: Vec<String>,
    /// Files of the user that are in the copy and never in Git. See `Git::keep_out`.
    pub out: Vec<String>,
}

/// Git with exact bytes, for the folder `top` and the Git folder `dir`. Only to read.
pub fn look(git: &Programs, dir: &Path, top: &Path, excludes: Option<&str>) -> Run<'static> {
    // A copy that was cleaned up still has its snapshots.
    let r = git.own(if top.is_dir() { top } else { dir }).env("GIT_DIR", dir).env("GIT_WORK_TREE", top);
    let r = r.set("core.autocrlf", "false").set("core.symlinks", symlinks());
    match excludes {
        Some(e) => r.set("core.excludesFile", e),
        None => r,
    }
}

/// Which of these names Git leaves out.
pub fn ignored<S: AsRef<str>>(git: Run, names: &[S]) -> Result<Vec<String>, Problem> {
    check_ignore(git, &[], names)
}

/// `more`: options for `git check-ignore`.
pub fn check_ignore<S: AsRef<str>>(git: Run, more: &[&str], names: &[S]) -> Result<Vec<String>, Problem> {
    // To Git a `:` in front begins an order, such as `:(glob)`, and this command can't be told to take names as they are.
    let asked = names.iter().map(|n| match n.as_ref() {
        n if n.starts_with(':') => format!("./{n}"),
        n => n.to_string(),
    });
    let out = git.args(["check-ignore", "-z", "--stdin"]).args(more).names(asked).run()?;
    // 1: none of them.
    if out.code > 1 {
        return Err(failed(" check-ignore", &out));
    }
    let name = |n: String| if n.starts_with("./:") { n[2..].to_string() } else { n };
    Ok(split(&out.out).into_iter().map(name).collect())
}

impl Tree<'_> {
    /// Git with exact bytes.
    pub fn run(&self) -> Run<'_> {
        self.look().hold(self.hold)
    }

    /// The same for something that only reads. It doesn't need the hold, so two of these can run at the same time.
    pub fn look(&self) -> Run<'static> {
        look(self.git, &self.dir, &self.top, self.excludes.as_deref())
    }

    pub fn tracked(&self) -> Result<Tracked, Problem> {
        let mut tracked = Tracked::new(&self.look().args(["ls-files", "-s", "-z"]).list()?);
        tracked.out = self.out.iter().map(|n| n.to_lowercase()).collect();
        Ok(tracked)
    }

    pub fn scan(&self, tracked: &Tracked) -> Result<Scan, Problem> {
        match std::fs::symlink_metadata(&self.top) {
            Ok(m) if m.is_dir() => Ok(scan(&self.top, tracked, self.saved())),
            // Also when the folder itself became a link to another place.
            _ => Err(crate::gone("The folder is gone.", &self.top)),
        }
    }

    /// When the list of Git was last written.
    fn saved(&self) -> Option<SystemTime> {
        std::fs::metadata(self.dir.join("index")).and_then(|m| m.modified()).ok()
    }

    /// Names on disk that Git knows with other capitals.
    pub fn renamed(&self, tracked: &Tracked, found: &Scan) -> Vec<String> {
        let differs = |n: &&String| found.names.get(&n.to_lowercase()).is_some_and(|d| d != *n);
        let mut names: Vec<String> = tracked.names.keys().filter(differs).cloned().collect();
        names.retain(|n| !self.odd.contains(n));
        names
    }

    /// Everything in the folder that isn't ignored, as a Git tree.
    pub fn take(&self, tracked: &Tracked, found: &Scan) -> Result<String, Problem> {
        let under = |list: &[String], name: &str| list.iter().any(|l| within(name, l));
        let mut drop = self.renamed(tracked, found);
        if !found.links.is_empty() {
            drop.extend(tracked.names.keys().filter(|n| under(&found.links, n)).cloned());
        }
        let mut repos = found.repos.clone();
        repos.retain(|r| tracked.names.get(r) != Some(&Mode::Submodule));
        if !repos.is_empty() {
            let ignored = self.ignored("", &repos)?;
            repos.retain(|r| !under(&ignored, r));
            drop.extend(tracked.names.keys().filter(|n| under(&repos, n)).cloned());
        }
        self.forget(&drop)?;

        let skip: Vec<&String> = found.links.iter().chain(&found.skip).chain(&repos).collect();
        // Many small files are slow to make, because Windows looks at each of them. So many objects go into one file. Not
        // for a few, and not again and again: Git would have to search through all of those files.
        let packs = std::fs::read_dir(self.dir.join("objects").join("pack")).map_or(0, |d| d.count() / 3);
        self.add("", &skip, found.fresh >= 100 && packs < 50)?;
        for repo in &repos {
            self.take_inner(repo, &skip)?;
        }
        write_tree(&self.dir, self.run())
    }

    /// Takes names out of Git's list. The files stay.
    pub fn forget(&self, names: &[String]) -> Result<(), Problem> {
        if names.is_empty() {
            return Ok(());
        }
        self.run().args(["update-index", "--force-remove", "-z", "--stdin"]).names(names).ok().map(drop)
    }

    /// For the folder itself, or for a repository inside it, which then gets a list of its own.
    fn at(&self, sub: &str) -> Run<'_> {
        if sub.is_empty() {
            return self.run();
        }
        let top = self.top.join(sub);
        self.run().cwd(&top).env("GIT_WORK_TREE", &top).env("GIT_INDEX_FILE", self.dir.join("inner.index"))
    }

    pub(crate) fn ignored<S: AsRef<str>>(&self, sub: &str, names: &[S]) -> Result<Vec<String>, Problem> {
        ignored(self.at(sub), names)
    }

    /// `git add` of everything in `sub`, without the names in `skip`.
    fn add(&self, sub: &str, skip: &[&String], many: bool) -> Result<(), Problem> {
        let from = if sub.is_empty() { 0 } else { sub.len() + 1 };
        let mut skip: Vec<&str> = (skip.iter().filter(|s| sub.is_empty() || (s.len() > from && within(s, sub))))
            .map(|s| &s[from..])
            .collect();
        // One inside another is already left out with it.
        skip.sort_unstable();
        skip.dedup_by(|b, a| within(b, a));
        if !skip.is_empty() {
            // Git gives an error when we name something that it ignores anyway.
            let ignored = self.ignored(sub, &skip)?;
            skip.retain(|s| !ignored.iter().any(|i| i == s));
        }
        let skip = skip.iter().map(|s| format!(":(exclude,literal){s}"));
        let what: Vec<String> = std::iter::once(".".to_string()).chain(skip).collect();
        let mut tries = 0;
        loop {
            let git = self.at(sub);
            // Files above this size are written into one pack, in the order they come.
            let git = if many { git.set("core.bigFileThreshold", "1") } else { git };
            let add = git.args(["add", "-A", "--pathspec-from-file=-", "--pathspec-file-nul"]);
            let out = add.names(&what).run()?;
            tries += 1;
            if out.code == 0 {
                return Ok(());
            }
            let p = failed(" add", &out);
            // Often only a virus scanner, or a program that just writes the file.
            if p.kind != ProblemKind::FolderBusy || tries == 5 {
                return Err(p);
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    }

    /// Git sees a repository inside the folder as one thing without files. We want the files.
    fn take_inner(&self, repo: &str, skip: &[&String]) -> Result<(), Problem> {
        let _ = std::fs::remove_file(self.dir.join("inner.index"));
        self.add(repo, skip, false)?;
        if self.at(repo).args(["ls-files", "-z"]).ok()?.is_empty() {
            return Ok(());
        }
        let tree = self.at(repo).args(["write-tree"]).text()?;
        self.run().args(["read-tree", &format!("--prefix={repo}/"), &tree]).ok().map(drop)
    }

    pub fn commit(&self, tree: &str, parent: Option<&str>, message: &str) -> Result<String, Problem> {
        let parent = parent.into_iter().flat_map(|p| ["-p", p]);
        self.run().args(["commit-tree", tree]).args(parent).args(["-F", "-"]).input(message).text()
    }

    /// The files that differ between two trees, as Git sees them: no renames, with kind and number of both sides.
    pub fn between(&self, a: &str, b: &str) -> Result<Vec<Entry>, Problem> {
        let out = self.look().args(["diff-tree", "-r", "-z", "--no-renames", "--raw", a, b]).list()?;
        Ok(out.chunks_exact(2).filter_map(|c| Entry::new(&c[0], &c[1])).collect())
    }

    pub fn changes(&self, a: &str, b: &str) -> Result<Vec<FileChange>, Problem> {
        let out = self.look().args(["diff-tree", "-r", "-z", "-M", "--raw", "--numstat", a, b]).list()?;
        let mut out = out.into_iter();
        let (mut files, mut count) = (Vec::<FileChange>::new(), HashMap::new());
        while let Some(line) = out.next() {
            if line.starts_with(':') {
                let state = match line.rsplit(' ').next().and_then(|s| s.chars().next()) {
                    Some('A') => FileState::Added,
                    Some('D') => FileState::Removed,
                    Some('R') => FileState::Renamed,
                    _ => FileState::Changed,
                };
                let from = if state == FileState::Renamed { out.next() } else { None };
                let path = out.next().unwrap_or_default();
                files.push(FileChange {
                    path,
                    from,
                    state,
                    added: 0,
                    removed: 0,
                    binary: false,
                    why: None,
                    maybe: false,
                });
            } else {
                let mut part = line.splitn(3, '\t');
                let (added, removed) = (part.next().unwrap_or(""), part.next().unwrap_or(""));
                let mut path = part.next().unwrap_or("").to_string();
                if path.is_empty() {
                    // Renamed: the old and the new name follow.
                    out.next();
                    path = out.next().unwrap_or_default();
                }
                let n = |s: &str| s.parse().unwrap_or(0);
                count.insert(path, (n(added), n(removed), added == "-"));
            }
        }
        for f in &mut files {
            (f.added, f.removed, f.binary) = count.get(&f.path).copied().unwrap_or_default();
        }
        Ok(files)
    }
}

/// A name, or something in a folder with that name.
pub fn within(name: &str, folder: &str) -> bool {
    name.strip_prefix(folder).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub path: String,
    /// `A`, `D`, `M` or `T`.
    pub state: char,
    pub old_mode: String,
    pub new_mode: String,
    pub old: String,
    pub new: String,
}

impl Entry {
    pub fn new(info: &str, path: &str) -> Option<Entry> {
        let mut p = info.strip_prefix(':')?.split(' ').map(String::from);
        let (old_mode, new_mode, old, new) = (p.next()?, p.next()?, p.next()?, p.next()?);
        Some(Entry { path: path.into(), state: p.next()?.chars().next()?, old_mode, new_mode, old, new })
    }
}

/// Locks that a killed `git` left in a Git folder of ours. Nobody else works there while we have its `Hold`.
pub fn unlock(dir: &Path) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = e.file_name();
        if name.to_string_lossy().ends_with(".lock") {
            let _ = std::fs::remove_file(e.path());
        } else if (name == "refs" || dir.components().any(|c| c.as_os_str() == "refs"))
            && e.file_type().is_ok_and(|t| t.is_dir())
        {
            unlock(&e.path());
        }
    }
}

/// The last bytes of Git's list are a sum over all of it. So this changes with every change in the list.
fn list_sum(dir: &Path) -> Option<String> {
    let mut f = std::fs::File::open(dir.join("index")).ok()?;
    f.seek(SeekFrom::End(-20)).ok()?;
    let mut sum = [0; 20];
    f.read_exact(&mut sum).ok()?;
    // Git can be told to leave it out.
    (sum != [0; 20]).then(|| sum.iter().map(|b| format!("{b:02x}")).collect())
}

/// The tree of the list in this Git folder, if it's still the list that we last wrote a tree of.
pub fn known_tree(dir: &Path) -> Option<String> {
    let note = std::fs::read_to_string(dir.join("savrion.tree")).ok()?;
    let (sum, tree) = note.strip_suffix('\n')?.split_once(' ')?;
    (list_sum(dir)? == sum).then(|| tree.to_string())
}

/// `git write-tree`, or nothing at all when the list didn't change.
pub fn write_tree(dir: &Path, git: Run) -> Result<String, Problem> {
    if let Some(tree) = known_tree(dir) {
        return Ok(tree);
    }
    let tree = git.args(["write-tree"]).text()?;
    if let Some(sum) = list_sum(dir) {
        // Without this note we only do it again.
        let _ = std::fs::write(dir.join("savrion.tree"), format!("{sum} {tree}\n"));
    }
    Ok(tree)
}

/// Lets a name in a Git folder of ours point to a commit, as `git update-ref` does. Nobody else works there now.
pub fn point(dir: &Path, name: &str, commit: &str) -> Result<(), Problem> {
    let failed = |e| other("Savrion can't save in its own folder.", e);
    let (path, new) = (dir.join(name), dir.join("savrion.ref"));
    std::fs::create_dir_all(path.parent().unwrap_or(&path)).map_err(failed)?;
    let mut f = std::fs::File::create(&new).map_err(failed)?;
    f.write_all(format!("{commit}\n").as_bytes()).and_then(|()| f.sync_all()).map_err(failed)?;
    drop(f);
    computer::rename(&new, &path).map_err(failed)
}

/// An empty Git folder of ours, the same as `git init --bare` makes. `same`: shares what's in this other one.
pub fn new_dir(dir: &Path, format: &str, same: Option<&Path>) -> Result<(), Problem> {
    for d in ["objects/info", "objects/pack", "refs/heads"] {
        std::fs::create_dir_all(dir.join(d)).map_err(|e| other(NOTHING, e))?;
    }
    let config = match format {
        "sha1" => "[core]\n\trepositoryformatversion = 0\n\tbare = true\n".to_string(),
        f => format!("[core]\n\trepositoryformatversion = 1\n\tbare = true\n[extensions]\n\tobjectformat = {f}\n"),
    };
    text_file(&dir.join("config"), &config)?;
    text_file(&dir.join("HEAD"), "ref: refs/heads/main\n")?;
    if let Some(other) = same {
        share(&dir.join("objects"), other)?;
    }
    Ok(())
}

/// What `git clone --shared` does: objects that aren't here are read from the other folder.
pub fn share(objects: &Path, mirror: &Path) -> Result<(), Problem> {
    let place = mirror.join("objects").to_string_lossy().replace('\\', "/");
    text_file(&objects.join("info").join("alternates"), &format!("{place}\n"))?;
    // A repository with only the newest part of its history.
    let (from, git_dir) = (mirror.join("shallow"), objects.parent().unwrap_or(objects));
    if from.is_file() {
        std::fs::copy(from, git_dir.join("shallow")).map_err(|e| other(NOTHING, e))?;
    }
    Ok(())
}
