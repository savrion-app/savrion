//! Hears on a Mac and Linux that something in a folder moved, as `watch.rs` needs it. macOS tells it of a whole folder
//! (FSEvents). Linux only of each folder by itself (inotify), so there the folders that count are watched, and new ones too.
//!
//! What can't be heard, such as a folder on another computer or on a Linux without room for more watches, is looked at
//! every [`POLL`], as before. And because a hint can be missed, everything is looked at once more every [`AGAIN`].

use std::path::{Path, PathBuf};
use std::time::Duration;

const POLL: Duration = Duration::from_secs(10);
const AGAIN: Duration = Duration::from_secs(300);
/// How often a watcher looks whether anybody still needs it.
const TURN: Duration = Duration::from_secs(2);

/// Until `on` or `heard` says no. `folders`: the ones with files that count.
pub fn wait(
    top: &Path,
    folders: impl Fn() -> Vec<PathBuf>,
    on: impl Fn() -> bool,
    heard: impl Fn() -> bool,
) {
    while on() {
        if !is_far(top) && !sys::hear(top, &folders, &on, &heard) {
            return;
        }
        // It can't be heard, or the folder is gone. Look now and then, and try it again.
        std::thread::sleep(POLL);
        if !on() || !heard() {
            return;
        }
    }
}

/// On another computer, or made up by a program: nobody tells this system what changes there.
fn is_far(folder: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    let Ok(name) = std::ffi::CString::new(folder.as_os_str().as_bytes()) else {
        return true;
    };
    // SAFETY: the name ends with a zero, and there is one place to write to.
    let it = unsafe {
        let mut it: libc::statfs = std::mem::zeroed();
        if libc::statfs(name.as_ptr(), &mut it) != 0 {
            return true;
        }
        it
    };
    #[cfg(target_os = "macos")]
    return it.f_flags & libc::MNT_LOCAL as u32 == 0;
    #[cfg(not(target_os = "macos"))]
    {
        // NFS, three times Windows, FUSE and 9P. From `linux/magic.h`.
        const FAR: [u32; 6] = [
            0x6969,
            0x517B,
            0xFF53_4D42,
            0xFE53_4D42,
            0x6573_5546,
            0x0102_1997,
        ];
        FAR.contains(&(it.f_type as u32))
    }
}

#[cfg(not(target_os = "macos"))]
mod sys {
    use super::{AGAIN, TURN};
    use std::collections::HashMap;
    use std::ffi::CString;
    use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
    use std::os::unix::ffi::{OsStrExt, OsStringExt};
    use std::path::{Path, PathBuf};
    use std::time::Instant;

    const WHAT: u32 = libc::IN_CREATE
        | libc::IN_DELETE
        | libc::IN_MODIFY
        | libc::IN_ATTRIB
        | libc::IN_MOVED_FROM
        | libc::IN_MOVED_TO
        | libc::IN_ONLYDIR
        | libc::IN_DONT_FOLLOW
        | libc::IN_EXCL_UNLINK;

    struct Watches {
        fd: OwnedFd,
        /// The folder of each number that the system gave.
        all: HashMap<i32, PathBuf>,
    }

    impl Watches {
        fn new() -> Option<Self> {
            // SAFETY: a plain call, and the number it gives is ours alone.
            let fd = unsafe {
                let fd = libc::inotify_init1(libc::IN_CLOEXEC | libc::IN_NONBLOCK);
                (fd >= 0).then(|| OwnedFd::from_raw_fd(fd))?
            };
            let all = HashMap::new();
            Some(Self { fd, all })
        }

        /// False: the system has no room for more. A folder that is gone in the meantime is no reason to stop.
        fn add(&mut self, folder: &Path) -> bool {
            let Ok(name) = CString::new(folder.as_os_str().as_bytes()) else {
                return true;
            };
            // SAFETY: the name ends with a zero and lives through the call.
            let n = unsafe { libc::inotify_add_watch(self.fd.as_raw_fd(), name.as_ptr(), WHAT) };
            if n < 0 {
                let why = std::io::Error::last_os_error().raw_os_error();
                return !matches!(why, Some(libc::ENOSPC | libc::ENOMEM));
            }
            self.all.insert(n, folder.into());
            true
        }

        /// A new folder, with those in it: they can be there before we hear of the first.
        fn add_new(&mut self, folder: PathBuf) -> bool {
            let mut left = vec![folder];
            while let Some(folder) = left.pop() {
                let name = folder.file_name().unwrap_or_default();
                if name == ".git" || name == "node_modules" {
                    continue;
                }
                if !self.add(&folder) {
                    return false;
                }
                let inside = std::fs::read_dir(&folder).into_iter().flatten().flatten();
                let folders = inside.filter(|f| f.file_type().is_ok_and(|t| t.is_dir()));
                left.extend(folders.map(|f| f.path()));
            }
            true
        }
    }

    /// True: it can't go on like this. False: nobody needs it anymore.
    pub fn hear(
        top: &Path,
        folders: &impl Fn() -> Vec<PathBuf>,
        on: &impl Fn() -> bool,
        heard: &impl Fn() -> bool,
    ) -> bool {
        let Some(mut w) = Watches::new() else {
            return true;
        };
        if !w.add(top) || w.all.is_empty() || !folders().iter().all(|f| w.add(f)) {
            return true;
        }
        // What changed before it was watched.
        if !heard() {
            return false;
        }
        let mut last = Instant::now();
        // Room for whole events, which begin at a multiple of four.
        let mut room = vec![0u32; 16 << 10];
        loop {
            let mut ready = libc::pollfd {
                fd: w.fd.as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            };
            // SAFETY: one descriptor that is open for as long as the call takes.
            let n = unsafe { libc::poll(&mut ready, 1, TURN.as_millis() as i32) };
            if !on() {
                return false;
            }
            if n <= 0 {
                if last.elapsed() > AGAIN {
                    last = Instant::now();
                    if !heard() {
                        return false;
                    }
                }
                continue;
            }
            let size = std::mem::size_of_val(&room[..]);
            // SAFETY: the system writes at most `size` bytes in the room.
            let n = unsafe { libc::read(w.fd.as_raw_fd(), room.as_mut_ptr().cast(), size) };
            let Ok(n) = usize::try_from(n) else { continue };
            // SAFETY: so many bytes were written just now, and `u32` has no wrong values as bytes.
            let bytes = unsafe { std::slice::from_raw_parts(room.as_ptr().cast::<u8>(), n) };
            for (number, mask, name) in events(bytes) {
                if mask & libc::IN_Q_OVERFLOW != 0 {
                    // Some were lost, and one of those can be a new folder. So all of it anew.
                    return heard();
                }
                if mask & libc::IN_IGNORED != 0 {
                    if w.all.remove(&number).is_some_and(|f| f == top) {
                        return true;
                    }
                    continue;
                }
                let new = mask & (libc::IN_CREATE | libc::IN_MOVED_TO) != 0;
                if new
                    && mask & libc::IN_ISDIR != 0
                    && let Some(folder) = w.all.get(&number)
                {
                    let folder = folder.join(std::ffi::OsString::from_vec(name.to_vec()));
                    if !w.add_new(folder) {
                        return heard();
                    }
                }
            }
            last = Instant::now();
            if !heard() {
                return false;
            }
        }
    }

    /// Of each: the number of the watch, what happened, and the name in that folder.
    pub fn events(mut bytes: &[u8]) -> Vec<(i32, u32, &[u8])> {
        const HEAD: usize = std::mem::size_of::<libc::inotify_event>();
        let mut all = vec![];
        while bytes.len() >= HEAD {
            let number = |at: usize| u32::from_ne_bytes([0, 1, 2, 3].map(|i| bytes[at + i]));
            let long = number(12) as usize;
            let Some(name) = bytes.get(HEAD..HEAD + long) else {
                break;
            };
            let end = name.iter().position(|b| *b == 0).unwrap_or(name.len());
            all.push((number(0) as i32, number(4), &name[..end]));
            bytes = &bytes[HEAD + long..];
        }
        all
    }
}

#[cfg(target_os = "macos")]
mod sys {
    use super::{AGAIN, TURN};
    use std::ffi::{CStr, CString, c_char, c_void};
    use std::os::unix::ffi::OsStrExt;
    use std::path::{Path, PathBuf};
    use std::ptr::{null, null_mut};
    use std::sync::{Condvar, Mutex, PoisonError};
    use std::time::Instant;

    // https://developer.apple.com/documentation/coreservices/file_system_events
    #[repr(C)]
    struct Context {
        version: isize,
        info: *mut c_void,
        retain: *const c_void,
        release: *const c_void,
        describe: *const c_void,
    }
    type Told = extern "C" fn(
        *const c_void,
        *mut c_void,
        usize,
        *const *const c_char,
        *const u32,
        *const u64,
    );
    #[link(name = "CoreServices", kind = "framework")]
    unsafe extern "C" {
        fn FSEventStreamCreate(
            allocator: *const c_void,
            told: Told,
            context: *const Context,
            paths: *const c_void,
            since: u64,
            latency: f64,
            flags: u32,
        ) -> *mut c_void;
        fn FSEventStreamSetDispatchQueue(stream: *mut c_void, queue: *mut c_void);
        fn FSEventStreamStart(stream: *mut c_void) -> u8;
        fn FSEventStreamStop(stream: *mut c_void);
        fn FSEventStreamInvalidate(stream: *mut c_void);
        fn FSEventStreamRelease(stream: *mut c_void);
    }
    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        static kCFTypeArrayCallBacks: c_void;
        fn CFStringCreateWithCString(a: *const c_void, t: *const c_char, e: u32) -> *const c_void;
        fn CFArrayCreate(
            a: *const c_void,
            all: *const *const c_void,
            n: isize,
            how: *const c_void,
        ) -> *const c_void;
        fn CFRelease(it: *const c_void);
    }
    unsafe extern "C" {
        fn dispatch_queue_create(name: *const c_char, how: *const c_void) -> *mut c_void;
        fn dispatch_sync_f(queue: *mut c_void, with: *mut c_void, work: extern "C" fn(*mut c_void));
        fn dispatch_release(it: *mut c_void);
    }
    const UTF8: u32 = 0x0800_0100;
    const FROM_NOW: u64 = u64::MAX;
    /// The first change is told at once, and only those that follow it wait for each other.
    const NO_DEFER: u32 = 2;
    const LATENCY: f64 = 0.3;

    #[derive(Default)]
    struct Moved(Mutex<bool>, Condvar);

    extern "C" fn told(
        _: *const c_void,
        info: *mut c_void,
        n: usize,
        paths: *const *const c_char,
        _: *const u32,
        _: *const u64,
    ) {
        // SAFETY: `info` is the `Moved` of `hear`, which goes only after the last call of this. There are `n` paths, each
        // with a zero at its end.
        let (moved, counts) = unsafe {
            let own = |i: usize| super::is_gits(CStr::from_ptr(*paths.add(i)).to_bytes());
            (&*info.cast::<Moved>(), (0..n).any(|i| !own(i)))
        };
        if counts {
            *moved.0.lock().unwrap_or_else(PoisonError::into_inner) = true;
            moved.1.notify_one();
        }
    }

    extern "C" fn nothing(_: *mut c_void) {}

    /// Dropping it ends it, and then `told` isn't called anymore.
    struct Stream {
        stream: *mut c_void,
        queue: *mut c_void,
        moved: Box<Moved>,
    }

    impl Stream {
        fn new(top: &Path) -> Option<Self> {
            let name = CString::new(top.as_os_str().as_bytes()).ok()?;
            let moved = Box::<Moved>::default();
            // SAFETY: everything lives through the call that reads it, and what is made here is given back once. The box
            // doesn't move, so its address stays right for as long as the stream is there.
            unsafe {
                let name = CFStringCreateWithCString(null(), name.as_ptr(), UTF8);
                if name.is_null() {
                    return None;
                }
                let paths = CFArrayCreate(null(), &name, 1, &raw const kCFTypeArrayCallBacks);
                CFRelease(name);
                if paths.is_null() {
                    return None;
                }
                let context = Context {
                    version: 0,
                    info: (&raw const *moved).cast_mut().cast(),
                    retain: null(),
                    release: null(),
                    describe: null(),
                };
                let stream =
                    FSEventStreamCreate(null(), told, &context, paths, FROM_NOW, LATENCY, NO_DEFER);
                CFRelease(paths);
                if stream.is_null() {
                    return None;
                }
                let queue = dispatch_queue_create(c"savrion.watch".as_ptr(), null());
                FSEventStreamSetDispatchQueue(stream, queue);
                let started = FSEventStreamStart(stream) != 0;
                let new = Self {
                    stream,
                    queue,
                    moved,
                };
                started.then_some(new)
            }
        }
    }

    impl Drop for Stream {
        fn drop(&mut self) {
            // SAFETY: made in `new` and given back once, here. The empty work waits for a call that still goes on.
            unsafe {
                FSEventStreamStop(self.stream);
                FSEventStreamInvalidate(self.stream);
                dispatch_sync_f(self.queue, null_mut(), nothing);
                FSEventStreamRelease(self.stream);
                dispatch_release(self.queue);
            }
        }
    }

    /// True: it can't go on like this. False: nobody needs it anymore.
    pub fn hear(
        top: &Path,
        _: &impl Fn() -> Vec<PathBuf>,
        on: &impl Fn() -> bool,
        heard: &impl Fn() -> bool,
    ) -> bool {
        let Some(s) = Stream::new(top) else {
            return true;
        };
        // What changed before it was watched.
        if !heard() {
            return false;
        }
        let mut last = Instant::now();
        loop {
            let moved = s.moved.0.lock().unwrap_or_else(PoisonError::into_inner);
            let wait = s.moved.1.wait_timeout_while(moved, TURN, |m| !*m);
            let moved = std::mem::take(&mut *wait.unwrap_or_else(PoisonError::into_inner).0);
            if !on() {
                return false;
            }
            if !top.is_dir() {
                return true;
            }
            if moved || last.elapsed() > AGAIN {
                last = Instant::now();
                if !heard() {
                    return false;
                }
            }
        }
    }
}

/// Git writes there all the time, also when we only ask it something.
#[cfg(any(test, target_os = "macos"))]
fn is_gits(path: &[u8]) -> bool {
    path.split(|b| *b == b'/').any(|p| p == b".git")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
    use std::time::Instant;

    #[test]
    fn a_change_is_heard_within_a_second() {
        let dir = tempfile::tempdir().unwrap();
        let top = dir.path().canonicalize().unwrap();
        std::fs::create_dir_all(top.join("src/deep")).unwrap();
        std::fs::create_dir_all(top.join(".git")).unwrap();
        std::fs::write(top.join("src/deep/a.txt"), "1").unwrap();
        let (on, times) = (
            Arc::new(AtomicBool::new(true)),
            Arc::new(AtomicUsize::new(0)),
        );
        let thread = std::thread::spawn({
            let (top, on, times) = (top.clone(), on.clone(), times.clone());
            move || {
                let folders = || vec![top.join("src"), top.join("src/deep")];
                let heard = || {
                    times.fetch_add(1, SeqCst);
                    true
                };
                wait(&top, folders, || on.load(SeqCst), heard);
            }
        });
        // The first says that it watches. macOS can still tell of what was made just before.
        let until = |more: usize, most: Duration| {
            let end = Instant::now() + most;
            while times.load(SeqCst) < more && Instant::now() < end {
                std::thread::sleep(Duration::from_millis(10));
            }
            times.load(SeqCst) >= more
        };
        assert!(until(1, Duration::from_secs(10)));
        let quiet = || std::thread::sleep(Duration::from_millis(1500));
        let steps: [(&str, &dyn Fn()); 6] = [
            ("change", &|| {
                std::fs::write(top.join("src/deep/a.txt"), "22").unwrap()
            }),
            ("new", &|| {
                std::fs::write(top.join("src/b.txt"), "1").unwrap()
            }),
            ("rename", &|| {
                std::fs::rename(top.join("src/b.txt"), top.join("src/c.txt")).unwrap()
            }),
            ("delete", &|| {
                std::fs::remove_file(top.join("src/c.txt")).unwrap()
            }),
            ("new folder", &|| {
                std::fs::create_dir_all(top.join("made/in")).unwrap()
            }),
            ("in the new folder", &|| {
                std::fs::write(top.join("made/in/x"), "1").unwrap()
            }),
        ];
        for (what, step) in steps {
            quiet();
            let before = times.load(SeqCst);
            step();
            assert!(until(before + 1, Duration::from_secs(1)), "{what}");
        }
        quiet();
        let before = times.load(SeqCst);
        std::fs::write(top.join(".git/index"), "1").unwrap();
        quiet();
        assert_eq!(times.load(SeqCst), before, "what Git writes doesn't count");
        on.store(false, SeqCst);
        thread.join().unwrap();
    }

    #[test]
    fn only_a_whole_name_is_gits() {
        assert!(is_gits(b"/p/.git/index") && is_gits(b"/p/.git/"));
        assert!(!is_gits(b"/p/.gitignore") && !is_gits(b"/p/a.git/x"));
    }
}
