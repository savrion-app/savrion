//! The Files tab: what is in a folder of a task's copy, one folder at a time, and what changed in the folders that a
//! window shows. Nothing watches the disk, because that would keep folders open that the agent wants to delete. After
//! something that can change files (a step, a check, output of a terminal) the folders that are shown are read again, a
//! moment later and one round at a time. What else changes them, such as an editor, shows in their times, and those are
//! looked at every two seconds. So a thousand files in `node_modules` cost nothing unless that folder is open.
//!
//! The file that a window shows is looked at in the same rounds, by its own time and size: a list of names doesn't change when
//! a file is written again at the same size, and its folder can be closed.

use crate::dir::{self, Entry};
use crate::engine::{Engine, blocking_light};
use crate::hub::{Window, lock};
use crate::problem;
use protocol::{Change, FileAt, Id, Problem, TreeEntry, WorksIn};
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

/// How long after a change the folders are read again, so a burst of changes is read once.
const SETTLE: Duration = Duration::from_millis(300);
/// How often the times of the folders are looked at.
pub const LOOK: Duration = Duration::from_secs(2);

/// Git needs seconds for the marks of a folder with more names than this. Then the names go first, without them.
const MANY: usize = 2000;

#[derive(Default)]
pub struct Trees(Mutex<HashMap<Id, Shown>>);

#[derive(Default)]
struct Shown {
    folders: HashMap<String, Open>,
    files: HashMap<String, Held>,
    /// A round of reading is coming or going on.
    reading: bool,
    /// Something changed during it, so there is another one.
    again: bool,
    /// How many rounds there were.
    rounds: u64,
    /// How long the last one took. After a slow one the next waits longer, so it never takes all the time there is.
    took: Duration,
}

/// A folder that windows show.
struct Open {
    by: Vec<Arc<Window>>,
    /// What they know of it.
    sum: u64,
    /// The time of the folder when it was read.
    time: Option<SystemTime>,
}

/// A file that windows show.
#[derive(Default)]
struct Held {
    by: Vec<Arc<Window>>,
    /// What they know of it. None: they still wait for the first answer.
    at: Option<Option<FileAt>>,
    /// It wasn't there the last time. Many programs put a new file in the place of the old one, so that counts from the second time.
    missing: bool,
}

/// None: it isn't there. An error: it may not be shown, or it can't be opened right now.
fn file_at(copy: &Path, path: &str) -> Result<Option<FileAt>, Problem> {
    let meta = match crate::files::open_shown(copy, path) {
        Ok(f) => f.metadata().ok(),
        Err(p) => {
            let gone = agents::place(copy, path) == agents::Place::Inside
                && std::fs::symlink_metadata(copy.join(path))
                    .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound);
            return if gone { Ok(None) } else { Err(p) };
        }
    };
    let time = meta.as_ref().and_then(|m| m.modified().ok());
    let since = time.and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok());
    Ok(Some(FileAt {
        time: since.unwrap_or_default().as_nanos().to_string(),
        size: meta.map_or(0, |m| m.len()),
    }))
}

struct List {
    entries: Vec<TreeEntry>,
    sum: u64,
    time: Option<SystemTime>,
}

/// One folder of the copy, sorted, without `.git` and without the marks of what Git ignores.
fn list(copy: &Path, folder: &str) -> Result<List, Problem> {
    let gone = || problem("This folder isn't there anymore.", Some(folder.into()));
    let open = dir::open(copy, folder).ok_or_else(gone)?;
    // First the time: what changes while we read is then seen the next time.
    let time = dir::changed(&open);
    let mut found = dir::read(&open).map_err(|_| gone())?;
    found.retain(|e| !e.name.eq_ignore_ascii_case(".git"));
    found.sort_by_cached_key(|e| (!e.folder, e.name.to_lowercase(), e.name.clone()));
    let mut sum = DefaultHasher::new();
    let entries = found.into_iter().map(|e| listed(e, &mut sum)).collect();
    Ok(List {
        entries,
        sum: sum.finish(),
        time,
    })
}

fn listed(e: Entry, sum: &mut DefaultHasher) -> TreeEntry {
    let size = (!e.folder && !e.link).then_some(e.size);
    (&e.name, e.folder, e.link, size).hash(sum);
    TreeEntry {
        size,
        folder: e.folder,
        link: e.link,
        ignored: false,
        name: e.name,
    }
}

/// The folder where the task works. A copy that became a link doesn't count: everything where it leads would be inside.
/// The user's own folder may be one, because the user chose it.
pub fn copy_of(e: &Engine, task: &Id) -> Result<PathBuf, Problem> {
    let copy = lock(&e.extras).get(task).map(|x| x.copy.clone());
    let own = e.hub.task(task).is_some_and(|t| t.works == WorksIn::Folder);
    copy.filter(|c| if own { c.is_dir() } else { is_real(c) })
        .ok_or_else(|| problem("This task has no files yet.", None))
}

fn is_real(folder: &Path) -> bool {
    std::fs::symlink_metadata(folder).is_ok_and(|m| m.is_dir())
}

/// Marks what Git ignores, as the snapshots of the task see it. One question to Git for all of them.
fn mark(e: &Engine, task: &Id, lists: &mut [(String, List)]) {
    let whole = |folder: &str, name: &str| match folder {
        "" => name.to_string(),
        f => format!("{f}/{name}"),
    };
    let all = lists
        .iter()
        .flat_map(|(f, l)| l.entries.iter().map(move |t| whole(f, &t.name)));
    // Without the marks it still works: they are only a quiet hint.
    let Ok(ignored) = e.git.ignored(task, &all.collect::<Vec<_>>()) else {
        return;
    };
    for (folder, l) in lists {
        for t in &mut l.entries {
            t.ignored = ignored.contains(&whole(folder, &t.name));
        }
    }
}

fn is_list_of<'a>(task: &'a Id, folder: &'a str) -> impl Fn(&Change) -> bool + 'a {
    move |c| matches!(c, Change::Tree { task: t, folder: f, .. } if t == task && f == folder)
}

impl Trees {
    /// Reads a folder for a window, which hears from then on when it changes. Runs on a thread that may wait.
    pub fn read(
        e: &Arc<Engine>,
        window: &Arc<Window>,
        task: &Id,
        folder: &str,
    ) -> Result<Vec<TreeEntry>, Problem> {
        let rounds = lock(&e.trees.0).get(task).map_or(0, |s| s.rounds);
        let copy = copy_of(e, task)?;
        let mut lists = [(folder.to_string(), list(&copy, folder)?)];
        let marked = lists[0].1.entries.len() <= MANY;
        if marked {
            mark(e, task, &mut lists);
        }
        let [(_, List { entries, sum, time })] = lists;
        // The next round finds another sum, so it sends the list again, with the marks.
        let sum = if marked { sum } else { !sum };
        let stale = {
            let mut all = lock(&e.trees.0);
            // It may have gone while we read.
            if !e.hub.has_window(window) {
                return Ok(entries);
            }
            let s = all.entry(task.clone()).or_default();
            let o = s.folders.entry(folder.into()).or_insert_with(|| Open {
                by: vec![],
                sum,
                time,
            });
            o.by.retain(|w| !Arc::ptr_eq(w, window));
            if o.sum != sum {
                for w in &o.by {
                    w.change(Change::Tree {
                        task: task.clone(),
                        folder: folder.into(),
                        entries: entries.clone(),
                    });
                }
            }
            (o.sum, o.time) = (sum, time);
            o.by.push(window.clone());
            // An older list that still waits would come after the reply.
            window.forget(is_list_of(task, folder));
            // A round may have read it later than we did.
            s.reading || s.rounds != rounds || !marked
        };
        if stale {
            Trees::touched(e, task);
        }
        Ok(entries)
    }

    /// This window doesn't show the folder anymore, nor any folder in it.
    pub fn close(&self, window: &Arc<Window>, task: &Id, folder: &str) {
        let inside = format!("{folder}/");
        self.leave(window, |t, f| {
            t == task && (folder.is_empty() || f == folder || f.starts_with(&inside))
        });
    }

    pub fn window_gone(&self, window: &Arc<Window>) {
        self.leave(window, |_, _| true);
        for s in lock(&self.0).values_mut() {
            s.files.retain(|_, f| {
                f.by.retain(|w| !Arc::ptr_eq(w, window));
                !f.by.is_empty()
            });
        }
    }

    /// This window shows a file. It hears of it once [`Trees::watch`] has looked.
    pub fn hold(&self, window: &Arc<Window>, task: &Id, path: &str) {
        let mut all = lock(&self.0);
        let f = all.entry(task.clone()).or_default();
        let f = f.files.entry(path.into()).or_default();
        f.by.retain(|w| !Arc::ptr_eq(w, window));
        f.by.push(window.clone());
    }

    pub fn let_go(&self, window: &Arc<Window>, task: &Id, path: &str) {
        let mut all = lock(&self.0);
        let Some(s) = all.get_mut(task) else { return };
        if let Some(f) = s.files.get_mut(path) {
            f.by.retain(|w| !Arc::ptr_eq(w, window));
            if f.by.is_empty() {
                s.files.remove(path);
            }
        }
    }

    /// How a file is now, for a window that holds it. Runs on a thread that may wait.
    pub fn watch(
        e: &Arc<Engine>,
        window: &Arc<Window>,
        task: &Id,
        path: &str,
    ) -> Result<Option<FileAt>, Problem> {
        let now = copy_of(e, task).and_then(|copy| file_at(&copy, path));
        // It may have gone while we looked, and then nobody else lets it go.
        if now.is_err() || !e.hub.has_window(window) {
            e.trees.let_go(window, task, path);
        }
        let now = now?;
        if let Some(f) = lock(&e.trees.0)
            .get_mut(task)
            .and_then(|s| s.files.get_mut(path))
        {
            f.tell(task, path, &now, Some(window));
        }
        Ok(now)
    }

    fn leave(&self, window: &Arc<Window>, which: impl Fn(&Id, &str) -> bool) {
        for (task, s) in lock(&self.0).iter_mut() {
            s.folders.retain(|f, o| {
                if which(task, f) {
                    o.by.retain(|w| !Arc::ptr_eq(w, window));
                }
                !o.by.is_empty()
            });
        }
    }

    /// The task is gone, or it works in another folder now. A file that is still shown is looked at there.
    pub fn forget(&self, task: &Id) {
        let mut all = lock(&self.0);
        if let Some(s) = all.remove(task).filter(|s| !s.files.is_empty()) {
            let files = s.files;
            all.insert(
                task.clone(),
                Shown {
                    files,
                    ..Shown::default()
                },
            );
        }
    }

    /// Something may have changed files of this task. The folders that are shown are read again a moment later.
    pub fn touched(e: &Arc<Engine>, task: &Id) {
        let wait = {
            let mut all = lock(&e.trees.0);
            let Some(s) = all.get_mut(task).filter(|s| s.any()) else {
                return;
            };
            if std::mem::replace(&mut s.reading, true) {
                s.again = true;
                return;
            }
            SETTLE.max(s.took * 4)
        };
        let (e, task) = (e.clone(), task.clone());
        tokio::spawn(async move {
            tokio::time::sleep(wait).await;
            if let Some(s) = lock(&e.trees.0).get_mut(&task) {
                // What came until now is in this round.
                s.again = false;
            }
            let (reader, id) = (e.clone(), task.clone());
            let began = Instant::now();
            // Only reads: the engine can end before it's done.
            let _ = blocking_light(move || {
                read_again(&reader, &id);
                Ok(())
            })
            .await;
            let again = {
                let mut all = lock(&e.trees.0);
                let Some(s) = all.get_mut(&task) else { return };
                (s.reading, s.took) = (false, began.elapsed());
                s.rounds += 1;
                std::mem::take(&mut s.again)
            };
            if again {
                Trees::touched(&e, &task);
            }
        });
    }

    /// Looks if something that we don't hear of, such as an editor, added or took out files in a folder that is shown.
    pub fn look(e: &Arc<Engine>) {
        let shown: Vec<(Id, Vec<_>)> = lock(&e.trees.0)
            .iter()
            .filter(|(_, s)| !s.reading && s.any())
            .map(|(t, s)| {
                let folders = s.folders.iter().map(|(f, o)| (f.clone(), o.time));
                (t.clone(), folders.collect())
            })
            .collect();
        for (task, folders) in shown {
            let Ok(copy) = copy_of(e, &task) else {
                continue;
            };
            files_again(e, &task, &copy);
            let now = |f: &str| dir::open(&copy, f).and_then(|d| dir::changed(&d));
            if folders.iter().any(|(f, time)| now(f) != *time) {
                Trees::touched(e, &task);
            }
        }
    }

    pub fn any(&self) -> bool {
        lock(&self.0).values().any(Shown::any)
    }
}

impl Shown {
    fn any(&self) -> bool {
        !self.folders.is_empty() || !self.files.is_empty()
    }
}

impl Held {
    /// Keeps how the file is now and tells the windows that know something else. `not`: this one gets it as a reply.
    fn tell(&mut self, task: &Id, path: &str, now: &Option<FileAt>, not: Option<&Arc<Window>>) {
        self.missing = false;
        let was = self.at.replace(now.clone());
        if was.is_none_or(|was| was == *now) {
            return;
        }
        for w in &self.by {
            if not.is_some_and(|n| Arc::ptr_eq(n, w)) {
                continue;
            }
            // Only the newest counts.
            w.forget(
                |c| matches!(c, Change::FileAt { task: t, path: p, .. } if t == task && p == path),
            );
            w.change(Change::FileAt {
                task: task.clone(),
                path: path.into(),
                at: now.clone(),
            });
        }
    }
}

/// Looks at the files that are shown. One question for each, and most of the time there is one.
fn files_again(e: &Engine, task: &Id, copy: &Path) {
    let files: Vec<String> = match lock(&e.trees.0).get(task) {
        Some(s) => s.files.keys().cloned().collect(),
        None => return,
    };
    for path in files {
        // It can be shut for as long as somebody writes in it. The next look comes soon.
        let Ok(now) = file_at(copy, &path) else {
            continue;
        };
        let mut all = lock(&e.trees.0);
        let held = all.get_mut(task).and_then(|s| s.files.get_mut(&path));
        let Some(f) = held.filter(|f| f.at.is_some()) else {
            continue;
        };
        if now.is_none() && !std::mem::replace(&mut f.missing, true) {
            continue;
        }
        f.tell(task, &path, &now, None);
    }
}

fn read_again(e: &Engine, task: &Id) {
    let Ok(copy) = copy_of(e, task) else { return };
    files_again(e, task, &copy);
    let folders: Vec<(String, u64)> = match lock(&e.trees.0).get(task) {
        Some(s) => s.folders.iter().map(|(f, o)| (f.clone(), o.sum)).collect(),
        None => return,
    };
    let mut lists = vec![];
    for (folder, was) in folders {
        // A folder that went away is empty now.
        let now = list(&copy, &folder).unwrap_or_else(|_| List {
            entries: vec![],
            sum: DefaultHasher::new().finish(),
            time: None,
        });
        if now.sum != was {
            lists.push((folder, now));
        } else if let Some(o) = lock(&e.trees.0)
            .get_mut(task)
            .and_then(|s| s.folders.get_mut(&folder))
        {
            o.time = now.time;
        }
    }
    mark(e, task, &mut lists);
    let mut all = lock(&e.trees.0);
    let Some(s) = all.get_mut(task) else { return };
    for (folder, List { entries, sum, time }) in lists {
        // Closed in the meantime.
        let Some(o) = s.folders.get_mut(&folder) else {
            continue;
        };
        (o.sum, o.time) = (sum, time);
        for w in &o.by {
            // Only the newest list counts.
            w.forget(is_list_of(task, &folder));
            w.change(Change::Tree {
                task: task.clone(),
                folder: folder.clone(),
                entries: entries.clone(),
            });
        }
    }
}

#[cfg(test)]
#[test]
fn only_visible_sizes_change_the_folder_listing() {
    let row = |folder, link, size| {
        let mut sum = DefaultHasher::new();
        let entry = listed(
            Entry {
                name: "item".into(),
                folder,
                link,
                size,
            },
            &mut sum,
        );
        (entry.size, sum.finish())
    };
    // APFS changes a directory's byte count as its children come and go.
    let folder = row(true, false, 64);
    assert_eq!(folder.0, None);
    assert_eq!(folder, row(true, false, 96));
    let link = row(false, true, 64);
    assert_eq!(link.0, None);
    assert_eq!(link, row(false, true, 96));
    assert_ne!(folder.1, link.1);
    let file = row(false, false, 64);
    assert_eq!(file.0, Some(64));
    assert_ne!(file.1, row(false, false, 96).1);
}

#[cfg(test)]
#[test]
fn a_file_written_again_at_the_same_size_is_another_one() {
    let tmp = tempfile::tempdir().unwrap();
    let copy = tmp.path().join("copy");
    std::fs::create_dir_all(copy.join("docs")).unwrap();
    let file = copy.join("docs/report.pdf");
    std::fs::write(&file, "one").unwrap();
    let was = file_at(&copy, "docs/report.pdf").unwrap().unwrap();
    assert_eq!(was, file_at(&copy, "docs/report.pdf").unwrap().unwrap());
    std::thread::sleep(Duration::from_millis(30));
    std::fs::write(&file, "two").unwrap();
    let now = file_at(&copy, "docs/report.pdf").unwrap().unwrap();
    assert!(now.size == was.size && now.time != was.time);
    std::fs::remove_file(&file).unwrap();
    assert_eq!(file_at(&copy, "docs/report.pdf").unwrap(), None);
    // The same rules as for reading it.
    std::fs::write(copy.join(".env"), "x").unwrap();
    std::fs::write(tmp.path().join("beside.txt"), "x").unwrap();
    for no in [
        ".env",
        "../beside.txt",
        "../nothing.txt",
        ".git/config",
        "docs",
    ] {
        assert!(file_at(&copy, no).is_err(), "{no}");
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::fs;

    /// Links need a right that tests may not have. A junction doesn't.
    fn junction(to: &Path, at: &Path) {
        let mut c = crate::hidden::command("cmd");
        let out = c.args(["/c", "mklink", "/J"]).arg(at).arg(to).output();
        assert!(out.unwrap().status.success());
    }

    #[test]
    fn a_folder_is_listed_without_git_and_without_ways_out() {
        let tmp = tempfile::tempdir().unwrap();
        let copy = tmp.path().join("copy");
        for d in [
            ".git",
            "src/deep",
            "Zeta",
            "alpha",
            "sub/.git/hooks",
            "käse 日本",
        ] {
            fs::create_dir_all(copy.join(d)).unwrap();
        }
        for f in ["b.txt", "A.md", "src/x.js", ".git/config", ".env"] {
            fs::write(copy.join(f), "12345").unwrap();
        }
        let names = |f: &str| -> Vec<(String, bool, Option<u64>)> {
            let entries = list(&copy, f).unwrap().entries;
            entries
                .into_iter()
                .map(|e| (e.name, e.folder, e.size))
                .collect()
        };
        let want = [
            ("alpha", true, None),
            ("käse 日本", true, None),
            ("src", true, None),
            ("sub", true, None),
            ("Zeta", true, None),
            (".env", false, Some(5)),
            ("A.md", false, Some(5)),
            ("b.txt", false, Some(5)),
        ];
        assert_eq!(names(""), want.map(|(n, f, s)| (n.to_string(), f, s)));
        assert_eq!(names("src").len(), 2);
        assert_eq!(names("src/deep"), []);
        assert_eq!(names("käse 日本"), []);
        assert_eq!(names("sub"), [], "no .git deeper either");

        // A junction is shown, never followed, also when it stays inside.
        let outside = tmp.path().join("outside");
        fs::create_dir_all(outside.join("secret")).unwrap();
        fs::write(tmp.path().join("beside.txt"), "x").unwrap();
        junction(&outside, &copy.join("away"));
        junction(&copy.join("src"), &copy.join("within"));
        junction(&copy.join(".git"), &copy.join("hidden"));
        for link in ["away", "within", "hidden"] {
            let top = list(&copy, "").unwrap().entries;
            let l = top.iter().find(|e| e.name == link).unwrap();
            assert!(l.link && !l.folder && l.size.is_none());
        }
        let whole = outside.to_string_lossy().into_owned();
        let odd = [
            "..",
            "../outside",
            "src/..",
            "src/../..",
            ".",
            "./src",
            "src/.",
            "/",
            "/src",
            "src/",
            "src//deep",
            ".git",
            ".GIT",
            ".git/hooks",
            "sub/.git",
            "GIT~1",
            "git~1/hooks",
            ".git.",
            ".git ",
            ".git::$INDEX_ALLOCATION",
            "src::$INDEX_ALLOCATION",
            "src:stream",
            "b.txt",
            "b.txt:x",
            "C:",
            "C:/Windows",
            "C:Windows",
            r"\\?\C:\",
            r"\\localhost\c$",
            "//localhost/c$",
            r"src\deep",
            "SRC",
            "nothing",
            "NUL",
            "~",
            "away",
            "away/secret",
            "within",
            "within/deep",
            "hidden",
            "hidden/hooks",
            "src\0",
            "*",
            &whole,
        ];
        for odd in odd {
            assert!(list(&copy, odd).is_err(), "{odd:?}");
        }
        // The copy itself became a link: then everything where it leads would be inside.
        junction(&copy, &tmp.path().join("copy2"));
        assert!(is_real(&copy) && !is_real(&tmp.path().join("copy2")));
    }

    /// The folder that was judged is the one that is read, whatever is put in its place.
    #[test]
    fn a_link_put_in_its_place_is_not_read() {
        let tmp = tempfile::tempdir().unwrap();
        let (copy, outside) = (tmp.path().join("copy"), tmp.path().join("outside"));
        fs::create_dir_all(copy.join("src")).unwrap();
        fs::create_dir_all(outside.join("secret")).unwrap();
        fs::write(copy.join("src/mine.txt"), "").unwrap();
        let open = dir::open(&copy, "src").unwrap();
        fs::rename(copy.join("src"), copy.join("old")).unwrap();
        junction(&outside, &copy.join("src"));
        let names: Vec<String> = dir::read(&open)
            .unwrap()
            .into_iter()
            .map(|e| e.name)
            .collect();
        assert_eq!(names, ["mine.txt"]);
        assert!(dir::open(&copy, "src").is_none());
    }
}
