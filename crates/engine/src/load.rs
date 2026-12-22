//! What this computer gives to each task now, and how much room Savrion's own folder takes. Only reads.

use crate::engine::{Engine, disk};
use crate::hub::lock;
use protocol::*;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::time::Duration;

/// Processor time is measured over this long.
const LOOK: Duration = Duration::from_millis(500);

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
        .filter(|p| p.name.eq_ignore_ascii_case("savrion.exe"))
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

/// Little memory is free: less than a tenth of it, or on a Mac when macOS itself says so. False when nobody can tell.
#[cfg(windows)]
pub fn little_is_free() -> bool {
    let (all, free) = sys::room();
    free.saturating_mul(10) < all
}
#[cfg(target_os = "linux")]
pub fn little_is_free() -> bool {
    std::fs::read_to_string("/proc/meminfo").is_ok_and(|text| little_in(&text))
}
#[cfg(target_os = "macos")]
pub fn little_is_free() -> bool {
    // 1 is normal, 2 a warning and 4 critical.
    let (mut level, mut size) = (0i32, std::mem::size_of::<i32>());
    let name = c"kern.memorystatus_vm_pressure_level";
    // SAFETY: the name ends with a zero, and `size` says how large the only place to write to is.
    let end = unsafe {
        libc::sysctlbyname(
            name.as_ptr(),
            (&raw mut level).cast(),
            &mut size,
            std::ptr::null_mut(),
            0,
        )
    };
    end == 0 && level > 1
}
#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
pub fn little_is_free() -> bool {
    false
}

/// `/proc/meminfo` of Linux.
#[cfg(any(test, target_os = "linux"))]
fn little_in(text: &str) -> bool {
    let of = |name: &str| -> Option<u64> {
        let line = text.lines().find_map(|l| l.strip_prefix(name))?;
        line.split_whitespace().next()?.parse().ok()
    };
    match (of("MemTotal:"), of("MemAvailable:")) {
        (Some(all), Some(free)) => free.saturating_mul(10) < all,
        _ => false,
    }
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
fn is_link(_: &std::fs::Metadata) -> bool {
    false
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

/// Elsewhere the page says that it can't tell.
#[cfg(not(windows))]
mod sys {
    pub struct Program {
        pub id: u32,
        pub parent: u32,
        pub name: String,
    }
    pub fn programs() -> Vec<Program> {
        vec![]
    }
    pub fn memory(_: u32) -> u64 {
        0
    }
    pub fn time(_: u32) -> u64 {
        0
    }
    pub fn whole() -> (u64, u64) {
        (0, 0)
    }
    pub fn room() -> (u64, u64) {
        (0, 0)
    }
    pub fn disk(_: &std::path::Path) -> (u64, u64) {
        (0, 0)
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

    #[test]
    fn little_memory_is_less_than_a_tenth() {
        let text = |free: u32| {
            format!(
                "MemTotal:       16000 kB\nMemFree:          10 kB\nMemAvailable:   {free} kB\n"
            )
        };
        assert!(little_in(&text(1599)) && !little_in(&text(1600)));
        assert!(!little_in("MemTotal: 16000 kB\n") && !little_in(""));
        // Whatever it says here, asking works.
        little_is_free();
    }

    #[cfg(windows)]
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
