//! What agents started, after the engine itself is gone without ending it: a crash or a kill. [`start`] runs once when
//! the engine starts, before it starts anything.
//!
//! **Windows** needs nothing here: every agent runs in a [`crate::job::Job`], and Windows ends what is in it when the
//! engine's last handle closes, however the engine ends. The engine itself isn't in such a job on purpose: a sign-in
//! opens the user's browser and Git can too, and those must not end with Savrion.
//!
//! **Linux and macOS** have nothing like it without cgroups, so the next engine of the same data folder cleans up:
//! - Every program that [`crate::job::command`] makes gets `SAVRION_RUN` in its environment, and passes it on to what it
//!   starts, also to programs that leave our process groups (`setsid`, a double fork). It holds a random id of this run
//!   of the engine and which data folder it has (the disk and number of the folder itself).
//! - `started.json` in the data folder lists the runs that didn't end cleanly.
//! - The next engine holds `engine.lock`, so the old one is gone. It ends the programs with the mark of a listed run and
//!   of this very folder, and what is in a process group that such a program leads.
//!
//! **The proof is in the program, never in the file.** The file only says which runs may be cleaned up. No process ids
//! are kept, so one that came back for another program means nothing. A file that is damaged, made up or copied from
//! another Savrion's folder can't point at anything: a mark of another folder never fits. On Linux the check and the
//! signal go through a pidfd, so the id can't change in between either.
//!
//! Not marked, and so never ended: sign-ins, which open the user's browser ([`crate::job::command_apart`]), and what the
//! user starts in a terminal of Savrion, which can go on by the user's wish (tmux).
//!
//! Not covered: a program that removed `SAVRION_RUN` from its environment *and* leads or shares no group with one that
//! has it. A program whose environment macOS doesn't show. A program of another user. What the engine started without
//! `job::command` (its own short Git calls). A process that a service started for us. `PR_SET_PDEATHSIG` isn't used: it
//! fires when the starting *thread* ends, and Tokio ends its blocking threads.

use std::path::Path;

/// In the data folder.
pub const FILE: &str = "started.json";

/// Once, when the engine holds its lock and before it starts anything. Ends what an engine before this one left
/// running, and gets ready to clean up after this one. What it says goes in the log.
pub fn start(data: &Path) -> Option<String> {
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    return unix::start(data);
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        let _ = data;
        None
    }
}

/// When the engine ends normally, after it ended everything: nothing to clean up the next time.
pub fn finish() {
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    unix::finish();
}

/// For every program that `job::command` makes.
pub(crate) fn mark(c: &mut tokio::process::Command) {
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    unix::mark(c);
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    let _ = c;
}

/// What decides which programs end, apart from the system, so that its tests run everywhere.
#[cfg(any(target_os = "linux", target_os = "macos", test))]
mod choice {
    use serde::{Deserialize, Serialize};

    #[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
    pub struct List {
        pub runs: Vec<Run>,
    }

    /// One run of an engine that may have left programs.
    #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
    pub struct Run {
        pub id: String,
    }

    /// The value of `SAVRION_RUN`. `place`: the disk and number of the data folder.
    pub fn mark_of(run: &str, place: &str) -> String {
        format!("{run}.{place}")
    }

    /// A program of this user as the system lists it now. Ended programs that nobody collected yet aren't listed.
    #[derive(Debug, Clone, PartialEq)]
    pub struct Seen {
        pub id: u32,
        pub group: u32,
        /// Linux: clock ticks since the boot. macOS: microseconds since 1970.
        pub start: u64,
        /// Its `SAVRION_RUN`.
        pub mark: Option<String>,
    }

    /// What ends: programs with the mark of an old run of this folder, and the members of a group that one of them leads.
    /// Only a program itself, or the one that started it, puts it in a group, and only within its session.
    ///
    /// `mine`: the mark this engine was started with. If it's an old run's, Savrion itself was opened from something that
    /// the old engine started, such as a command of an agent. Its window and all else here then has that mark too, so
    /// nothing ends.
    pub fn chosen(
        runs: &[Run],
        place: &str,
        now: &[Seen],
        me: u32,
        mine: Option<&str>,
    ) -> Vec<Seen> {
        let marks: Vec<String> = runs.iter().map(|r| mark_of(&r.id, place)).collect();
        let old = |mark: Option<&str>| mark.is_some_and(|m| marks.iter().any(|o| o == m));
        if old(mine) {
            return vec![];
        }
        let leads: Vec<&Seen> = now
            .iter()
            .filter(|p| p.id == p.group && old(p.mark.as_deref()))
            .collect();
        now.iter()
            .filter(|p| p.id > 1 && p.id != me)
            .filter(|p| {
                old(p.mark.as_deref())
                    || leads.iter().any(|l| p.group == l.id && p.start >= l.start)
            })
            .cloned()
            .collect()
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
mod unix {
    use super::FILE;
    use super::choice::{List, Run, Seen, chosen, mark_of};
    use std::path::{Path, PathBuf};
    use std::sync::{Mutex, OnceLock};
    use std::time::{Duration, Instant};

    /// In the environment of every program that the engine starts for an agent.
    pub const VAR: &str = "SAVRION_RUN";

    struct Now {
        data: PathBuf,
        run: String,
        mark: String,
    }

    static NOW: OnceLock<Now> = OnceLock::new();
    /// Around every change of the file.
    static WRITE: Mutex<()> = Mutex::new(());

    fn read(data: &Path) -> Result<List, String> {
        match std::fs::read(data.join(FILE)) {
            Ok(bytes) => serde_json::from_slice(&bytes).map_err(|e| e.to_string()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(List::default()),
            Err(e) => Err(e.to_string()),
        }
    }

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

    /// Which folder this is: the disk and the number of the folder on it. A copy of the folder has another number, also
    /// while the first one is in use, and a moved one keeps it.
    pub fn place(data: &Path) -> std::io::Result<String> {
        use std::os::unix::fs::MetadataExt;
        let it = std::fs::metadata(data)?;
        Ok(format!("{:x}.{:x}", it.dev(), it.ino()))
    }

    pub fn start(data: &Path) -> Option<String> {
        let place = match place(data) {
            Ok(place) => place,
            Err(e) => {
                return Some(format!(
                    "The data folder couldn't be looked at, so nothing of an earlier engine was ended: {e}"
                ));
            }
        };
        let run = format!("{:016x}{:016x}", crate::random(), crate::random());
        let _one = WRITE.lock().unwrap_or_else(|e| e.into_inner());
        let (mut list, unread) = match read(data) {
            Ok(list) => (list, None),
            Err(e) => (List::default(), Some(e)),
        };
        let _ = NOW.set(Now {
            data: data.to_owned(),
            run: run.clone(),
            mark: mark_of(&run, &place),
        });
        // Old runs stay listed until they're cleaned up: a crash in between leaves them for the next start.
        let old = list.runs.clone();
        list.runs.push(Run { id: run.clone() });
        let saved = write(data, &list);
        let ended = end_old(&old, &place, std::env::var(VAR).ok().as_deref());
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
    pub fn end_old(runs: &[Run], place: &str, mine: Option<&str>) -> usize {
        if runs.is_empty() {
            return 0;
        }
        end(chosen(runs, place, &all(), std::process::id(), mine))
    }

    pub fn finish() {
        if let Some(now) = NOW.get() {
            let _one = WRITE.lock().unwrap_or_else(|e| e.into_inner());
            if let Ok(mut list) = read(&now.data) {
                list.runs.retain(|r| r.id != now.run);
                let _ = write(&now.data, &list);
            }
        }
    }

    pub fn mark(c: &mut tokio::process::Command) {
        if let Some(now) = NOW.get() {
            c.env(VAR, &now.mark);
        }
    }

    /// How long a program gets after SIGTERM, and then after SIGKILL. As in `job_unix.rs`.
    const GRACE: Duration = Duration::from_millis(400);
    const GONE: Duration = Duration::from_millis(500);

    fn uid() -> u32 {
        // SAFETY: a plain call without pointers.
        unsafe { libc::getuid() }
    }

    /// Asks them to end, waits a moment, and then ends them. How many got the first signal.
    fn end(chosen: Vec<Seen>) -> usize {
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
        let mark = std::fs::read(format!("{folder}/environ"))
            .ok()
            .and_then(|env| run_in(env.split(|b| *b == 0)));
        Some(Seen {
            id,
            group,
            start,
            mark,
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
        let prefix = format!("{VAR}=");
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
            Some(Seen {
                id,
                group: info.pbi_pgid,
                start: info.pbi_start_tvsec * 1_000_000 + info.pbi_start_tvusec,
                mark: environment(id).and_then(|env| run_in(env.iter().map(Vec::as_slice))),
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
            if libc::sysctl(
                ask.as_mut_ptr(),
                2,
                (&raw mut most).cast(),
                &mut size,
                null_mut(),
                0,
            ) != 0
            {
                return None;
            }
            let mut all = vec![0u8; most.max(0) as usize];
            let mut size = all.len();
            let mut ask = [libc::CTL_KERN, libc::KERN_PROCARGS2, id as libc::c_int];
            if libc::sysctl(
                ask.as_mut_ptr(),
                3,
                all.as_mut_ptr().cast(),
                &mut size,
                null_mut(),
                0,
            ) != 0
            {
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
        Some(
            parts
                .take_while(|p| !p.is_empty())
                .map(<[u8]>::to_vec)
                .collect(),
        )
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
    use super::choice::{List, Run, Seen, chosen, mark_of};

    /// The data folder of this test: a disk and the number of a folder.
    const HERE: &str = "10.2a";

    fn seen(id: u32, group: u32, start: u64, mark: Option<&str>) -> Seen {
        Seen {
            id,
            group,
            start,
            mark: mark.map(Into::into),
        }
    }

    fn runs(ids: &[&str]) -> Vec<Run> {
        ids.iter().map(|id| Run { id: (*id).into() }).collect()
    }

    fn ends(runs: &[Run], now: &[Seen]) -> Vec<u32> {
        chosen(runs, HERE, now, 50, None)
            .iter()
            .map(|p| p.id)
            .collect()
    }

    #[test]
    fn only_programs_of_an_old_run_are_chosen() {
        let (old, new) = (mark_of("old", HERE), mark_of("new", HERE));
        let now = [
            // The old agent, its child that lost the mark, and one that left the group with `setsid`.
            seen(100, 100, 1000, Some(&old)),
            seen(101, 100, 1001, None),
            seen(200, 200, 1002, Some(&old)),
            // This engine and what it started now.
            seen(50, 50, 5000, Some(&old)),
            seen(300, 300, 5001, Some(&new)),
            // The user's own Claude, and init.
            seen(400, 400, 10, None),
            seen(1, 1, 0, Some(&old)),
        ];
        assert_eq!(ends(&runs(&["old"]), &now), [100, 101, 200]);
        assert_eq!(ends(&[], &now), Vec::<u32>::new());
    }

    /// The ids of the old programs came back for others: nothing of a program but its own mark counts.
    #[test]
    fn a_reused_id_is_left_alone() {
        let now = [
            seen(100, 100, 9000, None),
            seen(101, 100, 9001, None),
            seen(200, 200, 2000, Some("x")),
        ];
        assert_eq!(ends(&runs(&["old"]), &now), Vec::<u32>::new());
    }

    /// Marked, but only a member of a group that somebody else leads, as after `exec` into the user's own shell job.
    #[test]
    fn a_group_of_somebody_else_is_left_alone() {
        let old = mark_of("old", HERE);
        let now = [
            seen(100, 100, 1000, None),
            seen(101, 100, 1001, Some(&old)),
            seen(102, 100, 1002, None),
        ];
        assert_eq!(ends(&runs(&["old"]), &now), [101]);
        // And nothing older than the one that leads.
        let now = [seen(100, 100, 1000, Some(&old)), seen(90, 100, 999, None)];
        assert_eq!(ends(&runs(&["old"]), &now), [100]);
    }

    /// A second Savrion with another data folder runs. Its `started.json` was copied here with the rest of its folder,
    /// or somebody wrote its run in ours by hand.
    #[test]
    fn a_list_from_another_savrion_ends_nothing_of_it() {
        let other = mark_of("theirs", "10.2b");
        let now = [
            seen(100, 100, 1000, Some(&other)),
            seen(101, 100, 1001, None),
        ];
        for made_up in ["theirs", "theirs.10.2b", "", ".", "theirs.10"] {
            assert_eq!(
                ends(&runs(&[made_up]), &now),
                Vec::<u32>::new(),
                "{made_up}"
            );
        }
        assert_eq!(chosen(&runs(&["theirs"]), "10.2b", &now, 50, None).len(), 2);
    }

    /// Savrion was opened again by a command of an agent, so its own window has the old mark.
    #[test]
    fn a_savrion_opened_by_an_old_program_does_not_end_itself() {
        let old = mark_of("old", HERE);
        let now = [seen(40, 40, 900, Some(&old)), seen(50, 50, 901, Some(&old))];
        let runs = runs(&["old"]);
        assert_eq!(chosen(&runs, HERE, &now, 50, Some(&old)), []);
        assert_eq!(chosen(&runs, HERE, &now, 50, Some("another")).len(), 1);
    }

    #[test]
    fn the_list_reads_what_it_wrote_and_refuses_the_rest() {
        let list = List { runs: runs(&["a"]) };
        let text = serde_json::to_string(&list).unwrap();
        assert_eq!(text, r#"{"runs":[{"id":"a"}]}"#);
        assert_eq!(serde_json::from_str::<List>(&text).unwrap(), list);
        for damaged in [
            "",
            "\0\0\0",
            r#"{"runs":[{"id":"#,
            "{}",
            r#"{"runs":[7]}"#,
            "[]x",
        ] {
            assert!(
                serde_json::from_str::<List>(damaged).is_err(),
                "{damaged:?}"
            );
        }
    }

    /// What an agent leaves after a crash, with real programs: this test, started again in other roles. Not `sh` and
    /// `sleep`: macOS doesn't show the environment of its own programs.
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    #[test]
    #[allow(
        clippy::zombie_processes,
        reason = "what is left on purpose is the test"
    )]
    fn programs_of_a_crashed_engine_end_at_the_next_start() {
        use super::unix::{VAR, all, end_old, one, place};
        use std::process::{Child, Stdio};
        use std::time::{Duration, Instant};
        const ROLE: &str = "SAVRION_TEST_LEFTOVER_ROLE";
        const NAME: &str = "leftovers::tests::programs_of_a_crashed_engine_end_at_the_next_start";
        let again = |role: &str, mark: Option<&str>| -> Child {
            let mut c = crate::job::command(std::env::current_exe().unwrap());
            let c = c.as_std_mut();
            c.args([NAME, "--exact", "--nocapture", "--test-threads=1"])
                .env(ROLE, role)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            if role != "agent" && role != "other" {
                // In the group of the one that starts it, as what an agent starts.
                std::os::unix::process::CommandExt::process_group(c, unsafe { libc::getpgrp() });
            }
            match mark {
                Some(mark) => c.env(VAR, mark),
                None => c.env_remove(VAR),
            };
            c.spawn().unwrap()
        };
        let long = Duration::from_secs(60);
        if let Ok(role) = std::env::var(ROLE) {
            let mine = std::env::var(VAR).ok();
            match role.as_str() {
                "agent" => {
                    again("sleeper", mine.as_deref());
                    // It lost the mark, and is still in the group.
                    again("sleeper", None);
                    again("apart", mine.as_deref());
                }
                "apart" => {
                    // SAFETY: a plain call without pointers.
                    assert!(unsafe { libc::setsid() } > 0);
                    again("sleeper", mine.as_deref());
                }
                _ => {}
            }
            std::thread::sleep(long);
            return;
        }
        let (here, copy) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let (here, copy) = (place(here.path()).unwrap(), place(copy.path()).unwrap());
        assert_ne!(here, copy);
        let run = format!("test{:016x}", crate::random());
        let mark = mark_of(&run, &here);
        let mut agent = again("agent", Some(&mark));
        // Not ours to end: a program without the mark, and one of a Savrion with another folder.
        let mut other = again("other", None);
        let theirs = mark_of(&run, &copy);
        let mut second = again("other", Some(&theirs));
        let group = agent.id();
        let left = || {
            let ours = |p: &Seen| p.mark.as_deref() == Some(mark.as_str()) || p.group == group;
            all().into_iter().filter(ours).count()
        };
        let until = Instant::now() + Duration::from_secs(20);
        while left() < 5 && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(20));
        }
        let before = left();
        let runs = runs(&[&run]);
        // Started from one of them: nothing ends.
        let spared = end_old(&runs, &here, Some(&mark));
        let ended = end_old(&runs, &here, None);
        let _ = agent.wait();
        let after = left();
        let alive = [one(other.id()).is_some(), one(second.id()).is_some()];
        for child in [&mut other, &mut second] {
            let _ = child.kill();
            let _ = child.wait();
        }
        assert_eq!(before, 5, "the agent, its two, the one apart and its own");
        assert_eq!((spared, ended, after), (0, 5, 0));
        assert_eq!(alive, [true, true]);
    }

    /// Windows: what an agent started ends when the engine is killed, by the job of the agent. What has no job goes on,
    /// such as the browser that a sign-in opened. Engine and sleeper are this test, started again in another role.
    #[cfg(windows)]
    #[tokio::test]
    #[allow(
        clippy::zombie_processes,
        reason = "the sleeper is left on purpose, and the test ends it"
    )]
    async fn agents_end_when_the_engine_is_killed_and_a_browser_does_not() {
        use std::io::{BufRead, Write};
        use std::process::Stdio;
        use windows_sys::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
        use windows_sys::Win32::System::Threading::*;
        const ROLE: &str = "SAVRION_TEST_LEFTOVER_ROLE";
        const NAME: &str =
            "leftovers::tests::agents_end_when_the_engine_is_killed_and_a_browser_does_not";
        let again = |role: &str, out: Stdio| {
            let mut c = crate::job::command(std::env::current_exe().unwrap());
            c.args([NAME, "--exact", "--nocapture", "--test-threads=1"])
                .env(ROLE, role)
                .kill_on_drop(false)
                .stdin(Stdio::null())
                .stdout(out)
                .stderr(Stdio::null());
            c
        };
        let long = std::time::Duration::from_secs(60);
        match std::env::var(ROLE).as_deref() {
            Ok("sleeper") => {
                std::thread::sleep(long);
                return;
            }
            Ok(role @ ("agent" | "browser")) => {
                let data = tempfile::tempdir().unwrap();
                assert_eq!(super::start(data.path()), None);
                let sleeper = again("sleeper", Stdio::null()).spawn().unwrap();
                let _job = (role == "agent").then(|| crate::job::Job::new(&sleeper).unwrap());
                println!("sleeper {}", sleeper.id().unwrap());
                std::io::stdout().flush().unwrap();
                std::thread::sleep(long);
                return;
            }
            _ => {}
        }
        // True if the sleeper of this engine ended after the engine was killed.
        let ends_with = |role: &str| -> bool {
            let mut engine = again(role, Stdio::piped());
            let mut engine = engine.as_std_mut().spawn().unwrap();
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
                let most = if role == "browser" { 1_000 } else { 5_000 };
                let ended = WaitForSingleObject(sleeper, most) == WAIT_OBJECT_0;
                if !ended {
                    TerminateProcess(sleeper, 1);
                    WaitForSingleObject(sleeper, 5_000);
                }
                CloseHandle(sleeper);
                ended
            }
        };
        assert!(ends_with("agent"));
        assert!(!ends_with("browser"));
    }
}
