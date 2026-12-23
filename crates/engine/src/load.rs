//! What this computer gives to each task now, and how much room Savrion's own folder takes. Only reads.

use crate::engine::{Engine, disk};
use crate::hub::lock;
use protocol::*;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::time::Duration;

/// Processor time is measured over this long.
const LOOK: Duration = Duration::from_millis(500);

/// The name of the program with the window.
const WINDOW: &str = if cfg!(windows) {
    "savrion.exe"
} else {
    "savrion"
};

pub fn now(e: &Engine) -> Reply {
    let all = sys::programs();
    // Their folders, not their chats.
    let tasks = e.store.listed();
    // What goes on is of its own task, also when others work in the same folder.
    let mut going: HashMap<Id, Vec<(Program, Vec<u32>)>> = HashMap::new();
    for (task, its) in lock(&e.serving).iter() {
        let live = its
            .iter()
            .filter_map(|(p, kept)| Some((p.clone(), kept.upgrade()?.programs())));
        going.insert(task.clone(), live.collect());
    }
    let of_others = |task: &Id, id: &u32| {
        going
            .iter()
            .any(|(other, its)| other != task && its.iter().any(|(_, ids)| ids.contains(id)))
    };
    let mut groups: Vec<(Option<Id>, Vec<u32>)> = tasks
        .into_iter()
        .filter(|(t, _)| t.deleted.is_none())
        .map(|(t, x)| {
            let mut ids = agents::running(&x.copy);
            ids.retain(|id| !of_others(&t.id, id));
            (Some(t.id), ids)
        })
        .collect();
    let mut taken: HashSet<u32> = HashSet::new();
    for (_, ids) in &mut groups {
        // Tasks that work in the same folder have the same programs, and each counts once.
        ids.retain(|id| taken.insert(*id));
    }
    groups.retain(|(_, ids)| !ids.is_empty());
    groups.push((None, ours(&all, &taken)));

    let spent = |ids: &[u32]| -> u64 { ids.iter().map(|id| sys::time(*id)).sum() };
    let before: Vec<u64> = groups.iter().map(|(_, ids)| spent(ids)).collect();
    let whole = sys::whole();
    std::thread::sleep(LOOK);
    let (busy, total) = {
        let after = sys::whole();
        (
            after.0.saturating_sub(whole.0),
            after.1.saturating_sub(whole.1).max(1),
        )
    };
    let percent = |part: u64| (part as f64 * 100.0 / total as f64).clamp(0.0, 100.0) as f32;
    let loads = groups
        .into_iter()
        .zip(before)
        .map(|((task, ids), before)| Load {
            goes_on: (task
                .as_ref()
                .and_then(|t| going.get(t))
                .into_iter()
                .flatten())
            .map(|(p, ids)| ProgramLoad {
                id: p.id.clone(),
                name: p.name.clone(),
                memory: ids.iter().map(|id| sys::memory(*id)).sum(),
            })
            .collect(),
            task,
            memory: ids.iter().map(|id| sys::memory(*id)).sum(),
            // A program that ended in between takes its time along.
            cpu: percent(spent(&ids).saturating_sub(before)),
            programs: ids.len() as u32,
        })
        .collect();
    let (memory, free) = sys::room();
    Reply::Resources {
        resources: Resources {
            memory,
            free,
            cpu: percent(busy),
            loads,
        },
    }
}

/// The engine and the window, with the browser parts that draw it. Not what runs for a task.
fn ours(all: &[sys::Program], taken: &HashSet<u32>) -> Vec<u32> {
    let me = std::process::id();
    let mut ids = vec![me];
    // The window started the engine. When it was closed and opened again, it's found by its name.
    let windows: Vec<u32> = all
        .iter()
        .filter(|p| p.name.eq_ignore_ascii_case(WINDOW))
        .map(|p| p.id)
        .collect();
    let parent = all.iter().find(|p| p.id == me).map(|p| p.parent);
    match parent.filter(|p| windows.contains(p)) {
        Some(p) => ids.push(p),
        None => ids.extend(windows),
    }
    let mut i = 0;
    while i < ids.len() {
        let of = ids[i];
        for p in all.iter().filter(|p| p.parent == of) {
            if !ids.contains(&p.id) && !taken.contains(&p.id) {
                ids.push(p.id);
            }
        }
        i += 1;
    }
    ids
}

pub fn storage(e: &Engine) -> Result<Reply, Problem> {
    let (free, whole) = sys::disk(&e.data);
    let (mut chats, mut files, mut desks, mut other, mut copies) = (0, 0, 0, 0, vec![]);
    for entry in std::fs::read_dir(&e.data).map_err(disk)?.flatten() {
        let size = size(&entry.path());
        match entry.file_name().to_string_lossy().as_ref() {
            "chats" => chats += size,
            "files" => files += size,
            "desks" => desks += size,
            "aside" => {}
            "copies" => {
                for copy in std::fs::read_dir(entry.path()).map_err(disk)?.flatten() {
                    copies.push(CopySize {
                        task: copy.file_name().to_string_lossy().into_owned(),
                        size: self::size(&copy.path()),
                    });
                }
            }
            _ => other += size,
        }
    }
    copies.sort_by_key(|c| std::cmp::Reverse(c.size));
    Ok(Reply::Storage {
        storage: Storage {
            folder: e.data.to_string_lossy().into_owned(),
            chats,
            files,
            copies,
            desks,
            held: e.git.held().iter().map(|h| h.bytes).sum(),
            other,
            free,
            size: whole,
        },
    })
}

/// All files in it. A link is never followed: what it leads to isn't ours.
fn size(path: &Path) -> u64 {
    let (mut sum, mut left) = (0, vec![path.to_path_buf()]);
    while let Some(p) = left.pop() {
        let Ok(m) = std::fs::symlink_metadata(&p) else {
            continue;
        };
        if m.is_file() {
            sum += m.len();
        } else if m.is_dir()
            && !is_link(&m)
            && let Ok(inside) = std::fs::read_dir(&p)
        {
            left.extend(inside.flatten().map(|e| e.path()));
        }
    }
    sum
}

#[cfg(windows)]
fn is_link(m: &std::fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    // A junction is a folder with this mark.
    m.file_attributes() & 0x400 != 0
}
#[cfg(not(windows))]
fn is_link(m: &std::fs::Metadata) -> bool {
    m.file_type().is_symlink()
}

/// The number and the name of every program that runs.
#[cfg(windows)]
pub fn names() -> Vec<(u32, String)> {
    let all = sys::programs().into_iter();
    all.map(|p| (p.id, p.name)).collect()
}

#[cfg(windows)]
mod sys {
    use std::mem::{size_of, zeroed};
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;
    use std::ptr::null_mut;
    use windows_sys::Win32::Foundation::{CloseHandle, FILETIME, HANDLE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    use windows_sys::Win32::System::Diagnostics::ToolHelp::*;
    use windows_sys::Win32::System::ProcessStatus::{
        K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX,
    };
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    use windows_sys::Win32::System::Threading::{
        GetProcessTimes, GetSystemTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };

    pub struct Program {
        pub id: u32,
        pub parent: u32,
        pub name: String,
    }

    pub fn programs() -> Vec<Program> {
        let mut all = vec![];
        // SAFETY: plain calls; the handle is closed, and `entry` says its own size.
        unsafe {
            let list = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if list == INVALID_HANDLE_VALUE {
                return all;
            }
            let mut entry: PROCESSENTRY32W = zeroed();
            entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
            let mut more = Process32FirstW(list, &mut entry);
            while more != 0 {
                let name = entry.szExeFile;
                let end = name.iter().position(|c| *c == 0).unwrap_or(name.len());
                all.push(Program {
                    id: entry.th32ProcessID,
                    parent: entry.th32ParentProcessID,
                    name: String::from_utf16_lossy(&name[..end]),
                });
                more = Process32NextW(list, &mut entry);
            }
            CloseHandle(list);
        }
        all
    }

    fn ask<T: Default>(id: u32, f: impl FnOnce(HANDLE) -> T) -> T {
        // SAFETY: the handle is closed once, after its only use.
        unsafe {
            let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, id);
            if p.is_null() {
                return T::default();
            }
            let out = f(p);
            CloseHandle(p);
            out
        }
    }
    fn number(t: FILETIME) -> u64 {
        u64::from(t.dwHighDateTime) << 32 | u64::from(t.dwLowDateTime)
    }

    /// What it really holds. Parts that several programs share would count more than once, so the smaller of the two.
    pub fn memory(id: u32) -> u64 {
        ask(id, |p| {
            // SAFETY: `PROCESS_MEMORY_COUNTERS_EX` begins with the plain one, and the size says which it is.
            unsafe {
                let mut m: PROCESS_MEMORY_COUNTERS_EX = zeroed();
                let size = size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
                m.cb = size;
                let at = (&raw mut m).cast::<PROCESS_MEMORY_COUNTERS>();
                if K32GetProcessMemoryInfo(p, at, size) == 0 {
                    return 0;
                }
                m.WorkingSetSize.min(m.PrivateUsage) as u64
            }
        })
    }

    /// Processor time so far, in units of 100 ns.
    pub fn time(id: u32) -> u64 {
        ask(id, |p| {
            // SAFETY: four places to write to.
            unsafe {
                let (mut a, mut b, mut kernel, mut user) = (zeroed(), zeroed(), zeroed(), zeroed());
                if GetProcessTimes(p, &mut a, &mut b, &mut kernel, &mut user) == 0 {
                    return 0;
                }
                number(kernel) + number(user)
            }
        })
    }

    /// Of all processors together: how long they worked, and how long there was. Windows counts idle time as kernel time.
    pub fn whole() -> (u64, u64) {
        // SAFETY: three places to write to.
        unsafe {
            let (mut idle, mut kernel, mut user) = (zeroed(), zeroed(), zeroed());
            if GetSystemTimes(&mut idle, &mut kernel, &mut user) == 0 {
                return (0, 0);
            }
            let total = number(kernel) + number(user);
            (total.saturating_sub(number(idle)), total)
        }
    }

    pub fn room() -> (u64, u64) {
        // SAFETY: the structure says its own size.
        unsafe {
            let mut m: MEMORYSTATUSEX = zeroed();
            m.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
            GlobalMemoryStatusEx(&mut m);
            (m.ullTotalPhys, m.ullAvailPhys)
        }
    }

    /// What is free on the drive of this folder, and how large it is.
    pub fn disk(folder: &Path) -> (u64, u64) {
        let name: Vec<u16> = folder.as_os_str().encode_wide().chain([0]).collect();
        let (mut free, mut whole) = (0, 0);
        // SAFETY: the name ends with a zero, and there are two places to write to.
        unsafe { GetDiskFreeSpaceExW(name.as_ptr(), &mut free, &mut whole, null_mut()) };
        (free, whole)
    }
}

/// The room on the disk of this folder, for the two below.
#[cfg(unix)]
fn room_on_disk(folder: &Path) -> (u64, u64) {
    use std::os::unix::ffi::OsStrExt;
    let Ok(name) = std::ffi::CString::new(folder.as_os_str().as_bytes()) else {
        return (0, 0);
    };
    // SAFETY: the name ends with a zero, and there is one place to write to.
    unsafe {
        let mut it: libc::statvfs = std::mem::zeroed();
        if libc::statvfs(name.as_ptr(), &mut it) != 0 {
            return (0, 0);
        }
        let of = |blocks: u64| blocks.saturating_mul(it.f_frsize as u64);
        #[allow(
            clippy::unnecessary_cast,
            reason = "a Mac counts blocks in 32 bits and Linux in 64"
        )]
        (of(it.f_bavail as u64), of(it.f_blocks as u64))
    }
}

/// All of it is in `/proc`: https://docs.kernel.org/filesystems/proc.html
#[cfg(all(unix, not(target_os = "macos")))]
mod sys {
    pub(super) use super::room_on_disk as disk;

    pub struct Program {
        pub id: u32,
        pub parent: u32,
        pub name: String,
    }

    /// The name, and all that comes behind it. The name in brackets can hold spaces and brackets itself.
    fn stat(id: u32) -> Option<(String, Vec<String>)> {
        let stat = std::fs::read_to_string(format!("/proc/{id}/stat")).ok()?;
        let (before, rest) = stat.rsplit_once(')')?;
        let name = before.split_once('(')?.1.to_string();
        Some((name, rest.split_whitespace().map(Into::into).collect()))
    }

    pub fn programs() -> Vec<Program> {
        let all = std::fs::read_dir("/proc").into_iter().flatten().flatten();
        all.filter_map(|f| {
            let id = f.file_name().to_str()?.parse().ok()?;
            let (name, rest) = stat(id)?;
            let parent = rest.get(1)?.parse().ok()?;
            Some(Program { id, parent, name })
        })
        .collect()
    }

    /// What it holds for itself. Parts that several programs share would count more than once.
    pub fn memory(id: u32) -> u64 {
        let said = std::fs::read_to_string(format!("/proc/{id}/statm")).unwrap_or_default();
        let mut pages = said
            .split(' ')
            .skip(1)
            .map(|n| n.trim().parse().unwrap_or(0));
        let (resident, shared): (u64, u64) = (pages.next().unwrap_or(0), pages.next().unwrap_or(0));
        // SAFETY: a plain call without pointers.
        let page = unsafe { libc::sysconf(libc::_SC_PAGESIZE) };
        resident.saturating_sub(shared) * u64::try_from(page).unwrap_or(4096)
    }

    /// Processor time so far, in ticks of the system.
    pub fn time(id: u32) -> u64 {
        let ticks = |all: &[String], at: usize| all.get(at).and_then(|n| n.parse::<u64>().ok());
        stat(id).map_or(0, |(_, all)| {
            ticks(&all, 11).unwrap_or(0) + ticks(&all, 12).unwrap_or(0)
        })
    }

    /// Of all processors together: how long they worked, and how long there was, in the same ticks.
    pub fn whole() -> (u64, u64) {
        let said = std::fs::read_to_string("/proc/stat").unwrap_or_default();
        let first = said.lines().next().unwrap_or_default();
        // user, nice, system, idle, waiting for a disk, two sorts of interrupts and stolen. What comes behind is in user too.
        let all: Vec<u64> = first
            .split_whitespace()
            .skip(1)
            .take(8)
            .map(|n| n.parse().unwrap_or(0))
            .collect();
        let total: u64 = all.iter().sum();
        let idle: u64 = all.iter().skip(3).take(2).sum();
        (total - idle, total)
    }

    pub fn room() -> (u64, u64) {
        let said = std::fs::read_to_string("/proc/meminfo").unwrap_or_default();
        let of = |name: &str| -> u64 {
            let line = said.lines().find_map(|l| l.strip_prefix(name));
            let kb = line.and_then(|l| l.split_whitespace().next()?.parse::<u64>().ok());
            kb.unwrap_or(0) * 1024
        };
        (of("MemTotal:"), of("MemAvailable:"))
    }
}

#[cfg(target_os = "macos")]
mod sys {
    pub(super) use super::room_on_disk as disk;
    use std::mem::{size_of, zeroed};
    use std::sync::OnceLock;

    pub struct Program {
        pub id: u32,
        pub parent: u32,
        pub name: String,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Timebase {
        numer: u32,
        denom: u32,
    }
    unsafe extern "C" {
        fn mach_host_self() -> libc::mach_port_t;
        fn mach_timebase_info(info: *mut Timebase) -> i32;
    }

    /// The program that asked the system to start this one. The parts of WebKit that draw the window are started by the
    /// system itself, so their parent doesn't say whose they are. Not in the headers of Apple, so only used if it's there.
    fn asked_by(id: i32) -> Option<i32> {
        type Ask = unsafe extern "C" fn(i32) -> i32;
        static FOUND: OnceLock<Option<Ask>> = OnceLock::new();
        let ask = FOUND.get_or_init(|| {
            // SAFETY: the name ends with a zero, and the function takes and gives one number.
            unsafe {
                let name = c"responsibility_get_pid_responsible_for_pid";
                let at = libc::dlsym(libc::RTLD_DEFAULT, name.as_ptr());
                (!at.is_null()).then(|| std::mem::transmute::<*mut libc::c_void, Ask>(at))
            }
        });
        // SAFETY: as above.
        let by = ask.map(|ask| unsafe { ask(id) })?;
        (by > 1 && by != id).then_some(by)
    }

    pub fn programs() -> Vec<Program> {
        // SAFETY: the system writes at most the bytes it's told. Without a place to write it says how many it needs.
        let ids = unsafe {
            let need = libc::proc_listallpids(std::ptr::null_mut(), 0).max(0) as usize;
            let mut ids = vec![0i32; need + 64];
            let bytes = (ids.len() * size_of::<i32>()) as i32;
            let n = libc::proc_listallpids(ids.as_mut_ptr().cast(), bytes);
            ids.truncate(n.max(0) as usize);
            ids
        };
        // Those of another user say nothing, and are none of ours.
        ids.into_iter()
            .filter(|id| *id > 0)
            .filter_map(one)
            .collect()
    }

    fn one(id: i32) -> Option<Program> {
        // SAFETY: the system fills at most `size` bytes of it, and all of it is numbers.
        let it = unsafe {
            let mut it: libc::proc_bsdinfo = zeroed();
            let size = size_of::<libc::proc_bsdinfo>() as i32;
            let at = (&raw mut it).cast();
            (libc::proc_pidinfo(id, libc::PROC_PIDTBSDINFO, 0, at, size) == size).then_some(it)?
        };
        let text = |all: &[libc::c_char]| {
            let bytes: Vec<u8> = all
                .iter()
                .take_while(|c| **c != 0)
                .map(|c| *c as u8)
                .collect();
            String::from_utf8_lossy(&bytes).into_owned()
        };
        let long = text(&it.pbi_name);
        let parent = match it.pbi_ppid {
            1 => asked_by(id)
                .and_then(|p| u32::try_from(p).ok())
                .unwrap_or(1),
            other => other,
        };
        Some(Program {
            id: id as u32,
            parent,
            name: if long.is_empty() {
                text(&it.pbi_comm)
            } else {
                long
            },
        })
    }

    fn used(id: u32) -> Option<libc::rusage_info_v2> {
        // SAFETY: the place has the shape that the second argument names.
        unsafe {
            let mut it: libc::rusage_info_v2 = zeroed();
            let at = (&raw mut it).cast();
            (libc::proc_pid_rusage(id as i32, libc::RUSAGE_INFO_V2, at) == 0).then_some(it)
        }
    }

    /// As the Activity Monitor shows it.
    pub fn memory(id: u32) -> u64 {
        used(id).map_or(0, |u| u.ri_phys_footprint)
    }

    /// Processor time so far, in nanoseconds.
    pub fn time(id: u32) -> u64 {
        // The system counts in ticks: 1 ns on Intel, about 42 ns on Apple Silicon.
        static BASE: OnceLock<Timebase> = OnceLock::new();
        let base = BASE.get_or_init(|| {
            let mut base = Timebase { numer: 1, denom: 1 };
            // SAFETY: one place to write to.
            unsafe { mach_timebase_info(&mut base) };
            base
        });
        let ticks = used(id).map_or(0, |u| u.ri_user_time + u.ri_system_time);
        (u128::from(ticks) * u128::from(base.numer) / u128::from(base.denom.max(1))) as u64
    }

    fn port() -> libc::mach_port_t {
        // One for the whole time: each call counts one more use of it.
        static PORT: OnceLock<libc::mach_port_t> = OnceLock::new();
        // SAFETY: a plain call without pointers.
        *PORT.get_or_init(|| unsafe { mach_host_self() })
    }

    /// Of all processors together: how long they worked, and how long there was, in nanoseconds.
    pub fn whole() -> (u64, u64) {
        // SAFETY: the count says how many numbers fit in the place.
        let t = unsafe {
            let mut it: libc::host_cpu_load_info = zeroed();
            let mut count = (size_of::<libc::host_cpu_load_info>() / size_of::<i32>()) as u32;
            let at = (&raw mut it).cast();
            if libc::host_statistics64(port(), libc::HOST_CPU_LOAD_INFO, at, &mut count) != 0 {
                return (0, 0);
            }
            it.cpu_ticks.map(u64::from)
        };
        // A hundred ticks in a second. In order: user, system, idle, nice.
        let total: u64 = t.iter().sum();
        ((total - t[2]) * 10_000_000, total * 10_000_000)
    }

    pub fn room() -> (u64, u64) {
        // SAFETY: each size says how much fits in its place, and the name ends with a zero.
        unsafe {
            let (mut whole, mut size) = (0u64, size_of::<u64>());
            let at = (&raw mut whole).cast();
            libc::sysctlbyname(
                c"hw.memsize".as_ptr(),
                at,
                &mut size,
                std::ptr::null_mut(),
                0,
            );
            let mut it: libc::vm_statistics64 = zeroed();
            let mut count = (size_of::<libc::vm_statistics64>() / size_of::<i32>()) as u32;
            let at = (&raw mut it).cast();
            if libc::host_statistics64(port(), libc::HOST_VM_INFO64, at, &mut count) != 0 {
                return (whole, 0);
            }
            // What nobody uses now can be had at once.
            let pages = u64::from(it.free_count) + u64::from(it.inactive_count);
            let page = u64::try_from(libc::sysconf(libc::_SC_PAGESIZE)).unwrap_or(16384);
            (whole, (pages * page).min(whole))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_is_as_large_as_its_files() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("a/b")).unwrap();
        std::fs::write(dir.path().join("a/one"), [0; 1000]).unwrap();
        std::fs::write(dir.path().join("a/b/two"), [0; 500]).unwrap();
        assert_eq!(size(dir.path()), 1500);
        assert_eq!(size(&dir.path().join("gone")), 0);
    }

    /// A child that takes 100 MB and keeps a processor busy is this test, started again.
    #[test]
    fn a_child_that_takes_memory_and_time_is_seen() {
        const TAKES: &str = "SAVRION_TEST_TAKES";
        const SIZE: usize = 100 << 20;
        if std::env::var_os(TAKES).is_some() {
            let held = vec![7u8; SIZE];
            println!("ready");
            let until = std::time::Instant::now() + Duration::from_secs(20);
            while std::time::Instant::now() < until {
                std::hint::black_box(&held);
            }
            return;
        }
        let mut c = crate::hidden::command(std::env::current_exe().unwrap());
        c.args([
            "load::tests::a_child_that_takes_memory_and_time_is_seen",
            "--exact",
            "--nocapture",
        ])
        .env(TAKES, "1")
        .stdout(std::process::Stdio::piped());
        let mut child = c.spawn().unwrap();
        let out = std::io::BufReader::new(child.stdout.take().unwrap());
        let ready = std::io::BufRead::lines(out)
            .map_while(Result::ok)
            .any(|l| l.contains("ready"));
        let (before, whole) = (sys::time(child.id()), sys::whole());
        std::thread::sleep(Duration::from_secs(1));
        let (after, then) = (sys::time(child.id()), sys::whole());
        let all = sys::programs();
        let memory = sys::memory(child.id());
        let ids = ours(&all, &HashSet::new());
        child.kill().unwrap();
        child.wait().unwrap();
        assert!(ready);
        assert!(
            memory >= SIZE as u64 && memory < 4 * SIZE as u64,
            "{memory}"
        );
        assert!(
            all.iter()
                .any(|p| p.id == child.id() && p.parent == std::process::id())
        );
        assert!(ids.contains(&child.id()));
        // One processor was busy with it, of all there are. A computer with much else to do gives it less.
        let part = (after - before) as f64 / (then.1 - whole.1) as f64;
        let one = 1.0 / std::thread::available_parallelism().unwrap().get() as f64;
        assert!(part > one / 5.0 && part < one * 2.0, "{part} of {one}");
        assert!(then.0 - whole.0 <= then.1 - whole.1 && then.0 > whole.0);
    }

    #[test]
    fn this_program_is_one_of_ours_and_takes_memory() {
        let all = sys::programs();
        let ids = ours(&all, &HashSet::new());
        assert!(ids.contains(&std::process::id()));
        assert!(sys::memory(std::process::id()) > 1 << 20);
        let (total, free) = sys::room();
        assert!(free > 0 && free < total);
        let (free, size) = sys::disk(&std::env::temp_dir());
        assert!(free > 0 && free < size);
        // A program that a task started counts for that task only.
        let child = all
            .iter()
            .find(|p| p.parent == std::process::id())
            .map(|p| p.id);
        if let Some(c) = child {
            assert!(!ours(&all, &HashSet::from([c])).contains(&c));
        }
    }
}
