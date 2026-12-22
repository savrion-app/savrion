//! Whether a program still runs. For the hook of Codex: Codex ends it when it gives a step up, and says nothing about it.

#[cfg(windows)]
pub use windows::Alive;

#[cfg(windows)]
mod windows {
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject,
    };

    /// Held open, so Windows can't give its number to another program in the meantime.
    pub struct Alive(HANDLE);

    // SAFETY: a handle of a program may be used from any thread.
    unsafe impl Send for Alive {}

    impl Alive {
        pub fn of(program: u32) -> Option<Alive> {
            // SAFETY: a plain call. `Alive` closes the handle.
            let process = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, program) };
            (!process.is_null()).then_some(Alive(process))
        }

        /// Waits until it has ended.
        pub fn wait(&self) {
            // SAFETY: the handle is open as long as this lives.
            unsafe { WaitForSingleObject(self.0, u32::MAX) };
        }

        pub fn ended(&self) -> bool {
            // SAFETY: the handle is open as long as this lives.
            unsafe { WaitForSingleObject(self.0, 0) == WAIT_OBJECT_0 }
        }
    }

    impl Drop for Alive {
        fn drop(&mut self) {
            // SAFETY: it's ours, and closed once.
            unsafe { CloseHandle(self.0) };
        }
    }
}

#[cfg(unix)]
pub use unix::Alive;

#[cfg(unix)]
mod unix {
    use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
    use std::sync::atomic::{AtomicBool, Ordering::SeqCst};

    /// Holds on to this very program, so another one that gets its number later isn't taken for it. Linux has a pidfd for
    /// that, since 5.3, and a Mac a kqueue.
    pub struct Alive(OwnedFd, AtomicBool);

    impl Alive {
        /// None: it's gone, or the system can't tell. Then a question goes away at the end of the turn.
        pub fn of(program: u32) -> Option<Alive> {
            let id = libc::pid_t::try_from(program).ok().filter(|id| *id > 1)?;
            Some(Alive(open(id)?, AtomicBool::new(false)))
        }

        /// Waits until it has ended.
        pub fn wait(&self) {
            while !self.look(-1) {}
        }

        pub fn ended(&self) -> bool {
            self.look(0)
        }

        /// `most`: milliseconds, or -1 for as long as it takes.
        fn look(&self, most: i32) -> bool {
            if !self.1.load(SeqCst) && happened(self.0.as_raw_fd(), most) {
                // A kqueue says it only once.
                self.1.store(true, SeqCst);
            }
            self.1.load(SeqCst)
        }
    }

    #[cfg(not(target_os = "macos"))]
    fn open(id: libc::pid_t) -> Option<OwnedFd> {
        // SAFETY: a plain call, and the number it gives is ours alone.
        unsafe {
            let fd = libc::syscall(libc::SYS_pidfd_open, id, 0) as libc::c_int;
            (fd >= 0).then(|| OwnedFd::from_raw_fd(fd))
        }
    }

    #[cfg(not(target_os = "macos"))]
    fn happened(fd: libc::c_int, most: i32) -> bool {
        let mut it = libc::pollfd {
            fd,
            events: libc::POLLIN,
            revents: 0,
        };
        // SAFETY: one descriptor that is open for as long as the call takes.
        unsafe { libc::poll(&mut it, 1, most) > 0 && it.revents & libc::POLLIN != 0 }
    }

    #[cfg(target_os = "macos")]
    fn open(id: libc::pid_t) -> Option<OwnedFd> {
        let ask = libc::kevent {
            ident: id as usize,
            filter: libc::EVFILT_PROC,
            flags: libc::EV_ADD | libc::EV_ONESHOT,
            fflags: libc::NOTE_EXIT,
            data: 0,
            udata: std::ptr::null_mut(),
        };
        // SAFETY: plain calls. The number is ours alone, and one question is read.
        unsafe {
            let fd = libc::kqueue();
            let queue = (fd >= 0).then(|| OwnedFd::from_raw_fd(fd))?;
            libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC);
            let done = libc::kevent(fd, &ask, 1, std::ptr::null_mut(), 0, std::ptr::null());
            (done == 0).then_some(queue)
        }
    }

    #[cfg(target_os = "macos")]
    fn happened(fd: libc::c_int, most: i32) -> bool {
        let none = libc::timespec {
            tv_sec: 0,
            tv_nsec: 0,
        };
        let most = if most < 0 {
            std::ptr::null()
        } else {
            &raw const none
        };
        // SAFETY: there is room for one answer, and all of it lives through the call.
        unsafe {
            let mut it: libc::kevent = std::mem::zeroed();
            libc::kevent(fd, std::ptr::null(), 0, &mut it, 1, most) > 0
        }
    }
}
