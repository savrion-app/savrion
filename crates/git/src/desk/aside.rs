//! Things that a task is about to delete and that Savrion has no copy of. They are moved away on the same drive, which takes no
//! time and no room, however large they are. An Undo moves them back.
//!
//! The line in the log comes before the move. Whether something is away is then only a question of where it is, so a crash at
//! any moment leaves it in one place or the other.
//!
//! **Only the user empties this.** Each thing also has a file in `aside/list`, which has nothing to do with the task or the
//! project: when those go, it stays, and [`Git::held`] still has it. Not in the Recycle Bin of Windows: that throws out old
//! things by itself when it's full, and what doesn't fit in it is gone without a word.

use super::Room;
use super::book::{Line, One, Side, now};
use super::look::Ended;
use super::store::{From, Kept, Rank};
use super::worth::{LOOK, files_until, inside, whole};
use crate::{Desk, Git, delete, file_name, other, plain_path, problem, text_file};
use protocol::{Id, LeftAlone, Problem, ProblemKind};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const TAKEN: &str = "There is something else with this name now. The old one is in ";
/// Beside the folder of the user, when our own data is on another drive.
const NEAR: &str = ".savrion-aside";
const OPEN: &str = "It's open in another program, or it can't be moved.";
/// How long [`held_in`] looks for sizes, all together.
const ALL: Duration = Duration::from_secs(4);
const GONE: &str = "This isn't there anymore.";

/// Something that was moved away.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Held {
    /// Begins with when, so the newest comes last.
    pub id: String,
    pub task: Id,
    /// What the task was called then.
    pub title: String,
    /// Where it was.
    pub path: PathBuf,
    /// Where it is.
    pub to: PathBuf,
    /// In nanoseconds since 1970.
    pub at: u64,
    pub folder: bool,
    /// At least this much: a very large folder isn't counted to the end.
    #[serde(skip)]
    pub bytes: u64,
}

impl Git {
    /// Moves these away: files and folders, as [`crate::matching`] gives them, also outside the folder of this task. Gives
    /// what went, and what didn't, with why. After this the command of the agent finds nothing to delete there.
    pub fn desk_aside(
        &self,
        desk: &Desk,
        task: &Id,
        title: &str,
        paths: &[PathBuf],
    ) -> Result<(Vec<String>, Vec<LeftAlone>), Problem> {
        let mut room = self.room(desk)?;
        let (mut went, mut left) = (vec![], vec![]);
        // For the folder itself: what is in it. An agent can't go on without the folder where it works.
        let mut all = vec![];
        for path in paths {
            match inside(&room.top, path) {
                Some(rel) if rel.is_empty() => {
                    all.extend(fs::read_dir(&room.top).into_iter().flatten().flatten().map(|e| e.path()));
                }
                _ => all.push(path.clone()),
            }
        }
        for (n, path) in all.iter().enumerate() {
            let mut no = |path: String, why: &str| left.push(LeftAlone { path, why: why.into() });
            let rel = match inside(&room.top, path) {
                Some(rel) => rel,
                None => match self.elsewhere(&room.top, path) {
                    Some(full) => full,
                    None => {
                        no(path.to_string_lossy().into(), "Too much depends on this folder to move it.");
                        continue;
                    }
                },
            };
            let here = !Path::new(&rel).is_absolute();
            if here && rel.split('/').any(|p| p.eq_ignore_ascii_case(".git")) {
                no(rel, "It belongs to Git, so it's the history of the project.");
                continue;
            }
            if went.iter().any(|w: &String| rel.starts_with(&format!("{w}/"))) {
                // It went with its folder.
                continue;
            }
            let full = room.top.join(&rel);
            let Ok(meta) = fs::symlink_metadata(&full) else { continue };
            let name = format!("{}-{n}", now());
            let mut why = OPEN;
            let near = if here { room.top.parent() } else { full.parent() };
            let near = near.map(|p| p.join(NEAR).join(task));
            for home in [Some(self.data.join("aside").join(task)), near].into_iter().flatten() {
                let to = home.join(&name).join(full.file_name().unwrap_or_default());
                if fs::create_dir_all(home.join(&name)).is_err() {
                    continue;
                }
                let held = Held {
                    id: name.clone(),
                    task: task.clone(),
                    title: title.into(),
                    path: full.clone(),
                    to: to.clone(),
                    at: now(),
                    folder: meta.is_dir(),
                    bytes: 0,
                };
                self.write_held(&held)?;
                let line = Line::Aside {
                    at: now(),
                    task: task.clone(),
                    path: rel.clone(),
                    to: to.clone(),
                    folder: meta.is_dir(),
                };
                room.book.add(line, true)?;
                match fs::rename(&full, &to) {
                    Ok(()) => {
                        why = "";
                        break;
                    }
                    Err(e) => {
                        let _ = fs::remove_dir(home.join(&name));
                        // The data of Savrion is on another drive than this folder.
                        if e.kind() != std::io::ErrorKind::CrossesDevices {
                            break;
                        }
                    }
                }
            }
            if !why.is_empty() {
                no(rel, why);
                continue;
            }
            // What we did have of it is deleted by this task too.
            let under = format!("{rel}/");
            let known = room.book.table.keys().filter(|k| **k == rel || k.starts_with(&under));
            let known: Vec<String> = known.cloned().collect();
            if !known.is_empty() {
                // Nothing says how a step left them, so all that changed until now counts.
                room.note(Some(Ended { task, left: &[], at: u64::MAX }), &known)?;
            }
            went.push(rel);
        }
        Ok((went, left))
    }
}

impl Git {
    /// The whole path of something outside the folder of the task. None: a disk, or a folder that has this one, our own data
    /// or everything of the user in it.
    fn elsewhere(&self, top: &Path, path: &Path) -> Option<String> {
        let real = |p: &Path| plain_path(&p.canonicalize().ok()?).ok();
        path.file_name()?;
        let full = PathBuf::from(whole(path));
        let home = std::env::home_dir();
        let needed = [Some(top), Some(self.data.as_path()), home.as_deref()];
        let in_use = needed.into_iter().flatten().filter_map(real).any(|n| n.starts_with(&full));
        let ours = real(&self.data).is_some_and(|d| full.starts_with(d));
        (!in_use && !ours).then(|| whole(path))
    }

    fn write_held(&self, held: &Held) -> Result<(), Problem> {
        let failed = |e: String| other("Savrion can't save in its own folder.", e);
        let file = file_of(&self.data, &held.id);
        fs::create_dir_all(file.parent().unwrap_or(&file)).map_err(|e| failed(e.to_string()))?;
        text_file(&file, &serde_json::to_string(held).map_err(|e| failed(e.to_string()))?)
    }

    /// A short file can be a cut-off write or a later edit. Keep it in Put Back before replacing it.
    pub(crate) fn keep_interrupted(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        let at = now();
        let id = format!("{at}-merge");
        let home = self.data.join("aside/merge");
        fs::create_dir_all(&home)?;
        let dir = home.join(&id);
        fs::create_dir(&dir)?;
        let held = Held {
            id,
            task: String::new(),
            title: "Interrupted merge".into(),
            path: path.into(),
            to: dir.join(path.file_name().ok_or(io::ErrorKind::InvalidInput)?),
            at,
            folder: false,
            bytes: bytes.len() as u64,
        };
        self.write_held(&held).map_err(|p| io::Error::other(p.text))?;
        computer::save(&held.to, bytes)
    }

    /// Everything that was moved away and is still there, the newest first, also of tasks and projects that are gone.
    pub fn held(&self) -> Vec<Held> {
        held_in(&self.data)
    }

    /// Puts it where it was, or in the same folder with another `name`. Never over something that is there now: then nothing
    /// moves. A folder goes into the one that is there now, when nothing in it has the same name.
    pub fn held_back(&self, id: &str, name: Option<&str>) -> Result<(), Problem> {
        let mut held = held_one(&self.data, id)?;
        if let Some(name) = name {
            if !can_be_a_name(name) {
                return Err(other("A file can't have this name.", name));
            }
            held.path.set_file_name(name);
        }
        let there = !missing(&held.path);
        let same = if there && name.is_some() { vec![held.to.clone()] } else { merge(&held.to, &held.path, true) };
        if let Some(first) = same.first() {
            let text = format!("{TAKEN}{}", held.to.display());
            return Err(problem(ProblemKind::Taken, &text, Some(first.display().to_string())));
        }
        let mut rooms = vec![];
        for desk in self.desks().into_iter().filter(|d| plain_path(&d.top).is_ok_and(|top| held.path.starts_with(top)))
        {
            let mut room = self.room(&desk)?;
            room.look(None)?;
            rooms.push(room);
        }
        let stuck = merge(&held.to, &held.path, false);
        for mut room in rooms {
            room.look_at_ours()?;
        }
        if !stuck.is_empty() {
            let text =
                "It can't go back now. Another program may have it open, or the drive isn't there. It's still kept.";
            return Err(other(text, stuck[0].display()));
        }
        held_done(&self.data, &held.id, &held.to)
    }

    /// Deletes it for good. Only when the user asks for it.
    pub fn held_delete(&self, id: &str) -> Result<(), Problem> {
        held_delete_in(&self.data, id)
    }

    /// For a task in a copy, with `desk` as its copy and the task as the key: brings back what it moved away since this
    /// snapshot. An Undo of a task in the folder of the user does this by itself.
    pub fn aside_back(
        &self,
        desk: &Desk,
        task: &Id,
        snapshot: &str,
        look: bool,
    ) -> Result<(Vec<String>, Vec<LeftAlone>), Problem> {
        if !self.desk_dir(&desk.key).is_dir() {
            return Ok((vec![], vec![]));
        }
        let snaps = self.data.join("snaps").join(task).join("raw.git");
        let ask = ["show", "-s", "--format=%ct", snapshot, "--"];
        let at = self.git.own(&snaps).env("GIT_DIR", &snaps).args(ask).text()?;
        let at = at.trim().parse::<u64>().unwrap_or(0) * 1_000_000_000;
        let mut room = self.room(desk)?;
        let later = |l: &Option<Line>| matches!(l, Some(Line::Aside { at: t, .. }) if *t >= at);
        let from = room.book.lines.iter().position(later).unwrap_or(room.book.lines.len());
        room.come_back(task, from, None, look)
    }

    /// What this task has away now, by the name of the thing that went.
    pub fn desk_away(&self, desk: &Desk, task: &Id) -> Result<Vec<String>, Problem> {
        Ok(self.room(desk)?.away(task, 0).into_keys().collect())
    }
}

// These need only our folder, so the uninstaller can ask for them without anything else being touched.

fn file_of(data: &Path, id: &str) -> PathBuf {
    data.join("aside").join("list").join(format!("{id}.json"))
}

/// See [`Git::held`]. With hundreds of large folders a size can be too small, and never the list.
pub fn held_in(data: &Path) -> Vec<Held> {
    let list = fs::read_dir(data.join("aside").join("list")).into_iter().flatten().flatten();
    let mut all: Vec<Held> = list
        .filter_map(|e| serde_json::from_slice(&fs::read(e.path()).ok()?).ok())
        // Put back, or on a drive that isn't there now.
        .filter(|h: &Held| !missing(&h.to))
        .collect();
    let end = Instant::now() + ALL;
    for h in &mut all {
        let now = Instant::now();
        let until = (now + LOOK).min(end).max(now + Duration::from_millis(10));
        h.bytes = files_until(&h.to, until).iter().map(|f| f.1).sum();
    }
    all.sort_by(|a, b| b.id.cmp(&a.id));
    all
}

fn held_one(data: &Path, id: &str) -> Result<Held, Problem> {
    file_name(id)?;
    let read = fs::read(file_of(data, id)).ok().and_then(|b| serde_json::from_slice::<Held>(&b).ok());
    read.filter(|h| !missing(&h.to)).ok_or_else(|| other(GONE, id))
}

/// See [`Git::held_delete`].
pub fn held_delete_in(data: &Path, id: &str) -> Result<(), Problem> {
    let held = held_one(data, id)?;
    // Only a folder that we made for this one thing.
    let own = held.to.parent().filter(|p| p.file_name().is_some_and(|n| n == id));
    delete(own.ok_or_else(|| other(GONE, id))?)?;
    held_done(data, &held.id, &held.to)
}

fn missing(path: &Path) -> bool {
    matches!(fs::symlink_metadata(path), Err(e) if e.kind() == io::ErrorKind::NotFound)
}

/// Its folders go when nothing else is in them.
fn held_done(data: &Path, id: &str, to: &Path) -> Result<(), Problem> {
    if !missing(to) {
        return Err(other("Savrion couldn't check that everything was moved.", to.display()));
    }
    fs::remove_file(file_of(data, id)).map_err(|e| other("Savrion couldn't update the list of kept files.", e))?;
    for folder in to.ancestors().skip(1).take(3) {
        let _ = fs::remove_dir(folder);
    }
    Ok(())
}

/// What Windows takes as one name. It would cut a dot or a space off the end without saying so.
fn can_be_a_name(name: &str) -> bool {
    let odd = |c: char| c.is_control() || r#"\/:*?"<>|"#.contains(c);
    let stem = name.split('.').next().unwrap_or_default().trim_end().to_ascii_uppercase();
    let port =
        |p: &str| stem.strip_prefix(p).is_some_and(|n| n.len() == 1 && n != "0" && n.as_bytes()[0].is_ascii_digit());
    let device = ["CON", "PRN", "AUX", "NUL"].contains(&stem.as_str()) || port("COM") || port("LPT");
    !name.is_empty()
        && name.encode_utf16().count() <= 255
        && !name.contains(odd)
        && !name.ends_with(['.', ' '])
        && !device
}

impl Room<'_> {
    /// What this task has away now since this line. By the name of the thing that went.
    pub fn away(&self, task: &Id, from: usize) -> BTreeMap<String, PathBuf> {
        let mut all = BTreeMap::new();
        for line in self.book.lines.iter().skip(from) {
            if let Some(Line::Aside { task: t, path, to, .. }) = line
                && t == task
                && !missing(to)
            {
                // The first one is what was there at that moment. A later one with the same name came after it.
                all.entry(path.clone()).or_insert(to.clone());
            }
        }
        all
    }

    /// Moves back what went away since `from`. `look`: only says what would happen.
    pub fn come_back(
        &mut self,
        task: &Id,
        from: usize,
        wanted: Option<&[String]>,
        look: bool,
    ) -> Result<(Vec<String>, Vec<LeftAlone>), Problem> {
        let (mut back, mut left) = (vec![], vec![]);
        for (path, to) in self.away(task, from) {
            let under = |a: &str, b: &str| a == b || a.starts_with(&format!("{b}/"));
            if wanted.is_some_and(|w| !w.iter().any(|w| under(w, &path) || under(&path, w))) {
                continue;
            }
            let full = self.top.join(&path);
            let why = if Path::new(&path).is_absolute() { None } else { self.why_not(&path) };
            let stuck = if why.is_none() { merge(&to, &full, look) } else { vec![to.clone()] };
            if stuck.is_empty() {
                if !look {
                    let id = to.parent().and_then(Path::file_name).unwrap_or_default().to_string_lossy().into_owned();
                    held_done(&self.git.data, &id, &to)?;
                    self.returned(task, &path)?;
                }
                back.push(path);
            } else {
                let why = why.map_or(TAKEN.into(), |w| format!("{w} The old one is in "));
                left.push(LeftAlone { path, why: format!("{why}{}", to.display()) });
            }
        }
        if !look && !back.is_empty() {
            self.book.add(Line::Returned { at: now(), task: task.clone(), paths: back.clone() }, true)?;
        }
        Ok((back, left))
    }
}

impl Room<'_> {
    /// What we also had of it, and what the log calls deleted, is there again.
    fn returned(&mut self, task: &Id, path: &str) -> Result<(), Problem> {
        let under = format!("{path}/");
        let mut files = vec![];
        for (file, net) in self.nets(task, 0) {
            // One that we had no copy of is simply there again: see `nets`.
            let gone = net.parts.last().is_some_and(|p| p.1 == Side::Gone && !matches!(p.0, Side::Not(_)));
            let size = fs::symlink_metadata(self.top.join(&file)).ok().filter(|m| m.is_file()).map(|m| m.len());
            if let (true, Some(size)) = (gone && (file == path || file.starts_with(&under)), size) {
                files.push((file, size, net.out, net.program));
            }
        }
        let from = files.iter().map(|(f, size, ..)| From::File(self.top.join(f), *size, Rank::Touched)).collect();
        let kept = self.keep(from)?;
        let one = |((path, _, out, program), k): ((String, u64, bool, bool), Kept)| One {
            path,
            before: Side::Gone,
            after: k.has.map_or_else(Side::Not, Side::Blob),
            tasks: vec![task.clone()],
            out,
            program,
            ..One::default()
        };
        let dids: Vec<One> = files.into_iter().zip(kept).map(one).collect();
        match dids.is_empty() {
            true => Ok(()),
            false => self.book.add(Line::Look { at: now(), snap: None, full: false, dids }, true),
        }
    }
}

/// Moves `from` to `to`, and into it when both are folders. Never over something. Gives what had to stay.
fn merge(from: &Path, to: &Path, look: bool) -> Vec<PathBuf> {
    let Ok(is) = fs::symlink_metadata(from) else { return vec![from.into()] };
    let there = match fs::symlink_metadata(to) {
        Ok(m) => m,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            if look {
                return vec![];
            }
            let made = to.parent().map_or(Ok(()), fs::create_dir_all);
            return if made.and_then(|()| move_back(from, to)).is_ok() { vec![] } else { vec![from.into()] };
        }
        Err(_) => return vec![from.into()],
    };
    if !there.is_dir() || !is.is_dir() {
        return vec![from.into()];
    }
    let Ok(parts) = fs::read_dir(from).and_then(|d| d.collect::<io::Result<Vec<_>>>()) else {
        return vec![from.into()];
    };
    let stuck: Vec<PathBuf> = parts.into_iter().flat_map(|e| merge(&e.path(), &to.join(e.file_name()), look)).collect();
    if stuck.is_empty() && !look && fs::remove_dir(from).is_err() {
        return vec![from.into()];
    }
    stuck
}

#[cfg(not(windows))]
fn move_back(from: &Path, to: &Path) -> io::Result<()> {
    fs::rename(from, to)
}

/// Windows' ordinary rename replaces a file saved after our last check. Omit REPLACE_EXISTING.
#[cfg(windows)]
fn move_back(from: &Path, to: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{MOVEFILE_COPY_ALLOWED, MOVEFILE_WRITE_THROUGH, MoveFileExW};
    let wide = |path: &Path| path.as_os_str().encode_wide().chain([0]).collect::<Vec<_>>();
    let (from, to) = (wide(from), wide(to));
    // A copy kept during merge recovery may be on another drive. held_done checks that the source is gone.
    let flags = MOVEFILE_COPY_ALLOWED | MOVEFILE_WRITE_THROUGH;
    // SAFETY: both paths are zero-terminated and stay alive for the call.
    if unsafe { MoveFileExW(from.as_ptr(), to.as_ptr(), flags) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(all(test, windows))]
#[test]
fn recovery_refuses_a_file_saved_between_check_and_move() {
    let dir = tempfile::tempdir().unwrap();
    let before = dir.path().join("before");
    let after = dir.path().join("after");
    fs::write(&before, "kept").unwrap();
    // Another program saves to this name after Put Back found it free.
    fs::write(&after, "mine").unwrap();
    assert!(move_back(&before, &after).is_err());
    assert_eq!(fs::read_to_string(before).unwrap(), "kept");
    assert_eq!(fs::read_to_string(after).unwrap(), "mine");
}
