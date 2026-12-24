//! Reading a file of the user. On Mac and Linux a pipe can have the name of a file, and opening that waits until something
//! writes in it. That can be never.

use std::fs::{File, Metadata};
use std::io::{Read, Result};
use std::path::Path;

/// Opens it to read, also through a link. Anything else than a plain file is an error.
pub fn open_plain(path: &Path) -> Result<File> {
    look_plain(path).map(|(file, _)| file)
}

/// The same with what the system says of the file, so nobody has to ask that twice.
#[cfg(not(unix))]
pub fn look_plain(path: &Path) -> Result<(File, Metadata)> {
    let file = File::open(path)?;
    let is = file.metadata()?;
    Ok((file, is))
}

#[cfg(unix)]
pub fn look_plain(path: &Path) -> Result<(File, Metadata)> {
    use std::io::ErrorKind;
    use std::os::unix::fs::OpenOptionsExt;
    let plain = |is: bool| if is { Ok(()) } else { Err(std::io::Error::from(ErrorKind::InvalidInput)) };
    let file = match File::options().read(true).custom_flags(libc::O_NONBLOCK).open(path) {
        // Another program has it for itself for a moment, or it still has to come from elsewhere. Those are worth a wait.
        Err(e) if e.kind() == ErrorKind::WouldBlock => {
            plain(std::fs::metadata(path)?.is_file())?;
            File::open(path)?
        }
        done => done?,
    };
    let is = file.metadata()?;
    plain(is.is_file())?;
    // Reading may wait again: a file that is only online comes in then. To Linux it makes no difference for a plain file.
    #[cfg(target_os = "macos")]
    if unsafe { libc::fcntl(std::os::unix::io::AsRawFd::as_raw_fd(&file), libc::F_SETFL, 0) } != 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok((file, is))
}

/// All of it, as [`open_plain`] opens it.
pub fn read_plain(path: &Path) -> Result<Vec<u8>> {
    let mut all = vec![];
    open_plain(path)?.read_to_end(&mut all)?;
    Ok(all)
}

/// The same as text.
pub fn read_plain_text(path: &Path) -> Result<String> {
    let mut all = String::new();
    open_plain(path)?.read_to_string(&mut all)?;
    Ok(all)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn a_plain_file_is_read_also_through_a_link() {
        let tmp = tempfile::tempdir().unwrap();
        let (real, way) = (tmp.path().join("real"), tmp.path().join("way"));
        fs::create_dir(&real).unwrap();
        fs::write(real.join("a.txt"), "text").unwrap();
        crate::link_folder(&way, &real).unwrap();
        assert_eq!(read_plain(&real.join("a.txt")).unwrap(), b"text");
        assert_eq!(read_plain_text(&way.join("a.txt")).unwrap(), "text");
        assert!(open_plain(&real).is_err() && open_plain(&way).is_err());
        assert_eq!(open_plain(&real.join("b.txt")).unwrap_err().kind(), std::io::ErrorKind::NotFound);
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(real.join("a.txt"), tmp.path().join("one")).unwrap();
            assert_eq!(read_plain(&tmp.path().join("one")).unwrap(), b"text");
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_pipe_is_never_waited_for() {
        let tmp = tempfile::tempdir().unwrap();
        let pipe = tmp.path().join("pipe");
        let name = std::ffi::CString::new(pipe.to_str().unwrap()).unwrap();
        assert_eq!(unsafe { libc::mkfifo(name.as_ptr(), 0o600) }, 0);
        std::os::unix::fs::symlink(&pipe, tmp.path().join("way")).unwrap();
        let (done, ends) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let no = [&pipe, &tmp.path().join("way")].map(|p| read_plain(p).is_err());
            done.send(no).unwrap();
        });
        assert_eq!(ends.recv_timeout(std::time::Duration::from_secs(10)), Ok([true, true]));
    }
}
