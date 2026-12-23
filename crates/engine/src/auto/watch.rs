//! When files of a project's own folder change. The system only hints that something moved; what really changed comes
//! from comparing names, sizes and times, so build output and Git's own files don't count.

use crate::engine::Engine;
use protocol::{Problem, Project};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// A folder is read again this long after the last hint, or at the latest after `SLOWEST` when hints never stop.
const SETTLE: Duration = Duration::from_secs(2);
const SLOWEST: Duration = Duration::from_secs(15);

/// Name, with `/` from the top: size, and when it was changed in milliseconds since 1970.
pub type Files = BTreeMap<String, (u64, i64)>;

pub struct Watched {
    file: PathBuf,
    pub files: Files,
    hints: Hints,
    hinted: Option<Instant>,
    read: Instant,
}

impl Watched {
    /// `fresh`: what changed before this moment doesn't count. Otherwise the first `changes` also has what changed
    /// while Savrion was closed.
    pub fn new(
        e: &Arc<Engine>,
        project: &Project,
        file: PathBuf,
        fresh: bool,
    ) -> Result<Self, Problem> {
        let saved: Option<Files> = match fresh {
            true => None,
            false => std::fs::read(&file)
                .ok()
                .and_then(|b| serde_json::from_slice(&b).ok()),
        };
        let hints = Hints::of(e, project);
        let files = match saved {
            Some(f) => f,
            None => read(e, project)?,
        };
        let w = Self {
            file,
            files,
            hints,
            hinted: Some(Instant::now() - SLOWEST),
            read: Instant::now() - SLOWEST,
        };
        w.save();
        Ok(w)
    }

    /// The names that changed since the last time. Nothing while files still move.
    pub fn changes(&mut self, e: &Engine, project: &Project, finished: bool) -> Vec<String> {
        if self.hints.0.swap(false, Ordering::SeqCst) {
            self.hinted = Some(Instant::now());
        }
        // Unix polls less often than we wait for our own writes. Include them
        // in the baseline before counting other edits again.
        if cfg!(unix) && finished && self.hinted.is_none() {
            self.hinted = Some(Instant::now() - SLOWEST);
        }
        let Some(hinted) = self.hinted else {
            return vec![];
        };
        if hinted.elapsed() < SETTLE && self.read.elapsed() < SLOWEST {
            return vec![];
        }
        let began = Instant::now();
        // A folder that can't be read now, such as a drive that is gone, hasn't lost all its files.
        let Ok(now) = read(e, project) else {
            self.read = began;
            return vec![];
        };
        (self.hinted, self.read) = (None, began);
        let changed: Vec<String> = now
            .iter()
            .filter(|(name, is)| self.files.get(*name) != Some(*is))
            .map(|(name, _)| name)
            .chain(self.files.keys().filter(|name| !now.contains_key(*name)))
            .cloned()
            .collect();
        if !changed.is_empty() {
            self.files = now;
            self.save();
        }
        changed
    }

    /// Something to look at soon, so the loop has to come back.
    pub fn moves(&self) -> bool {
        self.hinted.is_some() || self.hints.0.load(Ordering::SeqCst)
    }

    fn save(&self) {
        // Without it, only what changes while Savrion is closed is missed.
        if let Ok(json) = serde_json::to_vec(&self.files) {
            let _ = super::write(&self.file, &json);
        }
    }
}

pub fn read(e: &Engine, project: &Project) -> Result<Files, Problem> {
    let top = Path::new(&project.folder);
    let files = e.git.listed(project)?.into_iter().filter_map(|name| {
        let meta = std::fs::symlink_metadata(top.join(&name)).ok()?;
        let at = meta
            .modified()
            .ok()?
            .duration_since(std::time::UNIX_EPOCH)
            .ok()?;
        (!meta.is_dir()).then_some((name, (meta.len(), at.as_millis() as i64)))
    });
    Ok(files.collect())
}

/// `only` as in `Starts::Files`. `any_case`: see `computer::ignores_case`.
pub fn counts(only: Option<&str>, name: &str, any_case: bool) -> bool {
    let Some(only) = only else { return true };
    let (only, name) = match any_case {
        true => (only.trim().to_lowercase(), name.to_lowercase()),
        false => (only.trim().to_string(), name.to_string()),
    };
    if let Some(end) = only.strip_prefix('*') {
        return name.ends_with(end);
    }
    let only = only.trim_end_matches('/');
    name == only
        || name
            .strip_prefix(only)
            .is_some_and(|rest| rest.starts_with('/'))
}

/// True when something below a folder may have changed. Ends when it's dropped.
struct Hints(Arc<AtomicBool>);

impl Hints {
    fn of(e: &Arc<Engine>, project: &Project) -> Self {
        let hint = Arc::new(AtomicBool::new(false));
        let folder = PathBuf::from(&project.folder);
        #[cfg(unix)]
        let folders = {
            let (engine, project) = (Arc::downgrade(e), project.clone());
            move || {
                let names = engine.upgrade().and_then(|e| e.git.listed(&project).ok());
                folders_of(Path::new(&project.folder), &names.unwrap_or_default())
            }
        };
        let (mine, engine) = (Arc::downgrade(&hint), Arc::downgrade(e));
        let heard = move || {
            let (Some(hint), Some(e)) = (mine.upgrade(), engine.upgrade()) else {
                return false;
            };
            hint.store(true, Ordering::SeqCst);
            e.auto.hint();
            true
        };
        let here = Arc::downgrade(&hint);
        // Its own thread, because it waits nearly all the time.
        let _ = std::thread::Builder::new()
            .name("watch".into())
            .stack_size(128 << 10)
            .spawn(move || {
                let on = || here.strong_count() > 0;
                #[cfg(unix)]
                super::hears::wait(&folder, folders, on, heard);
                #[cfg(not(unix))]
                wait(&folder, on, heard);
            });
        Self(hint)
    }
}

#[cfg(windows)]
fn wait(folder: &Path, on: impl Fn() -> bool, heard: impl Fn() -> bool) {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::{INVALID_HANDLE_VALUE, WAIT_OBJECT_0, WAIT_TIMEOUT};
    use windows_sys::Win32::Storage::FileSystem::*;
    use windows_sys::Win32::System::Threading::WaitForSingleObject;
    let path: Vec<u16> = folder.as_os_str().encode_wide().chain([0]).collect();
    let what =
        FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_DIR_NAME | FILE_NOTIFY_CHANGE_LAST_WRITE;
    while on() {
        // SAFETY: the path ends with a zero and lives through the call, and the handle is closed once, here.
        unsafe {
            let h = FindFirstChangeNotificationW(path.as_ptr(), 1, what);
            if h != INVALID_HANDLE_VALUE {
                loop {
                    match WaitForSingleObject(h, 2000) {
                        WAIT_TIMEOUT if on() => continue,
                        WAIT_OBJECT_0 if heard() && FindNextChangeNotification(h) != 0 => {}
                        _ => break,
                    }
                }
                FindCloseChangeNotification(h);
            }
        }
        // The folder is gone, or on a drive that can't say it. Look now and then.
        std::thread::sleep(Duration::from_secs(5));
        if !on() || !heard() {
            return;
        }
    }
}

/// Every folder that has one of these files somewhere in it.
#[cfg(any(test, unix))]
fn folders_of(top: &Path, names: &[String]) -> Vec<PathBuf> {
    let mut all = std::collections::BTreeSet::new();
    for name in names {
        for (i, _) in name.rmatch_indices('/') {
            if !all.insert(&name[..i]) {
                break;
            }
        }
    }
    all.into_iter().map(|f| top.join(f)).collect()
}

#[cfg(test)]
mod tests {
    use super::{counts, folders_of};
    use std::path::Path;

    #[test]
    fn capitals_count_only_where_the_disk_says_so() {
        assert!(
            counts(Some("Docs"), "docs/a.md", true) && !counts(Some("Docs"), "docs/a.md", false)
        );
        assert!(counts(Some("*.MD"), "a.md", true) && !counts(Some("*.MD"), "a.md", false));
    }

    #[test]
    fn the_folders_that_have_files() {
        let names = ["a.txt", "x/b.txt", "x/y/z/c.txt", "x/y/z/d.txt"].map(String::from);
        let top = Path::new("top");
        let all = ["x", "x/y", "x/y/z"].map(|f| top.join(f));
        assert_eq!(folders_of(top, &names), all);
    }

    #[test]
    fn a_folder_a_file_or_an_ending() {
        let counts = |only, name| counts(only, name, false);
        assert!(counts(None, "a/b.ts"));
        assert!(counts(Some("docs"), "docs/a.md") && counts(Some("docs/"), "docs/x/a.md"));
        assert!(!counts(Some("docs"), "docs2/a.md") && !counts(Some("docs"), "src/docs/a.md"));
        assert!(counts(Some("src/a.ts"), "src/a.ts") && !counts(Some("src/a.ts"), "src/a.tsx"));
        assert!(counts(Some("*.md"), "x/y.md") && !counts(Some("*.md"), "x.mdx"));
    }
}
