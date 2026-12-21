//! Jobs on Linux and macOS. [`super::command`] starts every program as the leader of its own process group, so what it
//! starts is in that group too. A job is that group, plus everything below its programs that made a group or session of
//! its own (a shell with job control, `setsid`), as long as a parent links it to us when it's looked at. Groups and
//! sessions seen once are remembered, so their programs stay in the job when the parent in between is gone.
//!
//! Ending is SIGTERM to all of it, a moment to finish, then SIGKILL to what is left. What a program started after it
//! left every group of ours and lost its parent can't be found this way; Windows has no such hole.
//!
//! A program is its number and the moment it began: once a program of ours ends, the system gives its number to the next
//! program of anybody, and that one must never be ended or taken in.

use super::Child;
use std::collections::HashSet;
use std::io::{Error, Result};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::{Duration, Instant};

/// How long a program gets after SIGTERM, and then after SIGKILL.
const GRACE: Duration = Duration::from_millis(400);
const GONE: Duration = Duration::from_millis(500);

struct Group {
    /// Process groups and sessions that a program of the job made. Their number is the id of the one that made it.
    marks: Mutex<Vec<Mark>>,
    /// Programs that are in it with everything below them: the number and when it began.
    roots: Mutex<Vec<(u32, u64)>>,
    /// For [`running`].
    top: Mutex<Option<PathBuf>>,
}

/// A program and everything it started. Dropping it ends all of it, as on Windows. What goes on after a turn is in it too,
/// and isn't ended by [`Job::end`] and [`Job::end_others`].
pub struct Job(Arc<Group>, Mutex<Vec<Weak<crate::kept::Kept>>>);

/// Every job that lives, for [`running`], [`is_ours`] and [`end_all`].
static ALL: Mutex<Vec<Weak<Group>>> = Mutex::new(vec![]);

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// One program as the system lists it. Ended programs that nobody collected yet (zombies) aren't listed.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Proc {
    id: u32,
    parent: u32,
    group: u32,
    /// 0 where the system doesn't tell (macOS).
    session: u32,
    /// When it began, as the system counts. With the number it tells this program from a later one with that number.
    start: u64,
}

/// A group or session that a program of the job made.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Mark {
    id: u32,
    /// When the program that made it began. None: it was gone already when the job learned of it.
    start: Option<u64>,
}

impl Mark {
    /// Still the group or session of the job. A number stays taken while anything is in a group or session with it, so
    /// only a program that has the number itself and began at another moment means that ours ended and the number went
    /// to somebody else.
    fn holds(&self, all: &[Proc]) -> bool {
        let reused = all
            .iter()
            .any(|p| p.id == self.id && self.start.is_some_and(|s| s != p.start));
        !reused
            && all
                .iter()
                .any(|p| p.group == self.id || p.session == self.id)
    }
}

#[cfg(target_os = "linux")]
fn one(id: u32) -> Option<Proc> {
    let stat = std::fs::read_to_string(format!("/proc/{id}/stat")).ok()?;
    // The name in brackets can hold spaces and brackets itself.
    let (_, rest) = stat.rsplit_once(')')?;
    let mut fields = rest.split_whitespace();
    let state = fields.next()?;
    if state == "Z" || state == "X" {
        return None;
    }
    let mut number = || fields.next()?.parse::<u32>().ok();
    let parent = number()?;
    let group = number()?;
    let session = number()?;
    // Field 22 of stat, after the terminal and 14 others: clock ticks from the start of the system.
    let start = fields.nth(15)?.parse::<u64>().ok()?;
    Some(Proc {
        id,
        parent,
        group,
        session,
        start,
    })
}

#[cfg(target_os = "linux")]
fn all() -> Vec<Proc> {
    let Ok(dir) = std::fs::read_dir("/proc") else {
        return vec![];
    };
    dir.filter_map(|entry| one(entry.ok()?.file_name().to_str()?.parse().ok()?))
        .collect()
}

#[cfg(target_os = "linux")]
fn start_of(id: u32) -> Option<u64> {
    one(id).map(|p| p.start)
}

#[cfg(target_os = "macos")]
fn all() -> Vec<Proc> {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut ps = super::command("/bin/ps").into_std();
    // One `-o` each: after `=` the rest of an argument is a header. The start comes last, as it has spaces.
    ps.args([
        "-A", "-o", "pid=", "-o", "ppid=", "-o", "pgid=", "-o", "stat=", "-o", "lstart=",
    ])
    // The same way of writing the time each time.
    .env("LC_ALL", "C")
    .stdin(std::process::Stdio::null())
    .stderr(std::process::Stdio::null());
    let Ok(out) = ps.output() else {
        return vec![];
    };
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            let id = fields.next()?.parse().ok()?;
            let parent = fields.next()?.parse().ok()?;
            let group = fields.next()?.parse().ok()?;
            if fields.next()?.starts_with('Z') {
                return None;
            }
            // To the second, such as `Mon Dec 21 10:00:00 2026`.
            let began: Vec<&str> = fields.collect();
            if began.is_empty() {
                return None;
            }
            let mut start = DefaultHasher::new();
            began.hash(&mut start);
            Some(Proc {
                id,
                parent,
                group,
                session: 0,
                start: start.finish(),
            })
        })
        .collect()
}

#[cfg(target_os = "macos")]
fn start_of(id: u32) -> Option<u64> {
    all().into_iter().find(|p| p.id == id).map(|p| p.start)
}

/// How often to look again while waiting. A look costs more on macOS, where it runs `ps`.
const LOOK: Duration = Duration::from_millis(if cfg!(target_os = "macos") { 40 } else { 10 });

impl Group {
    /// Its programs that run now. Learns the groups and sessions that they made, and forgets those that are gone: their
    /// number is free again and can come back for a program of somebody else.
    fn members(&self, all: &[Proc]) -> Vec<Proc> {
        let me = std::process::id();
        let mut marks = lock(&self.marks);
        let mut roots = lock(&self.roots);
        // The same program, not the next one that got its number.
        roots.retain(|(id, start)| all.iter().any(|p| p.id == *id && p.start == *start));
        marks.retain(|mark| mark.holds(all));
        let mut inside: HashSet<u32> = roots.iter().map(|(id, _)| *id).collect();
        loop {
            let before = (inside.len(), marks.len());
            for p in all {
                let ours = marks.iter().any(|m| m.id == p.group || m.id == p.session)
                    || inside.contains(&p.parent);
                if ours && p.id > 1 && p.id != me {
                    inside.insert(p.id);
                }
            }
            for p in all.iter().filter(|p| inside.contains(&p.id)) {
                for made in [p.group, p.session] {
                    if made == p.id && !marks.iter().any(|m| m.id == made) {
                        marks.push(Mark {
                            id: made,
                            start: Some(p.start),
                        });
                    }
                }
            }
            if (inside.len(), marks.len()) == before {
                break;
            }
        }
        let mut ours: Vec<Proc> = all
            .iter()
            .filter(|p| inside.contains(&p.id))
            .copied()
            .collect();
        ours.sort_unstable_by_key(|p| p.id);
        ours.dedup_by_key(|p| p.id);
        ours
    }

    fn programs(&self, all: &[Proc]) -> Vec<u32> {
        ids(&self.members(all))
    }

    fn marks(&self) -> Vec<Mark> {
        lock(&self.marks).clone()
    }
}

fn ids(procs: &[Proc]) -> Vec<u32> {
    procs.iter().map(|p| p.id).collect()
}

/// The numbers of these groups and sessions that are still those of the job, looked at now.
fn holding(marks: &[Mark]) -> Vec<u32> {
    if marks.is_empty() {
        return vec![];
    }
    let now = all();
    marks
        .iter()
        .filter(|m| m.holds(&now))
        .map(|m| m.id)
        .collect()
}

/// Sends `signal` to these programs and to everything in these groups.
fn send(ids: &[u32], marks: &[u32], signal: libc::c_int) {
    let me = std::process::id();
    // SAFETY: plain calls without pointers.
    let own_group = unsafe { libc::getpgrp() } as u32;
    for id in ids.iter().copied().filter(|id| *id > 1 && *id != me) {
        // SAFETY: as above. The id was listed as ours a moment ago.
        unsafe { libc::kill(id as libc::pid_t, signal) };
    }
    for mark in marks.iter().copied() {
        if mark > 1 && mark != me && mark != own_group {
            // SAFETY: as above. A program of ours made this group, and it wasn't empty when it was looked at.
            unsafe { libc::killpg(mark as libc::pid_t, signal) };
        }
    }
}

/// Those of them that still run after waiting up to `most`: the same programs, not others that got their number since.
fn wait(procs: &[Proc], most: Duration) -> Vec<Proc> {
    let until = Instant::now() + most;
    loop {
        let now = all();
        let left: Vec<Proc> = procs
            .iter()
            .copied()
            .filter(|p| now.iter().any(|n| n.id == p.id && n.start == p.start))
            .collect();
        if left.is_empty() || Instant::now() >= until {
            return left;
        }
        std::thread::sleep(LOOK);
    }
}

/// Asks them to end, waits a moment, and then ends them. Returns when they're gone or after about a second, so that
/// files are still when this returns. `marks`: groups that end as a whole.
fn finish(procs: &[Proc], marks: &[Mark]) {
    if procs.is_empty() && marks.is_empty() {
        return;
    }
    send(&ids(procs), &holding(marks), libc::SIGTERM);
    let left = wait(procs, GRACE);
    if left.is_empty() && marks.is_empty() {
        return;
    }
    send(&ids(&left), &holding(marks), libc::SIGKILL);
    wait(&left, GONE);
}

/// The ids of everything that runs for a folder, such as the copy of a task: its agent and its checks, with all they
/// started.
pub fn running(top: &Path) -> Vec<u32> {
    let groups: Vec<Arc<Group>> = lock(&ALL).iter().filter_map(Weak::upgrade).collect();
    let groups: Vec<&Arc<Group>> = groups
        .iter()
        .filter(|g| lock(&g.top).as_deref() == Some(top))
        .collect();
    if groups.is_empty() {
        return vec![];
    }
    let now = all();
    let mut ids: Vec<u32> = groups.iter().flat_map(|g| g.programs(&now)).collect();
    ids.sort_unstable();
    ids.dedup();
    ids
}

/// If this program was started by an agent, a check or a terminal, or by something they started.
pub fn is_ours(program: u32) -> bool {
    let groups: Vec<Arc<Group>> = lock(&ALL).iter().filter_map(Weak::upgrade).collect();
    if groups.is_empty() {
        return false;
    }
    let now = all();
    groups.iter().any(|g| g.programs(&now).contains(&program))
}

/// Ends every job and waits until it's gone, for when the engine stops. Windows does this by itself when the engine's
/// handles close, also when it crashes.
pub fn end_all() {
    let groups: Vec<Arc<Group>> = lock(&ALL).iter().filter_map(Weak::upgrade).collect();
    let now = all();
    let (mut procs, mut marks) = (vec![], vec![]);
    for group in &groups {
        procs.extend(group.members(&now));
        marks.extend(group.marks());
    }
    finish(&procs, &marks);
}

impl Job {
    /// For a program that [`super::command`] made: it leads its own group.
    pub fn new(child: &Child) -> Result<Job> {
        let id = child
            .id()
            .ok_or_else(|| Error::other("it ended right away"))?;
        // SAFETY: a plain call without pointers.
        let leads = unsafe { libc::getpgid(id as libc::pid_t) } == id as libc::pid_t;
        let job = Job::empty()?;
        // One that already ended can't be told from a later program with its number, so only its group stays.
        let start = start_of(id);
        if let Some(start) = start {
            lock(&job.0.roots).push((id, start));
        }
        if leads {
            lock(&job.0.marks).push(Mark { id, start });
            // For the next engine, if this one crashes.
            crate::leftovers::leads(id);
        }
        Ok(job)
    }

    /// Nothing runs in it yet.
    pub fn empty() -> Result<Job> {
        let group = Arc::new(Group {
            marks: Mutex::default(),
            roots: Mutex::default(),
            top: Mutex::default(),
        });
        let mut known = lock(&ALL);
        known.retain(|g| g.strong_count() > 0);
        known.push(Arc::downgrade(&group));
        Ok(Job(group, Mutex::default()))
    }

    /// From now on this program and what it starts is in here too. It stays in the job where it was.
    pub fn add(&self, program: u32) -> Result<()> {
        if program <= 1 || program == std::process::id() {
            return Err(Error::other("not a program of ours"));
        }
        let start = start_of(program).ok_or_else(|| Error::other("it doesn't run"))?;
        lock(&self.0.roots).push((program, start));
        Ok(())
    }

    /// This goes on when the rest ends.
    pub fn spare(&self, kept: &Arc<crate::kept::Kept>) {
        let mut all = lock(&self.1);
        all.retain(|k| k.strong_count() > 0);
        all.push(Arc::downgrade(kept));
    }

    /// The programs that go on when the rest ends.
    pub fn spared(&self) -> Vec<u32> {
        // First out of the lock: letting go of the last one ends its programs.
        let all: Vec<_> = lock(&self.1).iter().filter_map(Weak::upgrade).collect();
        all.iter().flat_map(|k| k.programs()).collect()
    }

    /// Says for which folder it runs, for `running`.
    pub fn runs_for(self, top: &Path) -> Job {
        *lock(&self.0.top) = Some(top.to_owned());
        self
    }

    /// The ids of all programs that run in it.
    pub fn programs(&self) -> Vec<u32> {
        self.0.programs(&all())
    }

    /// Ends all programs in it except these, and waits until they're gone.
    pub fn end_others(&self, keep: &[u32]) {
        let spared = self.spared();
        let ends: Vec<Proc> = self
            .0
            .members(&all())
            .into_iter()
            .filter(|p| !keep.contains(&p.id) && !spared.contains(&p.id))
            .collect();
        finish(&ends, &[]);
    }

    /// The same for these, as far as they are in it.
    pub fn end_these(&self, ids: &[u32]) {
        let ends: Vec<Proc> = self
            .0
            .members(&all())
            .into_iter()
            .filter(|p| ids.contains(&p.id))
            .collect();
        finish(&ends, &[]);
    }

    /// Ends everything in it, except what goes on.
    pub fn end(&self) {
        // One of them can just be starting another.
        for _ in 0..5 {
            let spared = self.spared();
            let left: Vec<Proc> = self
                .0
                .members(&all())
                .into_iter()
                .filter(|p| !spared.contains(&p.id))
                .collect();
            if left.is_empty() {
                return;
            }
            // The groups as a whole only when nothing in them goes on.
            let marks = if spared.is_empty() {
                self.0.marks()
            } else {
                vec![]
            };
            finish(&left, &marks);
        }
    }
}

impl Drop for Job {
    /// Ends all of it, also what was spared, as Windows does when the last handle of a job closes. The wait for SIGKILL
    /// happens apart, so that dropping doesn't hold anybody up.
    fn drop(&mut self) {
        let procs = self.0.members(&all());
        if procs.is_empty() {
            return;
        }
        // Just looked at by `members`.
        let marks = self.0.marks();
        let now: Vec<u32> = marks.iter().map(|m| m.id).collect();
        send(&ids(&procs), &now, libc::SIGTERM);
        std::thread::spawn(move || {
            let left = wait(&procs, GRACE);
            if !left.is_empty() {
                send(&ids(&left), &holding(&marks), libc::SIGKILL);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::{Group, Job, Mark, Proc, all, lock};
    use std::process::Stdio;
    use std::sync::Mutex;
    use std::time::{Duration, Instant};

    /// A shell that starts programs that start programs, each waiting a long time.
    fn start(script: &str) -> tokio::process::Child {
        let mut c = super::super::command("sh");
        c.arg("-c")
            .arg(script)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        c.spawn().unwrap()
    }

    /// Waits until the job has at least this many programs, and gives them.
    fn grown(job: &Job, count: usize) -> Vec<u32> {
        let until = Instant::now() + Duration::from_secs(10);
        loop {
            let ids = job.programs();
            if ids.len() >= count {
                return ids;
            }
            assert!(Instant::now() < until, "only {ids:?}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn alive(ids: &[u32]) -> Vec<u32> {
        let now = all();
        ids.iter()
            .copied()
            .filter(|id| now.iter().any(|p| p.id == *id))
            .collect()
    }

    fn p(id: u32, parent: u32, group: u32, session: u32, start: u64) -> Proc {
        Proc {
            id,
            parent,
            group,
            session,
            start,
        }
    }

    /// Once a program of the job ended, its number can come back for a program of somebody else, such as the shell of a
    /// terminal with a group and session of its own. That one, what it started and its group are never the job's.
    #[test]
    fn a_number_that_came_back_for_another_program_is_not_ours() {
        // Not among all jobs, so that no other test looks at it with the real programs in between.
        let group = Group {
            marks: Mutex::new(vec![Mark {
                id: 5000,
                start: Some(7),
            }]),
            roots: Mutex::new(vec![(5000, 7)]),
            top: Mutex::default(),
        };
        let first = [
            p(5000, 1, 5000, 4000, 7),
            p(5001, 5000, 5000, 4000, 8),
            p(5100, 5001, 5100, 5100, 9),
            p(6000, 1, 6000, 6000, 9),
        ];
        assert_eq!(group.programs(&first), [5000, 5001, 5100]);
        // The leader ended; what it started still counts, through its group.
        let later = [p(5001, 1, 5000, 4000, 8), p(5100, 1, 5100, 5100, 9)];
        assert_eq!(group.programs(&later), [5001, 5100]);
        // All of it ended, and the numbers came back for others.
        let others = [
            p(5000, 1, 5000, 5000, 70),
            p(5002, 5000, 5000, 5000, 71),
            p(5100, 1, 5100, 5100, 72),
        ];
        assert!(group.programs(&others).is_empty());
        assert!(group.marks().is_empty());
        assert!(lock(&group.roots).is_empty());
        // A program is added with the moment it began, so it must run.
        let job = Job::empty().unwrap();
        assert!(job.add(std::process::id()).is_err());
        assert!(job.add(u32::MAX - 1).is_err(), "no such program");
    }

    #[test]
    fn a_group_of_another_program_with_our_old_number_is_not_ours() {
        let mark = Mark {
            id: 300,
            start: Some(1),
        };
        assert!(mark.holds(&[p(300, 1, 300, 300, 1)]));
        assert!(mark.holds(&[p(301, 1, 300, 300, 2)]), "its maker ended");
        assert!(!mark.holds(&[p(300, 1, 300, 300, 2)]), "another maker");
        assert!(!mark.holds(&[p(300, 1, 300, 300, 2), p(301, 300, 300, 300, 3)]));
        assert!(!mark.holds(&[p(5, 1, 5, 5, 1)]), "empty");
        let unknown = Mark {
            id: 300,
            start: None,
        };
        assert!(unknown.holds(&[p(301, 1, 300, 300, 2)]));
    }

    /// The real start of this test program, twice the same.
    #[test]
    fn a_program_has_one_start() {
        let me = std::process::id();
        let start = super::start_of(me).unwrap();
        assert_eq!(super::start_of(me), Some(start));
        assert!(all().iter().any(|p| p.id == me && p.start == start));
    }

    // The tests sleep for 300 seconds, so that a leak shows instead of ending by itself.
    const NESTED: &str = "sleep 300 & (sleep 300 & sleep 300) & sh -c 'sleep 300 & wait' & wait";

    #[tokio::test]
    async fn end_stops_children_and_grandchildren() {
        let mut child = start(NESTED);
        let leader = child.id().unwrap();
        let job = Job::new(&child).unwrap();
        // The shell, its sleep, the subshell and its two, the inner shell and its sleep. A shell can run the last command of
        // a subshell in its own place, so one less.
        let ids = grown(&job, 6);
        assert!(ids.contains(&leader));
        job.end();
        assert_eq!(alive(&ids), Vec::<u32>::new());
        assert!(job.programs().is_empty());
        let status = tokio::time::timeout(Duration::from_secs(5), child.wait())
            .await
            .unwrap()
            .unwrap();
        assert!(!status.success());
    }

    /// What stops at the end of a turn: everything the agent started, but not the agent.
    #[tokio::test]
    async fn end_others_keeps_the_agent_and_ends_what_it_started() {
        // The second read keeps it going after the others end.
        let mut child = start("read line; (sleep 300 & sleep 300) & read line");
        let leader = child.id().unwrap();
        let job = Job::new(&child).unwrap();
        assert_eq!(grown(&job, 1), [leader]);
        let keep = job.programs();
        // Only now does it start the rest.
        use tokio::io::AsyncWriteExt;
        child
            .stdin
            .as_mut()
            .unwrap()
            .write_all(b"go\n")
            .await
            .unwrap();
        let ids = grown(&job, 3);
        job.end_others(&keep);
        let others: Vec<u32> = ids.iter().copied().filter(|id| *id != leader).collect();
        assert_eq!(alive(&others), Vec::<u32>::new());
        assert_eq!(alive(&[leader]), [leader]);
        job.end();
        assert_eq!(alive(&[leader]), Vec::<u32>::new());
        let _ = child.wait().await;
    }

    /// A program that ignores SIGTERM still ends.
    #[tokio::test]
    async fn end_kills_what_ignores_the_request() {
        let mut child = start("trap '' TERM; sh -c \"trap '' TERM; sleep 300\" & wait");
        let job = Job::new(&child).unwrap();
        let ids = grown(&job, 2);
        let began = Instant::now();
        job.end();
        assert_eq!(alive(&ids), Vec::<u32>::new());
        assert!(began.elapsed() < Duration::from_secs(5));
        let _ = child.wait().await;
    }

    #[tokio::test]
    async fn dropping_the_job_ends_everything() {
        let mut child = start(NESTED);
        let job = Job::new(&child).unwrap();
        let ids = grown(&job, 6);
        drop(job);
        let until = Instant::now() + Duration::from_secs(5);
        while !alive(&ids).is_empty() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(alive(&ids), Vec::<u32>::new());
        let _ = child.wait().await;
    }

    /// A grandchild in a session of its own still belongs to the job, and ends with it.
    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn end_reaches_a_grandchild_in_its_own_session() {
        if !std::path::Path::new("/usr/bin/setsid").exists() {
            return;
        }
        let mut child = start("/usr/bin/setsid sh -c 'sleep 300 & wait' & wait");
        let job = Job::new(&child).unwrap();
        let ids = grown(&job, 3);
        job.end();
        assert_eq!(alive(&ids), Vec::<u32>::new());
        let _ = child.wait().await;
    }

    #[tokio::test]
    async fn running_lists_the_programs_of_a_folder() {
        let folder = tempfile::tempdir().unwrap();
        let mut child = start(NESTED);
        let job = Job::new(&child).unwrap().runs_for(folder.path());
        let ids = grown(&job, 6);
        let listed = super::running(folder.path());
        assert!(ids.iter().all(|id| listed.contains(id)), "{listed:?}");
        assert!(super::is_ours(ids[0]));
        assert!(!super::is_ours(std::process::id()));
        job.end();
        assert!(super::running(folder.path()).is_empty());
        let _ = child.wait().await;
    }
}
