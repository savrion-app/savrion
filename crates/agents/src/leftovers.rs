//! What the engine started, after the engine itself is gone without ending it: a crash, a kill, a power cut of the
//! engine alone. [`start`] runs once when the engine starts, before it starts anything.
//!
//! **Windows:** the engine goes in a job that ends everything in it when the engine's last handle closes, however the
//! engine ends (`job::end_with_me`). Nothing is left for the next start.
//!
//! **Linux and macOS** have nothing like it without cgroups, so the next engine of the same data folder cleans up:
//! - Every program that [`crate::job::command`] makes gets `SAVRION_RUN=<id of this run>` in its environment, and
//!   passes it on to what it starts, also to programs that leave our process groups (`setsid`, a double fork).
//! - `started.json` in the data folder lists the runs that didn't end cleanly, and for each the process groups that its
//!   jobs lead, with the start time and program of the leader.
//! - The next engine holds `engine.lock`, so the old one is gone. It ends what has an old run's id in its environment,
//!   and the groups whose leader still has the same start time and program. A program that got the id of one of ours
//!   after it ended matches neither. On Linux the check and the signal go through a pidfd, so the id can't change in
//!   between.
//!
//! Not covered: a program that removed `SAVRION_RUN` from its environment *and* left our process groups, or whose group
//! leader ended or ran another program. A program of another user. What the engine started itself without
//! `job::command` (its own short Git calls). A process that a service started for us (Windows: WMI, the task scheduler).
//! `PR_SET_PDEATHSIG` isn't used: it fires when the starting *thread* ends, and Tokio ends its blocking threads.

use serde::{Deserialize, Serialize};
use std::path::Path;

/// In the environment of every program that the engine starts.
#[cfg_attr(not(any(target_os = "linux", target_os = "macos")), allow(dead_code))]
const VAR: &str = "SAVRION_RUN";
/// In the data folder.
pub const FILE: &str = "started.json";

#[derive(Debug, Default, Serialize, Deserialize)]
#[cfg_attr(not(any(target_os = "linux", target_os = "macos")), allow(dead_code))]
struct List {
    runs: Vec<Run>,
}

/// One run of an engine that may have left programs.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[cfg_attr(not(any(target_os = "linux", target_os = "macos")), allow(dead_code))]
struct Run {
    id: String,
    /// Linux: start times count from the boot, and a reboot ends everything anyway.
    #[serde(default)]
    boot: String,
    #[serde(default)]
    groups: Vec<Leader>,
}

/// The first program of a process group that a job of the run leads.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(not(any(target_os = "linux", target_os = "macos")), allow(dead_code))]
struct Leader {
    id: u32,
    start: u64,
    /// The file name of its program.
    exe: String,
}

/// A program of this user as the system lists it now. Ended programs that nobody collected yet aren't listed.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(not(any(target_os = "linux", target_os = "macos")), allow(dead_code))]
struct Seen {
    id: u32,
    group: u32,
    /// Linux: clock ticks since the boot. macOS: microseconds since 1970.
    start: u64,
    exe: String,
    /// Its `SAVRION_RUN`.
    run: Option<String>,
}

/// What ends: programs with the id of an old run, and the members of a group whose leader is still the same program.
#[cfg_attr(not(any(target_os = "linux", target_os = "macos")), allow(dead_code))]
fn chosen(runs: &[Run], now: &[Seen], me: u32) -> Vec<Seen> {
    let ids: Vec<&str> = runs.iter().map(|r| r.id.as_str()).collect();
    let groups: Vec<&Leader> = runs
        .iter()
        .flat_map(|r| &r.groups)
        .filter(|l| {
            now.iter()
                .any(|p| p.id == l.id && p.start == l.start && p.exe == l.exe)
        })
        .collect();
    now.iter()
        .filter(|p| p.id > 1 && p.id != me)
        .filter(|p| {
            p.run.as_deref().is_some_and(|r| ids.contains(&r))
                || groups
                    .iter()
                    .any(|l| p.group == l.id && p.start >= l.start)
        })
        .cloned()
        .collect()
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
struct Now {
    data: std::path::PathBuf,
    run: String,
    boot: String,
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
static NOW: std::sync::OnceLock<Now> = std::sync::OnceLock::new();
/// Around every change of the file.
#[cfg(any(target_os = "linux", target_os = "macos"))]
static WRITE: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn read(data: &Path) -> Result<List, String> {
    match std::fs::read(data.join(FILE)) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|e| e.to_string()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(List::default()),
        Err(e) => Err(e.to_string()),
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn write(data: &Path, list: &List) -> std::io::Result<()> {
    if list.runs.is_empty() {
        return match std::fs::remove_file(data.join(FILE)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        };
    }
    let json = serde_json::to_vec(list).map_err(std::io::Error::other)?;
    computer::save(&data.join(FILE), &json)
}

/// Once, when the engine holds its lock and before it starts anything. Ends what an engine before this one left
/// running, and gets ready to clean up after this one. What it says goes in the log.
#[cfg(windows)]
pub fn start(_: &Path) -> Option<String> {
    crate::job::end_with_me().err().map(|e| {
        format!("The engine couldn't make sure that what it starts ends with it after a crash: {e}")
    })
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
pub fn start(_: &Path) -> Option<String> {
    None
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
pub fn start(data: &Path) -> Option<String> {
    let run = format!("{:016x}{:016x}", crate::random(), crate::random());
    let boot = sys::boot();
    let _one = WRITE.lock().unwrap_or_else(|e| e.into_inner());
    let (mut list, unread) = match read(data) {
        Ok(list) => (list, None),
        Err(e) => (List::default(), Some(e)),
    };
    let _ = NOW.set(Now {
        data: data.to_owned(),
        run: run.clone(),
        boot: boot.clone(),
    });
    // Old runs stay listed until they're cleaned up: a crash in between leaves them for the next start.
    let old = list.runs.clone();
    list.runs.push(Run {
        id: run.clone(),
        boot: boot.clone(),
        groups: vec![],
    });
    let saved = write(data, &list);
    let ended = end_old(&old, &boot);
    list.runs.retain(|r| r.id == run);
    let cleaned = write(data, &list);
    let mut said = vec![];
    if let Some(e) = unread {
        said.push(format!(
            "{FILE} couldn't be read, so nothing of an earlier engine was ended: {e}"
        ));
    }
    if ended > 0 {
        said.push(format!(
            "Ended {ended} programs that an earlier engine started and left running."
        ));
    }
    if let Err(e) = saved.and(cleaned) {
        said.push(format!(
            "{FILE} couldn't be saved. After a crash, programs that this engine started may go on: {e}"
        ));
    }
    (!said.is_empty()).then(|| said.join(" "))
}

/// Ends what these runs left, and returns how many programs got the signal.
#[cfg(any(target_os = "linux", target_os = "macos"))]
fn end_old(runs: &[Run], boot: &str) -> usize {
    let runs: Vec<Run> = runs.iter().filter(|r| r.boot == boot).cloned().collect();
    if runs.is_empty() {
        return 0;
    }
    sys::end(chosen(&runs, &sys::all(), std::process::id()))
}

/// When the engine ends normally, after it ended everything: nothing to clean up the next time.
pub fn finish() {
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    if let Some(now) = NOW.get() {
        let _one = WRITE.lock().unwrap_or_else(|e| e.into_inner());
        if let Ok(mut list) = read(&now.data) {
            list.runs.retain(|r| r.id != now.run);
            let _ = write(&now.data, &list);
        }
    }
}

/// For every program that `job::command` makes.
pub(crate) fn mark(c: &mut tokio::process::Command) {
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    if let Some(now) = NOW.get() {
        c.env(VAR, &now.run);
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    let _ = c;
}

/// A job of this run leads a process group with this program. Leaders that ended are forgotten.
#[cfg(any(target_os = "linux", target_os = "macos"))]
pub(crate) fn leads(id: u32) {
    let Some(now) = NOW.get() else { return };
    let Some(seen) = sys::one(id) else { return };
    let _one = WRITE.lock().unwrap_or_else(|e| e.into_inner());
    let mut list = read(&now.data).unwrap_or_default();
    let run = match list.runs.iter().position(|r| r.id == now.run) {
        Some(i) => &mut list.runs[i],
        None => {
            list.runs.push(Run {
                id: now.run.clone(),
                boot: now.boot.clone(),
                groups: vec![],
            });
            list.runs.last_mut().expect("just added")
        }
    };
    run.groups
        .retain(|l| sys::one(l.id).is_some_and(|p| p.start == l.start && p.exe == l.exe));
    run.groups.push(Leader {
        id,
        start: seen.start,
        exe: seen.exe,
    });
    let _ = write(&now.data, &list);
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
mod sys {
    use super::Seen;
    use std::time::{Duration, Instant};

    /// How long a program gets after SIGTERM, and then after SIGKILL. As in `job_unix.rs`.
    const GRACE: Duration = Duration::from_millis(400);
    const GONE: Duration = Duration::from_millis(500);

    fn uid() -> u32 {
        // SAFETY: a plain call without pointers.
        unsafe { libc::getuid() }
    }

    /// Asks them to end, waits a moment, and then ends them. How many got the first signal.
    pub fn end(chosen: Vec<Seen>) -> usize {
        let asked: Vec<Seen> = chosen
            .into_iter()
            .filter(|p| signal(p, libc::SIGTERM))
            .collect();
        let left = wait(&asked, GRACE);
        for p in &left {
            signal(p, libc::SIGKILL);
        }
        wait(&left, GONE);
        asked.len()
    }

    fn wait(all: &[Seen], most: Duration) -> Vec<Seen> {
        let until = Instant::now() + most;
        loop {
            let left: Vec<Seen> = all.iter().filter(|p| same(p)).cloned().collect();
            if left.is_empty() || Instant::now() >= until {
                return left;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// The same program still runs under this id.
    fn same(p: &Seen) -> bool {
        one(p.id).is_some_and(|now| now.start == p.start)
    }

    #[cfg(target_os = "linux")]
    pub fn boot() -> String {
        std::fs::read_to_string("/proc/sys/kernel/random/boot_id")
            .map(|b| b.trim().to_owned())
            .unwrap_or_default()
    }

    #[cfg(not(target_os = "linux"))]
    pub fn boot() -> String {
        // Start times are since 1970 here, not since the boot.
        String::new()
    }

    /// The signal goes only to the program that was looked at.
    #[cfg(target_os = "linux")]
    fn signal(p: &Seen, signal: libc::c_int) -> bool {
        // SAFETY: plain system calls. The pidfd is closed below.
        unsafe {
            let fd = libc::syscall(libc::SYS_pidfd_open, p.id as libc::pid_t, 0) as libc::c_int;
            if fd < 0 {
                // Before Linux 5.3: look, and send right away.
                return same(p) && libc::kill(p.id as libc::pid_t, signal) == 0;
            }
            // The pidfd holds on to the program it was opened for. If that's still the one we looked at, the signal
            // reaches it and no other, even if it ends in between.
            let sent = same(p)
                && libc::syscall(
                    libc::SYS_pidfd_send_signal,
                    fd,
                    signal,
                    std::ptr::null::<libc::siginfo_t>(),
                    0,
                ) == 0;
            libc::close(fd);
            sent
        }
    }

    #[cfg(not(target_os = "linux"))]
    fn signal(p: &Seen, signal: libc::c_int) -> bool {
        // SAFETY: a plain call without pointers. Looked at just before; macOS has no pidfd.
        same(p) && unsafe { libc::kill(p.id as libc::pid_t, signal) } == 0
    }

    #[cfg(target_os = "linux")]
    pub fn one(id: u32) -> Option<Seen> {
        use std::os::unix::fs::MetadataExt;
        let folder = format!("/proc/{id}");
        if std::fs::metadata(&folder).ok()?.uid() != uid() {
            return None;
        }
        let stat = std::fs::read_to_string(format!("{folder}/stat")).ok()?;
        // The name in brackets can hold spaces and brackets itself.
        let (_, rest) = stat.rsplit_once(')')?;
        let fields: Vec<&str> = rest.split_whitespace().collect();
        if matches!(fields.first(), Some(&"Z" | &"X" | &"x")) {
            return None;
        }
        let group = fields.get(2)?.parse().ok()?;
        let start = fields.get(19)?.parse().ok()?;
        let exe = std::fs::read_link(format!("{folder}/exe"))
            .ok()
            .and_then(|p| Some(p.file_name()?.to_string_lossy().into_owned()))
            .unwrap_or_default();
        let exe = exe.strip_suffix(" (deleted)").unwrap_or(&exe).to_owned();
        let run = std::fs::read(format!("{folder}/environ"))
            .ok()
            .and_then(|env| run_in(env.split(|b| *b == 0)));
        Some(Seen {
            id,
            group,
            start,
            exe,
            run,
        })
    }

    #[cfg(target_os = "linux")]
    pub fn all() -> Vec<Seen> {
        let Ok(dir) = std::fs::read_dir("/proc") else {
            return vec![];
        };
        dir.filter_map(|entry| one(entry.ok()?.file_name().to_str()?.parse().ok()?))
            .collect()
    }

    /// The value of `SAVRION_RUN` among these `NAME=value` entries.
    fn run_in<'a>(mut env: impl Iterator<Item = &'a [u8]>) -> Option<String> {
        let prefix = format!("{}=", super::VAR);
        env.find_map(|e| e.strip_prefix(prefix.as_bytes()))
            .map(|v| String::from_utf8_lossy(v).into_owned())
    }

    #[cfg(target_os = "macos")]
    pub fn one(id: u32) -> Option<Seen> {
        use std::mem::zeroed;
        // SAFETY: the buffers are as large as said, and read only after a complete fill.
        unsafe {
            let mut info: libc::proc_bsdinfo = zeroed();
            let size = size_of::<libc::proc_bsdinfo>() as libc::c_int;
            let got = libc::proc_pidinfo(
                id as libc::c_int,
                libc::PROC_PIDTBSDINFO,
                0,
                (&raw mut info).cast(),
                size,
            );
            // 5: SZOMB, ended and not collected yet.
            if got != size || info.pbi_uid != uid() || info.pbi_status == 5 {
                return None;
            }
            let mut path = vec![0u8; 4096];
            let n = libc::proc_pidpath(id as libc::c_int, path.as_mut_ptr().cast(), path.len() as u32);
            path.truncate(n.max(0) as usize);
            let exe = std::path::Path::new(<std::ffi::OsStr as std::os::unix::ffi::OsStrExt>::from_bytes(&path))
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            Some(Seen {
                id,
                group: info.pbi_pgid,
                start: info.pbi_start_tvsec * 1_000_000 + info.pbi_start_tvusec,
                exe,
                run: environment(id).and_then(|env| run_in(env.iter().map(Vec::as_slice))),
            })
        }
    }

    /// The environment that the program started with, from `KERN_PROCARGS2`: the number of arguments, the path of the
    /// program, zeros, the arguments, then the environment, each ended by a zero.
    #[cfg(target_os = "macos")]
    fn environment(id: u32) -> Option<Vec<Vec<u8>>> {
        use std::ptr::null_mut;
        // SAFETY: the buffers are as large as said, and only the part that was filled is read.
        let all = unsafe {
            let mut most: libc::c_int = 0;
            let mut size = size_of::<libc::c_int>();
            let mut ask = [libc::CTL_KERN, libc::KERN_ARGMAX];
            if libc::sysctl(ask.as_mut_ptr(), 2, (&raw mut most).cast(), &mut size, null_mut(), 0) != 0 {
                return None;
            }
            let mut all = vec![0u8; most.max(0) as usize];
            let mut size = all.len();
            let mut ask = [libc::CTL_KERN, libc::KERN_PROCARGS2, id as libc::c_int];
            if libc::sysctl(ask.as_mut_ptr(), 3, all.as_mut_ptr().cast(), &mut size, null_mut(), 0) != 0 {
                return None;
            }
            all.truncate(size);
            all
        };
        let count = i32::from_ne_bytes(all.get(..4)?.try_into().ok()?).max(0) as usize;
        let rest = &all[4..];
        // The path of the program, then zeros up to the arguments.
        let path = rest.iter().position(|b| *b == 0)?;
        let mut at = path;
        while rest.get(at) == Some(&0) {
            at += 1;
        }
        let mut parts = rest[at..].split(|b| *b == 0);
        for _ in 0..count {
            parts.next()?;
        }
        Some(parts.take_while(|p| !p.is_empty()).map(<[u8]>::to_vec).collect())
    }

    #[cfg(target_os = "macos")]
    pub fn all() -> Vec<Seen> {
        // SAFETY: the buffer is as large as said, and only the part that was filled is read.
        let ids = unsafe {
            let count = libc::proc_listallpids(std::ptr::null_mut(), 0);
            if count <= 0 {
                return vec![];
            }
            // Room for programs that start meanwhile.
            let mut ids = vec![0 as libc::pid_t; count as usize + 64];
            let bytes = (ids.len() * size_of::<libc::pid_t>()) as libc::c_int;
            let got = libc::proc_listallpids(ids.as_mut_ptr().cast(), bytes);
            ids.truncate(got.max(0) as usize);
            ids
        };
        ids.into_iter()
            .filter(|id| *id > 0)
            .filter_map(|id| one(id as u32))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(id: u32, group: u32, start: u64, exe: &str, run: Option<&str>) -> Seen {
        Seen {
            id,
            group,
            start,
            exe: exe.into(),
            run: run.map(Into::into),
        }
    }

    fn run(id: &str, groups: Vec<Leader>) -> Run {
        Run {
            id: id.into(),
            boot: String::new(),
            groups,
        }
    }

    #[test]
    fn only_programs_of_an_old_run_are_chosen() {
        let me = 50;
        let old = [run("old", vec![Leader { id: 100, start: 1000, exe: "node".into() }])];
        let now = [
            // The old agent, its child, and one that left the group with `setsid` but kept the environment.
            seen(100, 100, 1000, "node", Some("old")),
            seen(101, 100, 1001, "bash", None),
            seen(200, 200, 1002, "sleep", Some("old")),
            // This engine and what it started now.
            seen(me, me, 5000, "engine", Some("old")),
            seen(300, 300, 5001, "node", Some("new")),
            // Somebody else's program, and init.
            seen(400, 400, 10, "bash", None),
            seen(1, 1, 0, "init", Some("old")),
        ];
        let ids: Vec<u32> = chosen(&old, &now, me).iter().map(|p| p.id).collect();
        assert_eq!(ids, [100, 101, 200]);
    }

    #[test]
    fn a_reused_id_is_left_alone() {
        let old = [run(
            "old",
            vec![
                Leader { id: 100, start: 1000, exe: "node".into() },
                Leader { id: 200, start: 2000, exe: "codex".into() },
            ],
        )];
        let now = [
            // Another program got id 100 after the old one ended, and leads a group of the same number.
            seen(100, 100, 9000, "node", None),
            seen(101, 100, 9001, "sh", None),
            // Id 200 started at the same moment but is another program: the start time alone doesn't decide.
            seen(200, 200, 2000, "python3", None),
            seen(201, 200, 2001, "sh", None),
        ];
        assert_eq!(chosen(&old, &now, 50), []);
    }

    #[test]
    fn a_member_older_than_its_leader_is_left_alone() {
        let old = [run("old", vec![Leader { id: 100, start: 1000, exe: "node".into() }])];
        let now = [seen(100, 100, 1000, "node", None), seen(90, 100, 999, "sh", None)];
        let ids: Vec<u32> = chosen(&old, &now, 50).iter().map(|p| p.id).collect();
        assert_eq!(ids, [100]);
    }

    #[test]
    fn nothing_is_chosen_without_old_runs() {
        let now = [seen(100, 100, 1000, "node", Some("new"))];
        assert_eq!(chosen(&[], &now, 50), []);
    }

    #[test]
    fn the_list_reads_what_it_wrote() {
        let list = List {
            runs: vec![Run {
                id: "a".into(),
                boot: "b".into(),
                groups: vec![Leader { id: 7, start: 8, exe: "node".into() }],
            }],
        };
        let again: List = serde_json::from_slice(&serde_json::to_vec(&list).unwrap()).unwrap();
        assert_eq!(again.runs[0].groups, list.runs[0].groups);
        assert_eq!(again.runs[0].boot, "b");
        let older: List = serde_json::from_str(r#"{"runs":[{"id":"a"}]}"#).unwrap();
        assert!(older.runs[0].groups.is_empty());
    }

    /// What an agent leaves after a crash: a child in its group, and programs that left the group and their parent.
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    #[test]
    fn programs_of_a_crashed_engine_end_at_the_next_start() {
        use std::process::Stdio;
        let old = format!("test{:016x}", crate::random());
        let line = if cfg!(target_os = "linux") && Path::new("/usr/bin/setsid").exists() {
            "sleep 300 & (/usr/bin/setsid sh -c 'sleep 300 & sleep 300' &); wait"
        } else {
            "sleep 300 & (sh -c 'sleep 300 & sleep 300' &); wait"
        };
        let start = |c: &mut tokio::process::Command| {
            c.as_std_mut()
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .unwrap()
        };
        let mut agent = start(crate::job::command("sh").args(["-c", line]).env(VAR, &old));
        // Not ours to end: it has no mark, and its id is listed with another start time, as an id that came back.
        let mut other = start(crate::job::command("sleep").arg("300"));
        let marked = || sys::all().into_iter().filter(|p| p.run.as_deref() == Some(old.as_str())).count();
        let until = std::time::Instant::now() + std::time::Duration::from_secs(10);
        // A shell may run its last command in its own place, so there are four or five.
        while marked() < 4 && std::time::Instant::now() < until {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        std::thread::sleep(std::time::Duration::from_millis(300));
        let before = marked();
        let (lead, stranger) = (sys::one(agent.id()).unwrap(), sys::one(other.id()).unwrap());
        let runs = [Run {
            id: old.clone(),
            boot: sys::boot(),
            groups: vec![
                Leader { id: lead.id, start: lead.start, exe: lead.exe },
                Leader { id: stranger.id, start: stranger.start + 1, exe: stranger.exe },
            ],
        }];
        let ended = end_old(&runs, &sys::boot());
        let after = marked();
        let spared = sys::one(other.id()).is_some();
        let _ = other.kill();
        let _ = other.wait();
        let _ = agent.wait();
        assert!(before >= 4, "sh, its sleep, and the shell that left with its sleeps: {before}");
        assert_eq!((ended, after), (before, 0));
        assert!(spared);
        // Another boot: nothing of it can still run.
        assert_eq!(end_old(&runs, "another boot"), 0);
    }

    /// Engine, helper and sleeper are this test, started again with another role.
    #[cfg(windows)]
    #[test]
    #[allow(clippy::zombie_processes, reason = "the sleeper is left on purpose, and the test ends it")]
    fn programs_end_when_the_engine_is_killed() {
        use std::io::{BufRead, Write};
        use std::process::Stdio;
        use windows_sys::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
        use windows_sys::Win32::System::Threading::*;
        const ROLE: &str = "SAVRION_TEST_LEFTOVER_ROLE";
        const NAME: &str = "leftovers::tests::programs_end_when_the_engine_is_killed";
        let again = |role: &str, out: Stdio| {
            let mut c = crate::job::command(std::env::current_exe().unwrap());
            let c = c.as_std_mut();
            c.args([NAME, "--exact", "--nocapture", "--test-threads=1"])
                .env(ROLE, role)
                .stdin(Stdio::null())
                .stdout(out)
                .stderr(Stdio::null());
            c.spawn().unwrap()
        };
        match std::env::var(ROLE).as_deref() {
            Ok("sleeper") => {
                std::thread::sleep(std::time::Duration::from_secs(60));
                return;
            }
            Ok(role @ ("engine" | "plain")) => {
                if role == "engine" {
                    assert_eq!(start(Path::new("unused")), None);
                }
                // The plain way, without a `Job`, as Git starts.
                let sleeper = again("sleeper", Stdio::null());
                println!("sleeper {}", sleeper.id());
                std::io::stdout().flush().unwrap();
                std::thread::sleep(std::time::Duration::from_secs(60));
                return;
            }
            _ => {}
        }
        // True if the sleeper of this engine ended after the engine was killed.
        let ends_with = |role: &str| -> bool {
            let mut engine = again(role, Stdio::piped());
            let out = std::io::BufReader::new(engine.stdout.take().unwrap());
            let id: u32 = out
                .lines()
                .map_while(Result::ok)
                // The test harness writes the name of the test on the same line.
                .find_map(|l| l.split("sleeper ").nth(1)?.trim().parse().ok())
                .expect("the engine says which sleeper it started");
            // SAFETY: plain calls; the handle is closed below. Opened while its engine runs, so it's our sleeper.
            unsafe {
                let access = PROCESS_SYNCHRONIZE | PROCESS_TERMINATE;
                let sleeper = OpenProcess(access, 0, id);
                assert!(!sleeper.is_null());
                // As a crash: nothing of the engine runs after this.
                engine.kill().unwrap();
                engine.wait().unwrap();
                let most = if role == "plain" { 1_000 } else { 5_000 };
                let ended = WaitForSingleObject(sleeper, most) == WAIT_OBJECT_0;
                if !ended {
                    TerminateProcess(sleeper, 1);
                    WaitForSingleObject(sleeper, 5_000);
                }
                CloseHandle(sleeper);
                ended
            }
        };
        assert!(!ends_with("plain"), "the test sees the gap without the engine's job");
        assert!(ends_with("engine"));
    }
}
