//! A second launch should restore Savrion even on desktops without a tray host.
//! Watch the existing private lock. No polling, network listener or command payload.
use std::ffi::CString;
use std::fs::File;
use std::io::{self, Read};
use std::os::fd::FromRawFd;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::time::SystemTime;
use tokio::io::unix::AsyncFd;

pub fn request(lock: &File) -> io::Result<()> {
    lock.set_modified(SystemTime::now())
}

/// Register before trying the lock so a second start during setup is queued.
pub fn watch(data: &Path) -> io::Result<File> {
    let path = CString::new(data.join("window.lock").as_os_str().as_bytes())?;
    // SAFETY: no pointer arguments. The returned descriptor belongs to this File.
    let fd = unsafe { libc::inotify_init1(libc::IN_NONBLOCK | libc::IN_CLOEXEC) };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: fd is a new, open descriptor, owned exactly once.
    let file = unsafe { File::from_raw_fd(fd) };
    let events = libc::IN_MODIFY | libc::IN_ATTRIB | libc::IN_DONT_FOLLOW;
    // SAFETY: the File and NUL-terminated path remain alive for the call.
    if unsafe { libc::inotify_add_watch(fd, path.as_ptr(), events) } < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(file)
}

/// If registration fails the main window stays visible and closing it quits.
pub fn listen(app: &tauri::AppHandle, file: io::Result<File>) -> bool {
    let Ok(events) = tauri::async_runtime::block_on(async {
        let file = file?;
        // SAFETY: the AsyncFd owns the File, so its descriptor stays open and the same until the AsyncFd is dropped.
        io::Result::Ok(unsafe { AsyncFd::register(file) }?)
    }) else {
        return false;
    };
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let mut buf = [0; 256];
        while let Ok(mut ready) = events.readable().await {
            match ready.try_io(|fd| fd.get_ref().read(&mut buf)) {
                Err(_) => continue,
                Ok(Err(e)) if e.kind() == io::ErrorKind::Interrupted => continue,
                Ok(Err(_)) | Ok(Ok(0)) => break,
                Ok(Ok(_)) => {
                    let target = app.clone();
                    if app
                        .run_on_main_thread(move || crate::shell::show(&target))
                        .is_err()
                    {
                        break;
                    }
                }
            }
        }
    });
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_launch_wakes_only_the_locked_profile_without_changing_its_contents() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("window.lock");
        std::fs::write(&path, "unchanged").unwrap();
        let first = File::open(&path).unwrap();
        first.try_lock().unwrap();
        let mut events = watch(home.path()).unwrap();
        let second = File::options().read(true).write(true).open(&path).unwrap();
        assert!(second.try_lock().is_err());
        let mut buf = [0; 256];
        let other = File::create(home.path().join("another.lock")).unwrap();
        request(&other).unwrap();
        assert_eq!(
            events.read(&mut buf).unwrap_err().kind(),
            io::ErrorKind::WouldBlock
        );
        request(&second).unwrap();
        assert!(events.read(&mut buf).unwrap() > 0);
        assert_eq!(std::fs::read_to_string(path).unwrap(), "unchanged");
        assert!(second.try_lock().is_err());
    }

    #[test]
    fn a_missing_lock_does_not_create_a_listener() {
        let home = tempfile::tempdir().unwrap();
        assert_eq!(
            watch(home.path()).unwrap_err().kind(),
            io::ErrorKind::NotFound
        );
    }
}
