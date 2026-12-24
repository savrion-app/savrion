//! Files: what the window reads from a copy, what the user pasted, and text in any encoding.

use crate::{problem, time};
use agents::Place;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use protocol::{FileLook, Id, Problem};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

/// More than this isn't text that anyone reads here, and it would only make the window slow.
pub const LARGEST: u64 = 10 * 1024 * 1024;

/// The text of a file in the copy. Never of anything else, and never a file with secrets.
pub fn read_text(copy: &Path, path: &str) -> Result<String, Problem> {
    let wrong = |text: &str, detail: &dyn ToString| Err(problem(text, Some(detail.to_string())));
    let path = path.trim();
    let open = open_shown(copy, path)?;
    let size = open.metadata().map_or(0, |m| m.len());
    if size > LARGEST {
        return wrong(
            "This file is too large to show here.",
            &format!("{} MB", size >> 20),
        );
    }
    let mut bytes = Vec::new();
    if let Err(e) = (&open).take(LARGEST).read_to_end(&mut bytes) {
        return wrong("Savrion can't read this file.", &e);
    }
    let text = decode(&bytes);
    if text.contains('\0') {
        return wrong("This isn't a text file.", &path);
    }
    Ok(text)
}

/// A file of the copy that the window may show, opened. Never of anything else, and never a file with secrets.
pub fn open_shown(copy: &Path, path: &str) -> Result<File, Problem> {
    let wrong = |text: &str, detail: &dyn ToString| Err(problem(text, Some(detail.to_string())));
    let path = path.trim();
    let outside = "Savrion only opens files in the folder where the task works.";
    match agents::place(copy, path) {
        Place::Inside => {}
        Place::Git => return wrong("This file belongs to Git and not to the project.", &path),
        _ => return wrong(outside, &path),
    }
    let file = copy.join(path);
    if fs::metadata(&file).is_ok_and(|m| !m.is_file()) {
        return wrong("This is a folder.", &path);
    }
    let open = match File::open(&file) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return wrong("This file isn't there anymore.", &path);
        }
        Err(e) => return wrong("Savrion can't open this file.", &e),
    };
    // A program of the agent could have put a link here just now. So ask where the opened file really is.
    let (real, top) = match (real_path(&open, &file), copy.canonicalize()) {
        (Ok(real), Ok(top)) if real.starts_with(&top) => (real, top),
        _ => return wrong(outside, &path),
    };
    let names = real
        .strip_prefix(&top)
        .unwrap_or(&real)
        .components()
        .map(|c| c.as_os_str().to_string_lossy());
    for name in names {
        if git::is_env(&name) {
            return wrong(
                "This file holds secrets, so Savrion doesn't show it.",
                &path,
            );
        }
        if name.eq_ignore_ascii_case(".git") {
            return wrong("This file belongs to Git and not to the project.", &path);
        }
    }
    Ok(open)
}

/// A problem if this is one of the files that the user keeps out of Git and that came to the copy anyway.
pub fn keeps_keys(copy: &Path, path: &str, kept: &[String]) -> Result<(), Problem> {
    let real = |p: &str| copy.join(p).canonicalize().ok();
    let this = real(path.trim());
    if this.is_some() && kept.iter().any(|k| real(k) == this) {
        let text = "This file is your own and can hold secrets, so Savrion doesn't show it.";
        return Err(problem(text, Some(path.into())));
    }
    Ok(())
}

/// A file of the copy as it was before an allowed edit, so that Undo can put it back exactly.
#[derive(Clone, Debug, PartialEq)]
pub struct Before {
    /// As the step names it, from the top of the copy.
    pub path: String,
    /// None: it wasn't there.
    pub bytes: Option<Vec<u8>>,
}

/// None: Savrion can't keep this one, so an Undo leaves it as the agent made it. That is the case for anything outside
/// the copy, in `.git`, a folder, and a file with secrets, which Savrion never reads.
pub fn before(copy: &Path, path: &str) -> Option<Before> {
    let file = inside(copy, path)?;
    let bytes = match File::open(&file) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(_) => return None,
        Ok(open) => {
            // A program of the agent could have put a link here just now.
            let (real, top) = (real_path(&open, &file).ok()?, copy.canonicalize().ok()?);
            if !real.starts_with(&top) || !open.metadata().ok()?.is_file() {
                return None;
            }
            let mut bytes = Vec::new();
            (&open).read_to_end(&mut bytes).ok()?;
            Some(bytes)
        }
    };
    Some(Before {
        path: path.to_owned(),
        bytes,
    })
}

/// Restore only the result of this edit. Stage the old bytes first so a write failure
/// cannot truncate the user's file, then check for changes right before replacement.
pub fn put_back(copy: &Path, b: &Before, expected: &Before) -> std::io::Result<()> {
    let not_here = || std::io::Error::other("not a file of the copy anymore");
    let file = inside(copy, &b.path).ok_or_else(not_here)?;
    let staged = if let Some(bytes) = &b.bytes {
        let dir = file.parent().ok_or_else(not_here)?;
        fs::create_dir_all(dir)?;
        let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
        tmp.write_all(bytes)?;
        tmp.as_file().sync_data()?;
        Some(tmp)
    } else {
        None
    };
    // On Windows, keep other writers out during the comparison. Rename needs the handle closed.
    #[cfg(windows)]
    let guard = if expected.bytes.is_some() {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::FILE_SHARE_READ;
        Some(
            File::options()
                .read(true)
                .share_mode(FILE_SHARE_READ)
                .open(&file)?,
        )
    } else {
        None
    };
    if before(copy, &b.path).as_ref() != Some(expected) {
        return Err(std::io::Error::other("the file changed after the edit"));
    }
    #[cfg(windows)]
    drop(guard);
    match (staged, &expected.bytes) {
        (Some(tmp), Some(_)) => tmp.persist(file).map(drop).map_err(|e| e.error),
        (Some(tmp), None) => tmp.persist_noclobber(file).map(drop).map_err(|e| e.error),
        (None, Some(_)) => fs::remove_file(file),
        (None, None) => Ok(()),
    }
}

/// A picture that the agent names for a choice, as a path from the top of the copy with `/`. Only a picture file that is
/// really in the copy: never one through a link, in `.git` or with secrets.
pub fn picture(copy: &Path, named: &str) -> Option<String> {
    let kind = Path::new(named.trim())
        .extension()?
        .to_str()?
        .to_ascii_lowercase();
    if !["png", "jpg", "jpeg", "gif", "webp", "bmp", "avif"].contains(&kind.as_str()) {
        return None;
    }
    let file = inside(copy, named)?;
    let open = File::open(&file).ok()?;
    let (real, top) = (real_path(&open, &file).ok()?, copy.canonicalize().ok()?);
    if !open.metadata().ok()?.is_file() {
        return None;
    }
    let rest = real.strip_prefix(&top).ok()?;
    let parts: Vec<String> = rest
        .components()
        .map(|c| c.as_os_str().to_str().map(String::from))
        .collect::<Option<_>>()?;
    // Judged by the real names too: `GIT~1` or `.git.` reach `.git` as well.
    let hidden = |n: &String| git::is_env(n) || n.eq_ignore_ascii_case(".git");
    (!parts.iter().any(hidden)).then(|| parts.join("/"))
}

/// The file in the copy, if it is a plain one that Savrion may touch.
fn inside(copy: &Path, path: &str) -> Option<PathBuf> {
    let path = path.trim();
    if agents::place(copy, path) != Place::Inside {
        return None;
    }
    let names = Path::new(path).components();
    let secret = names
        .map(|c| c.as_os_str().to_string_lossy())
        .any(|n| git::is_env(&n) || n.eq_ignore_ascii_case(".git"));
    let file = copy.join(path);
    let plain = fs::symlink_metadata(&file).map_or(true, |m| m.is_file());
    (!secret && plain).then_some(file)
}

#[cfg(windows)]
pub fn real_path(open: &File, _: &Path) -> std::io::Result<PathBuf> {
    use std::os::windows::{ffi::OsStringExt, io::AsRawHandle};
    use windows_sys::Win32::Storage::FileSystem::GetFinalPathNameByHandleW;
    let mut name = vec![0u16; 32_768];
    // SAFETY: the file is open, and the length is that of `name`.
    let n = unsafe {
        GetFinalPathNameByHandleW(
            open.as_raw_handle(),
            name.as_mut_ptr(),
            name.len() as u32,
            0,
        )
    };
    match n as usize {
        0 => Err(std::io::Error::last_os_error()),
        n if n >= name.len() => Err(std::io::Error::other("the path is too long")),
        n => Ok(std::ffi::OsString::from_wide(&name[..n]).into()),
    }
}

#[cfg(unix)]
pub fn real_path(_: &File, path: &Path) -> std::io::Result<PathBuf> {
    path.canonicalize()
}

/// PowerShell writes UTF-16 with `>`. Other bytes that aren't UTF-8 don't hide the rest of the file.
pub fn decode(bytes: &[u8]) -> String {
    let wide = |of: fn([u8; 2]) -> u16, bytes: &[u8]| {
        String::from_utf16_lossy(
            &bytes
                .chunks_exact(2)
                .map(|b| of([b[0], b[1]]))
                .collect::<Vec<_>>(),
        )
    };
    match bytes {
        [0xff, 0xfe, rest @ ..] => wide(u16::from_le_bytes, rest),
        [0xfe, 0xff, rest @ ..] => wide(u16::from_be_bytes, rest),
        [a, 0, b, 0, ..] if *a != 0 && *b != 0 => wide(u16::from_le_bytes, bytes),
        [0, a, 0, b, ..] if *a != 0 && *b != 0 => wide(u16::from_be_bytes, bytes),
        all => String::from_utf8_lossy(all)
            .trim_start_matches('\u{feff}')
            .into(),
    }
}

// ---------- what the user pasted: `files/<id>/<name>`, and in `files/<id>.task` the tasks it was sent to

fn folder(data: &Path) -> PathBuf {
    data.join("files")
}

pub fn keep(data: &Path, name: &str, base64: &str) -> Result<PathBuf, Problem> {
    let broke =
        |e: &dyn ToString| problem("Savrion can't save what you pasted.", Some(e.to_string()));
    let bytes = STANDARD.decode(base64).map_err(|e| broke(&e))?;
    keep_bytes(data, name, &bytes).map_err(|e| broke(&e))
}

/// A file of our own for a task, such as the notes of a handover. Its agent may read it, and it goes with the task.
pub fn keep_for(data: &Path, task: &Id, name: &str, text: &str) -> Result<PathBuf, Problem> {
    let file = keep_bytes(data, name, text.as_bytes())
        .map_err(|e| problem("Savrion can't save a file.", Some(e.to_string())))?;
    belongs(data, task, &[file.to_string_lossy().into_owned()]);
    Ok(file)
}

/// What a service made for a task: a picture or speech, looked at already. Its agent may read it, and it goes with the task.
pub fn keep_made(data: &Path, task: &Id, name: &str, bytes: &[u8]) -> std::io::Result<PathBuf> {
    let file = keep_bytes(data, name, bytes)?;
    belongs(data, task, &[file.to_string_lossy().into_owned()]);
    Ok(file)
}

/// Such a file that nobody needs anymore. Only that one, and the folder that was made for it.
pub fn drop_made(file: &Path) {
    let _ = fs::remove_file(file);
    if let Some(dir) = file.parent()
        && fs::remove_dir(dir).is_ok()
    {
        let _ = fs::remove_file(dir.with_extension("task"));
    }
}

/// The folder and the name of such a file of this task, for the user to save it somewhere else.
pub fn made(data: &Path, task: &Id, file: &str) -> Option<(PathBuf, String)> {
    let (dir, name) = (
        own_folder(data, Path::new(file))?,
        Path::new(file).file_name()?,
    );
    is_given(data, task, file).then(|| (dir, name.to_string_lossy().into_owned()))
}

/// What the page in the browser tab looked like after a step of the agent. `file` is where the step says that it is, and it
/// only counts in a folder of its own among our files.
pub fn keep_page(data: &Path, task: &Id, file: &str, base64: &str) -> std::io::Result<()> {
    let file = Path::new(file);
    let (dir, odd) = (
        file.parent().unwrap_or(file),
        std::io::ErrorKind::InvalidInput,
    );
    let its = dir.file_name().and_then(|n| n.to_str()).unwrap_or_default();
    let plain = !its.is_empty() && its.chars().all(|c| c.is_ascii_alphanumeric());
    if !plain
        || dir.parent() != Some(&folder(data))
        || file.file_name() != Some("page.jpg".as_ref())
    {
        return Err(odd.into());
    }
    let bytes = STANDARD.decode(base64).map_err(|_| odd)?;
    fs::create_dir_all(dir)?;
    File::create_new(file)?.write_all(&bytes)?;
    belongs(data, task, &[file.to_string_lossy().into_owned()]);
    Ok(())
}

/// A picture that came from a tool or an agent: `picture.rs` looked at it.
pub fn keep_shown(data: &Path, task: &Id, name: &str, bytes: &[u8]) -> std::io::Result<String> {
    let file = keep_bytes(data, name, bytes)?;
    let file = file.to_string_lossy().into_owned();
    belongs(data, task, std::slice::from_ref(&file));
    Ok(file)
}

/// The folder where those pictures go.
pub fn pages(data: &Path) -> PathBuf {
    folder(data)
}

fn keep_bytes(data: &Path, name: &str, bytes: &[u8]) -> std::io::Result<PathBuf> {
    let dir = folder(data).join(time::new_id());
    fs::create_dir_all(&dir)?;
    let file = dir.join(safe_name(name));
    File::create_new(&file)?.write_all(bytes)?;
    Ok(file)
}

// What Savrion made of a file for the agent (look.rs): in a folder here too, with what it knows of it in `files/<id>.look`.

/// Where that goes. True: a new folder. A file that was dropped without a path is in one already, and then it goes next to it,
/// so that both stay as long as the task.
pub fn place_for(data: &Path, file: &Path) -> std::io::Result<(PathBuf, bool)> {
    if let Some(dir) = own_folder(data, file) {
        return Ok((dir, false));
    }
    let dir = folder(data).join(time::new_id());
    fs::create_dir_all(&dir)?;
    Ok((dir, true))
}

fn own_folder(data: &Path, file: &Path) -> Option<PathBuf> {
    let dir = file.parent()?;
    let id = dir.file_name()?.to_str()?;
    (dir.parent()? == folder(data) && id.chars().all(|c| c.is_ascii_alphanumeric()))
        .then(|| dir.into())
}

/// If this fails, the window only knows less of it the next time.
pub fn keep_look(dir: &Path, look: &FileLook) {
    if let Ok(text) = serde_json::to_vec(look) {
        let _ = fs::write(dir.with_extension("look"), text);
    }
}

/// None: this isn't something that Savrion made.
pub fn looked(data: &Path, file: &str) -> Option<FileLook> {
    let dir = own_folder(data, Path::new(file))?;
    let look: FileLook =
        serde_json::from_slice(&fs::read(dir.with_extension("look")).ok()?).ok()?;
    (look.give == file && look.give != look.from).then_some(look)
}

/// A name that every system can save, and that leads nowhere else.
pub fn safe_name(name: &str) -> String {
    let last = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let good = |c: char| {
        if c.is_control() || "<>:\"|?*".contains(c) {
            '_'
        } else {
            c
        }
    };
    // From the end, because that has the extension.
    let chars: Vec<char> = last.chars().map(good).collect();
    let name: String = chars[chars.len().saturating_sub(100)..].iter().collect();
    let name = name.trim_matches(|c: char| c == '.' || c.is_whitespace());
    if name.is_empty() || agents::is_device(name) {
        format!("file-{name}")
    } else {
        name.into()
    }
}

/// From now on these files stay as long as the task, and its agent can read them without asking.
pub fn belongs(data: &Path, task: &Id, files: &[String]) {
    for file in files {
        let Ok(rest) = Path::new(file).strip_prefix(folder(data)) else {
            continue;
        };
        let Some(id) = rest
            .components()
            .next()
            .and_then(|c| c.as_os_str().to_str())
        else {
            continue;
        };
        // If this fails, the agent has to ask, and the file goes after 30 days.
        let list = File::options()
            .create(true)
            .append(true)
            .open(folder(data).join(format!("{id}.task")));
        let _ = list.and_then(|mut f| writeln!(f, "{task}"));
    }
}

/// The same for what the user sends. A task that an older Savrion doesn't know keeps its files there too, also when the
/// computer stops before this one can end.
pub fn belongs_to(data: &Path, task: &protocol::Task, files: &[String]) {
    belongs(data, &task.id, files);
    if store::placed(task) && !files.is_empty() {
        hold(data, std::slice::from_ref(&task.id));
    }
}

/// What others wrote on GitHub, as our words quote it. It's marked in a place that no window and no agent can write, so it
/// never passes for a file of the user.
pub fn keep_github(data: &Path, name: &str, text: &str) -> Result<PathBuf, Problem> {
    let broke = |e: std::io::Error| problem("Savrion can't save a file.", Some(e.to_string()));
    let file = keep_bytes(data, name, text.as_bytes()).map_err(broke)?;
    if let Some(dir) = file.parent() {
        fs::write(dir.with_extension("github"), "").map_err(broke)?;
    }
    Ok(file)
}

/// The text of a file that `keep_github` made. None: it's another file.
pub fn of_github(data: &Path, file: &str) -> Option<String> {
    is_github(data, file)
        .then(|| fs::read_to_string(file).ok())
        .flatten()
}

pub fn is_github(data: &Path, file: &str) -> bool {
    Path::new(file).parent().is_some_and(|dir| {
        dir.parent() == Some(folder(data).as_path()) && dir.with_extension("github").is_file()
    })
}

/// The user gave this file to the task.
pub fn is_given(data: &Path, task: &Id, file: &str) -> bool {
    given(data)
        .any(|(dir, tasks)| tasks.contains(task) && agents::place(&dir, file) == Place::Inside)
}

fn given(data: &Path) -> impl Iterator<Item = (PathBuf, Vec<String>)> {
    let dirs = fs::read_dir(folder(data))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir());
    dirs.filter_map(|dir| {
        // A missing list means a draft. An unreadable or unfinished one does not prove
        // ownership, nor is it evidence that the file can be deleted.
        let tasks = match fs::read_to_string(dir.with_extension("task")) {
            // An empty line is from `hold`.
            Ok(s) if s.ends_with('\n') && !s.trim().is_empty() => s,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
            _ => return None,
        };
        let owners = tasks.lines().filter(|line| !line.is_empty());
        Some((dir, owners.map(Into::into).collect()))
    })
}

/// Savrion 0.1.1 doesn't have these tasks in its list, and removes the files of tasks that aren't. It leaves files alone
/// whose list of tasks has an empty line, so these get one.
pub fn hold(data: &Path, tasks: &[Id]) {
    if tasks.is_empty() {
        return;
    }
    for (dir, owners) in given(data) {
        let list = dir.with_extension("task");
        if owners.iter().any(|o| tasks.contains(o))
            && fs::read_to_string(&list).is_ok_and(|s| !s.contains("\n\n"))
            && let Ok(mut f) = File::options().append(true).open(&list)
        {
            let _ = f.write_all(b"\n");
        }
    }
}

/// Removes what belongs to this task alone, once it's gone. The rest is for `clean`.
pub fn clean_of(data: &Path, task: &Id) {
    let alone = |owners: &[String]| !owners.is_empty() && owners.iter().all(|o| o == task);
    for (dir, owners) in given(data).collect::<Vec<_>>() {
        if alone(&owners) {
            remove(&dir);
        }
    }
}

fn remove(dir: &Path) {
    if fs::remove_dir_all(dir).is_ok() {
        for kind in ["task", "github", "look"] {
            let _ = fs::remove_file(dir.with_extension(kind));
        }
    }
}

/// Removes what belongs to no task that still exists. What was never sent can still be in a message someone is writing,
/// so it stays until it's older than `before`.
pub fn clean(data: &Path, tasks: &[Id], before: std::time::SystemTime) {
    for (dir, owners) in given(data).collect::<Vec<_>>() {
        let old = fs::metadata(&dir)
            .and_then(|m| m.modified())
            .is_ok_and(|t| t < before);
        let goes = if owners.is_empty() {
            old
        } else {
            !owners.iter().any(|o| tasks.contains(o))
        };
        if goes {
            remove(&dir);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, SystemTime};

    #[test]
    fn recovery_keeps_attachments_with_unreadable_or_partial_owners() {
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path();
        let old = SystemTime::now() + Duration::from_secs(86_400);
        for owner in [b"\xff".as_slice(), b"task-par", b"", b"old\ntask-par"] {
            let file = keep(data, "notes.txt", "aGk=").unwrap();
            fs::write(file.parent().unwrap().with_extension("task"), owner).unwrap();
            clean(data, &["task-partial".into()], old);
            assert_eq!(fs::read(&file).unwrap(), b"hi");
        }
    }

    /// Savrion 0.1.1 leaves files alone when their list has an empty line. Here they're still of the task.
    #[test]
    fn files_that_an_older_savrion_has_to_leave_alone() {
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path();
        let now = SystemTime::now();
        let text = |p: &PathBuf| p.to_string_lossy().into_owned();
        let owners = |p: &Path| fs::read_to_string(p.parent().unwrap().with_extension("task"));
        let a = keep_for(data, &"placed".into(), "a.txt", "a").unwrap();
        let b = keep_for(data, &"usual".into(), "b.txt", "b").unwrap();
        for _ in 0..2 {
            hold(data, &["placed".into()]);
        }
        assert_eq!(owners(&a).unwrap(), "placed\n\n");
        assert_eq!(owners(&b).unwrap(), "usual\n");
        assert!(is_given(data, &"placed".into(), &text(&a)));
        belongs(data, &"branch".into(), &[text(&a)]);
        clean(data, &["branch".into()], now);
        assert!(a.is_file() && !b.exists());
        clean(data, &[], now);
        assert!(!a.exists() && owners(&a).is_err());
    }

    #[test]
    fn a_picture_of_a_choice_is_only_one_inside_the_copy() {
        let tmp = tempfile::tempdir().unwrap();
        let copy = tmp.path().join("copy");
        fs::create_dir_all(copy.join("design")).unwrap();
        fs::create_dir_all(copy.join(".git")).unwrap();
        for f in ["design/a.png", "design/notes.txt", ".git/b.png"] {
            fs::write(copy.join(f), b"x").unwrap();
        }
        fs::write(tmp.path().join("outside.png"), b"x").unwrap();
        // Review 5: Git's folder by its other names on Windows.
        for p in [".git./b.png", ".GIT./b.png", "GIT~1/b.png", ".git /b.png"] {
            assert_eq!(picture(&copy, p), None, "{p}");
        }
        let full = copy.join("design/a.png").to_string_lossy().into_owned();
        assert_eq!(
            picture(&copy, "design/a.png").as_deref(),
            Some("design/a.png")
        );
        let alias = if cfg!(windows) {
            r"design\a.png"
        } else {
            "design/./a.png"
        };
        assert_eq!(picture(&copy, alias).as_deref(), Some("design/a.png"));
        assert_eq!(picture(&copy, &full).as_deref(), Some("design/a.png"));
        for no in [
            "design/notes.txt",
            ".git/b.png",
            "../outside.png",
            "design/missing.png",
            "design/a.png:x.png",
            "design",
        ] {
            assert_eq!(picture(&copy, no), None, "{no}");
        }
        let outside = tmp
            .path()
            .join("outside.png")
            .to_string_lossy()
            .into_owned();
        assert_eq!(picture(&copy, &outside), None);
        // Through a folder link it would lead out.
        computer::link_folder(&copy.join("out"), tmp.path()).unwrap();
        assert_eq!(picture(&copy, "out/outside.png"), None);
    }

    #[test]
    fn an_edit_is_put_back_exactly_and_nothing_outside_is_touched() {
        let tmp = tempfile::tempdir().unwrap();
        let copy = tmp.path().join("copy");
        fs::create_dir_all(copy.join("src")).unwrap();
        fs::write(copy.join("src/cart.js"), b"a\r\nb\xff").unwrap();
        fs::write(tmp.path().join("outside.js"), b"x").unwrap();
        fs::write(copy.join(".env"), b"KEY=1").unwrap();

        let changed = before(&copy, "src/cart.js").unwrap();
        let new = before(&copy, "src/new/discount.js").unwrap();
        assert_eq!(new.bytes, None);
        fs::write(copy.join("src/cart.js"), b"changed").unwrap();
        fs::create_dir_all(copy.join("src/new")).unwrap();
        fs::write(copy.join("src/new/discount.js"), b"new").unwrap();
        let cart = before(&copy, "src/cart.js").unwrap();
        let discount = before(&copy, "src/new/discount.js").unwrap();
        put_back(&copy, &changed, &cart).unwrap();
        put_back(&copy, &new, &discount).unwrap();
        assert_eq!(fs::read(copy.join("src/cart.js")).unwrap(), b"a\r\nb\xff");
        assert!(!copy.join("src/new/discount.js").exists());

        for path in ["../outside.js", ".env", ".git/config", "src"] {
            assert_eq!(before(&copy, path), None, "{path}");
        }
        let sneaky = Before {
            path: "../outside.js".into(),
            bytes: None,
        };
        assert!(put_back(&copy, &sneaky, &sneaky).is_err());
        assert!(tmp.path().join("outside.js").exists());
    }

    #[test]
    fn pasted_files_belong_to_their_task() {
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path();
        let (a, b) = (
            keep(data, "a.png", "aGk=").unwrap(),
            keep(data, "b.png", "aGk=").unwrap(),
        );
        let text = |p: &Path| p.to_str().unwrap().to_owned();
        belongs(data, &"t".into(), &[text(&a), "C:/Windows/win.ini".into()]);
        assert!(is_given(data, &"t".into(), &text(&a)));
        assert!(
            !is_given(data, &"other".into(), &text(&a)) && !is_given(data, &"t".into(), &text(&b))
        );
        let away = a.parent().unwrap().join("../../engine.address");
        assert!(!is_given(data, &"t".into(), &text(&away)));

        let day = Duration::from_secs(86_400);
        clean(data, &["t".into()], SystemTime::now() - day);
        assert!(a.exists() && b.exists());
        clean(data, &["t".into()], SystemTime::now() + day);
        assert!(a.exists() && !b.exists(), "never sent, and old");
        let beside = a.parent().unwrap().with_extension("look");
        fs::write(&beside, "{}").unwrap();
        clean(data, &[], SystemTime::now() - day);
        assert!(!a.exists() && !beside.exists(), "its task is gone");
    }

    #[test]
    fn text_in_every_form() {
        let wide =
            |t: &str, of: fn(u16) -> [u8; 2]| t.encode_utf16().flat_map(of).collect::<Vec<u8>>();
        for bytes in [
            b"A=secret".to_vec(),
            "\u{feff}A=secret".into(),
            wide("\u{feff}A=secret", u16::to_le_bytes),
            wide("\u{feff}A=secret", u16::to_be_bytes),
            wide("A=secret", u16::to_le_bytes),
            wide("A=secret", u16::to_be_bytes),
        ] {
            assert_eq!(decode(&bytes), "A=secret");
        }
        assert!(decode(b"N=caf\xe9\nA=secret").contains("A=secret"));
    }

    #[cfg(unix)]
    #[test]
    fn a_pipe_is_not_a_file_to_keep_or_show() {
        let tmp = tempfile::tempdir().unwrap();
        crate::fifo::make(&tmp.path().join("a.png"));
        let none =
            move || before(tmp.path(), "a.png").is_none() && picture(tmp.path(), "a.png").is_none();
        assert!(crate::fifo::in_time(none));
    }
}
