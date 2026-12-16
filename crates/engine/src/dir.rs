//! What is in one folder of a copy, read from the opened folder itself. So nothing that changes on the disk in the
//! meantime, such as a link that a program of the agent puts in its place, can make it another folder.

use crate::files::real_path;
use agents::Place;
use std::fs::File;
use std::io::Result;
use std::path::Path;
use std::time::SystemTime;

#[derive(Debug, PartialEq)]
pub struct Entry {
    pub name: String,
    pub folder: bool,
    /// A link, a junction, or anything else that leads to another place.
    pub link: bool,
    pub size: u64,
}

/// A real folder of the copy, open. `folder` from the top with `/`, exactly as the names are on disk. None for anything
/// else: outside, through a link (also one that stays inside), in `.git`, a short name, a file, or gone.
pub fn open(copy: &Path, folder: &str) -> Option<File> {
    let path = match folder {
        "" => copy.to_path_buf(),
        f if agents::place(copy, f) == Place::Inside => copy.join(f),
        _ => return None,
    };
    let dir = open_folder(&path).ok()?;
    if !dir.metadata().ok()?.is_dir() {
        return None;
    }
    let (real, top) = (real_path(&dir, &path).ok()?, copy.canonicalize().ok()?);
    let real = real.strip_prefix(&top).ok()?.to_str()?.replace('\\', "/");
    let git = real.split('/').any(|n| n.eq_ignore_ascii_case(".git"));
    (real == folder && !git).then_some(dir)
}

/// When something was last added to it or taken out.
pub fn changed(dir: &File) -> Option<SystemTime> {
    dir.metadata().and_then(|m| m.modified()).ok()
}

#[cfg(windows)]
fn open_folder(path: &Path) -> Result<File> {
    use std::os::windows::fs::OpenOptionsExt;
    use windows_sys::Win32::Storage::FileSystem::*;
    File::options()
        .access_mode(FILE_LIST_DIRECTORY | FILE_READ_ATTRIBUTES | SYNCHRONIZE)
        // The agent can still rename and delete it.
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
        // The second one: a link is opened itself, and never what it leads to.
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
}

/// All names, in the order of the disk. Nothing in the folder is opened for it.
#[cfg(windows)]
pub fn read(dir: &File) -> Result<Vec<Entry>> {
    use std::mem::offset_of;
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Foundation::ERROR_NO_MORE_FILES;
    use windows_sys::Win32::Storage::FileSystem::*;
    const NAME: usize = offset_of!(FILE_FULL_DIR_INFO, FileName);
    /// Every mark in `EaSize` with this bit leads to another place. Others, such as a file of OneDrive, don't.
    const LEADS_AWAY: u32 = 0x2000_0000;
    // Numbers of 8 bytes, so that it begins where Windows wants it.
    let mut room = vec![0u64; 32 << 10];
    let size = room.len() * 8;
    let mut all = vec![];
    loop {
        // SAFETY: `room` is as large as we say and lives until the call returns.
        let got = unsafe {
            GetFileInformationByHandleEx(
                dir.as_raw_handle(),
                FileFullDirectoryInfo,
                room.as_mut_ptr().cast(),
                size as u32,
            )
        };
        if got == 0 {
            let e = std::io::Error::last_os_error();
            return match e.raw_os_error() {
                Some(n) if n as u32 == ERROR_NO_MORE_FILES => Ok(all),
                _ => Err(e),
            };
        }
        let mut at = 0;
        loop {
            // SAFETY: Windows filled `room` with a row of these, each with the distance to the next one, and 0 in the
            // last. The length of the name is checked against the end of the room.
            let (info, name) = unsafe {
                let start = room.as_ptr().cast::<u8>().add(at);
                let info = start.cast::<FILE_FULL_DIR_INFO>().read_unaligned();
                let most = size.saturating_sub(at + NAME);
                let long = (info.FileNameLength as usize).min(most) / 2;
                (
                    info,
                    std::slice::from_raw_parts(start.add(NAME).cast::<u16>(), long),
                )
            };
            // A name that isn't text can't be asked for either.
            if let Ok(name) = String::from_utf16(name)
                && name != "."
                && name != ".."
            {
                let has = |bit| info.FileAttributes & bit != 0;
                let link = has(FILE_ATTRIBUTE_REPARSE_POINT) && info.EaSize & LEADS_AWAY != 0;
                all.push(Entry {
                    name,
                    folder: has(FILE_ATTRIBUTE_DIRECTORY) && !link,
                    link,
                    size: info.EndOfFile as u64,
                });
            }
            match info.NextEntryOffset as usize {
                0 => break,
                next if at + next + size_of::<FILE_FULL_DIR_INFO>() > size => break,
                next => at += next,
            }
        }
    }
}

#[cfg(unix)]
fn open_folder(path: &Path) -> Result<File> {
    File::open(path)
}

#[cfg(unix)]
pub fn read(dir: &File) -> Result<Vec<Entry>> {
    use std::os::fd::AsRawFd;
    let path = format!("/dev/fd/{}", dir.as_raw_fd());
    let mut all = vec![];
    for e in std::fs::read_dir(path)?.flatten() {
        // Of the link itself, not of what it leads to.
        if let (Ok(name), Ok(meta)) = (e.file_name().into_string(), e.metadata()) {
            all.push(Entry {
                name,
                folder: meta.is_dir(),
                link: meta.is_symlink(),
                size: meta.len(),
            });
        }
    }
    Ok(all)
}
