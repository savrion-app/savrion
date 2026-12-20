//! Direct invocations (including a second copy of the binary) bypass Dock reopen.
//! Observe only this profile's existing window lock. No commands or socket.
use std::fs::File;
use std::io;
use std::os::fd::{AsRawFd, FromRawFd};
use std::time::SystemTime;

pub fn request(lock: &File) -> io::Result<()> {
    lock.set_modified(SystemTime::now())
}

// Register before try_lock so a second start during setup is not lost.
// The original file stays in crash::Crash. Never duplicate its exclusive lock.
pub fn watch(lock: &File) -> io::Result<File> {
    // SAFETY: no arguments. A successful descriptor belongs only to events.
    let fd = unsafe { libc::kqueue() };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    let events = unsafe { File::from_raw_fd(fd) };
    // SAFETY: fd is live and no child process has been started yet.
    if unsafe { libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC) } < 0 {
        return Err(io::Error::last_os_error());
    }
    let change = libc::kevent {
        ident: lock.as_raw_fd() as usize,
        filter: libc::EVFILT_VNODE,
        flags: libc::EV_ADD | libc::EV_CLEAR,
        fflags: libc::NOTE_ATTRIB | libc::NOTE_WRITE,
        data: 0,
        udata: std::ptr::null_mut(),
    };
    // SAFETY: one change, no returned events. Registration does not wait.
    if unsafe { libc::kevent(fd, &change, 1, std::ptr::null_mut(), 0, std::ptr::null()) } < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(events)
}

fn next(events: &File, timeout: Option<&libc::timespec>) -> io::Result<bool> {
    let mut event = std::mem::MaybeUninit::<libc::kevent>::uninit();
    let limit = timeout.map_or(std::ptr::null(), std::ptr::from_ref);
    // SAFETY: writable space for one event, no changes. The optional timeout
    // outlives the call. Only one successful result initializes event.
    let n = unsafe {
        libc::kevent(
            events.as_raw_fd(),
            std::ptr::null(),
            0,
            event.as_mut_ptr(),
            1,
            limit,
        )
    };
    if n < 0 {
        return Err(io::Error::last_os_error());
    }
    if n == 0 {
        return Ok(false);
    }
    let event = unsafe { event.assume_init() };
    Ok(event.flags & (libc::EV_ERROR | libc::EV_EOF) == 0
        && event.fflags & (libc::NOTE_ATTRIB | libc::NOTE_WRITE) != 0)
}

pub fn listen(app: &tauri::AppHandle, events: File) -> io::Result<()> {
    let app = app.clone();
    std::thread::Builder::new()
        .name("mac-reopen".into())
        .spawn(move || {
            loop {
                match next(&events, None) {
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                    Ok(true) => {
                        let target = app.clone();
                        if app
                            .run_on_main_thread(move || {
                                let _ = target.show();
                                crate::shell::show(&target);
                            })
                            .is_err()
                        {
                            break;
                        }
                    }
                    _ => break,
                }
            }
        })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_second_start_in_the_same_profile_wakes_the_owner() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("window.lock");
        std::fs::write(&path, "unchanged").unwrap();
        let open = || File::options().read(true).write(true).open(&path).unwrap();
        let owner = open();
        let events = watch(&owner).unwrap();
        owner.try_lock().unwrap();
        let other = tempfile::tempfile_in(home.path()).unwrap();
        request(&other).unwrap();
        let now = libc::timespec {
            tv_sec: 0,
            tv_nsec: 0,
        };
        assert!(!next(&events, Some(&now)).unwrap());
        let again = open();
        assert!(again.try_lock().is_err());
        let wait = libc::timespec {
            tv_sec: 2,
            tv_nsec: 0,
        };
        for _ in 0..2 {
            request(&again).unwrap();
            assert!(next(&events, Some(&wait)).unwrap());
            assert!(!next(&events, Some(&now)).unwrap());
        }
        assert_eq!(std::fs::read_to_string(path).unwrap(), "unchanged");
        assert!(again.try_lock().is_err());
        drop(owner);
        again.try_lock().unwrap();
    }
}
