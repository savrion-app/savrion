//! What Windows knows of a program: where it listens, if it has a window, and how it was started.

use super::{HashMap, Run};
use std::ffi::{OsString, c_void};
use std::mem::{size_of, zeroed};
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;
use std::ptr::null_mut;
use windows_sys::Wdk::System::Threading::{NtQueryInformationProcess, ProcessBasicInformation};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::NetworkManagement::IpHelper::*;
use windows_sys::Win32::Networking::WinSock::{AF_INET, AF_INET6};
use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
use windows_sys::Win32::System::Diagnostics::ToolHelp::*;
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// Windows itself, which listens for programs that use http.sys.
pub const SYSTEM: u32 = 4;

pub struct Program {
    pub parent: u32,
    /// 100 ns since 1601. 0: Windows doesn't say.
    pub began: u64,
    pub name: String,
}

struct Open(HANDLE);

impl Open {
    fn of(id: u32, access: u32) -> Option<Open> {
        // SAFETY: a plain call. `Open` closes the handle.
        let p = unsafe { OpenProcess(access, 0, id) };
        (!p.is_null()).then_some(Open(p))
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        // SAFETY: it's ours, and closed once.
        unsafe { CloseHandle(self.0) };
    }
}

pub fn all() -> HashMap<u32, Program> {
    let mut all = HashMap::new();
    // SAFETY: plain calls; `one` says its own size, and `Open` closes the handle.
    unsafe {
        let list = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if list == INVALID_HANDLE_VALUE {
            return all;
        }
        let list = Open(list);
        let mut one = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..zeroed()
        };
        let mut more = Process32FirstW(list.0, &mut one);
        while more != 0 {
            let (id, name) = (one.th32ProcessID, one.szExeFile);
            let end = name.iter().position(|c| *c == 0).unwrap_or(name.len());
            let name = String::from_utf16_lossy(&name[..end]);
            all.insert(
                id,
                Program {
                    parent: one.th32ParentProcessID,
                    began: began(id),
                    name,
                },
            );
            more = Process32NextW(list.0, &mut one);
        }
    }
    all
}

fn began(id: u32) -> u64 {
    let Some(p) = Open::of(id, PROCESS_QUERY_LIMITED_INFORMATION) else {
        return 0;
    };
    // SAFETY: four places to write to.
    unsafe {
        let [mut a, mut b, mut c, mut d]: [FILETIME; 4] = zeroed();
        match GetProcessTimes(p.0, &mut a, &mut b, &mut c, &mut d) {
            0 => 0,
            _ => u64::from(a.dwHighDateTime) << 32 | u64::from(a.dwLowDateTime),
        }
    }
}

/// Every port of this computer where somebody listens, and who.
pub fn listeners() -> Vec<(u16, u32)> {
    let mut all = vec![];
    for family in [AF_INET, AF_INET6] {
        let mut room: Vec<u64> = vec![0; 1024];
        // It can grow between two calls.
        for _ in 0..5 {
            let mut size = (room.len() * 8) as u32;
            let at = room.as_mut_ptr().cast::<c_void>();
            let kind = TCP_TABLE_OWNER_PID_LISTENER;
            // SAFETY: `size` says how many bytes `room` has.
            let code = unsafe { GetExtendedTcpTable(at, &mut size, 0, u32::from(family), kind, 0) };
            if code == 0 {
                // SAFETY: Windows filled it with a whole table of this kind.
                unsafe { rows(room.as_ptr().cast(), family == AF_INET6, &mut all) };
            }
            if code != ERROR_INSUFFICIENT_BUFFER {
                break;
            }
            room = vec![0; size as usize / 8 + 256];
        }
    }
    all.sort_unstable();
    all.dedup();
    all
}

/// # Safety
/// `at` is a whole table of this kind.
unsafe fn rows(at: *const u8, six: bool, all: &mut Vec<(u16, u32)>) {
    let port = |p: u32| u16::from_be(p as u16);
    // SAFETY: the table begins with how many rows follow.
    unsafe {
        let count = at.cast::<u32>().read() as usize;
        let first = at.add(size_of::<u32>());
        for i in 0..count {
            all.push(match six {
                true => {
                    let row = first
                        .cast::<MIB_TCP6ROW_OWNER_PID>()
                        .add(i)
                        .read_unaligned();
                    (port(row.dwLocalPort), row.dwOwningPid)
                }
                false => {
                    let row = first.cast::<MIB_TCPROW_OWNER_PID>().add(i).read_unaligned();
                    (port(row.dwLocalPort), row.dwOwningPid)
                }
            });
        }
    }
}

struct Look<'a> {
    ids: &'a [u32],
    found: Option<String>,
}

/// What stands above a window of one of these that is on the screen. Not a terminal: that is only where it runs.
pub fn window(ids: &[u32]) -> Option<String> {
    let mut look = Look { ids, found: None };
    // SAFETY: `look` lives until the call returns.
    unsafe { EnumWindows(Some(each), &raw mut look as LPARAM) };
    look.found
}

unsafe extern "system" fn each(window: HWND, look: LPARAM) -> i32 {
    // SAFETY: `look` is the one of `window` above, and each call gets room with its size.
    unsafe {
        let look = &mut *(look as *mut Look);
        let (mut of, mut title, mut class) = (0, [0u16; 200], [0u16; 64]);
        GetWindowThreadProcessId(window, &mut of);
        if !look.ids.contains(&of) || IsWindowVisible(window) == 0 {
            return 1;
        }
        let n = GetWindowTextW(window, title.as_mut_ptr(), title.len() as i32);
        let m = GetClassNameW(window, class.as_mut_ptr(), class.len() as i32);
        let title = String::from_utf16_lossy(&title[..n as usize]);
        let class = String::from_utf16_lossy(&class[..m as usize]);
        if title.trim().is_empty()
            || ["ConsoleWindowClass", "PseudoConsoleWindow"].contains(&class.as_str())
        {
            return 1;
        }
        look.found = Some(title);
        0
    }
}

/// Stops all threads of a program for a moment, or lets them go on.
pub fn hold(id: u32, hold: bool) {
    #[link(name = "ntdll")]
    unsafe extern "system" {
        fn NtSuspendProcess(process: HANDLE) -> i32;
        fn NtResumeProcess(process: HANDLE) -> i32;
    }
    let Some(p) = Open::of(id, PROCESS_SUSPEND_RESUME) else {
        return;
    };
    // SAFETY: the handle is open. Windows counts, so each pause is taken back once.
    unsafe {
        match hold {
            true => NtSuspendProcess(p.0),
            false => NtResumeProcess(p.0),
        }
    };
}

// ---------- how it was started

/// Where these are in a 64 bit program. They have been in the same place since Windows 7. If that ever changes, reading
/// fails or gives nonsense that doesn't start, and the user only misses "Start again".
const PARAMETERS: usize = 0x20;
const FOLDER: usize = 0x38;
const LINE: usize = 0x70;
const ENVIRONMENT: usize = 0x80;
const ENVIRONMENT_SIZE: usize = 0x3f0;

struct Start {
    process: Open,
    at: usize,
}

impl Start {
    fn of(id: u32) -> Option<Start> {
        if cfg!(not(target_pointer_width = "64")) {
            return None;
        }
        let process = Open::of(id, PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_VM_READ)?;
        // SAFETY: room for what is asked, with its size.
        let peb = unsafe {
            let mut basic: PROCESS_BASIC_INFORMATION = zeroed();
            let size = size_of::<PROCESS_BASIC_INFORMATION>() as u32;
            let at = (&raw mut basic).cast();
            if NtQueryInformationProcess(process.0, ProcessBasicInformation, at, size, null_mut())
                < 0
            {
                return None;
            }
            basic.PebBaseAddress as usize
        };
        let mut start = Start { process, at: peb };
        start.at = start.number(PARAMETERS)?;
        Some(start)
    }

    fn read(&self, at: usize, bytes: usize) -> Option<Vec<u8>> {
        let (mut to, mut got) = (vec![0u8; bytes], 0);
        let room = to.as_mut_ptr().cast();
        // SAFETY: `to` has room for this many bytes. Reading a place that isn't there only fails.
        let ok = unsafe {
            ReadProcessMemory(self.process.0, at as *const c_void, room, bytes, &mut got)
        };
        (ok != 0 && got == bytes).then_some(to)
    }

    fn number(&self, at: usize) -> Option<usize> {
        Some(u64::from_le_bytes(self.read(self.at + at, 8)?.try_into().ok()?) as usize)
    }

    fn text(&self, at: usize) -> Option<OsString> {
        let bytes = self.number(at)? & 0xffff;
        Some(OsString::from_wide(&wide(
            &self.read(self.number(at + 8)?, bytes)?,
        )))
    }
}

fn wide(bytes: &[u8]) -> Vec<u16> {
    bytes
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .collect()
}

pub fn line(id: u32) -> Option<String> {
    Some(Start::of(id)?.text(LINE)?.to_string_lossy().into_owned())
}

pub fn recipe(id: u32) -> Option<Run> {
    let start = Start::of(id)?;
    let size = start.number(ENVIRONMENT_SIZE).unwrap_or(0).min(1 << 20);
    let env = start
        .number(ENVIRONMENT)
        .and_then(|at| start.read(at, size))
        .unwrap_or_default();
    let env = wide(&env)
        .split(|c| *c == 0)
        .take_while(|v| !v.is_empty())
        .filter_map(|v| {
            let text = String::from_utf16_lossy(v);
            text.split_once('=')
                .map(|(n, v)| (n.to_string(), v.to_string()))
        })
        .filter(|(n, _)| !n.is_empty())
        .collect();
    let mut exe = [0u16; 1024];
    let mut length = exe.len() as u32;
    // SAFETY: `length` says how much room there is.
    if unsafe { QueryFullProcessImageNameW(start.process.0, 0, exe.as_mut_ptr(), &mut length) } == 0
    {
        return None;
    }
    Some(Run {
        exe: PathBuf::from(OsString::from_wide(&exe[..length as usize])),
        line: start.text(LINE)?.to_string_lossy().into_owned(),
        folder: PathBuf::from(start.text(FOLDER)?),
        env,
    })
}
