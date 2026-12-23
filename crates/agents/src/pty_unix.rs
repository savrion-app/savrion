//! A private controlling terminal. Only the child changes sessions or redirects stdio.

use super::MOST;
use std::ffi::{CStr, OsStr};
use std::fs::{File, OpenOptions};
use std::io::{self, Error, Result};
use std::os::fd::AsRawFd;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::Path;
use std::process::{Child, Command};
use std::sync::{Mutex, MutexGuard, PoisonError};

#[path = "pty_unix_select.rs"]
mod select;
#[cfg(test)]
#[path = "pty_unix_tests.rs"]
mod tests;

struct Terminal<'a> {
    cwd: &'a Path,
    env: &'a [(String, String)],
    size: (u16, u16),
}

impl select::EmbeddedPty<(Pty, Reader, Writer)> for Terminal<'_> {
    fn trusted_executable(&mut self, path: &'static str) -> bool {
        let Ok(resolved) = Path::new(path).canonicalize() else {
            return false;
        };
        // /bin can itself link to /usr/bin, and sh is often a symlink.
        // Restrict both names to protected system directories. No PATH search.
        let protected = |p: &Path| {
            p.metadata()
                .is_ok_and(|m| m.uid() == 0 && m.mode() & 0o022 == 0)
        };
        matches!(resolved.parent(), Some(p) if p == Path::new("/bin") || p == Path::new("/usr/bin"))
            && Path::new(path).ancestors().all(protected)
            && resolved.ancestors().all(protected)
            && resolved
                .metadata()
                .is_ok_and(|m| m.is_file() && m.mode() & 0o111 != 0)
    }

    fn attach(&mut self, shell: select::Shell) -> Result<(Pty, Reader, Writer)> {
        let label = shell.program.rsplit('/').next().unwrap_or(shell.program);
        self.shell(Path::new(shell.program), shell.arguments, label)
    }
}

impl Terminal<'_> {
    fn shell(
        &self,
        program: &Path,
        arguments: &[&str],
        label: &'static str,
    ) -> Result<(Pty, Reader, Writer)> {
        let mut command = crate::job::command_for_session(program);
        command.args(arguments).env("SHELL", program);
        attach(command.as_std_mut(), label, self.cwd, self.env, self.size)
    }

    /// The shell that the user chose for every terminal, such as fish. This computer lists it in `/etc/shells`, which only
    /// its owner can change, so it can also lie outside the folders of the system.
    fn chosen(&self, program: &Path) -> Result<(Pty, Reader, Writer)> {
        const NAMES: [&str; 9] = [
            "zsh", "bash", "fish", "sh", "nu", "ksh", "dash", "csh", "tcsh",
        ];
        let label = NAMES
            .into_iter()
            .find(|n| program.file_name().is_some_and(|f| f == *n));
        let label = label.unwrap_or("shell");
        let arguments: &[&str] = match (cfg!(target_os = "macos"), label) {
            // These take it only alone.
            (true, "csh" | "tcsh") => &["-l"],
            (true, _) => &["-i"],
            _ => &["--norc", "-i"],
        };
        self.shell(program, arguments, label)
    }
}

pub fn open(
    cwd: &Path,
    env: &[(String, String)],
    size: (u16, u16),
    wanted: &str,
) -> Result<(Pty, Reader, Writer)> {
    let host = if cfg!(target_os = "macos") {
        select::Host::Mac
    } else {
        select::Host::Linux
    };
    let login = std::env::var("SHELL").ok();
    let mut terminal = Terminal { cwd, env, size };
    if wanted.is_empty()
        && let Some(chosen) = computer::shell()
    {
        return terminal.chosen(&chosen);
    }
    select::open(host, wanted, login.as_deref(), Some(&mut terminal))
}

/// The terminal program of an agent, with nothing in between.
pub fn start(
    cwd: &Path,
    what: &crate::InTerminal,
    size: (u16, u16),
) -> Result<(Pty, Reader, Writer)> {
    let mut command = crate::job::command_for_session(&what.program);
    command.args(&what.args);
    for name in &what.gone {
        command.env_remove(name);
    }
    attach(command.as_std_mut(), what.name, cwd, &what.env, size)
}

fn checked(value: libc::c_int) -> Result<()> {
    if value < 0 {
        Err(Error::last_os_error())
    } else {
        Ok(())
    }
}

fn pair() -> Result<(File, File)> {
    // Rust opens these with close-on-exec atomically, even while other agents start.
    let mut options = OpenOptions::new();
    options.read(true).write(true).custom_flags(libc::O_NOCTTY);
    let master = options
        .custom_flags(libc::O_NOCTTY | libc::O_NONBLOCK)
        .open("/dev/ptmx")?;
    options.custom_flags(libc::O_NOCTTY);
    let fd = master.as_raw_fd();
    let mut name = [0u8; 256];
    // SAFETY: master stays open, and name has room for the slave path (128 bytes
    // on Darwin). Use a per-call buffer even when two terminals open together.
    unsafe {
        checked(libc::grantpt(fd))?;
        checked(libc::unlockpt(fd))?;
        #[cfg(target_os = "linux")]
        {
            let err = libc::ptsname_r(fd, name.as_mut_ptr().cast(), name.len());
            if err != 0 {
                return Err(Error::from_raw_os_error(err));
            }
        }
        #[cfg(target_os = "macos")]
        checked(libc::ioctl(
            fd,
            libc::TIOCPTYGNAME.into(),
            name.as_mut_ptr(),
        ))?;
    }
    let path = CStr::from_bytes_until_nul(&name)
        .map_err(|_| Error::other("The terminal name is too long."))?;
    let slave = options.open(OsStr::from_bytes(path.to_bytes()))?;
    Ok((master, slave))
}

fn resize(master: &File, cols: u16, rows: u16) -> Result<()> {
    let size = libc::winsize {
        ws_col: cols.clamp(1, MOST),
        ws_row: rows.clamp(1, MOST),
        ws_xpixel: 0,
        ws_ypixel: 0,
    };
    // SAFETY: this ioctl reads one winsize, which lives until the call returns.
    checked(unsafe { libc::ioctl(master.as_raw_fd(), libc::TIOCSWINSZ, &size) })
}

fn attach(
    command: &mut Command,
    shell: &'static str,
    cwd: &Path,
    env: &[(String, String)],
    (cols, rows): (u16, u16),
) -> Result<(Pty, Reader, Writer)> {
    let (master, slave) = pair()?;
    resize(&master, cols, rows)?;
    let (closed, stop) = io::pipe()?;
    let output = Reader {
        master: master.try_clone()?,
        closed: closed.try_clone()?,
        remaining: None,
    };
    let input = Writer {
        master: master.try_clone()?,
        closed,
    };
    command
        .current_dir(cwd)
        .env("TERM", "xterm-256color")
        .envs(env.iter().map(|(key, value)| (key, value)))
        .stdin(slave.try_clone()?)
        .stdout(slave.try_clone()?)
        .stderr(slave);
    // SAFETY: between fork and exec, only make direct system calls. A failure
    // is reported through spawn's error pipe before the program runs.
    unsafe {
        command.pre_exec(|| {
            checked(libc::setsid())?;
            checked(libc::ioctl(libc::STDIN_FILENO, libc::TIOCSCTTY as _, 0))?;
            // A desktop launcher can ignore or mask terminal signals. Restore
            // the usual job-control behaviour only in this new session.
            let mut signals = std::mem::MaybeUninit::<libc::sigset_t>::uninit();
            checked(libc::sigemptyset(signals.as_mut_ptr()))?;
            for signal in [
                libc::SIGINT,
                libc::SIGQUIT,
                libc::SIGHUP,
                libc::SIGTSTP,
                libc::SIGTTIN,
                libc::SIGTTOU,
                libc::SIGWINCH,
                libc::SIGCHLD,
            ] {
                if libc::signal(signal, libc::SIG_DFL) == libc::SIG_ERR {
                    return Err(Error::last_os_error());
                }
                checked(libc::sigaddset(signals.as_mut_ptr(), signal))?;
            }
            checked(libc::sigprocmask(
                libc::SIG_UNBLOCK,
                signals.as_ptr(),
                std::ptr::null_mut(),
            ))?;
            Ok(())
        });
    }
    let child = command.spawn()?;
    let pty = Pty {
        child: Mutex::new(Some(child)),
        master: Mutex::new(Some(master)),
        stop: Mutex::new(Some(stop)),
        shell,
    };
    Ok((pty, output, input))
}

pub struct Pty {
    child: Mutex<Option<Child>>,
    master: Mutex<Option<File>>,
    stop: Mutex<Option<io::PipeWriter>>,
    pub shell: &'static str,
}

pub struct Reader {
    master: File,
    closed: io::PipeReader,
    remaining: Option<usize>,
}

pub struct Writer {
    master: File,
    closed: io::PipeReader,
}

/// Poll a nonblocking master and a close-only pipe together. A descendant can
/// keep the slave open after the shell exits. Both threads must still wake up.
fn ready(master: &File, closed: &io::PipeReader, events: i16) -> Result<bool> {
    let mut descriptors = [
        libc::pollfd {
            fd: master.as_raw_fd(),
            events,
            revents: 0,
        },
        libc::pollfd {
            fd: closed.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        },
    ];
    loop {
        // SAFETY: both descriptors and both pollfd slots live through this call.
        let count = unsafe { libc::poll(descriptors.as_mut_ptr(), 2, -1) };
        match checked(count) {
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
            Ok(()) => return Ok(descriptors[1].revents == 0),
        }
    }
}

impl io::Read for Reader {
    fn read(&mut self, bytes: &mut [u8]) -> Result<usize> {
        if bytes.is_empty() {
            return Ok(0);
        }
        loop {
            if self.remaining.is_none() && !ready(&self.master, &self.closed, libc::POLLIN)? {
                // Drain only the bytes already queued at shutdown. A writer
                // that ignores hangup cannot keep the reader alive indefinitely.
                let mut queued: libc::c_int = 0;
                // SAFETY: FIONREAD writes one int. A closed PTY may return EIO.
                let result = unsafe {
                    libc::ioctl(self.master.as_raw_fd(), libc::FIONREAD as _, &mut queued)
                };
                self.remaining = Some(if result < 0 {
                    bytes.len()
                } else {
                    queued.max(0) as usize
                });
            }
            let limit = self.remaining.unwrap_or(bytes.len()).min(bytes.len());
            if limit == 0 {
                return Ok(0);
            }
            match io::Read::read(&mut self.master, &mut bytes[..limit]) {
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) if e.kind() == io::ErrorKind::WouldBlock && self.remaining.is_none() => {
                    continue;
                }
                Err(e)
                    if e.kind() == io::ErrorKind::WouldBlock
                        || e.raw_os_error() == Some(libc::EIO) =>
                {
                    return Ok(0);
                }
                Ok(n) => {
                    if let Some(left) = &mut self.remaining {
                        *left -= n;
                    }
                    return Ok(n);
                }
                Err(e) => return Err(e),
            }
        }
    }
}

impl io::Write for Writer {
    fn write(&mut self, bytes: &[u8]) -> Result<usize> {
        if bytes.is_empty() {
            return Ok(0);
        }
        while ready(&self.master, &self.closed, libc::POLLOUT)? {
            match io::Write::write(&mut self.master, bytes) {
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => continue,
                result => return result,
            }
        }
        Err(io::ErrorKind::BrokenPipe.into())
    }

    fn flush(&mut self) -> Result<()> {
        Ok(())
    }
}

// Keep the session leader's PID reserved until the last group signal. Blocking
// without the lock lets another thread stop a program waiting for user input.
fn observe(id: u32, flags: i32) -> Result<()> {
    let mut info = std::mem::MaybeUninit::<libc::siginfo_t>::uninit();
    loop {
        // SAFETY: waitid only writes to info. WNOWAIT leaves reaping to Child.
        let result = unsafe {
            libc::waitid(
                libc::P_PID,
                id as _,
                info.as_mut_ptr(),
                libc::WEXITED | libc::WNOWAIT | flags,
            )
        };
        match checked(result) {
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            other => return other,
        }
    }
}

// Only closing or dropping a PTY targets its foreground job. Grab its kernel
// handle while the shell still owns the terminal and cannot be reaped.
#[cfg(target_os = "linux")]
fn foreground_handle(master: &File, shell: libc::pid_t) -> Option<File> {
    use std::os::fd::FromRawFd;

    let fd = master.as_raw_fd();
    // SAFETY: master stays open, and these queries take only integer arguments.
    let group = unsafe { libc::tcgetpgrp(fd) };
    if group <= 1 || group == shell {
        return None;
    }
    // SAFETY: pidfd_open takes a PID and zero flags, returning a fresh descriptor.
    let raw = unsafe { libc::syscall(libc::SYS_pidfd_open, group, 0u32) };
    if raw < 0 {
        return None;
    }
    // SAFETY: take unique ownership immediately, including on validation failure.
    let handle = unsafe { File::from_raw_fd(raw as libc::c_int) };
    // SAFETY: check the terminal and group again after opening the handle. A
    // different session, a lost terminal or an exited leader gets no signal.
    let ours = unsafe {
        libc::tcgetsid(fd) == shell
            && libc::getsid(group) == shell
            && libc::getpgid(group) == group
            && libc::tcgetpgrp(fd) == group
    };
    ours.then_some(handle)
}

#[cfg(target_os = "linux")]
fn signal_foreground(mut send: impl FnMut(libc::c_uint) -> Result<()>) {
    // Older kernels reject the group flag. Retry only on that same handle.
    let result = send(libc::PIDFD_SIGNAL_PROCESS_GROUP);
    if matches!(result, Err(e) if e.raw_os_error() == Some(libc::EINVAL)) {
        let _ = send(0);
    }
}

#[cfg(target_os = "linux")]
fn stop_foreground(handle: File) {
    signal_foreground(|flags| {
        // SAFETY: the live descriptor pins the verified leader. The signal has
        // no payload and the kernel returns either zero or -1.
        let result = unsafe {
            libc::syscall(
                libc::SYS_pidfd_send_signal,
                handle.as_raw_fd(),
                libc::SIGKILL,
                std::ptr::null::<libc::siginfo_t>(),
                flags,
            )
        };
        checked(result as libc::c_int)
    });
}

fn stop_group(child: &Child, _terminal: Option<&Pty>) {
    let id = child.id();
    if id > 1 && observe(id, libc::WNOHANG).is_ok() {
        #[cfg(target_os = "linux")]
        let job = _terminal.and_then(|pty| {
            let master = pty.master();
            foreground_handle(master.as_ref()?, id as libc::pid_t)
        });
        // SAFETY: successful setsid made this child the group leader. The owner
        // holds the reaping lock. Never signal an arbitrary foreground group ID.
        unsafe { libc::killpg(id as libc::pid_t, libc::SIGKILL) };
        #[cfg(target_os = "linux")]
        if let Some(handle) = job {
            stop_foreground(handle);
        }
    }
}

impl Pty {
    fn child(&self) -> MutexGuard<'_, Option<Child>> {
        self.child.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn master(&self) -> MutexGuard<'_, Option<File>> {
        self.master.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn resize(&self, cols: u16, rows: u16) {
        if let Some(master) = self.master().as_ref() {
            let _ = resize(master, cols, rows);
        }
    }

    pub fn end(&self) {
        self.stop_io();
        if let Some(child) = self.child().as_ref() {
            stop_group(child, Some(self));
        }
    }

    /// The engine checks whether the shell has a foreground job. Other job
    /// groups can outlive a session if they ignore the kernel's hangup signal.
    pub fn programs(&self) -> Vec<u32> {
        let lock = self.child();
        let Some(child) = lock.as_ref() else {
            return vec![];
        };
        let mut ids = vec![child.id()];
        if let Some(master) = self.master().as_ref() {
            // SAFETY: the lock keeps this terminal open throughout the query.
            let foreground = unsafe { libc::tcgetpgrp(master.as_raw_fd()) };
            if foreground > 1 && foreground as u32 != child.id() {
                ids.push(foreground as u32);
            }
        }
        ids
    }

    pub fn wait(&self) -> Option<i32> {
        let id = self.child().as_ref()?.id();
        observe(id, 0).ok()?;
        let mut guard = self.child();
        let mut child = guard.take()?;
        stop_group(&child, None);
        self.stop_io();
        let status = child.wait().ok()?;
        status.code().or_else(|| status.signal().map(|s| 128 + s))
    }

    /// The user closes this terminal, and the program may still save what it has. The signal goes out by itself: the kernel
    /// only sends it when nobody has the terminal open anymore, and whoever types in it still has.
    pub fn leave(&self) {
        if let Some(child) = self.child().as_ref() {
            let id = child.id();
            if id > 1 && observe(id, libc::WNOHANG).is_ok() {
                // SAFETY: as in `stop_group`: our own child, which leads this group and isn't reaped while we hold the lock.
                unsafe { libc::killpg(id as libc::pid_t, libc::SIGHUP) };
            }
        }
    }

    pub fn hang_up(&self) {
        self.stop_io();
        self.master().take();
    }

    fn stop_io(&self) {
        self.stop
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
    }
}

impl Drop for Pty {
    fn drop(&mut self) {
        self.stop_io();
        if let Some(mut child) = self.child().take() {
            stop_group(&child, Some(self));
            // Normally the existing waiter has already reaped the leader. If
            // setup stopped before that thread started, don't make the caller
            // wait for a task stuck in an uninterruptible kernel operation.
            if matches!(child.try_wait(), Ok(None)) {
                let _ = std::thread::Builder::new()
                    .name("terminal reaper".into())
                    .spawn(move || {
                        let _ = child.wait();
                    });
            }
        }
    }
}
