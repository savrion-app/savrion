//! An agent that still runs after the engine itself is gone without ending it: a crash or a kill. [`start`] runs once when
//! the engine starts, before it starts anything.
//!
//! **Windows** needs nothing here: every agent runs in a [`crate::job::Job`], and Windows ends what is in it when the
//! engine's last handle closes, however the engine ends. The engine itself isn't in such a job on purpose: a sign-in
//! opens the user's browser and Git can too, and those must not end with Savrion.
//!
//! **Linux** has nothing like it without cgroups, so the next engine of the same data folder ends the agents that are
//! left. Only the programs that Savrion started itself as an agent, never what those started: that can be the user's
//! browser, editor or tmux by now, with work in it, and nothing in a program tells those apart. An agent gets SIGTERM
//! first, so it can end its own commands as it does at any other end.
//!
//! A program is only ended when all of this fits, and it's looked at through a pidfd, so the signal can't reach another:
//! - `started.json` in the data folder has its number and the moment it began, written right after Savrion started it,
//!   and this is still the same start of the computer. Two programs never share those three.
//! - Its own environment has the mark of that run: `SAVRION_RUN`, a random id of the run and which data folder it has (the
//!   disk and number of the folder itself). So a list that is damaged, made up or copied from another Savrion points at
//!   nothing. What an agent started has the mark too, and that alone is not enough.
//! - It leads its own process group, as every agent does, and it's a program of this user.
//!
//! Not reached: what an agent started and didn't end itself, an agent that began in the moment before it was written down,
//! and everything on a Linux before 5.3, which has no pidfd. `PR_SET_PDEATHSIG` isn't used: it fires when the starting
//! *thread* ends, and Tokio ends its blocking threads.
//!
//! **macOS: off.** It has no pidfd. A look and a signal are two steps there, and in between the program can end and its
//! number can go to another one. Its own programs also hide their environment, so the mark can't always be read. What would
//! be safe is a small program of Savrion between the engine and each agent, which ends its own child when the engine is
//! gone: the number of a child stays taken until its parent collects it.

use std::path::Path;

/// In the data folder.
pub const FILE: &str = "started.json";

/// Once, when the engine holds its lock and before it starts anything. Ends the agents that an engine before this one
/// left running, and gets ready to clean up after this one. What it says goes in the log.
pub fn start(data: &Path) -> Option<String> {
    #[cfg(target_os = "linux")]
    return linux::start(data);
    #[cfg(not(target_os = "linux"))]
    {
        let _ = data;
        None
    }
}

/// When the engine ends normally, after it ended everything: nothing to clean up the next time.
pub fn finish() {
    #[cfg(target_os = "linux")]
    linux::finish();
}

/// For every program that `job::command` makes.
pub(crate) fn mark(c: &mut tokio::process::Command) {
    #[cfg(target_os = "linux")]
    linux::mark(c);
    #[cfg(not(target_os = "linux"))]
    let _ = c;
}

/// Right after an agent was started. Only for agents: a check or a command can be the user's own editor.
pub(crate) fn agent(child: &tokio::process::Child) {
    #[cfg(target_os = "linux")]
    if let Some(id) = child.id() {
        linux::agent(id);
    }
    #[cfg(not(target_os = "linux"))]
    let _ = child;
}

/// What decides which programs end, apart from the system, so that its tests run everywhere.
#[cfg(any(target_os = "linux", test))]
mod choice {
    use serde::{Deserialize, Serialize};

    #[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
    pub struct List {
        pub runs: Vec<Run>,
    }

    /// One run of an engine that may have left agents.
    #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
    pub struct Run {
        pub id: String,
        /// Which start of the computer this was in. The moments of its agents count from there.
        pub boot: String,
        pub agents: Vec<Agent>,
    }

    /// A program that Savrion started itself.
    #[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
    pub struct Agent {
        pub id: u32,
        /// Clock ticks since the computer started.
        pub start: u64,
    }

    /// The value of `SAVRION_RUN`. `place`: the disk and number of the data folder.
    pub fn mark_of(run: &str, place: &str) -> String {
        format!("{run}.{place}")
    }

    /// A program of this user as the system knows it now. One that ended and that nobody collected yet isn't there.
    #[derive(Debug, Clone, PartialEq)]
    pub struct Seen {
        pub id: u32,
        pub group: u32,
        pub start: u64,
        /// Its `SAVRION_RUN`.
        pub mark: Option<String>,
    }

    /// Where and what this engine is.
    pub struct Here<'a> {
        pub place: &'a str,
        pub boot: &'a str,
        pub me: u32,
        /// The mark this engine was started with. If it's an old run's, Savrion itself was opened from something that the
        /// old engine started, such as a command of an agent. That agent may still work with it, so nothing ends.
        pub mine: Option<&'a str>,
    }

    /// The agents of these runs that still are what Savrion started. `look`: the program with this number now.
    pub fn chosen(runs: &[Run], here: &Here, look: impl Fn(u32) -> Option<Seen>) -> Vec<Seen> {
        if runs
            .iter()
            .any(|r| here.mine == Some(&mark_of(&r.id, here.place)))
        {
            return vec![];
        }
        let mut all = vec![];
        for run in runs
            .iter()
            .filter(|r| !here.boot.is_empty() && r.boot == here.boot)
        {
            let mark = mark_of(&run.id, here.place);
            for agent in run.agents.iter().filter(|a| a.id > 1 && a.id != here.me) {
                let same = |p: &Seen| {
                    p.id == agent.id
                        && p.start == agent.start
                        && p.group == p.id
                        && p.mark.as_deref() == Some(&mark)
                };
                all.extend(look(agent.id).filter(same));
            }
        }
        all
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use super::FILE;
    use super::choice::{Agent, Here, List, Run, Seen, chosen, mark_of};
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

    pub fn read(data: &Path) -> Result<List, String> {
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

    /// Another one after every start of the computer. Empty when the system doesn't say, and then nothing ends.
    fn boot() -> String {
        let said = std::fs::read_to_string("/proc/sys/kernel/random/boot_id");
        said.unwrap_or_default().trim().into()
    }

    pub fn start(data: &Path) -> Option<String> {
        let place = match place(data) {
            Ok(place) => place,
            Err(e) => {
                return Some(format!(
                    "The data folder couldn't be looked at, so no agent of an earlier engine was ended: {e}"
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
        list.runs.push(Run {
            id: run.clone(),
            boot: boot(),
            agents: vec![],
        });
        let saved = write(data, &list);
        let ended = end_old(&old, &place, std::env::var(VAR).ok().as_deref());
        list.runs.retain(|r| r.id == run);
        let cleaned = write(data, &list);
        let mut said = vec![];
        if let Some(e) = unread {
            said.push(format!(
                "{FILE} couldn't be read, so no agent of an earlier engine was ended: {e}"
            ));
        }
        if ended > 0 {
            said.push(format!(
                "Ended {ended} agents that an earlier engine started and left running."
            ));
        }
        if let Err(e) = saved.and(cleaned) {
            said.push(format!(
                "{FILE} couldn't be saved. After a crash, an agent that this engine started may go on: {e}"
            ));
        }
        (!said.is_empty()).then(|| said.join(" "))
    }

    /// Ends the agents these runs left, and returns how many got the signal.
    pub fn end_old(runs: &[Run], place: &str, mine: Option<&str>) -> usize {
        let here = Here {
            place,
            boot: &boot(),
            me: std::process::id(),
            mine,
        };
        end(chosen(runs, &here, one))
    }

    /// Changes what is listed of this run.
    fn change(how: impl FnOnce(&mut List, &str)) {
        if let Some(now) = NOW.get() {
            let _one = WRITE.lock().unwrap_or_else(|e| e.into_inner());
            if let Ok(mut list) = read(&now.data) {
                how(&mut list, &now.run);
                // Without it an agent goes on after a crash, as it did before. No reason to stop one that works.
                let _ = write(&now.data, &list);
            }
        }
    }

    pub fn finish() {
        change(|list, run| list.runs.retain(|r| r.id != run));
    }

    pub fn mark(c: &mut tokio::process::Command) {
        if let Some(now) = NOW.get() {
            c.env(VAR, &now.mark);
        }
    }

    /// Its number can't have gone to another program yet: the caller still has the child, which nobody collected.
    pub fn agent(id: u32) {
        let Some(new) = one(id) else {
            return;
        };
        change(|list, run| {
            if let Some(run) = list.runs.iter_mut().find(|r| r.id == run) {
                run.agents
                    .retain(|a| one(a.id).is_some_and(|p| p.start == a.start));
                run.agents.push(Agent {
                    id,
                    start: new.start,
                });
            }
        });
    }

    /// How long a program gets after SIGTERM, and then after SIGKILL. As in `job_unix.rs`.
    const GRACE: Duration = Duration::from_millis(400);
    const GONE: Duration = Duration::from_millis(500);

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

    /// The same program still runs under this number, and it's still what it was when it was chosen.
    fn same(p: &Seen) -> bool {
        one(p.id).as_ref() == Some(p)
    }

    /// The signal goes only to the program that was looked at.
    fn signal(p: &Seen, signal: libc::c_int) -> bool {
        // SAFETY: plain system calls. The pidfd is closed below.
        unsafe {
            let fd = libc::syscall(libc::SYS_pidfd_open, p.id as libc::pid_t, 0) as libc::c_int;
            if fd < 0 {
                // It's gone, or this is a Linux before 5.3. Without a pidfd nothing is certain, so nothing ends.
                return false;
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

    pub fn one(id: u32) -> Option<Seen> {
        use std::os::unix::fs::MetadataExt;
        let folder = format!("/proc/{id}");
        // SAFETY: a plain call without pointers.
        if std::fs::metadata(&folder).ok()?.uid() != unsafe { libc::getuid() } {
            return None;
        }
        let stat = std::fs::read_to_string(format!("{folder}/stat")).ok()?;
        // The name in brackets can hold spaces and brackets itself.
        let (_, rest) = stat.rsplit_once(')')?;
        let fields: Vec<&str> = rest.split_whitespace().collect();
        if matches!(fields.first(), Some(&"Z" | &"X" | &"x")) {
            return None;
        }
        let prefix = format!("{VAR}=");
        let mark = std::fs::read(format!("{folder}/environ"))
            .ok()
            .and_then(|env| {
                let its = env
                    .split(|b| *b == 0)
                    .find_map(|e| e.strip_prefix(prefix.as_bytes()));
                its.map(|v| String::from_utf8_lossy(v).into_owned())
            });
        Some(Seen {
            id,
            group: fields.get(2)?.parse().ok()?,
            start: fields.get(19)?.parse().ok()?,
            mark,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::choice::{Agent, Here, List, Run, Seen, chosen, mark_of};

    /// The data folder of this test: a disk and the number of a folder.
    const HERE: &str = "10.2a";
    const BOOT: &str = "this-boot";

    fn seen(id: u32, group: u32, start: u64, mark: Option<&str>) -> Seen {
        Seen {
            id,
            group,
            start,
            mark: mark.map(Into::into),
        }
    }

    fn run(id: &str, agents: &[(u32, u64)]) -> Run {
        let agents = agents.iter().map(|(id, start)| Agent {
            id: *id,
            start: *start,
        });
        Run {
            id: id.into(),
            boot: BOOT.into(),
            agents: agents.collect(),
        }
    }

    fn here(mine: Option<&str>) -> Here<'_> {
        Here {
            place: HERE,
            boot: BOOT,
            me: 50,
            mine,
        }
    }

    fn ends_at(runs: &[Run], here: &Here, now: &[Seen]) -> Vec<u32> {
        let look = |id| now.iter().find(|p| p.id == id).cloned();
        let all = chosen(runs, here, look);
        all.iter().map(|p| p.id).collect()
    }

    fn ends(runs: &[Run], now: &[Seen]) -> Vec<u32> {
        ends_at(runs, &here(None), now)
    }

    /// What an agent opened has its mark, and can be the user's own work by now.
    #[test]
    fn only_the_agent_itself_ends_and_never_what_it_opened() {
        let (old, new) = (mark_of("old", HERE), mark_of("new", HERE));
        let now = [
            seen(100, 100, 1000, Some(&old)),
            // An editor in the group of the agent, a browser with `setsid`, and one that lost the mark.
            seen(101, 100, 1001, Some(&old)),
            seen(200, 200, 1002, Some(&old)),
            seen(102, 100, 1003, None),
            // This engine and the agent it started now.
            seen(50, 50, 5000, Some(&old)),
            seen(300, 300, 5001, Some(&new)),
            // The user's own Claude, and init.
            seen(400, 400, 10, None),
            seen(1, 1, 0, Some(&old)),
        ];
        assert_eq!(ends(&[run("old", &[(100, 1000)])], &now), [100]);
        // Also when a list names all of them: each has to fit by itself.
        let all = [
            (101, 1001),
            (102, 1003),
            (50, 5000),
            (300, 5001),
            (400, 10),
            (1, 0),
        ];
        assert_eq!(ends(&[run("old", &all)], &now), Vec::<u32>::new());
        assert_eq!(ends(&[run("old", &[])], &now), Vec::<u32>::new());
        assert_eq!(ends(&[], &now), Vec::<u32>::new());
    }

    /// The number of the old agent went to another program, or the computer was started again since.
    #[test]
    fn a_reused_number_is_left_alone() {
        let old = mark_of("old", HERE);
        let runs = [run("old", &[(100, 1000)])];
        for now in [
            seen(100, 100, 9000, None),
            seen(100, 100, 1000, None),
            // A browser that an agent of the same run opened.
            seen(100, 100, 9000, Some(&old)),
        ] {
            assert_eq!(ends(&runs, &[now]), Vec::<u32>::new());
        }
        let same = [seen(100, 100, 1000, Some(&old))];
        assert_eq!(ends(&runs, &same), [100]);
        for boot in ["another-boot", ""] {
            let mut runs = runs.clone();
            runs[0].boot = boot.into();
            assert_eq!(ends(&runs, &same), Vec::<u32>::new());
            // Nor when the system doesn't say which start this is.
            let here = Here { boot, ..here(None) };
            if boot.is_empty() {
                assert_eq!(ends_at(&runs, &here, &same), Vec::<u32>::new());
            }
        }
    }

    /// A second Savrion with another data folder runs. Its `started.json` was copied here with the rest of its folder,
    /// or somebody wrote its run in ours by hand.
    #[test]
    fn a_list_from_another_savrion_ends_nothing_of_it() {
        let other = mark_of("theirs", "10.2b");
        let now = [seen(100, 100, 1000, Some(&other))];
        for made_up in ["theirs", "theirs.10.2b", "", ".", "theirs.10"] {
            let runs = [run(made_up, &[(100, 1000)])];
            assert_eq!(ends(&runs, &now), Vec::<u32>::new(), "{made_up}");
        }
        let there = Here {
            place: "10.2b",
            ..here(None)
        };
        assert_eq!(
            ends_at(&[run("theirs", &[(100, 1000)])], &there, &now),
            [100]
        );
    }

    /// Savrion was opened again by a command of an agent, which still works.
    #[test]
    fn a_savrion_opened_by_an_old_agent_does_not_end_it() {
        let old = mark_of("old", HERE);
        let now = [seen(40, 40, 900, Some(&old)), seen(50, 50, 901, Some(&old))];
        let runs = [run("old", &[(40, 900)])];
        assert_eq!(ends_at(&runs, &here(Some(&old)), &now), Vec::<u32>::new());
        assert_eq!(ends_at(&runs, &here(Some("another")), &now), [40]);
    }

    #[test]
    fn the_list_reads_what_it_wrote_and_refuses_the_rest() {
        let list = List {
            runs: vec![run("a", &[(7, 8)])],
        };
        let text = serde_json::to_string(&list).unwrap();
        assert_eq!(
            text,
            r#"{"runs":[{"id":"a","boot":"this-boot","agents":[{"id":7,"start":8}]}]}"#
        );
        assert_eq!(serde_json::from_str::<List>(&text).unwrap(), list);
        for damaged in [
            "",
            "\0\0\0",
            r#"{"runs":[{"id":"#,
            "{}",
            r#"{"runs":[7]}"#,
            r#"{"runs":[{"id":"a"}]}"#,
            "[]x",
        ] {
            assert!(
                serde_json::from_str::<List>(damaged).is_err(),
                "{damaged:?}"
            );
        }
    }

    /// A whole crash with real programs, all of them this test, started again in other roles: an engine starts an agent,
    /// the agent opens an editor in its own group and a browser with `setsid`, and the engine is killed. The next engine
    /// ends the agent and nothing else.
    #[cfg(target_os = "linux")]
    #[tokio::test]
    #[allow(
        clippy::zombie_processes,
        reason = "what is left on purpose is the test"
    )]
    async fn the_agent_of_a_crashed_engine_ends_at_the_next_start_and_the_users_programs_do_not() {
        use super::linux::{VAR, end_old, one, place, read};
        use std::process::Stdio;
        use std::time::{Duration, Instant};
        const ROLE: &str = "SAVRION_TEST_LEFTOVER_ROLE";
        const DATA: &str = "SAVRION_TEST_LEFTOVER_DATA";
        const NAME: &str = "leftovers::tests::the_agent_of_a_crashed_engine_ends_at_the_next_start_and_the_users_programs_do_not";
        let again = |mut c: tokio::process::Command, role: &str, data: &std::path::Path| {
            c.args([NAME, "--exact", "--nocapture", "--test-threads=1"])
                .env(ROLE, role)
                .env(DATA, data)
                .kill_on_drop(false)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            c
        };
        let me = std::env::current_exe().unwrap();
        // As an agent starts a program: it knows nothing of Savrion, and passes on what it has.
        let plain = || crate::job::command_for_session(&me);
        let says = |data: &std::path::Path, role: &str| {
            let new = data.join(format!("{role}.new"));
            std::fs::write(&new, std::process::id().to_string()).unwrap();
            std::fs::rename(new, data.join(role)).unwrap();
        };
        // None of them outlives the test for long, also when it fails.
        let long = Duration::from_secs(40);
        if let Ok(role) = std::env::var(ROLE) {
            let data = std::path::PathBuf::from(std::env::var_os(DATA).unwrap());
            match role.as_str() {
                "engine" => {
                    assert_eq!(super::start(&data), None);
                    let child = again(crate::job::command(&me), "agent", &data)
                        .spawn()
                        .unwrap();
                    super::agent(&child);
                    // A check of the user is marked too, and isn't an agent.
                    let _check = again(crate::job::command(&me), "check", &data)
                        .spawn()
                        .unwrap();
                    says(&data, &role);
                    std::thread::sleep(long);
                }
                "agent" => {
                    let _editor = again(plain(), "editor", &data).spawn().unwrap();
                    let _browser = again(plain(), "browser", &data).spawn().unwrap();
                    says(&data, &role);
                    std::thread::sleep(long);
                }
                _ => {
                    if role == "browser" {
                        // SAFETY: a plain call without pointers.
                        assert!(unsafe { libc::setsid() } > 0);
                    }
                    says(&data, &role);
                    std::thread::sleep(long);
                }
            }
            return;
        }
        let (data, copy) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let mut first = plain();
        first.env_remove(VAR);
        let mut engine = again(first, "engine", data.path()).spawn().unwrap();
        let roles = ["engine", "agent", "check", "editor", "browser"];
        let until = Instant::now() + Duration::from_secs(20);
        while !roles.iter().all(|r| data.path().join(r).exists()) && Instant::now() < until {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let id = |role: &str| -> u32 {
            let said = std::fs::read_to_string(data.path().join(role));
            said.unwrap_or_else(|e| panic!("{role}: {e}"))
                .parse()
                .unwrap()
        };
        let ids = roles.map(id);
        let marked = ids.map(|id| one(id).and_then(|p| p.mark).is_some());
        // As a crash: nothing of the engine runs after this.
        engine.kill().await.unwrap();
        let runs = read(data.path()).unwrap().runs;
        let (here, there) = (place(data.path()).unwrap(), place(copy.path()).unwrap());
        let mark = mark_of(&runs[0].id, &here);
        let alive = || ids.map(|id| one(id).is_some());
        // The same list in a copy of the folder, and an engine that the agent itself started.
        let (copied, inside) = (
            end_old(&runs, &there, None),
            end_old(&runs, &here, Some(&mark)),
        );
        let before = alive();
        let ended = end_old(&runs, &here, None);
        // It was asked to end by now, as `ended` says. Linux takes its environment away a moment before the program itself,
        // so it can still be seen here.
        let until = Instant::now() + Duration::from_secs(5);
        while one(ids[1]).is_some() && Instant::now() < until {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let after = alive();
        for id in ids {
            // Only those that are still the ones of this test, by the mark of this very run.
            if one(id).is_some_and(|p| p.mark.as_deref() == Some(&mark)) {
                // SAFETY: a plain call without pointers.
                unsafe { libc::kill(id as libc::pid_t, libc::SIGKILL) };
            }
        }
        assert_eq!(runs.len(), 1);
        assert_eq!(
            runs[0].agents.iter().map(|a| a.id).collect::<Vec<_>>(),
            [ids[1]]
        );
        assert_eq!(
            marked,
            [false, true, true, true, true],
            "all have the mark, also the browser"
        );
        assert_eq!((copied, inside, ended), (0, 0, 1));
        assert_eq!(before, [false, true, true, true, true]);
        assert_eq!(after, [false, false, true, true, true]);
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
