//! What is in a folder of the disk, with the number that the disk gave each file. Two files that swapped names have the same
//! size and maybe the same time, and only this number says that they did.

use super::book::nanos;
use std::fs;
use std::path::Path;

/// One name in a folder. Links aren't in the list.
pub struct Named {
    pub name: String,
    pub folder: bool,
    pub time: u64,
    pub size: u64,
    /// It's only on the internet, see [`super::look::online`].
    pub online: bool,
    /// 0: this disk has none.
    pub id: u64,
}

/// Reads folders one after the other.
#[derive(Default)]
pub struct Names {
    #[cfg(windows)]
    room: Vec<u64>,
}

impl Names {
    /// A folder that is gone in the meantime has nothing in it.
    pub fn of(&mut self, folder: &Path, each: &mut dyn FnMut(Named)) {
        #[cfg(windows)]
        if self.with_numbers(folder, each) {
            return;
        }
        for e in fs::read_dir(folder).into_iter().flatten().flatten() {
            // A name that isn't text can't be written down.
            let Ok(name) = e.file_name().into_string() else { continue };
            let (Ok(kind), Ok(m)) = (e.file_type(), e.metadata()) else { continue };
            if kind.is_file() || kind.is_dir() {
                each(Named {
                    name,
                    folder: kind.is_dir(),
                    time: m.modified().map_or(0, nanos),
                    size: m.len(),
                    online: super::look::online(&m),
                    id: number(&m),
                });
            }
        }
    }

    /// The same list as `read_dir` reads, and Windows gives the numbers with it, so no file has to be opened. False: this
    /// disk can't do that, and nothing was given.
    #[cfg(windows)]
    fn with_numbers(&mut self, folder: &Path, each: &mut dyn FnMut(Named)) -> bool {
        use std::mem::offset_of;
        use std::os::windows::fs::OpenOptionsExt;
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::Foundation::{ERROR_NO_MORE_FILES, GetLastError};
        use windows_sys::Win32::Storage::FileSystem::{
            FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS, FILE_ID_BOTH_DIR_INFO,
            FileIdBothDirectoryInfo, GetFileInformationByHandleEx,
        };
        /// In the kind of a link: it's another name for something.
        const LINK: u32 = 0x2000_0000;
        let Ok(dir) = fs::OpenOptions::new().read(true).custom_flags(FILE_FLAG_BACKUP_SEMANTICS).open(folder) else {
            return false;
        };
        self.room.resize(8 * 1024, 0);
        let size = self.room.len() * 8;
        let mut first = true;
        loop {
            // SAFETY: the room is as large as we say and starts where such a list may start, and the folder is open.
            let done = unsafe {
                let to = self.room.as_mut_ptr().cast();
                GetFileInformationByHandleEx(dir.as_raw_handle(), FileIdBothDirectoryInfo, to, size as u32)
            };
            if done == 0 {
                // SAFETY: only reads a number of this thread.
                let end = unsafe { GetLastError() } == ERROR_NO_MORE_FILES;
                return end || !first;
            }
            first = false;
            let mut at = 0;
            loop {
                let name_at = at + offset_of!(FILE_ID_BOTH_DIR_INFO, FileName);
                if name_at > size {
                    break;
                }
                // SAFETY: Windows wrote an entry here, aligned to 8 bytes. Only its fixed fields are read, and those are in the
                // room. The name behind it is taken from the room itself.
                let (next, attributes, kind, written, length, id, letters) = unsafe {
                    let e = self.room.as_ptr().cast::<u8>().add(at).cast::<FILE_ID_BOTH_DIR_INFO>();
                    (
                        (*e).NextEntryOffset,
                        (*e).FileAttributes,
                        (*e).EaSize,
                        (*e).LastWriteTime,
                        (*e).EndOfFile,
                        (*e).FileId,
                        (*e).FileNameLength as usize / 2,
                    )
                };
                if name_at + letters * 2 > size {
                    break;
                }
                // SAFETY: checked just above, and every two bytes are a letter.
                let name = unsafe {
                    let from = self.room.as_ptr().cast::<u8>().add(name_at).cast::<u16>();
                    String::from_utf16(std::slice::from_raw_parts(from, letters))
                };
                let link = attributes & FILE_ATTRIBUTE_REPARSE_POINT != 0 && kind & LINK != 0;
                if let Ok(name) = name
                    && !link
                    && name != "."
                    && name != ".."
                {
                    // From the year 1601 in steps of 100 nanoseconds, to 1970.
                    let time = u64::try_from(written - 116_444_736_000_000_000).unwrap_or(0).wrapping_mul(100);
                    each(Named {
                        name,
                        folder: attributes & FILE_ATTRIBUTE_DIRECTORY != 0,
                        time,
                        size: length as u64,
                        online: super::look::says_online(attributes),
                        id: id as u64,
                    });
                }
                if next == 0 {
                    break;
                }
                at += next as usize;
            }
        }
    }
}

#[cfg(unix)]
fn number(m: &fs::Metadata) -> u64 {
    std::os::unix::fs::MetadataExt::ino(m)
}

#[cfg(not(unix))]
fn number(_: &fs::Metadata) -> u64 {
    0
}

/// The number of one file, 0 when nobody knows. Doesn't follow a link and doesn't download anything.
pub fn number_of(file: &Path) -> u64 {
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::Storage::FileSystem::{
            BY_HANDLE_FILE_INFORMATION, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
            GetFileInformationByHandle,
        };
        let flags = FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT;
        let Ok(f) = fs::OpenOptions::new().access_mode(0).custom_flags(flags).open(file) else { return 0 };
        let mut is = BY_HANDLE_FILE_INFORMATION::default();
        // SAFETY: the file is open, and `is` is what Windows fills.
        match unsafe { GetFileInformationByHandle(f.as_raw_handle(), &mut is) } {
            0 => 0,
            _ => u64::from(is.nFileIndexHigh) << 32 | u64::from(is.nFileIndexLow),
        }
    }
    #[cfg(not(windows))]
    fs::symlink_metadata(file).map_or(0, |m| number(&m))
}

/// One state of a file of our own. When it was changed or replaced since, at least one of these is different, also when
/// somebody put its old time back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stamp {
    pub size: u64,
    id: u64,
    time: u64,
    /// When anything of it changed last, also its name or its time. Programs can't choose this one.
    change: u64,
}

impl Stamp {
    /// If this is that file, maybe with another name.
    pub fn is_file(&self, other: &Stamp) -> bool {
        (self.size, self.id, self.time) == (other.size, other.id, other.time)
    }
}

/// None: there is no such file.
pub fn stamp(file: &Path) -> std::io::Result<Option<Stamp>> {
    match state(file) {
        Ok(is) => Ok(Some(is)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

#[cfg(windows)]
fn state(file: &Path) -> std::io::Result<Stamp> {
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, FILE_BASIC_INFO, FileBasicInfo, GetFileInformationByHandle,
        GetFileInformationByHandleEx,
    };
    const READ_ATTRIBUTES: u32 = 0x80;
    let f = fs::OpenOptions::new().access_mode(READ_ATTRIBUTES).open(file)?;
    let (mut is, mut times) = (BY_HANDLE_FILE_INFORMATION::default(), FILE_BASIC_INFO::default());
    let room = size_of::<FILE_BASIC_INFO>() as u32;
    // SAFETY: the file is open, and both are what Windows fills, with their right size.
    let done = unsafe {
        GetFileInformationByHandle(f.as_raw_handle(), &mut is) != 0
            && GetFileInformationByHandleEx(f.as_raw_handle(), FileBasicInfo, (&raw mut times).cast(), room) != 0
    };
    if !done {
        return Err(std::io::Error::last_os_error());
    }
    Ok(Stamp {
        size: u64::from(is.nFileSizeHigh) << 32 | u64::from(is.nFileSizeLow),
        id: u64::from(is.nFileIndexHigh) << 32 | u64::from(is.nFileIndexLow),
        time: times.LastWriteTime as u64,
        change: times.ChangeTime as u64,
    })
}

#[cfg(unix)]
fn state(file: &Path) -> std::io::Result<Stamp> {
    use std::os::unix::fs::MetadataExt;
    let m = fs::symlink_metadata(file)?;
    let nanos = |s: i64, n: i64| (s as u64).wrapping_mul(1_000_000_000).wrapping_add(n as u64);
    Ok(Stamp {
        size: m.len(),
        id: m.ino(),
        time: nanos(m.mtime(), m.mtime_nsec()),
        change: nanos(m.ctime(), m.ctime_nsec()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_as_the_list_of_the_standard_library() {
        let tmp = tempfile::tempdir().unwrap();
        let top = tmp.path();
        // More than fits in the room at once.
        for i in 0..900 {
            fs::write(top.join(format!("a rather long name of a file, één {i}.txt")), "x".repeat(i)).unwrap();
        }
        fs::create_dir(top.join("in")).unwrap();
        let old = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_nanos(1_234_567_890_123_456_700);
        fs::write(top.join("old"), "").unwrap();
        fs::File::options().write(true).open(top.join("old")).unwrap().set_modified(old).unwrap();
        let (mut names, mut ours) = (Names::default(), vec![]);
        names.of(top, &mut |n| ours.push(n));
        assert_eq!(ours.len(), 902);
        for n in &ours {
            let m = fs::metadata(top.join(&n.name)).unwrap();
            assert_eq!((n.folder, n.online), (m.is_dir(), false), "{}", n.name);
            if !n.folder {
                let is = (m.modified().map_or(0, nanos), m.len(), number_of(&top.join(&n.name)));
                assert_eq!((n.time, n.size, n.id), is, "{}", n.name);
            }
        }
        let ids: std::collections::HashSet<u64> = ours.iter().map(|n| n.id).collect();
        assert_eq!(ids.len(), 902);
        names.of(&top.join("nothing"), &mut |_| panic!());
    }
}
