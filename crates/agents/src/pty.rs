//! The user's own shell on an embedded terminal. Windows uses ConPTY and a job.
//! Linux and macOS use a separate session with its own controlling terminal.

#[cfg(windows)]
use std::path::PathBuf;
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
use {
    crate::InTerminal,
    std::{fs::File, path::Path},
};

/// The most columns and rows of a terminal.
pub const MOST: u16 = 2000;

/// The user's shell: `wanted` ("cmd" or "powershell") if it says so, else PowerShell 7, else Windows PowerShell, else
/// cmd. Its program, the name the window shows, and what comes behind it. Only from folders given in full, never from the
/// current one. "powershell-plain" is for tests: without the user's profile, and nothing goes in the user's history.
#[cfg(windows)]
pub fn shell(wanted: &str) -> (PathBuf, &'static str, &'static str) {
    let system =
        PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into()));
    let cmd = (system.join(r"System32\cmd.exe"), "Command Prompt", "");
    let windows_ps = system.join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
    // The shell gets our PATH, with what was installed while we ran.
    computer::refresh();
    if wanted.eq_ignore_ascii_case("cmd") {
        return cmd;
    }
    let usual = computer::var("ProgramFiles").map(|p| p.join(r"PowerShell\7"));
    let seven = computer::find("pwsh.exe", usual);
    let more = match wanted {
        "powershell-plain" => {
            " -NoLogo -NoProfile -NoExit -Command \"Remove-Module PSReadLine -ErrorAction Ignore\""
        }
        _ => " -NoLogo",
    };
    match seven.or_else(|| windows_ps.is_file().then_some(windows_ps)) {
        Some(ps) => (ps, "PowerShell", more),
        _ => cmd,
    }
}

#[cfg(windows)]
pub use windows::{Pty, open, start};

#[cfg(windows)]
mod windows {
    use super::*;
    use crate::job::Job;
    use std::io::{Error, Result};
    use std::mem::{size_of, zeroed};
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use std::ptr::{null, null_mut};
    use std::sync::{Mutex, PoisonError};
    use windows_sys::Win32::Foundation::{HANDLE, WAIT_OBJECT_0};
    use windows_sys::Win32::System::Console::*;
    use windows_sys::Win32::System::Pipes::CreatePipe;
    use windows_sys::Win32::System::Threading::*;

    /// A running shell on its own pseudo console.
    pub struct Pty {
        /// None once it's closed. Windows must never get it again after that.
        console: Mutex<Option<HPCON>>,
        process: OwnedHandle,
        job: Job,
        pub shell: &'static str,
    }

    // SAFETY: the handles may be used from any thread.
    unsafe impl Send for Pty {}
    unsafe impl Sync for Pty {}

    /// The console keeps every cell in memory, so a size that no screen has is made smaller.
    fn size(cols: u16, rows: u16) -> COORD {
        COORD {
            X: cols.clamp(1, MOST) as i16,
            Y: rows.clamp(1, MOST) as i16,
        }
    }

    fn wide(s: &std::ffi::OsStr) -> Vec<u16> {
        s.encode_wide().chain([0]).collect()
    }

    fn owned(h: HANDLE) -> OwnedHandle {
        // SAFETY: a handle that we just made and nobody else closes.
        unsafe { OwnedHandle::from_raw_handle(h) }
    }

    /// Starts the shell in `cwd` with the environment of this process and `env` on top. Gives the shell, what it
    /// writes, and where to write what the user types.
    pub fn open(
        cwd: &Path,
        env: &[(String, String)],
        (cols, rows): (u16, u16),
        wanted: &str,
    ) -> Result<(Pty, File, File)> {
        let (program, name, more) = shell(wanted);
        launch(cwd, (env, &[]), (cols, rows), &program, name, more)
    }

    /// The same for the terminal program of an agent, with nothing in between.
    pub fn start(cwd: &Path, what: &InTerminal, size: (u16, u16)) -> Result<(Pty, File, File)> {
        let args: String = what
            .args
            .iter()
            .map(|a| format!(" {}", quoted(&a.to_string_lossy())))
            .collect();
        launch(
            cwd,
            (&what.env, &what.gone),
            size,
            &what.program,
            what.name,
            &args,
        )
    }

    /// One argument, as programs on Windows read it: a `\` only means something before a quote.
    pub(super) fn quoted(arg: &str) -> String {
        let plain = |c: char| c.is_ascii_alphanumeric() || "-_.:/\\=".contains(c);
        if !arg.is_empty() && arg.chars().all(plain) {
            return arg.into();
        }
        let (mut out, mut slashes) = (String::from("\""), 0);
        for c in arg.chars() {
            match c {
                '\\' => slashes += 1,
                '"' => {
                    out.push_str(&"\\".repeat(slashes + 1));
                    slashes = 0;
                }
                _ => slashes = 0,
            }
            out.push(c);
        }
        out + &"\\".repeat(slashes) + "\""
    }

    fn launch(
        cwd: &Path,
        (env, gone): (&[(String, String)], &[String]),
        (cols, rows): (u16, u16),
        program: &Path,
        name: &'static str,
        more: &str,
    ) -> Result<(Pty, File, File)> {
        // SAFETY: plain calls with values that live long enough. Every handle ends up owned, or is closed here.
        unsafe {
            let (mut in_read, mut in_write, mut out_read, mut out_write) =
                (null_mut(), null_mut(), null_mut(), null_mut());
            if CreatePipe(&mut in_read, &mut in_write, null(), 0) == 0 {
                return Err(Error::last_os_error());
            }
            let (in_read, in_write) = (owned(in_read), owned(in_write));
            if CreatePipe(&mut out_read, &mut out_write, null(), 0) == 0 {
                return Err(Error::last_os_error());
            }
            let (out_read, out_write) = (owned(out_read), owned(out_write));
            let mut console: HPCON = 0;
            let made = CreatePseudoConsole(
                size(cols, rows),
                in_read.as_raw_handle(),
                out_write.as_raw_handle(),
                0,
                &mut console,
            );
            if made < 0 {
                return Err(Error::from_raw_os_error(made));
            }
            // From here the console closes when this ends early.
            struct Console(HPCON);
            impl Drop for Console {
                fn drop(&mut self) {
                    // SAFETY: ours, closed once.
                    unsafe { ClosePseudoConsole(self.0) }
                }
            }
            let guard = Console(console);
            let mut bytes = 0usize;
            InitializeProcThreadAttributeList(null_mut(), 1, 0, &mut bytes);
            let mut list = vec![0u8; bytes];
            let attributes = list.as_mut_ptr().cast();
            if InitializeProcThreadAttributeList(attributes, 1, 0, &mut bytes) == 0 {
                return Err(Error::last_os_error());
            }
            let set = UpdateProcThreadAttribute(
                attributes,
                0,
                PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE as usize,
                console as *const _,
                size_of::<HPCON>(),
                null_mut(),
                null(),
            );
            let mut info: STARTUPINFOEXW = zeroed();
            info.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
            // Not the handles of this process: the shell has only the pseudo console.
            info.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
            info.lpAttributeList = attributes;
            let mut all: Vec<(std::ffi::OsString, std::ffi::OsString)> = std::env::vars_os()
                .filter(|(k, _)| !env.iter().any(|(n, _)| k.eq_ignore_ascii_case(n)))
                .filter(|(k, _)| !gone.iter().any(|n| k.eq_ignore_ascii_case(n)))
                .collect();
            all.extend(env.iter().map(|(k, v)| (k.into(), v.into())));
            let mut block: Vec<u16> = vec![];
            for (k, v) in &all {
                block.extend(k.encode_wide());
                block.push(b'=' as u16);
                block.extend(v.encode_wide());
                block.push(0);
            }
            block.push(0);
            let app = wide(program.as_os_str());
            let mut line = wide(format!("\"{}\"{more}", program.display()).as_ref());
            let dir = wide(cwd.as_os_str());
            let mut started: PROCESS_INFORMATION = zeroed();
            let flags =
                EXTENDED_STARTUPINFO_PRESENT | CREATE_UNICODE_ENVIRONMENT | CREATE_SUSPENDED;
            // A program inherits it when Ctrl+C is off for the one that starts it, as for one started in the background.
            SetConsoleCtrlHandler(None, 0);
            let ok = set != 0
                && CreateProcessW(
                    app.as_ptr(),
                    line.as_mut_ptr(),
                    null(),
                    null(),
                    0,
                    flags,
                    block.as_ptr().cast(),
                    dir.as_ptr(),
                    &info.StartupInfo,
                    &mut started,
                ) != 0;
            let fail = (!ok).then(Error::last_os_error);
            DeleteProcThreadAttributeList(attributes);
            drop(list);
            if let Some(e) = fail {
                return Err(e);
            }
            let (process, thread) = (owned(started.hProcess), owned(started.hThread));
            // In the job before it can start anything, so Stop and close end all of it.
            let job = match Job::of(process.as_raw_handle()).map(|j| j.runs_for(cwd)) {
                Ok(job) => job,
                Err(e) => {
                    TerminateProcess(process.as_raw_handle(), 1);
                    return Err(e);
                }
            };
            ResumeThread(thread.as_raw_handle());
            // The console has its own copies of these.
            drop((in_read, out_write));
            std::mem::forget(guard);
            let pty = Pty {
                console: Mutex::new(Some(console)),
                process,
                job,
                shell: name,
            };
            Ok((pty, File::from(out_read), File::from(in_write)))
        }
    }

    impl Pty {
        pub fn resize(&self, cols: u16, rows: u16) {
            let console = self.console.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some(console) = *console {
                // SAFETY: our own console, and it stays open while we hold the lock.
                unsafe { ResizePseudoConsole(console, size(cols, rows)) };
            }
        }

        /// Ends the shell and everything it started.
        pub fn end(&self) {
            self.job.end();
        }

        /// The ids of what runs in it.
        pub fn programs(&self) -> Vec<u32> {
            self.job.programs()
        }

        /// Waits until the shell ends, and gives its exit code.
        pub fn wait(&self) -> Option<i32> {
            // SAFETY: our own handle.
            unsafe {
                if WaitForSingleObject(self.process.as_raw_handle(), INFINITE) != WAIT_OBJECT_0 {
                    return None;
                }
                let mut code = 0u32;
                (GetExitCodeProcess(self.process.as_raw_handle(), &mut code) != 0)
                    .then_some(code as i32)
            }
        }
    }

    impl Pty {
        /// Closes the console, so whoever reads its output gets to the end. It may wait until that output is read.
        pub fn hang_up(&self) {
            let console = self
                .console
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .take();
            if let Some(console) = console {
                // SAFETY: ours, closed once.
                unsafe { ClosePseudoConsole(console) };
            }
        }
    }

    impl Pty {
        /// The user closes this terminal, and the program may still save what it has. Windows can wait here until it's gone.
        pub fn leave(&self) {
            self.hang_up();
        }
    }

    impl Drop for Pty {
        fn drop(&mut self) {
            self.job.end();
            self.hang_up();
        }
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[path = "pty_unix.rs"]
mod unix;
#[cfg(any(target_os = "linux", target_os = "macos"))]
pub use unix::{Pty, Reader, Writer, open, start};
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
pub type Reader = File;
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
pub type Writer = File;

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
pub struct Pty {
    pub shell: &'static str,
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
pub fn open(
    _: &Path,
    _: &[(String, String)],
    _: (u16, u16),
    _: &str,
) -> std::io::Result<(Pty, File, File)> {
    Err(std::io::Error::other(
        "The embedded terminal is unavailable on this system.",
    ))
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
pub fn start(cwd: &Path, _: &InTerminal, size: (u16, u16)) -> std::io::Result<(Pty, File, File)> {
    open(cwd, &[], size, "")
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
impl Pty {
    pub fn resize(&self, _: u16, _: u16) {}
    pub fn end(&self) {}
    pub fn programs(&self) -> Vec<u32> {
        vec![]
    }
    pub fn wait(&self) -> Option<i32> {
        None
    }
    pub fn hang_up(&self) {}
    pub fn leave(&self) {}
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    /// Every console or terminal window that can be seen.
    fn windows_seen() -> usize {
        use windows_sys::Win32::UI::WindowsAndMessaging::*;
        unsafe extern "system" fn each(window: *mut std::ffi::c_void, all: isize) -> i32 {
            let mut name = [0u16; 256];
            // SAFETY: `all` is the count below, which lives until EnumWindows returns.
            unsafe {
                let n = GetClassNameW(window, name.as_mut_ptr(), 256) as usize;
                let name = String::from_utf16_lossy(&name[..n]);
                if IsWindowVisible(window) != 0
                    && [
                        "ConsoleWindowClass",
                        "CASCADIA_HOSTING_WINDOW_CLASS",
                        "PseudoConsoleWindow",
                    ]
                    .contains(&&*name)
                {
                    *(all as *mut usize) += 1;
                }
            }
            1
        }
        let mut all = 0usize;
        // SAFETY: the count outlives the call.
        unsafe { EnumWindows(Some(each), &raw mut all as isize) };
        all
    }

    fn until(seen: &Mutex<String>, want: &str) -> bool {
        let began = Instant::now();
        while began.elapsed() < Duration::from_secs(20) {
            if seen.lock().unwrap().contains(want) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        false
    }

    #[test]
    fn arguments_arrive_as_they_are() {
        for (arg, line) in [
            ("--resume", "--resume"),
            (r"C:\a\b", r"C:\a\b"),
            ("C:\\my project\\", "\"C:\\my project\\\\\""),
            ("a=\"b c\"", "\"a=\\\"b c\\\"\""),
            ("\\\"", "\"\\\\\\\"\""),
            ("", "\"\""),
        ] {
            assert_eq!(windows::quoted(arg), line, "{arg}");
        }
    }

    #[test]
    fn a_shell_on_a_pseudo_console_shows_no_window_and_ends_whole() {
        let before = windows_seen();
        let dir = tempfile::tempdir().unwrap();
        let env = [("SAVRION_TEST_WORD".to_string(), "pty-ok".to_string())];
        let (pty, mut out, mut input) = open(dir.path(), &env, (80, 24), "cmd").unwrap();
        assert_eq!(pty.shell, "Command Prompt");
        let seen = Arc::new(Mutex::new(String::new()));
        let heard = seen.clone();
        let reader = std::thread::spawn(move || {
            let mut b = [0u8; 4096];
            while let Ok(n) = out.read(&mut b) {
                if n == 0 {
                    break;
                }
                heard
                    .lock()
                    .unwrap()
                    .push_str(&String::from_utf8_lossy(&b[..n]));
            }
        });
        input.write_all(b"echo %SAVRION_TEST_WORD% & cd\r").unwrap();
        assert!(until(&seen, "pty-ok"), "{}", seen.lock().unwrap());
        let folder = dir
            .path()
            .file_name()
            .unwrap()
            .to_string_lossy()
            .into_owned();
        assert!(until(&seen, &folder), "it runs in the folder");
        pty.resize(120, 40);
        // A program it started ends with it.
        input.write_all(b"ping -n 60 127.0.0.1\r").unwrap();
        assert!(until(&seen, "127.0.0.1"));
        // The screen shows what was typed before the program is there.
        let typed = Instant::now();
        while pty.programs().len() < 2 && typed.elapsed() < Duration::from_secs(10) {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(pty.programs().len() >= 2, "{:?}", pty.programs());
        assert_eq!(windows_seen(), before, "a console window showed");
        let began = Instant::now();
        pty.end();
        assert!(pty.wait().is_some());
        assert!(began.elapsed() < Duration::from_secs(5));
        assert_eq!(pty.programs(), Vec::<u32>::new());
        drop(pty);
        reader.join().unwrap();
        assert_eq!(windows_seen(), before, "a console window showed");
    }

    #[test]
    fn ctrl_c_ends_a_program_and_a_closed_console_takes_no_size() {
        let dir = tempfile::tempdir().unwrap();
        let (pty, mut out, mut input) = open(dir.path(), &[], (u16::MAX, 0), "cmd").unwrap();
        let seen = Arc::new(Mutex::new(String::new()));
        let heard = seen.clone();
        std::thread::spawn(move || {
            let mut b = [0u8; 4096];
            while let Ok(n @ 1..) = out.read(&mut b) {
                heard
                    .lock()
                    .unwrap()
                    .push_str(&String::from_utf8_lossy(&b[..n]));
            }
        });
        pty.resize(80, 24);
        input.write_all(b"ping -t 127.0.0.1\r").unwrap();
        assert!(until(&seen, "TTL="), "{}", seen.lock().unwrap());
        input.write_all(b"\x03").unwrap();
        let began = Instant::now();
        while pty.programs().len() > 1 {
            assert!(
                began.elapsed() < Duration::from_secs(5),
                "Ctrl+C did nothing"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(pty.programs().len(), 1, "the shell itself goes on");
        pty.end();
        pty.hang_up();
        pty.resize(100, 30);
        pty.hang_up();
    }

    #[test]
    fn exit_gives_the_code() {
        let dir = tempfile::tempdir().unwrap();
        let (pty, mut out, mut input) = open(dir.path(), &[], (80, 24), "cmd").unwrap();
        let reader = std::thread::spawn(move || {
            let mut b = [0u8; 4096];
            while matches!(out.read(&mut b), Ok(n) if n > 0) {}
        });
        input.write_all(b"exit 7\r").unwrap();
        assert_eq!(pty.wait(), Some(7));
        drop(pty);
        reader.join().unwrap();
    }
}
