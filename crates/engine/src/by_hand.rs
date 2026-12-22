//! What the user does with the files of a task by hand: change a text. Each path comes from
//! the window and is checked here: only plain names, from the top of the folder where the task works, never through a link
//! and never in `.git`. The folder of a file stays open during the work, so on Windows nobody can put a link in its place.

use crate::engine::{Asker, Engine};
use crate::files::{LARGEST, real_path};
use crate::hub::lock;
use crate::tree::{Trees, copy_of};
use crate::{dir, problem, text};
use protocol::*;
use sha2::{Digest, Sha256};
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
    let o = read(&spot(top, path)?)?.ok_or_else(|| problem(GONE, Some(path.into())))?;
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
    let at = spot(top, path)?;
    let was = read(&at)?;
    let old = was.as_ref().and_then(|o| text::read(&o.bytes));
    let new = text::with_ends(new, old.as_ref().map_or("", |o| &o.0), form.ends);
    let bytes = text::bytes_of(&new, form).map_err(|c| {
        let text = format!(
            "This file is in an older kind of text that has no “{c}”. Take that sign out, or save the file as UTF-8 in your own editor first."
        );
        problem(&text, None)
    })?;
    let written = Reply::Written {
        state: state_of(&bytes),
    };
    if let Some(o) = &was {
        if o.bytes == bytes {
            return Ok(written);
        }
        if o.meta.permissions().readonly() {
            return Err(problem(READ_ONLY, Some(path.into())));
        }
    }
    if was.as_ref().map(|o| o.state.as_str()) != state {
        let now = was.as_ref().map(as_text).transpose()?;
        return Ok(Reply::Differs { now });
    }
    swap(&at, &bytes, was).map_err(|e| told("save", &e))?;
    Ok(written)
}

/// Puts the whole new file in the place of the old one in one step.
fn swap(at: &Spot, bytes: &[u8], was: Option<Opened>) -> Io<()> {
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
        None => no_clobber(&half, &at.path),
        Some(o) => {
            // Windows can do this while the old one is still guarded. Not on every kind of drive.
            if fs::rename(&half, &at.path).is_ok() {
                return Ok(());
            }
            let state = o.state;
            drop(o.guard);
            patient(|| match fs::read(&at.path) {
                Ok(now) if state_of(&now) == state => fs::rename(&half, &at.path),
                Ok(_) => Err(Error::other("it changed at this very moment")),
                Err(e) => Err(e),
            })
        }
    });
    if done.is_err() {
        let _ = fs::remove_file(&half);
    }
    // The name of a file is in its folder, and that has to be on the disk too.
    #[cfg(unix)]
    if done.is_ok() {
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

#[cfg(test)]
#[path = "by_hand_tests.rs"]
mod tests;
