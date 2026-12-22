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
    opened(copy, folder, false)
}

/// The same, and on Windows nobody can rename or delete it, or a folder around it, as long as it's open. So a path that
/// begins with it leads there.
pub fn hold(copy: &Path, folder: &str) -> Option<File> {
    opened(copy, folder, true)
}

fn opened(copy: &Path, folder: &str, hold: bool) -> Option<File> {
    let path = match folder {
        "" => copy.to_path_buf(),
        f if agents::place(copy, f) == Place::Inside => copy.join(f),
        _ => return None,
    };
    #[cfg(windows)]
    let dir = open_folder(&path, hold).ok()?;
    #[cfg(windows)]
    if !dir.metadata().ok()?.is_dir() {
        return None;
    }
    #[cfg(unix)]
    let _ = hold;
    #[cfg(unix)]
    let dir = open_folder(&path, folder.is_empty()).ok()?;
    let (real, top) = (real_path(&dir, &path).ok()?, copy.canonicalize().ok()?);
    #[cfg(unix)]
    if !same_folder(&dir, &real) {
        return None;
    }
    let real = real.strip_prefix(&top).ok()?.to_str()?.replace('\\', "/");
    let git = real.split('/').any(|n| n.eq_ignore_ascii_case(".git"));
    (real == folder && !git).then_some(dir)
}

/// When something was last added to it or taken out.
pub fn changed(dir: &File) -> Option<SystemTime> {
    dir.metadata().and_then(|m| m.modified()).ok()
}

#[cfg(windows)]
fn open_folder(path: &Path, hold: bool) -> Result<File> {
    use std::os::windows::fs::OpenOptionsExt;
    use windows_sys::Win32::Storage::FileSystem::*;
    // The agent can still rename and delete it, unless it's held.
    let goes = if hold { 0 } else { FILE_SHARE_DELETE };
    File::options()
        .access_mode(FILE_LIST_DIRECTORY | FILE_READ_ATTRIBUTES | SYNCHRONIZE)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | goes)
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
fn open_folder(path: &Path, root: bool) -> Result<File> {
    use std::os::unix::fs::OpenOptionsExt;
    let flags = if root { 0 } else { libc::O_NOFOLLOW };
    File::options()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | flags)
        .open(path)
}

// Unix resolves the path by name. Check that the opened folder is still
// the one at that path before trusting its location.
#[cfg(unix)]
fn same_folder(dir: &File, real: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    let (Ok(opened), Ok(current)) = (dir.metadata(), std::fs::symlink_metadata(real)) else {
        return false;
    };
    (opened.dev(), opened.ino()) == (current.dev(), current.ino())
}

#[cfg(all(unix, not(target_os = "macos")))]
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

// On macOS /dev/fd/N isn't a directory path. Read relative to the open
// folder even if somebody replaces its path during the listing.
#[cfg(target_os = "macos")]
pub fn read(dir: &File) -> Result<Vec<Entry>> {
    use std::ffi::CStr;
    use std::io::Error;
    use std::mem::MaybeUninit;
    use std::os::fd::AsRawFd;

    struct Stream(*mut libc::DIR);
    impl Drop for Stream {
        fn drop(&mut self) {
            // SAFETY: this is the only owner of the successful fdopendir.
            unsafe { libc::closedir(self.0) };
        }
    }

    let parent = dir.as_raw_fd();
    let flags = libc::O_RDONLY | libc::O_DIRECTORY | libc::O_CLOEXEC;
    // SAFETY: dir stays open. Opening "." gives each listing its own cursor.
    let stream = unsafe {
        let fd = libc::openat(parent, c".".as_ptr(), flags);
        if fd < 0 {
            return Err(Error::last_os_error());
        }
        let ptr = libc::fdopendir(fd);
        if ptr.is_null() {
            let err = Error::last_os_error();
            libc::close(fd);
            return Err(err);
        }
        Stream(ptr)
    };
    let mut all = vec![];
    loop {
        // SAFETY: errno is thread-local. The stream and its null-terminated
        // name remain valid until the next readdir on this same stream.
        let name = unsafe {
            *libc::__error() = 0;
            let entry = libc::readdir(stream.0);
            if entry.is_null() {
                return if *libc::__error() == 0 {
                    Ok(all)
                } else {
                    Err(Error::last_os_error())
                };
            }
            CStr::from_ptr((&raw const (*entry).d_name).cast())
        };
        let Ok(text) = name.to_str() else { continue };
        if matches!(text, "." | "..") {
            continue;
        }
        // SAFETY: the name and parent are live. Only read the result on success.
        let meta = unsafe {
            let mut stat = MaybeUninit::zeroed();
            if libc::fstatat(
                parent,
                name.as_ptr(),
                stat.as_mut_ptr(),
                libc::AT_SYMLINK_NOFOLLOW,
            ) != 0
            {
                continue;
            }
            stat.assume_init()
        };
        let kind = meta.st_mode & libc::S_IFMT;
        all.push(Entry {
            name: text.into(),
            folder: kind == libc::S_IFDIR,
            link: kind == libc::S_IFLNK,
            size: meta.st_size as u64,
        });
    }
}

#[cfg(all(test, unix))]
#[test]
fn a_path_replaced_between_opening_and_checking_cannot_pass_as_the_open_folder() {
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("src");
    std::fs::create_dir(&src).unwrap();
    let opened = File::open(&src).unwrap();
    std::fs::rename(&src, tmp.path().join("old")).unwrap();
    std::fs::create_dir(&src).unwrap();
    let real = real_path(&opened, &src).unwrap();
    assert!(!same_folder(&opened, &real));

    // A project chosen through a link still works.
    let alias = tmp.path().join("chosen");
    std::os::unix::fs::symlink(&src, &alias).unwrap();
    assert!(open(&alias, "").is_some());
}

#[cfg(all(test, unix))]
#[test]
fn reading_stays_with_the_open_folder_after_a_rename() {
    let tmp = tempfile::tempdir().unwrap();
    let top = tmp.path();
    let src = top.join("src");
    std::fs::create_dir(&src).unwrap();
    std::fs::write(src.join("mine"), b"abc").unwrap();
    let dir = open(top, "src").unwrap();
    std::fs::rename(&src, top.join("old")).unwrap();
    std::os::unix::fs::symlink(top, &src).unwrap();
    for _ in 0..2 {
        assert_eq!(
            read(&dir).unwrap(),
            [Entry {
                name: "mine".into(),
                folder: false,
                link: false,
                size: 3,
            }]
        );
    }
}
