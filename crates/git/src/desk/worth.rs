//! What is worth a copy in our store, and what would be gone for good.
//!
//! The disk is the user's. Nobody asked for a second copy of a folder with films, so a look only keeps what is small and
//! what fits, the smallest first. A larger file is kept just before a step names it. What that leaves out is said before
//! something happens, with [`Git::desk_lost`].

use super::book::{Has, Known, Line, Side, Why, nanos};
use super::look::online;
use super::store::BIG;
use super::{Room, excludes};
use crate::tree::{ignored, look};
use crate::{Desk, Git, delete, plain_path, slashes, sys};
use protocol::{Id, LeftAlone, Lost, Problem};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

/// Together, of files that nobody touched yet. Never more than a twentieth of the room on the disk.
const MOST: u64 = 300 * 1000 * 1000;
/// This much of the disk always stays free.
const FREE: u64 = 500 * 1000 * 1000;
/// Files that the project leaves out are kept until this size: settings, keys, a small database.
const OUT: u64 = 10 * 1000 * 1000;
const HISTORY: &str = "It belongs to Git, so it's the history of a project.";
/// How long it may take to see how large something is outside the folder of the task.
pub const LOOK: Duration = Duration::from_secs(1);
/// Names in one answer.
const NAMES: usize = 200;

/// Packages and caches. They come back with one command, when the project leaves them out: a folder of the user can have the
/// same name.
const PACKAGES: [&str; 14] = [
    "node_modules",
    ".venv",
    "venv",
    "__pycache__",
    ".cache",
    ".parcel-cache",
    ".gradle",
    ".pytest_cache",
    ".mypy_cache",
    ".ruff_cache",
    ".tox",
    ".turbo",
    "pods",
    ".terraform",
];
/// Only a program gives a folder one of these names, so these come back whatever the project says.
const SURE: [&str; 2] = ["node_modules", "__pycache__"];
/// What a build makes.
const BUILDS: [&str; 10] =
    ["target", "dist", "build", "obj", ".next", ".nuxt", ".svelte-kit", "coverage", ".nyc_output", "deriveddata"];

fn has_part(path: &str, names: &[&str]) -> bool {
    path.split('/').any(|p| names.iter().any(|n| p.eq_ignore_ascii_case(n)))
}

fn packages(path: &str) -> bool {
    has_part(path, &PACKAGES)
}

/// A program made it, and can make it again.
pub fn made(path: &str) -> bool {
    packages(path) || has_part(path, &BUILDS)
}

pub fn database(path: &str) -> bool {
    let end = path.rsplit('.').next().unwrap_or_default().to_lowercase();
    ["db", "db3", "sqlite", "sqlite3", "mdb", "accdb", "realm", "rdb", "ldb", "mdf", "ldf"].contains(&end.as_str())
}

/// If a file that the project leaves out is kept.
pub fn small_out(path: &str, size: u64) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path).to_lowercase();
    // These come and go by themselves.
    let passes = ["-wal", "-shm", "-journal", ".log", ".tmp", ".pyc", ".tsbuildinfo", ".eslintcache", ".lock"];
    size <= OUT && !made(path) && !passes.iter().any(|p| name.ends_with(p))
}

/// A file, its size, and why nobody can bring it back.
type Gone = (String, u64, &'static str);

/// What was moved away before a command deleted it.
#[derive(Debug, Default)]
pub struct Rescued {
    /// From the top of the folder, or whole paths.
    pub went: Vec<String>,
    pub left: Vec<LeftAlone>,
    pub bytes: u64,
}

/// The room that is left for files that nobody touched, and for those that a step is going to touch.
pub struct Spare {
    /// For files that nobody touched.
    pub wide: u64,
    pub touched: u64,
}

impl Room<'_> {
    pub fn spare(&self) -> Spare {
        let store = files_in(&self.dir.join("store.git").join("objects")).iter().map(|f| f.1).sum::<u64>();
        let free = sys::free(&self.dir).unwrap_or(u64::MAX / 2);
        let room = free.saturating_sub(FREE);
        Spare { wide: MOST.min((free + store) / 20).saturating_sub(store).min(room), touched: room / 2 }
    }

    /// All bytes that something still refers to. None: a line that this version can't read, so it can be anything.
    fn in_use(&self) -> Option<HashSet<String>> {
        let mut ids: HashSet<String> = HashSet::new();
        ids.extend(self.book.table.values().filter_map(|k| match &k.has {
            Has::Own(id) => Some(id.clone()),
            _ => None,
        }));
        for line in &self.book.lines {
            let (Line::Look { dids: ones, .. } | Line::Undo { files: ones, .. } | Line::Undone { dids: ones, .. }) =
                line.as_ref()?
            else {
                continue;
            };
            for side in ones.iter().flat_map(|o| [&o.before, &o.after]) {
                if let Side::Blob(id) = side {
                    ids.insert(id.clone());
                }
            }
        }
        Some(ids)
    }
}

impl Git {
    /// What nobody could bring back if these files, folders or patterns such as `*.mov` went away now. Without `paths`: of the
    /// whole folder. Quick: it waits for nobody and reads no file. What changed since the last look counts as not kept.
    pub fn desk_lost(&self, desk: &Desk, paths: &[String]) -> Result<Lost, Problem> {
        let found: Vec<PathBuf> = match paths.is_empty() {
            true => vec![],
            false => {
                let top = plain_path(&desk.top)?;
                paths.iter().flat_map(|p| matching(&top, p, true)).collect()
            }
        };
        let mut gone = self.would_go(desk, (!paths.is_empty()).then_some(&found))?;
        gone.sort_by(|a, b| (b.1, &a.0).cmp(&(a.1, &b.0)));
        let (count, bytes) = (gone.len() as u32, gone.iter().map(|g| g.1).sum());
        let files = gone.into_iter().take(NAMES).map(|(path, _, why)| LeftAlone { path, why: why.into() }).collect();
        Ok(Lost { files, count, bytes })
    }

    /// For a command that is about to delete these, each one a whole path as [`matching`] finds it: moves away what nobody
    /// could bring back, so the command finds only the rest. Gives what went, how large that was, and what had to stay, with
    /// why. An Undo of this task brings it back. `copy`: it works in a copy with snapshots, so only what is outside of that
    /// counts. `title`: of the task, for the list of [`Git::held`].
    pub fn desk_rescue(
        &self,
        desk: &Desk,
        task: &Id,
        title: &str,
        paths: &[PathBuf],
        copy: bool,
    ) -> Result<Rescued, Problem> {
        let all = self.would_lose(desk, paths, copy)?;
        if all.is_empty() {
            return Ok(Rescued::default());
        }
        let paths: Vec<PathBuf> = all.iter().map(|a| a.0.clone()).collect();
        let (went, left) = self.desk_aside(desk, task, title, &paths)?;
        let under = |a: &str| went.iter().any(|w| a == w || a.strip_prefix(w).is_some_and(|r| r.starts_with('/')));
        let gone = all.iter().flat_map(|a| &a.1).filter(|g| under(&g.0));
        let mut sizes: Vec<(&str, u64)> = gone.map(|g| (g.0.as_str(), g.1)).collect();
        sizes.sort_unstable();
        sizes.dedup();
        let bytes = sizes.iter().map(|s| s.1).sum();
        Ok(Rescued { went, left, bytes })
    }

    /// Which of these [`Git::desk_rescue`] would move away now.
    pub fn desk_would_rescue(&self, desk: &Desk, paths: &[PathBuf], copy: bool) -> Result<Vec<String>, Problem> {
        let all = self.would_lose(desk, paths, copy)?;
        Ok(all.into_iter().map(|a| crate::slashes(&a.0.to_string_lossy())).collect())
    }

    /// Every one of these with something that nobody could bring back, and what that is.
    fn would_lose(&self, desk: &Desk, paths: &[PathBuf], copy: bool) -> Result<Vec<(PathBuf, Vec<Gone>)>, Problem> {
        let top = plain_path(&desk.top)?;
        let mut all: Vec<(PathBuf, String)> = vec![];
        let there = paths.iter().filter(|p| fs::symlink_metadata(p).is_ok());
        for path in there.map(|p| p.components().collect::<PathBuf>()) {
            match inside(&top, &path) {
                // Everything in the folder: one by one, so what we do have stays for the command.
                Some(rel) if rel.is_empty() && !copy => {
                    let parts = fs::read_dir(&path).into_iter().flatten().flatten();
                    all.extend(parts.filter_map(|e| Some((e.path(), e.file_name().into_string().ok()?))));
                }
                Some(_) if copy => {}
                Some(rel) => all.push((path, rel)),
                None => all.push((path.clone(), whole(&path))),
            }
        }
        let names: Vec<PathBuf> = all.iter().map(|a| a.0.clone()).collect();
        if names.is_empty() {
            return Ok(vec![]);
        }
        let gone = self.would_go(desk, Some(&names))?;
        let under = |a: &str, b: &str| a == b || a.strip_prefix(b).is_some_and(|r| r.starts_with('/'));
        let lost = |rel: &str| gone.iter().filter(|g| under(&g.0, rel)).cloned().collect::<Vec<Gone>>();
        let all = all.into_iter().map(|(path, rel)| (path, lost(&rel)));
        Ok(all.filter(|a| !a.1.is_empty()).collect())
    }

    /// None: everything in the folder.
    fn would_go(&self, desk: &Desk, paths: Option<&Vec<PathBuf>>) -> Result<Vec<Gone>, Problem> {
        let top = plain_path(&desk.top)?;
        let dir = self.desk_dir(&desk.key);
        let table = super::book::table(&dir).map(|(_, t)| t).unwrap_or_default();
        let mut gone: Vec<Gone> = vec![];
        let mut all: Vec<(String, fs::Metadata)> = vec![];
        // The history of a project in there. Git itself says when it's deleted with the whole folder.
        let mut history = vec![];
        let mut packed = vec![];
        if paths.is_none() {
            list(&top, "", false, &mut all, &mut vec![], &mut packed);
        }
        for path in paths.into_iter().flatten() {
            match inside(&top, path) {
                Some(rel) if rel.split('/').any(|p| p.eq_ignore_ascii_case(".git")) => {
                    gone.push((rel, 0, HISTORY));
                }
                Some(rel) => list(&top, &rel, false, &mut all, &mut history, &mut packed),
                None => {
                    // Outside it can be a whole disk. Then this much has to do.
                    let size = files_until(path, Instant::now() + LOOK).iter().map(|f| f.1).sum();
                    gone.push((whole(path), size, "It's outside the folder where this task works."));
                }
            }
        }
        // A folder with the name of packages can just as well be of the user. The project says so by leaving it out.
        let store = dir.join("store.git");
        let leaves_out = |names: &[&str]| -> Result<HashSet<String>, Problem> {
            if names.is_empty() || !store.is_dir() {
                return Ok(HashSet::new());
            }
            let git = look(&self.git, &store, &top, excludes(&dir).as_deref());
            Ok(ignored(git, names)?.into_iter().collect())
        };
        let names: Vec<&str> = packed.iter().map(String::as_str).collect();
        let out = leaves_out(&names)?;
        for rel in packed.iter().filter(|p| !out.contains(*p) && !has_part(p, &SURE)) {
            list(&top, rel, true, &mut all, &mut history, &mut vec![]);
        }
        gone.extend(history.into_iter().map(|h| (h, 0, HISTORY)));
        all.sort_by(|a, b| a.0.cmp(&b.0));
        all.dedup_by(|a, b| a.0 == b.0);
        // What a build made can be made again, when the project says so by leaving it out.
        let builds: Vec<&str> =
            all.iter().map(|f| f.0.as_str()).filter(|p| made(p) && !table.contains_key(*p)).collect();
        let out = leaves_out(&builds)?;
        let comes_back = |p: &String| out.contains(p) || has_part(p, &SURE) && !table.contains_key(p);
        for (path, m) in all.iter().filter(|f| !comes_back(&f.0)) {
            let is = (m.modified().map_or(0, nanos), m.len());
            let why = match table.get(path) {
                Some(Known { has: Has::Not(why), .. }) => why.words(),
                Some(k) if (k.time, k.size) != is => "It changed just now, and Savrion hasn't kept that yet.",
                Some(_) => continue,
                None if online(m) => Why::Online.words(),
                None if m.len() > BIG => Why::Big.words(),
                None => "Savrion has no copy of it.",
            };
            gone.push((path.clone(), m.len(), why));
        }
        Ok(gone)
    }

    /// Makes the stores of all folders as small as they can be.
    pub fn desks_tidy(&self) {
        for desk in self.desks() {
            let store = files_in(&self.desk_dir(&desk.key).join("store.git").join("objects"));
            // Below this there is nothing to win.
            if store.iter().map(|f| f.1).sum::<u64>() > 20 * 1000 * 1000 || store.len() > 1000 {
                let _ = self.desk_tidy(&desk);
            }
        }
    }

    /// Every folder where a task works, once.
    pub(super) fn desks(&self) -> Vec<Desk> {
        let tasks = fs::read_dir(self.data.join("tasks")).into_iter().flatten().flatten();
        let names = tasks.filter_map(|e| Some(e.file_name().to_str()?.strip_suffix(".desk")?.to_string()));
        let mut done = HashSet::new();
        names.filter_map(|t| self.desk(&t)).filter(|d| done.insert(d.key.clone())).collect()
    }

    /// Throws out of the store of a folder what nothing refers to anymore, such as how a file was between two looks, and
    /// keeps files that look like each other as one and what differs. Nobody waits for this, so messages go on meanwhile.
    #[doc(hidden)]
    pub fn desk_tidy(&self, desk: &Desk) -> Result<(), Problem> {
        let store = self.desk_dir(&desk.key).join("store.git");
        let objects = store.join("objects");
        let packs = objects.join("pack");
        let (ids, old) = {
            let room = self.room(desk)?;
            (room.in_use(), files_in(&objects))
        };
        let Some(ids) = ids.filter(|i| !i.is_empty()) else { return Ok(()) };
        let names: String = ids.iter().map(|id| format!("{id}\n")).collect();
        let git = self.git.own(&store).env("GIT_DIR", &store).set("pack.threads", "2");
        let git = self.git.lasting(git.set("core.bigFileThreshold", "5m"), "pack,pack-metadata");
        // It fails when one of them isn't there, and then everything stays.
        let new = git.args(["pack-objects", "-q"]).arg(&packs.join("pack")).input(names).text()?;
        let new = new.trim().to_string();
        if new.len() < 40 || !packs.join(format!("pack-{new}.idx")).is_file() {
            return Ok(());
        }
        // What is in the new pack doesn't have to be there loose too.
        self.git.own(&store).env("GIT_DIR", &store).args(["prune-packed", "-q"]).ok()?;
        let room = self.room(desk)?;
        // Something came to it in the meantime. The next time is early enough.
        if !room.in_use().is_some_and(|now| now.is_subset(&ids)) {
            return Ok(());
        }
        // Trees for a list of changes are made again when someone asks, but maybe not while they look at one.
        let day = SystemTime::now() - Duration::from_secs(24 * 60 * 60);
        for (file, _) in old {
            let name = file.file_name().unwrap_or_default().to_string_lossy().into_owned();
            let goes = match file.parent() == Some(packs.as_path()) {
                true => !name.contains(&new),
                false => fs::metadata(&file).and_then(|m| m.modified()).is_ok_and(|t| t < day),
            };
            if goes {
                // Maybe it's open for a moment. Then it goes the next time.
                let _ = delete(&file);
            }
        }
        Ok(())
    }
}

/// What a name from a command stands for, with `*` and `?` in any part of it. Only what is there. `dots`: a `*` also takes
/// names that begin with a dot, as PowerShell does and a Unix shell doesn't. With a `/` behind a link it's what is in the
/// folder that the link leads to, because that is what a command deletes then.
pub fn matching(top: &Path, pattern: &str, dots: bool) -> Vec<PathBuf> {
    // Elsewhere a space and a quote are letters in a name too.
    let pattern = if cfg!(windows) { pattern.trim().trim_matches(['"', '\'']) } else { pattern };
    let pattern = plain_name(slashes(pattern));
    let whole = Path::new(&pattern);
    let mut found = vec![if whole.is_absolute() { PathBuf::new() } else { top.to_path_buf() }];
    let parts = whole.components().map(|c| c.as_os_str().to_string_lossy().into_owned());
    for part in parts {
        if !part.contains(['*', '?']) {
            found.iter_mut().for_each(|f| f.push(&part));
            continue;
        }
        let mut next = vec![];
        for dir in &found {
            for e in fs::read_dir(dir).into_iter().flatten().flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                if fits(&part, &name) && (dots || part.starts_with('.') || !name.starts_with('.')) {
                    next.push(e.path());
                }
            }
        }
        found = next;
    }
    found.retain(|f| fs::symlink_metadata(f).is_ok());
    if !pattern.ends_with('/') {
        return found;
    }
    // `*/` is only about folders. For a name without a star the command says itself that it's no folder.
    if pattern.trim_end_matches('/').rsplit('/').next().is_some_and(|last| last.contains(['*', '?'])) {
        found.retain(|f| f.is_dir());
    }
    let link = |f: &Path| fs::symlink_metadata(f).is_ok_and(|m| m.is_symlink());
    let (links, mut found): (Vec<_>, Vec<_>) = found.into_iter().partition(|f| link(f));
    found.extend(links.iter().flat_map(fs::read_dir).flatten().flatten().map(|e| e.path()));
    found
}

/// `~` is the folder of the user, and Git Bash calls the disk `C:` `/c`.
fn plain_name(name: String) -> String {
    if let Some(rest) = name.strip_prefix('~').filter(|r| r.is_empty() || r.starts_with('/'))
        && let Some(home) = std::env::home_dir()
    {
        return format!("{}{rest}", home.display());
    }
    let mut c = name.chars();
    match (c.next(), c.next(), c.next()) {
        (Some('/'), Some(disk), None | Some('/')) if cfg!(windows) && disk.is_ascii_alphabetic() => {
            format!("{disk}:/{}", name.get(3..).unwrap_or(""))
        }
        _ => name,
    }
}

fn fits(pattern: &str, name: &str) -> bool {
    let low = |s: &str| if cfg!(windows) { s.to_lowercase() } else { s.to_string() };
    let (p, n): (Vec<char>, Vec<char>) = (low(pattern).chars().collect(), low(name).chars().collect());
    let (mut i, mut j, mut star) = (0, 0, None);
    while j < n.len() {
        if i < p.len() && (p[i] == '?' || p[i] == n[j]) && p[i] != '*' {
            (i, j) = (i + 1, j + 1);
        } else if i < p.len() && p[i] == '*' {
            star = Some((i, j));
            i += 1;
        } else if let Some((s, at)) = star {
            (i, j) = (s + 1, at + 1);
            star = Some((s, at + 1));
        } else {
            return false;
        }
    }
    p[i..].iter().all(|c| *c == '*')
}

/// Its name from the top of the folder. None: it's somewhere else, also when a link on the way leads there.
pub fn inside(top: &Path, path: &Path) -> Option<String> {
    // The thing itself can be a link. Then only the link is in the folder.
    let name = match path.components().next_back()? {
        std::path::Component::Normal(n) => Some(n),
        _ => None,
    };
    let link = fs::symlink_metadata(path).is_ok_and(|m| m.is_symlink());
    // Windows doesn't mind large letters. The whole path has the name as it really is.
    let real = match name.filter(|_| link || !path.exists()) {
        Some(n) => path.parent()?.canonicalize().ok()?.join(n),
        None => path.canonicalize().ok()?,
    };
    let top = top.canonicalize().ok()?;
    Some(crate::slashes(real.strip_prefix(top).ok()?.to_str()?))
}

/// The whole name of something outside the folder, without `..` and links on the way.
pub fn whole(path: &Path) -> String {
    let real = path.parent().and_then(|p| plain_path(&p.canonicalize().ok()?).ok());
    let full = real.zip(path.file_name()).map_or_else(|| path.to_path_buf(), |(p, name)| p.join(name));
    crate::slashes(&full.to_string_lossy())
}

/// All files in it with their sizes. Links are never followed.
fn files_in(path: &Path) -> Vec<(PathBuf, u64)> {
    files_until(path, Instant::now() + Duration::from_secs(60 * 60))
}

pub fn files_until(path: &Path, until: Instant) -> Vec<(PathBuf, u64)> {
    let (mut all, mut left) = (vec![], vec![path.to_path_buf()]);
    while let Some(p) = left.pop().filter(|_| Instant::now() < until) {
        match fs::symlink_metadata(&p) {
            Ok(m) if m.is_file() => all.push((p, m.len())),
            Ok(m) if m.is_dir() => left.extend(fs::read_dir(&p).into_iter().flatten().flatten().map(|e| e.path())),
            _ => {}
        }
    }
    all
}

/// The files of the folder `rel`, the history of projects in it, and the folders that look like packages. `deep`: also what
/// is in those.
fn list(
    top: &Path,
    rel: &str,
    deep: bool,
    all: &mut Vec<(String, fs::Metadata)>,
    history: &mut Vec<String>,
    packed: &mut Vec<String>,
) {
    let mut left = vec![rel.to_string()];
    while let Some(path) = left.pop() {
        let Ok(m) = fs::symlink_metadata(top.join(&path)) else { continue };
        if m.is_file() {
            all.push((path, m));
        } else if m.is_dir() && !deep && packages(&path) {
            packed.push(path);
        } else if m.is_dir() {
            for e in fs::read_dir(top.join(&path)).into_iter().flatten().flatten() {
                let Ok(name) = e.file_name().into_string() else { continue };
                let git = name.eq_ignore_ascii_case(".git");
                let name = if path.is_empty() { name } else { format!("{path}/{name}") };
                if git { history.push(name) } else { left.push(name) }
            }
        }
    }
}
