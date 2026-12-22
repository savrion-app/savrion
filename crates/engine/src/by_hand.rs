//! What the user does with the files of a task by hand: change a text, make, rename, move and delete. Each path comes from
//! the window and is checked here: only plain names, from the top of the folder where the task works, never through a link
//! and never in `.git`. The folder of a file stays open during the work, so on Windows nobody can put a link in its place.

use crate::bin::{self, Put};
use crate::engine::{Asker, Engine};
use crate::files::{LARGEST, real_path};
use crate::hub::lock;
use crate::tree::{Trees, copy_of};
use crate::{dir, problem, text, time};
use protocol::*;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs::{self, File, Metadata};
use std::io::{Error, ErrorKind, Read, Result as Io, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const GONE: &str = "This file isn't there anymore.";
const LINK: &str = "This is a link to another place, so Savrion leaves it alone.";
const TAKEN: &str = "Something here already has this name.";
const OPEN: &str = "Another program has it open. Close it there and try again.";
const SECRET: &str =
    "This file holds secrets, so Savrion doesn't open it. You can change it in your own editor.";
const BIN: &str = if cfg!(windows) {
    "Recycle Bin"
} else {
    "Trash"
};

/// What went to the Recycle Bin while this engine runs, so that Undo can take it out again: its task, where it was and
/// where it is.
#[derive(Default)]
pub struct Binnings(Mutex<HashMap<Id, (Id, String, PathBuf)>>);

/// One at a time, so that two windows never save the same file together.
static ONE: Mutex<()> = Mutex::new(());

pub fn call(e: &Arc<Engine>, call: Call) -> Result<Reply, Problem> {
    use Call::*;
    let _one = lock(&ONE);
    let (task, reply) = match call {
        TaskText { task, path } => {
            let top = copy_of(e, &task)?;
            not_kept(&path, &e.git.kept_out(&task)?)?;
            return Ok(Reply::TextFile {
                file: open(&top, &path)?,
            });
        }
        TaskWrite {
            task,
            path,
            text,
            form,
            state,
        } => {
            let top = place(e, &task)?;
            not_kept(&path, &e.git.kept_out(&task)?)?;
            (task, write(&top, &path, &text, form, state.as_deref())?)
        }
        TaskMake { task, path, folder } => {
            make(&place(e, &task)?, &path, folder)?;
            (task, Reply::Done)
        }
        TaskRename { task, from, to } => {
            let top = place(e, &task)?;
            not_kept(&from, &e.git.kept_out(&task)?)?;
            rename(&top, &from, &to)?;
            (task, Reply::Done)
        }
        TaskRemove {
            task,
            paths,
            forever,
        } => {
            let gone = remove(&place(e, &task)?, paths, forever, |path, inside| {
                let id = time::new_id();
                let it = (task.clone(), path.into(), inside);
                lock(&e.binnings.0).insert(id.clone(), it);
                id
            });
            (task, gone)
        }
        TaskRemoveUndo { task, back } => {
            let (top, mut gone, mut left) = (place(e, &task)?, vec![], vec![]);
            for id in back {
                let it = lock(&e.binnings.0).get(&id).cloned();
                let Some((_, path, inside)) = it.filter(|(t, ..)| *t == task) else {
                    continue;
                };
                match take_out(&top, &path, &inside) {
                    Ok(()) => {
                        lock(&e.binnings.0).remove(&id);
                        gone.push(Binned { path, back: None });
                    }
                    Err(p) => left.push(LeftAlone { path, why: p.text }),
                }
            }
            let no_bin = vec![];
            (task, Reply::Removed { gone, no_bin, left })
        }
        _ => return Err(problem("This isn't about a file.", None)),
    };
    // What it changed counts for the task, and shows in the folders.
    Trees::touched(e, &task);
    if let Some(worker) = lock(&e.differs).get(&task) {
        worker.notify_one();
    }
    Ok(reply)
}

pub fn answer(e: &Arc<Engine>, it: Call, to: Asker) {
    let e = e.clone();
    // `touched` starts work of its own, so this thread has to know the runtime: `blocking` runs on one of its threads.
    tokio::spawn(async move {
        let done = crate::engine::blocking(move || call(&e, it)).await;
        to.reply(done);
    });
}

/// The folder where a task works, when its files may change now.
fn place(e: &Engine, task: &Id) -> Result<PathBuf, Problem> {
    let t = e
        .hub
        .task(task)
        .ok_or_else(|| problem("This task is gone.", None))?;
    if t.deleted.is_some() {
        return Err(problem("This task is deleted. Bring it back first.", None));
    }
    if t.state == TaskState::Merging {
        let text = "This task is being merged. Press Undo first, or wait until it's done.";
        return Err(problem(text, None));
    }
    if e.files_change(task) {
        return Err(problem("Wait for the current file change to finish.", None));
    }
    copy_of(e, task)
}

/// Why a file or folder can't have this name.
fn bad_name(name: &str) -> Option<&'static str> {
    // Some systems leave these out when they compare names, so `.g\u{200c}it` would be `.git`.
    let unseen = |c: &char| !matches!(*c as u32, 0x200B..=0x200F | 0x202A..=0x202E | 0x2060..=0x206F | 0xFEFF);
    let seen: String = name.chars().filter(unseen).collect();
    let clean = seen.trim_end_matches(['.', ' ']);
    if name.is_empty() || name == "." || name == ".." {
        Some("This isn't a name.")
    } else if name.contains(['/', '\\']) || name.chars().any(char::is_control) {
        Some("A name can't have / or \\ in it.")
    } else if clean.eq_ignore_ascii_case(".git") {
        Some("This belongs to Git and not to the project.")
    } else if name.encode_utf16().count() > 255 {
        Some("This name is too long.")
    } else if !cfg!(windows) {
        None
    } else if name.contains(['<', '>', ':', '"', '|', '?', '*']) {
        Some("A name can't have any of these signs: < > : \" | ? *")
    } else if name.ends_with(['.', ' ']) {
        Some("A name can't end with a dot or a space.")
    } else if agents::is_device(name) || !git::can_save(name) {
        Some("Windows keeps this name for itself.")
    } else {
        None
    }
}

/// A place in the folder where a task works. There doesn't have to be something.
struct Spot {
    /// The folder it's in, open.
    dir: File,
    /// Its real place: no part of it is a link.
    path: PathBuf,
}

fn spot(top: &Path, path: &str) -> Result<Spot, Problem> {
    if let Some(why) = path.split('/').find_map(bad_name) {
        return Err(problem(why, Some(path.into())));
    }
    let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
    let gone = || {
        let text = "Its folder isn't there, or it's a link to another place.";
        problem(text, Some(path.into()))
    };
    let dir = dir::hold(top, folder).ok_or_else(gone)?;
    let real = real_path(&dir, &top.join(folder)).map_err(|_| gone())?;
    let path = real.join(name);
    Ok(Spot { dir, path })
}

/// A folder on the way to this place isn't there. One that is there and may not be used, such as a link, doesn't count.
fn no_folder(top: &Path, path: &str) -> Result<bool, Problem> {
    if let Some(why) = path.split('/').find_map(bad_name) {
        return Err(problem(why, Some(path.into())));
    }
    for (i, _) in path.match_indices('/') {
        if dir::open(top, &path[..i]).is_none() {
            let at = spot(top, &path[..i])?;
            let gone = |e: Error| e.kind() == ErrorKind::NotFound;
            return Ok(fs::symlink_metadata(&at.path).is_err_and(gone));
        }
    }
    Ok(false)
}

/// Makes the folders on the way to this place that aren't there.
fn folders(top: &Path, path: &str) -> Result<(), Problem> {
    for (i, _) in path.match_indices('/') {
        if dir::open(top, &path[..i]).is_none() {
            // The one around it stays open until this one is there.
            let at = spot(top, &path[..i])?;
            fs::create_dir(&at.path).map_err(|e| told("make", &e))?;
        }
    }
    Ok(())
}

fn no_secrets(path: &str) -> Result<(), Problem> {
    match path.split('/').any(git::is_env) {
        true => Err(problem(SECRET, Some(path.into()))),
        false => Ok(()),
    }
}

/// The same for the files that the user keeps out of Git and that came to the copy anyway. Only by name: to look on the disk
/// first would follow a link.
fn not_kept(path: &str, kept: &[String]) -> Result<(), Problem> {
    let same = |k: &String| k.replace('\\', "/").to_lowercase() == path.to_lowercase();
    match kept.iter().any(same) {
        true => Err(problem(SECRET, Some(path.into()))),
        false => Ok(()),
    }
}

/// How a failure of the disk is told.
fn told(what: &str, e: &Error) -> Problem {
    let text = match e.kind() {
        ErrorKind::NotFound => GONE.into(),
        ErrorKind::AlreadyExists | ErrorKind::DirectoryNotEmpty => TAKEN.into(),
        ErrorKind::StorageFull => "The disk is full.".into(),
        // Sharing and lock violations of Windows.
        _ if cfg!(windows) && matches!(e.raw_os_error(), Some(32 | 33)) => OPEN.into(),
        ErrorKind::PermissionDenied if cfg!(windows) => {
            format!(
                "Savrion can't {what} it. Another program may have it open, or you don't have the rights."
            )
        }
        ErrorKind::PermissionDenied => format!("You don't have the rights to {what} it."),
        _ => format!("Savrion can't {what} it."),
    };
    problem(&text, Some(e.to_string()))
}

/// Windows says for a moment that a file is in use, such as when a virus scanner reads what was just written.
fn patient<T>(mut work: impl FnMut() -> Io<T>) -> Io<T> {
    for _ in 0..12 {
        match work() {
            Err(e) if cfg!(windows) && matches!(e.raw_os_error(), Some(5 | 32 | 33)) => {
                std::thread::sleep(Duration::from_millis(40));
            }
            done => return done,
        }
    }
    work()
}

/// What is there: a plain file or a real folder, with exactly this name.
fn there(at: &Spot) -> Result<Metadata, Problem> {
    let gone = || problem(GONE, Some(at.path.to_string_lossy().into_owned()));
    let meta = fs::symlink_metadata(&at.path).map_err(|e| told("find", &e))?;
    if meta.is_symlink() {
        return Err(problem(LINK, None));
    }
    // Windows finds a file also by another name: in capitals, or the short one. That isn't the one the user sees.
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::*;
        let open = File::options()
            .access_mode(FILE_READ_ATTRIBUTES)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
            .open(&at.path)
            .map_err(|e| told("open", &e))?;
        if !real_path(&open, &at.path).is_ok_and(|p| p == at.path) {
            return Err(gone());
        }
    }
    #[cfg(unix)]
    if !at.path.canonicalize().is_ok_and(|p| p == at.path) {
        return Err(gone());
    }
    if !meta.is_file() && !meta.is_dir() {
        return Err(problem("This isn't an ordinary file.", None));
    }
    Ok(meta)
}

struct Opened {
    /// While it's open, no program on Windows can write in it. It can be replaced.
    guard: File,
    meta: Metadata,
    bytes: Vec<u8>,
    state: String,
}

/// None: there is no such file.
fn read(at: &Spot) -> Result<Option<Opened>, Problem> {
    let options = || {
        #[allow(unused_mut)]
        let mut o = File::options();
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            use windows_sys::Win32::Storage::FileSystem::{FILE_SHARE_DELETE, FILE_SHARE_READ};
            o.share_mode(FILE_SHARE_READ | FILE_SHARE_DELETE);
        }
        o.read(true).open(&at.path)
    };
    match fs::symlink_metadata(&at.path) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        _ if there(at)?.is_dir() => return Err(problem("This is a folder.", None)),
        _ => {}
    }
    let guard = match patient(options) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        done => done.map_err(|e| told("open", &e))?,
    };
    // A program could have put a link here just now, so the opened file says where it is.
    if !real_path(&guard, &at.path).is_ok_and(|p| p == at.path) {
        return Err(problem(LINK, None));
    }
    let meta = guard.metadata().map_err(|e| told("read", &e))?;
    if meta.len() > LARGEST {
        let size = format!("{} MB", meta.len() >> 20);
        return Err(problem(
            "This file is too large to change here.",
            Some(size),
        ));
    }
    let mut bytes = Vec::with_capacity(meta.len() as usize);
    (&guard)
        .take(LARGEST)
        .read_to_end(&mut bytes)
        .map_err(|e| told("read", &e))?;
    let state = state_of(&bytes);
    Ok(Some(Opened {
        guard,
        meta,
        bytes,
        state,
    }))
}

fn state_of(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn as_text(o: &Opened) -> Result<TextFile, Problem> {
    let (text, form) = text::read(&o.bytes).ok_or_else(|| {
        let text = "This isn't plain text, or a save could damage it, so it can't be changed here.";
        problem(text, None)
    })?;
    Ok(TextFile {
        text: text::plain(&text),
        state: o.state.clone(),
        form,
    })
}

const READ_ONLY: &str = "This file is read-only, so it can't be changed here.";

pub fn open(top: &Path, path: &str) -> Result<TextFile, Problem> {
    no_secrets(path)?;
    let gone = || problem(GONE, Some(path.into()));
    if no_folder(top, path)? {
        return Err(gone());
    }
    let o = read(&spot(top, path)?)?.ok_or_else(gone)?;
    if o.meta.permissions().readonly() {
        return Err(problem(READ_ONLY, Some(path.into())));
    }
    as_text(&o)
}

pub fn write(
    top: &Path,
    path: &str,
    new: &str,
    form: TextForm,
    state: Option<&str>,
) -> Result<Reply, Problem> {
    no_secrets(path)?;
    let at = match no_folder(top, path)? {
        // The file went with its whole folder. Only who knows that it's gone puts it there again.
        true if state.is_some() => return Ok(Reply::Differs { now: None }),
        true => None,
        false => Some(spot(top, path)?),
    };
    let was = at.as_ref().map(read).transpose()?.flatten();
    let old = was.as_ref().and_then(|o| text::read(&o.bytes));
    let new = text::with_ends(new, old.as_ref().map_or("", |o| &o.0), form.ends);
    let bytes = text::bytes_of(&new, form).map_err(|c| {
        let text = format!(
            "This file is in an older kind of text that has no “{c}”. Take that sign out, or save the file as UTF-8 in your own editor first."
        );
        problem(&text, None)
    })?;
    if let Some(o) = &was {
        if o.bytes == bytes {
            let state = o.state.clone();
            return Ok(Reply::Written { state });
        }
        if o.meta.permissions().readonly() {
            return Err(problem(READ_ONLY, Some(path.into())));
        }
    }
    if was.as_ref().map(|o| o.state.as_str()) != state {
        let now = was.as_ref().map(as_text).transpose()?;
        return Ok(Reply::Differs { now });
    }
    let at = match at {
        Some(at) => at,
        None => {
            folders(top, path)?;
            spot(top, path)?
        }
    };
    put(&at, &bytes, was)
}

/// `was`: what is there, as it was when it was looked at.
fn put(at: &Spot, bytes: &[u8], was: Option<Opened>) -> Result<Reply, Problem> {
    if swap(at, bytes, was).map_err(|e| told("save", &e))? {
        let state = state_of(bytes);
        return Ok(Reply::Written { state });
    }
    let now = read(at)?.as_ref().map(as_text).transpose()?;
    Ok(Reply::Differs { now })
}

/// Puts the whole new file in the place of the old one in one step. False: another program was there in the meantime, and
/// what that one wrote stays.
fn swap(at: &Spot, bytes: &[u8], was: Option<Opened>) -> Io<bool> {
    let name = at.path.file_name().unwrap_or_default().to_string_lossy();
    // The same name each time: what a crash left behind goes with the next save.
    let half = at.path.with_file_name(format!(
        ".savrion-{}.part",
        &state_of(name.as_bytes())[..12]
    ));
    if fs::symlink_metadata(&half).is_ok_and(|m| m.is_file()) {
        let _ = fs::remove_file(&half);
    }
    let done = part(&half, bytes, was.as_ref().map(|o| &o.meta)).and_then(|()| match was {
        None => match no_clobber(&half, &at.path) {
            Err(e) if e.kind() == ErrorKind::AlreadyExists => Ok(false),
            done => done.map(|()| true),
        },
        Some(o) => {
            // Putting the new one on the disk takes a while. In that time another program can have put its own file
            // here, also while the old one is guarded.
            let same = || match patient(|| fs::read(&at.path)) {
                Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
                now => now.map(|now| state_of(&now) == o.state),
            };
            if !same()? {
                return Ok(false);
            }
            // Windows can do this while the old one is still guarded. Not on every kind of drive.
            if fs::rename(&half, &at.path).is_ok() {
                return Ok(true);
            }
            drop(o.guard);
            patient(|| match same()? {
                true => fs::rename(&half, &at.path).map(|()| true),
                false => Ok(false),
            })
        }
    });
    if !matches!(done, Ok(true)) {
        let _ = fs::remove_file(&half);
    }
    // The name of a file is in its folder, and that has to be on the disk too.
    #[cfg(unix)]
    if matches!(done, Ok(true)) {
        let _ = at.dir.sync_all();
    }
    let _ = &at.dir;
    done
}

/// The new file under another name, with what the old one had: its rights, whether it's hidden, and its age.
fn part(half: &Path, bytes: &[u8], old: Option<&Metadata>) -> Io<()> {
    #[allow(unused_mut)]
    let mut options = File::options();
    options.write(true).create_new(true);
    #[cfg(windows)]
    if let Some(m) = old {
        use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
        use windows_sys::Win32::Storage::FileSystem::*;
        let keep = FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM | FILE_ATTRIBUTE_ARCHIVE;
        options.attributes(m.file_attributes() & keep);
    }
    let mut to = options.open(half)?;
    to.write_all(bytes)?;
    if let Some(m) = old {
        #[cfg(unix)]
        to.set_permissions(m.permissions())?;
        #[cfg(windows)]
        if let Ok(made) = m.created() {
            use std::os::windows::fs::FileTimesExt;
            let _ = to.set_times(fs::FileTimes::new().set_created(made));
        }
        let _ = m;
    }
    to.sync_all()
}

/// Gives it another name, and never in the place of something else.
fn no_clobber(from: &Path, to: &Path) -> Io<()> {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Storage::FileSystem::{MOVEFILE_WRITE_THROUGH, MoveFileExW};
        let wide = |p: &Path| p.as_os_str().encode_wide().chain([0]).collect::<Vec<u16>>();
        let (from, to) = (wide(from), wide(to));
        patient(|| {
            // SAFETY: both end with a zero and live until the call returns.
            match unsafe { MoveFileExW(from.as_ptr(), to.as_ptr(), MOVEFILE_WRITE_THROUGH) } {
                0 => Err(Error::last_os_error()),
                _ => Ok(()),
            }
        })
    }
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        let name = |p: &Path| std::ffi::CString::new(p.as_os_str().as_bytes());
        let (a, b) = (name(from)?, name(to)?);
        // SAFETY: both end with a zero and live until the call returns.
        #[cfg(target_os = "linux")]
        let done = unsafe {
            libc::syscall(
                libc::SYS_renameat2,
                libc::AT_FDCWD,
                a.as_ptr(),
                libc::AT_FDCWD,
                b.as_ptr(),
                1u32,
            )
        };
        // SAFETY: the same.
        #[cfg(not(target_os = "linux"))]
        let done = unsafe { libc::renamex_np(a.as_ptr(), b.as_ptr(), libc::RENAME_EXCL) };
        if done == 0 {
            return Ok(());
        }
        let e = Error::last_os_error();
        // This kind of drive can't promise it, so look first.
        match e.raw_os_error() {
            Some(libc::EINVAL | libc::ENOSYS | libc::ENOTSUP)
                if fs::symlink_metadata(to).is_err() =>
            {
                fs::rename(from, to)
            }
            Some(libc::EINVAL | libc::ENOSYS | libc::ENOTSUP) => {
                Err(ErrorKind::AlreadyExists.into())
            }
            _ => Err(e),
        }
    }
}

pub fn make(top: &Path, path: &str, folder: bool) -> Result<(), Problem> {
    if let Some(why) = path.split('/').find_map(bad_name) {
        return Err(problem(why, Some(path.into())));
    }
    if !folder && path.split('/').any(git::is_env) {
        let text =
            "Savrion doesn't make files for secrets. You can make this one in your own editor.";
        return Err(problem(text, None));
    }
    folders(top, path)?;
    let at = spot(top, path)?;
    let done = match folder {
        true => fs::create_dir(&at.path),
        false => File::create_new(&at.path).map(drop),
    };
    done.map_err(|e| told("make", &e))
}

pub fn rename(top: &Path, from: &str, to: &str) -> Result<(), Problem> {
    let hidden = |p: &str| p.rsplit('/').next().is_some_and(git::is_env);
    if hidden(from) || hidden(to) {
        let text =
            "Files with secrets keep their name here. You can rename this one outside Savrion.";
        return Err(problem(text, None));
    }
    if to
        .strip_prefix(from)
        .is_some_and(|rest| rest.starts_with('/'))
    {
        return Err(problem("A folder can't go into itself.", None));
    }
    let (a, b) = (spot(top, from)?, spot(top, to)?);
    there(&a)?;
    if a.path == b.path {
        return Ok(());
    }
    let done = no_clobber(&a.path, &b.path);
    // Only other capitals, on a system that sees no difference: then what is in the way is the file itself.
    #[cfg(unix)]
    let done = match done {
        Err(e) if e.kind() == ErrorKind::AlreadyExists => {
            use std::os::unix::fs::MetadataExt;
            let id = |p: &Path| fs::symlink_metadata(p).map(|m| (m.dev(), m.ino())).ok();
            match from.to_lowercase() == to.to_lowercase() && id(&a.path) == id(&b.path) {
                true => fs::rename(&a.path, &b.path),
                false => Err(e),
            }
        }
        done => done,
    };
    done.map_err(|e| told("move", &e))
}

/// `keep`: remembers where something is in the bin.
pub fn remove(
    top: &Path,
    mut paths: Vec<String>,
    forever: bool,
    keep: impl Fn(&str, PathBuf) -> Id,
) -> Reply {
    let (mut gone, mut no_bin, mut left) = (vec![], vec![], vec![]);
    paths.sort();
    paths.dedup();
    // What is in a folder that goes, goes with it.
    let all = paths.clone();
    paths.retain(|p| {
        !all.iter().any(|f| {
            p.strip_prefix(f.as_str())
                .is_some_and(|r| r.starts_with('/'))
        })
    });
    for path in paths {
        let done = spot(top, &path).and_then(|at| {
            let meta = there(&at)?;
            if forever {
                let done = match meta.is_dir() {
                    true => patient(|| fs::remove_dir_all(&at.path)),
                    false => patient(|| fs::remove_file(&at.path)),
                };
                return done.map(|()| Put::In(None)).map_err(|e| told("delete", &e));
            }
            bin::put(&at.path).map_err(|e| told("delete", &e))
        });
        match done {
            Ok(Put::In(inside)) => {
                let back = inside.map(|i| keep(&path, i));
                gone.push(Binned { path, back });
            }
            Ok(Put::NoBin) => no_bin.push(path),
            Err(p) => left.push(LeftAlone { path, why: p.text }),
        }
    }
    Reply::Removed { gone, no_bin, left }
}

fn take_out(top: &Path, path: &str, inside: &Path) -> Result<(), Problem> {
    let still = |why: &str| problem(&format!("{why} It's still in the {BIN}."), None);
    if fs::symlink_metadata(inside).is_err() {
        return Err(problem(&format!("It isn't in the {BIN} anymore."), None));
    }
    let at = spot(top, path).map_err(|_| still("The folder where it was is gone."))?;
    no_clobber(inside, &at.path).map_err(|e| still(&told("bring back", &e).text))?;
    bin::forget(inside);
    Ok(())
}

#[cfg(test)]
#[path = "by_hand_tests.rs"]
mod tests;
