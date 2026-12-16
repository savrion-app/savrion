//! A folder that is a way into another folder. On Windows a junction: that needs no special rights.

use std::io::{Error, Result};
use std::path::{Path, PathBuf};

/// Makes `link`, which may not exist yet. What is done in it happens in `to`.
#[cfg(unix)]
pub fn link_folder(link: &Path, to: &Path) -> Result<()> {
    let to = std::path::absolute(to)?;
    if !to.is_dir() {
        return Err(Error::other("there is no such folder"));
    }
    std::os::unix::fs::symlink(to, link)
}

#[cfg(windows)]
pub fn link_folder(link: &Path, to: &Path) -> Result<()> {
    use std::os::windows::{ffi::OsStrExt, fs::OpenOptionsExt, io::AsRawHandle};
    use windows_sys::Win32::Storage::FileSystem::{FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT};
    use windows_sys::Win32::System::{IO::DeviceIoControl, Ioctl::FSCTL_SET_REPARSE_POINT};

    let to = std::path::absolute(to)?;
    if !to.is_dir() {
        return Err(Error::other("there is no such folder"));
    }
    let shown: Vec<u16> = to.as_os_str().encode_wide().collect();
    if shown.starts_with(&[b'\\' as u16; 2]) {
        return Err(Error::other("a junction can't go to another computer"));
    }
    let real: Vec<u16> = "\\??\\".encode_utf16().chain(shown.iter().copied()).collect();
    // As Windows wants it: lengths in bytes, then both names, each with a zero behind it.
    let (a, b) = (real.len() * 2, shown.len() * 2);
    let words = [0, a, a + 2, b].map(|n| u16::try_from(n).map_err(|_| Error::other("the path is too long")));
    let mut names = vec![];
    for word in words {
        names.push(word?);
    }
    names.extend(real.into_iter().chain([0]).chain(shown).chain([0]));
    let size = u16::try_from(names.len() * 2).map_err(|_| Error::other("the path is too long"))?;
    let mut all: Vec<u8> = 0xA000_0003u32.to_le_bytes().into();
    all.extend(size.to_le_bytes());
    all.extend([0, 0]);
    all.extend(names.into_iter().flat_map(u16::to_le_bytes));

    std::fs::create_dir(link)?;
    let made = (|| {
        let flags = FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT;
        let folder = std::fs::OpenOptions::new().write(true).custom_flags(flags).open(link)?;
        let mut said = 0;
        // SAFETY: the handle is open, and `all` lives until the call is over.
        let ok = unsafe {
            DeviceIoControl(
                folder.as_raw_handle(),
                FSCTL_SET_REPARSE_POINT,
                all.as_ptr().cast(),
                all.len() as u32,
                std::ptr::null_mut(),
                0,
                &mut said,
                std::ptr::null_mut(),
            )
        };
        if ok == 0 { Err(Error::last_os_error()) } else { Ok(()) }
    })();
    if made.is_err() {
        let _ = std::fs::remove_dir(link);
    }
    made
}

/// Where a link leads. None: it's a normal folder or file, or it isn't there.
pub fn leads_to(link: &Path) -> Option<PathBuf> {
    let to = std::fs::read_link(link).ok()?;
    Some(match to.to_string_lossy().strip_prefix(r"\\?\") {
        Some(plain) => plain.into(),
        None => to,
    })
}

/// Takes the link away. The folder it leads to stays as it is.
pub fn unlink_folder(link: &Path) -> Result<()> {
    leads_to(link).ok_or_else(|| Error::other("not a link"))?;
    if cfg!(windows) { std::fs::remove_dir(link) } else { std::fs::remove_file(link) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_goes_in_and_away_without_touching_the_folder() {
        let dir = tempfile::tempdir().unwrap();
        let (to, link) = (dir.path().join("a b é"), dir.path().join("link"));
        assert!(link_folder(&link, &to).is_err() && !link.exists());
        std::fs::create_dir(&to).unwrap();
        std::fs::write(to.join("x"), "1").unwrap();
        link_folder(&link, &to).unwrap();
        assert_eq!(std::fs::read(link.join("x")).unwrap(), b"1");
        assert_eq!(leads_to(&link), Some(to.clone()));
        assert_eq!(leads_to(&to), None);
        assert!(link_folder(&link, &to).is_err() && unlink_folder(&to).is_err());
        unlink_folder(&link).unwrap();
        assert!(!link.exists() && to.join("x").exists());
    }
}
