//! The other Git programs on this computer: to end one of ours as Ctrl+C does, and to know if someone else is busy in a
//! repository.

use crate::sys;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::Duration;

/// A running `git`.
struct Seen {
    pid: u32,
    /// Of what started it, and of what started that.
    above: Vec<u32>,
    /// What it was started with, without the program. None: nobody can say.
    args: Option<Vec<String>>,
    /// Where it stands. None: nobody can say.
    cwd: Option<PathBuf>,
}

static HELPER: OnceLock<(PathBuf, Vec<String>)> = OnceLock::new();

/// How Git is asked to end by itself on Windows: this program, with the number of the process behind `args`, has to call
/// `ask_to_end`. It has to be another program, because it takes over the console of that Git for a moment.
pub fn end_gently_with(exe: PathBuf, args: Vec<String>) {
    hear_ctrl_c();
    let _ = HELPER.set((exe, args));
}

/// Ctrl+C for this process and what it started. Git then takes its locks away itself. False: that can't be done.
pub(crate) fn gently(pid: u32) -> bool {
    gently_with(HELPER.get(), pid)
}

pub(crate) fn gently_with(helper: Option<&(PathBuf, Vec<String>)>, pid: u32) -> bool {
    let mut c = match helper {
        _ if cfg!(not(windows)) => {
            let mut c = sys::command(Path::new("/bin/kill"));
            c.arg("-TERM");
            c
        }
        Some((exe, args)) => {
            let mut c = sys::command(exe);
            c.args(args);
            c
        }
        None => return false,
    };
    c.arg(pid.to_string()).output().is_ok_and(|o| o.status.success())
}

pub(crate) use here::{Tree, hear_ctrl_c};

/// Our own: the folder where each works, and whether it can write.
static OURS: Mutex<Vec<(u32, PathBuf, bool)>> = Mutex::new(Vec::new());

pub(crate) struct Ours(u32);

impl Ours {
    pub fn new(pid: u32, dir: PathBuf, writes: bool) -> Ours {
        OURS.lock().unwrap_or_else(PoisonError::into_inner).push((pid, dir, writes));
        Ours(pid)
    }
}

impl Drop for Ours {
    fn drop(&mut self) {
        OURS.lock().unwrap_or_else(PoisonError::into_inner).retain(|o| o.0 != self.0);
    }
}

/// If any Git, of ours or of someone else, can be writing in a repository for which `is` says yes. In doubt: yes.
pub(crate) fn busy(is: impl Fn(&Path) -> bool) -> bool {
    let mut doubt: Option<Vec<u32>> = None;
    for _ in 0..15 {
        let ours = OURS.lock().unwrap_or_else(PoisonError::into_inner).clone();
        let Some(all) = here::all() else { return true };
        let mut unknown = vec![];
        for g in &all {
            let yes = match ours.iter().find(|o| o.0 == g.pid || g.above.contains(&o.0)) {
                Some(o) => o.2 && is(&o.1),
                None => match (&g.args, &g.cwd) {
                    (Some(args), Some(cwd)) => writes(cwd, args, &is),
                    _ => {
                        unknown.push(g.pid);
                        false
                    }
                },
            };
            if yes {
                return true;
            }
        }
        // One that just starts or ends says nothing for a moment. Those that came later don't matter for this one.
        unknown.retain(|p| doubt.as_ref().is_none_or(|d| d.contains(p)));
        if unknown.is_empty() {
            return false;
        }
        doubt = Some(unknown);
        std::thread::sleep(Duration::from_millis(20));
    }
    true
}

/// A Git of someone else.
fn writes(cwd: &Path, args: &[String], is: impl Fn(&Path) -> bool) -> bool {
    let (dir, word) = stands(cwd, args);
    // These stay for hours next to an editor, and never have a lock.
    let waits = ["fsmonitor--daemon", "cat-file", "credential", "credential-cache--daemon", "daemon"];
    !word.is_some_and(|w| waits.contains(&w)) && dir.is_none_or(|d| is(&d))
}

/// The folder that this Git works in, and its command. None for the folder: it can be anywhere.
fn stands<'a>(cwd: &Path, args: &'a [String]) -> (Option<PathBuf>, Option<&'a str>) {
    let (mut dir, mut known, mut args) = (cwd.to_path_buf(), true, args.iter());
    while let Some(a) = args.next() {
        match a.as_str() {
            "-C" => dir = args.next().map_or(dir.clone(), |to| dir.join(to)),
            "-c" | "--work-tree" | "--namespace" | "--config-env" => drop(args.next()),
            "--git-dir" => {
                known = false;
                args.next();
            }
            a if a.starts_with("--git-dir=") => known = false,
            a if a.starts_with('-') => {}
            word => return (known.then_some(dir), Some(word)),
        }
    }
    (known.then_some(dir), None)
}

/// What started this one, and what started that.
fn above(pid: u32, up: &std::collections::HashMap<u32, u32>) -> Vec<u32> {
    let mut all = vec![];
    let mut at = pid;
    while let Some(p) = up.get(&at).filter(|p| **p != 0 && all.len() < 64 && !all.contains(*p)) {
        all.push(*p);
        at = *p;
    }
    all
}

#[cfg(windows)]
pub use here::ask_to_end;

#[cfg(windows)]
mod here {
    use super::{Seen, above};
    use std::collections::HashMap;
    use std::ffi::OsString;
    use std::mem::{size_of, zeroed};
    use std::os::windows::ffi::OsStringExt;
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use std::ptr::null_mut;
    use windows_sys::Wdk::System::Threading::{NtQueryInformationProcess, ProcessBasicInformation};
    use windows_sys::Win32::Foundation::{HANDLE, INVALID_HANDLE_VALUE, WAIT_TIMEOUT};
    use windows_sys::Win32::System::Console::*;
    use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
    use windows_sys::Win32::System::Diagnostics::ToolHelp::*;
    use windows_sys::Win32::System::Threading::*;

    /// Programs we start can hear Ctrl+C, also when we were started by one that can't.
    pub fn hear_ctrl_c() {
        // SAFETY: only sets a mark of this process.
        unsafe { SetConsoleCtrlHandler(None, 0) };
    }

    /// Sends Ctrl+C to this process and what it started. Only for a program that does nothing else: it lets go of its own
    /// console. False: that process has no console, or it's gone.
    pub fn ask_to_end(pid: u32) -> bool {
        // SAFETY: these only take numbers. The mark makes that we don't end ourselves.
        unsafe {
            FreeConsole();
            if AttachConsole(pid) == 0 {
                return false;
            }
            SetConsoleCtrlHandler(None, 1);
            GenerateConsoleCtrlEvent(CTRL_C_EVENT, 0) != 0
        }
    }

    /// A process and all that it started, held so that no other gets their numbers. The first can end before the rest.
    pub struct Tree(Vec<OwnedHandle>);

    impl Tree {
        pub fn of(pid: u32) -> Tree {
            let up = list().map(|l| l.0).unwrap_or_default();
            let all = up.keys().copied().filter(|p| *p == pid || above(*p, &up).contains(&pid));
            // SAFETY: only takes numbers. What it gives is ours.
            let open = |p| unsafe {
                let h = OpenProcess(PROCESS_TERMINATE | PROCESS_SYNCHRONIZE, 0, p);
                (!h.is_null()).then(|| OwnedHandle::from_raw_handle(h))
            };
            Tree(all.filter_map(open).collect())
        }

        pub fn runs(&self) -> bool {
            // SAFETY: the handles are open as long as this is there.
            self.0.iter().any(|h| unsafe { WaitForSingleObject(h.as_raw_handle(), 0) } == WAIT_TIMEOUT)
        }

        pub fn end(&self) {
            for h in &self.0 {
                // SAFETY: as above. One that has ended already only gives an error.
                unsafe { TerminateProcess(h.as_raw_handle(), 1) };
            }
        }
    }

    /// What started each process, and which are a Git. None: Windows doesn't say.
    fn list() -> Option<(HashMap<u32, u32>, Vec<u32>)> {
        let (mut up, mut gits) = (HashMap::new(), vec![]);
        // SAFETY: the list is ours until it's dropped, and each entry says its own size, as Windows asks.
        unsafe {
            let list = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if list == INVALID_HANDLE_VALUE {
                return None;
            }
            let list = OwnedHandle::from_raw_handle(list);
            let mut e: PROCESSENTRY32W = zeroed();
            e.dwSize = size_of::<PROCESSENTRY32W>() as u32;
            let mut more = Process32FirstW(list.as_raw_handle(), &mut e);
            if more == 0 {
                return None;
            }
            while more != 0 {
                up.insert(e.th32ProcessID, e.th32ParentProcessID);
                let name: Vec<u16> = e.szExeFile.iter().copied().take_while(|c| *c != 0).collect();
                if String::from_utf16_lossy(&name).eq_ignore_ascii_case("git.exe") {
                    gits.push(e.th32ProcessID);
                }
                more = Process32NextW(list.as_raw_handle(), &mut e);
            }
        }
        Some((up, gits))
    }

    pub fn all() -> Option<Vec<Seen>> {
        let (up, gits) = list()?;
        let seen = |pid: u32| {
            let (cwd, line) = told(pid).unzip();
            Seen { pid, above: above(pid, &up), args: line.map(|l: String| split(&l)), cwd }
        };
        Some(gits.into_iter().map(seen).collect())
    }

    /// Where a process stands and how it was started, from its own memory. Only Windows on 64 bits.
    fn told(pid: u32) -> Option<(std::path::PathBuf, String)> {
        if size_of::<usize>() != 8 {
            return None;
        }
        // SAFETY: only reads, and every read gives its size. What isn't there makes it fail.
        unsafe {
            let p = OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_VM_READ, 0, pid);
            if p.is_null() {
                return None;
            }
            let p = OwnedHandle::from_raw_handle(p);
            let mut info: PROCESS_BASIC_INFORMATION = zeroed();
            let size = size_of::<PROCESS_BASIC_INFORMATION>() as u32;
            let to = (&raw mut info).cast();
            if NtQueryInformationProcess(p.as_raw_handle(), ProcessBasicInformation, to, size, null_mut()) < 0 {
                return None;
            }
            let params = number(p.as_raw_handle(), info.PebBaseAddress as usize + 0x20)?;
            let cwd = text(p.as_raw_handle(), params + 0x38)?;
            let line = text(p.as_raw_handle(), params + 0x70)?;
            Some((OsString::from_wide(&cwd).into(), String::from_utf16_lossy(&line)))
        }
    }

    fn number(p: HANDLE, at: usize) -> Option<usize> {
        let mut n = 0usize;
        // SAFETY: there is room for exactly this many bytes.
        let ok = unsafe { ReadProcessMemory(p, at as _, (&raw mut n).cast(), size_of::<usize>(), null_mut()) };
        (ok != 0).then_some(n)
    }

    /// A `UNICODE_STRING`: its length in bytes, and where it is.
    fn text(p: HANDLE, at: usize) -> Option<Vec<u16>> {
        let (bytes, from) = (number(p, at)? & 0xFFFF, number(p, at + 8)?);
        let mut all = vec![0u16; bytes / 2];
        // SAFETY: there is room for exactly this many bytes.
        let ok = unsafe { ReadProcessMemory(p, from as _, all.as_mut_ptr().cast(), all.len() * 2, null_mut()) };
        (ok != 0 && !all.is_empty()).then_some(all)
    }

    /// A command line in its parts, without the program. Enough for the first words of a `git`.
    pub fn split(line: &str) -> Vec<String> {
        let (mut all, mut part, mut quoted, mut any) = (vec![], String::new(), false, false);
        for c in line.chars() {
            match c {
                '"' => (quoted, any) = (!quoted, true),
                ' ' | '\t' if !quoted => {
                    if any {
                        all.push(std::mem::take(&mut part));
                    }
                    any = false;
                }
                c => {
                    part.push(c);
                    any = true;
                }
            }
        }
        if any {
            all.push(part);
        }
        all.drain(..all.len().min(1));
        all
    }
}

#[cfg(not(windows))]
mod here {
    use super::{Seen, above};
    use std::collections::HashMap;
    use std::path::Path;

    pub fn hear_ctrl_c() {}

    /// Here `sys::end_tree` does it.
    pub struct Tree;

    impl Tree {
        pub fn of(_: u32) -> Tree {
            Tree
        }

        pub fn runs(&self) -> bool {
            false
        }

        pub fn end(&self) {}
    }

    /// None: `ps` doesn't say.
    pub fn all() -> Option<Vec<Seen>> {
        let out = crate::sys::command(Path::new("/bin/ps")).args(["-A", "-o", "pid=,ppid=,args="]).output().ok()?;
        let text = String::from_utf8_lossy(&out.stdout).into_owned();
        let (mut up, mut gits) = (HashMap::new(), vec![]);
        for line in text.lines() {
            let mut parts = line.split_whitespace();
            let mut number = || parts.next().and_then(|n| n.parse::<u32>().ok());
            let (Some(pid), Some(from)) = (number(), number()) else { continue };
            up.insert(pid, from);
            if parts.next().is_some_and(|p| p.rsplit('/').next() == Some("git")) {
                gits.push((pid, parts.map(String::from).collect::<Vec<_>>()));
            }
        }
        let seen = |(pid, args): (u32, Vec<String>)| {
            // Linux says it. On a Mac nobody does, and then a Git that isn't ours counts as busy.
            let cwd = std::fs::read_link(format!("/proc/{pid}/cwd")).ok();
            Seen { pid, above: above(pid, &up), args: Some(args), cwd }
        };
        (!up.is_empty()).then(|| gits.into_iter().map(seen).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn where_a_git_works_is_read_from_its_words() {
        let cwd = Path::new("top");
        let all = |line: &str| {
            let args: Vec<String> = line.split(' ').map(Into::into).collect();
            let (dir, word) = stands(cwd, &args);
            (dir, word.map(String::from))
        };
        assert_eq!(all("-c a=b status"), (Some(cwd.into()), Some("status".into())));
        assert_eq!(all("-C in -C deep --no-pager add ."), (Some(cwd.join("in").join("deep")), Some("add".into())));
        assert_eq!(all("--git-dir=x commit -m cat-file"), (None, Some("commit".into())));
    }

    #[cfg(windows)]
    #[test]
    fn a_line_in_parts() {
        let line = r#""C:\Program Files\Git\git.exe" -C "C:\my shop" commit  -m "a b""#;
        assert_eq!(here::split(line), ["-C", r"C:\my shop", "commit", "-m", "a b"]);
    }
}
