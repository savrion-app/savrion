//! Automations: work that starts by itself, as a normal task in its own copy.
//!
//! One loop does everything that starts, follows or ends a run (`tick.rs`), so there is never more than one run of an
//! automation. Calls of a window (here) only change the list and wake the loop. What has to survive is written before
//! anything starts: a run that was cut off goes on, and nothing starts twice.
//!
//! What is new on GitHub comes from a loop of its own (`asks.rs`), because an answer can take long. It only puts something
//! in the queue. Text of a stranger goes in `Cause::outside`, which is always quoted. Never put it in `AutoPlan::text` or
//! in our own words.

mod asks;
mod clock;
#[cfg(unix)]
mod hears;
mod posts;
mod speaks;
mod tick;
mod watch;
mod when;
mod words;

pub use asks::ask;
pub use tick::run;

use crate::engine::{Engine, blocking, disk, nobody};
use crate::hub::lock;
use crate::{problem, task, time};
use agents::run::Ended;
pub use clock::Clock;
use protocol::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::Notify;
pub use when::{DAY, weekday};
pub use words::LEAVE_IT;

/// How many runs an automation itself shows. All of them are in its file.
const SHOWN: usize = 7;
/// The user's command has no time limit, because nobody set one. Stop ends it.
const ALWAYS: Duration = Duration::from_secs(10 * 365 * 86_400);

/// Why something starts, with what is known about it from outside.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Cause {
    pub why: AutoWhy,
    pub late: Option<AutoLate>,
    /// Text that isn't the user's. It's always quoted.
    pub outside: Option<String>,
    /// Where on GitHub it happened, and the issue or pull request that the task is about.
    #[serde(default)]
    repo: Option<String>,
    #[serde(default)]
    on: Option<TaskGitHub>,
    /// How many runs before it were started by what was made in the user's name while an automation worked.
    #[serde(default)]
    chain: u32,
    /// The user tries it on something that happened before. Nothing goes to GitHub by itself then.
    #[serde(default)]
    tried: bool,
}

impl Cause {
    fn new(why: AutoWhy, late: Option<AutoLate>, outside: Option<String>) -> Self {
        Self {
            why,
            late,
            outside,
            repo: None,
            on: None,
            chain: 0,
            tried: false,
        }
    }
}

/// An automation with what only the engine knows of it.
#[derive(Serialize, Deserialize, Clone)]
struct Kept {
    a: Automation,
    /// Everything up to this moment had its run, in milliseconds since 1970.
    seen: i64,
    /// What has to start after the run that goes on now, oldest first.
    queue: Vec<Cause>,
    /// The files that changed since the last run, and when the last one did.
    changed: BTreeSet<String>,
    moved: i64,
    meter: Meter,
    /// Up to where it knows GitHub. None: it begins with the next answer.
    #[serde(default)]
    mark: Option<asks::Mark>,
    /// `Cause::chain` of the last run.
    #[serde(default)]
    chain: u32,
}

/// What belongs to the run that goes on. It changes all the time, so it isn't written each time.
#[derive(Serialize, Deserialize, Clone, Default)]
struct Meter {
    cause: Option<Cause>,
    /// What the command that looks first printed.
    found: Option<String>,
    /// How much of the plan was used when we last heard.
    plan: Option<f32>,
    used: Option<f32>,
    used_of: Option<String>,
    /// How long the agent worked.
    ms: u64,
    /// The user's own limit ended it. In our words.
    limit: Option<String>,
}

#[derive(Default)]
struct State {
    all: Vec<Kept>,
    /// The tasks that automations started, with their automation.
    own: HashMap<Id, Id>,
    /// The states of all tasks at the last look. None: nobody looked, so the next look only learns how things are.
    known: Option<HashMap<Id, TaskState>>,
    /// Runs that this engine started or went on with. Others are from before a restart.
    begun: HashSet<Id>,
    /// Runs that were cut off by a restart, and were told to go on just now.
    again: HashMap<Id, Instant>,
    /// Commands that look first, with their Stop.
    looks: HashMap<Id, Arc<Notify>>,
    watched: HashMap<Id, watch::Watched>,
    /// Projects in which the work of this automation was just merged. It doesn't start itself with that.
    merged: HashMap<Id, Id>,
    /// Projects whose own folder an automation works in now, or did just now. What changes there then starts none.
    inside: HashMap<Id, Instant>,
    /// The last look, to tell a computer that slept from one that was off.
    last: Option<i64>,
    /// Runs that just ended, with comments that go to GitHub without a click.
    sends: Vec<(Id, AutoRun)>,
}

pub struct Auto {
    clock: Clock,
    dir: PathBuf,
    /// When this engine began.
    began: i64,
    s: Mutex<State>,
    wake: Notify,
    /// For the loop that asks GitHub, and when each project is asked again.
    asks: Notify,
    turns: Mutex<HashMap<Id, asks::Turn>>,
    /// The command that the user tries out, with its Stop.
    tries: Mutex<Option<Arc<Notify>>>,
}

/// Written whole, on the disk, and only then put in place.
fn write(file: &Path, bytes: &[u8]) -> std::io::Result<()> {
    computer::save(file, bytes)
}

fn text_of(ms: i64) -> Time {
    time::text(ms.max(0) as u64)
}

fn millis(time: &str) -> i64 {
    time::millis(time).unwrap_or(0) as i64
}

impl Auto {
    pub fn open(data: &Path, fake: bool) -> Self {
        let (clock, dir) = (Clock::new(fake), data.join("auto"));
        let file = dir.join("list.json");
        // One that can't be read is put aside, never written over: the user can still get it back.
        let mut s = State {
            all: computer::load(&file).unwrap_or_default(),
            ..State::default()
        };
        for k in &mut s.all {
            let mut runs = read_runs(&dir, &k.a.id);
            posts::after_restart(&dir, &mut runs);
            s.own.extend(
                runs.iter()
                    .filter_map(|r| Some((r.task.clone()?, k.a.id.clone()))),
            );
            if let Some(r) = &k.a.running {
                if runs.iter().any(|old| old.id == r.id) {
                    // It ended, and only the list didn't know that yet.
                    (k.a.running, k.meter) = (None, Meter::default());
                } else if let Some(task) = &r.task {
                    s.own.insert(task.clone(), k.a.id.clone());
                }
            }
            k.a.runs = runs.split_off(runs.len().saturating_sub(SHOWN));
        }
        let began = clock.now();
        Self {
            clock,
            dir,
            began,
            s: Mutex::new(s),
            wake: Notify::new(),
            asks: Notify::new(),
            turns: Mutex::default(),
            tries: Mutex::default(),
        }
    }

    /// A run that goes on has this task.
    pub fn works_on(&self, task: &Id) -> bool {
        let its = |k: &Kept| {
            let run = k.a.running.as_ref();
            run.is_some_and(|r| r.task.as_ref() == Some(task))
        };
        lock(&self.s).all.iter().any(its)
    }

    /// An automation started this task.
    pub fn started(&self, task: &Id) -> bool {
        lock(&self.s).own.contains_key(task)
    }

    /// For the first window.
    pub fn show(&self, e: &Engine) {
        let mut s = lock(&self.s);
        // Recovery is complete, but no worker has woken yet. A due message
        // can finish before the first tick of the automation loop.
        if s.all
            .iter()
            .any(|k| k.live() && matches!(k.a.plan.starts, Starts::Task { .. }))
        {
            let extras = lock(&e.extras);
            s.known = Some(
                e.hub
                    .task_states(|t| tick::observed(t, || tick::has_turn(extras.get(&t.id)))),
            );
        }
        for k in s.all.iter().filter(|k| k.a.deleted.is_none()) {
            e.hub.change(Change::Auto { auto: k.a.clone() });
        }
    }

    /// Something can start by itself, so the engine stays, also without a window.
    pub fn keeps(&self) -> bool {
        let by_itself = |k: &Kept| k.live() && !matches!(k.a.plan.starts, Starts::Hand {});
        lock(&self.s)
            .all
            .iter()
            .any(|k| k.a.running.is_some() || by_itself(k))
    }

    /// One starts by itself before this moment, or runs.
    pub fn before(&self, time: &Time) -> bool {
        lock(&self.s).all.iter().any(|k| {
            k.a.running.is_some() || k.live() && k.a.next.as_ref().is_some_and(|n| n <= time)
        })
    }

    /// One starts within this time, or is about to. A run that waits for the user doesn't count.
    pub fn soon(&self, ms: i64) -> bool {
        let until = text_of(self.clock.now() + ms);
        let begins = |r: &AutoRun| matches!(r.state, AutoState::Starting | AutoState::Looking);
        lock(&self.s).all.iter().any(|k| {
            k.a.running.as_ref().is_some_and(begins)
                || k.live() && k.a.next.as_ref().is_some_and(|n| *n <= until)
        })
    }

    fn save(&self, s: &State) -> Result<(), Problem> {
        let json = serde_json::to_vec(&s.all).map_err(disk)?;
        write(&self.dir.join("list.json"), &json).map_err(disk)
    }

    /// Changes one automation, saves the list and shows it. When saving fails, nothing changed.
    fn edit(
        &self,
        e: &Engine,
        id: &Id,
        f: impl FnOnce(&mut Kept, i64) -> Result<(), Problem>,
    ) -> Result<Reply, Problem> {
        let now = self.clock.now();
        let mut s = lock(&self.s);
        let i = s.all.iter().position(|k| k.a.id == *id).ok_or_else(gone)?;
        let old = s.all[i].clone();
        let done = f(&mut s.all[i], now).and_then(|()| {
            s.all[i].a.next = self.next(&s.all[i], now);
            self.save(&s)
        });
        if let Err(p) = done {
            s.all[i] = old;
            return Err(p);
        }
        let auto = s.all[i].a.clone();
        self.tell(e, &auto);
        self.wake.notify_one();
        if s.all[i].live()
            && s.all[i].mark.is_none()
            && matches!(auto.plan.starts, Starts::GitHub { .. })
        {
            // So that "from now on" is now, and not in two minutes.
            lock(&self.turns).remove(&auto.plan.project);
            self.asks.notify_one();
        }
        Ok(Reply::Auto { auto })
    }

    fn tell(&self, e: &Engine, auto: &Automation) {
        e.hub.change(match auto.deleted {
            Some(_) => Change::AutoGone {
                id: auto.id.clone(),
            },
            None => Change::Auto { auto: auto.clone() },
        });
    }

    fn next(&self, k: &Kept, now: i64) -> Option<Time> {
        match &k.a.plan.starts {
            Starts::Time { every } if k.live() => {
                when::next(every, when::seen(k.seen, now).max(now), &|t| {
                    self.clock.zone(t)
                })
                .map(text_of)
            }
            _ => None,
        }
    }

    pub fn set(
        &self,
        e: &Engine,
        id: Option<Id>,
        mut plan: AutoPlan,
        on: bool,
    ) -> Result<Reply, Problem> {
        check(e, &mut plan)?;
        let id = match id {
            Some(id) => id,
            None => {
                let now = self.clock.now();
                let a = Automation {
                    id: time::new_id(),
                    plan: plan.clone(),
                    on: false,
                    created: text_of(now),
                    next: None,
                    running: None,
                    waiting: 0,
                    fails: 0,
                    paused: None,
                    deleted: None,
                    runs: vec![],
                    github: None,
                };
                let id = a.id.clone();
                let (queue, changed, meter) = (vec![], BTreeSet::new(), Meter::default());
                let mut s = lock(&self.s);
                s.all.push(Kept {
                    a,
                    seen: now,
                    queue,
                    changed,
                    moved: now,
                    meter,
                    mark: None,
                    chain: 0,
                });
                if let Err(p) = self.save(&s) {
                    s.all.pop();
                    return Err(p);
                }
                id
            }
        };
        self.edit(e, &id, |k, now| {
            if k.a.deleted.is_some() {
                return Err(problem(
                    "This automation was deleted. Bring it back first.",
                    None,
                ));
            }
            if !k.a.on || k.a.plan.starts != plan.starts || k.a.plan.project != plan.project {
                k.starts_here(now);
            }
            (k.a.plan, k.a.on, k.a.paused, k.a.fails) = (plan.clone(), on, None, 0);
            Ok(())
        })
    }

    pub fn switch(&self, e: &Engine, id: &Id, on: bool) -> Result<Reply, Problem> {
        self.edit(e, id, |k, now| {
            if k.a.on != on {
                k.starts_here(now);
                (k.a.on, k.a.paused) = (on, None);
                if on {
                    k.a.fails = 0;
                }
            }
            Ok(())
        })
    }

    pub fn run_now(&self, e: &Arc<Engine>, id: &Id) -> Result<Reply, Problem> {
        // One that waits for GitHub needs something to work on: the last real one.
        let plan = lock(&self.s)
            .all
            .iter()
            .find(|k| k.a.id == *id && k.a.running.is_none())
            .map(|k| k.a.plan.clone());
        let cause = match plan.map(|p| (p.project, p.starts)) {
            Some((project, Starts::GitHub { event, anyone })) => {
                self.last_event(e, &project, &event, anyone)?
            }
            _ => Cause::new(AutoWhy::Hand {}, None, None),
        };
        self.edit(e, id, |k, now| {
            if k.a.deleted.is_some() {
                return Err(gone());
            }
            if k.a.running.is_some() {
                return Err(problem(
                    "It already runs. Wait until this run is over, or stop it first.",
                    None,
                ));
            }
            k.begin(now, cause);
            Ok(())
        })
    }

    pub fn stop(&self, e: &Arc<Engine>, id: &Id) -> Result<Reply, Problem> {
        let mut s = lock(&self.s);
        let found = s
            .all
            .iter()
            .position(|k| k.a.id == *id && k.a.running.is_some());
        let Some((i, run)) = found.and_then(|i| Some((i, s.all[i].a.running.clone()?))) else {
            return Err(problem("This automation doesn't run now.", None));
        };
        if let Some(stop) = s.looks.get(&run.id) {
            stop.notify_one();
        } else if let Some(task) = run.task.filter(|t| e.hub.task(t).is_some()) {
            drop(s);
            e.call(Call::TaskStop { task }, nobody());
        } else {
            // It hasn't begun yet. When its task comes after all, `start` stops that.
            self.end(
                e,
                &mut s,
                i,
                self.clock.now(),
                AutoState::Stopped,
                "You stopped it".into(),
                None,
            );
            self.save(&s)?;
            self.tell(e, &s.all[i].a);
        }
        Ok(Reply::Done)
    }

    pub fn copy(&self, e: &Engine, id: &Id) -> Result<Reply, Problem> {
        let plan = lock(&self.s)
            .all
            .iter()
            .find(|k| k.a.id == *id)
            .map(|k| k.a.plan.clone());
        let mut plan = plan.ok_or_else(gone)?;
        plan.name += " copy";
        self.set(e, None, plan, false)
    }

    pub fn delete(&self, e: &Engine, id: &Id) -> Result<Reply, Problem> {
        self.edit(e, id, |k, now| {
            k.a.deleted.get_or_insert_with(|| text_of(now));
            k.queue.clear();
            k.a.waiting = 0;
            Ok(())
        })
        .map(|_| Reply::Done)
    }

    pub fn bring_back(&self, e: &Engine, id: &Id) -> Result<Reply, Problem> {
        self.edit(e, id, |k, now| {
            if k.a.deleted.take().is_some() {
                k.starts_here(now);
            }
            Ok(())
        })
    }

    pub fn runs(&self, id: Option<Id>, before: Option<Id>, limit: u32) -> Result<Reply, Problem> {
        let wanted =
            |k: &&Kept| k.a.deleted.is_none() && id.as_ref().is_none_or(|id| *id == k.a.id);
        let ids: Vec<Id> = lock(&self.s)
            .all
            .iter()
            .filter(wanted)
            .map(|k| k.a.id.clone())
            .collect();
        let mut runs: Vec<AutoRun> = ids.iter().flat_map(|id| read_runs(&self.dir, id)).collect();
        runs.retain(|r| before.as_ref().is_none_or(|b| r.id < *b));
        runs.sort_by(|a, b| b.id.cmp(&a.id));
        let limit = limit.clamp(1, 1000) as usize;
        let more = runs.len() > limit;
        runs.truncate(limit);
        Ok(Reply::AutoRuns { runs, more })
    }

    /// What would have started it last week. Only what Savrion really knows, never a guess.
    pub fn week(&self, e: &Engine, project: &Id, starts: &Starts) -> Result<Reply, Problem> {
        when::check(starts)?;
        let now = self.clock.now();
        let from = now - 7 * when::DAY;
        let zone = |t| self.clock.zone(t);
        let (mut next, mut note) = (None, None);
        let mut week: Vec<(i64, Option<String>)> = vec![];
        match starts {
            Starts::Hand {} => {}
            Starts::Time { every } => {
                next = when::next(every, now, &zone).map(text_of);
                week = when::between(every, from, now, &zone)
                    .into_iter()
                    .map(|t| (t, None))
                    .collect();
            }
            Starts::Task { merged } => {
                let own: HashSet<Id> = lock(&self.s).own.keys().cloned().collect();
                for t in e.hub.tasks_of(project) {
                    if t.deleted.is_some() || own.contains(&t.id) || millis(&t.since) < from {
                        continue;
                    }
                    let (events, _) = e.store.read(&t.chat, None, u32::MAX).map_err(disk)?;
                    let ended = |b: &Body| match b {
                        Body::MergeDone { .. } => *merged,
                        Body::TurnDone { .. } => !merged,
                        _ => false,
                    };
                    let times = events
                        .iter()
                        .filter(|ev| ended(&ev.body))
                        .map(|ev| millis(&ev.at));
                    week.extend(
                        times
                            .filter(|t| (from..=now).contains(t))
                            .map(|at| (at, Some(t.title.clone()))),
                    );
                }
            }
            Starts::Files { only, quiet } => {
                let project = e.hub.project(project).ok_or_else(no_project)?;
                let files = watch::read(e, &project)?;
                let any = computer::ignores_case(project.folder.as_ref());
                let mut times: Vec<(i64, String)> = files
                    .into_iter()
                    .filter(|(name, (_, at))| {
                        (from..=now).contains(at) && watch::counts(only.as_deref(), name, any)
                    })
                    .map(|(name, (_, at))| (at, name))
                    .collect();
                times.sort();
                let quiet = i64::from(*quiet) * 60_000;
                // Changes that follow each other within the quiet time are one start.
                for group in times.chunk_by(|a, b| b.0 - a.0 <= quiet) {
                    let Some(last) = group.last() else { continue };
                    let what = match group.len() {
                        1 => group[0].1.clone(),
                        n => format!("{} and {} more", group[0].1, n - 1),
                    };
                    week.push(((last.0 + quiet).min(now), Some(what)));
                }
                note = Some(
                    "Only the last change of each file is known, so it can have been more often."
                        .into(),
                );
            }
            Starts::GitHub { event, anyone } => {
                week = self.github_week(e, project, event, *anyone)?;
                note = match event {
                    GitHubEvent::Check { .. } => Some("Only checks of GitHub Actions are known for last week."),
                    _ if *anyone => None,
                    _ => Some("Who has write rights is looked up when it happens, so it can differ a little."),
                }
                .map(String::from);
            }
        }
        week.sort_by_key(|w| w.0);
        let week = week
            .into_iter()
            .map(|(at, what)| AutoMoment {
                at: text_of(at),
                what,
            })
            .collect();
        Ok(Reply::AutoWeek { next, week, note })
    }

    /// Tries the command that looks first. The click is the user's, and so is the command.
    pub async fn try_look(
        &self,
        e: &Arc<Engine>,
        project: &Id,
        command: &str,
    ) -> Result<Reply, Problem> {
        one_line(command)?;
        let project = e.hub.project(project).ok_or_else(no_project)?;
        let stop = Arc::new(Notify::new());
        if let Some(before) = lock(&self.tries).replace(stop.clone()) {
            before.notify_one();
        }
        let line = with_last(command, self.clock.now() - when::DAY);
        let ran =
            agents::run::check(Path::new(&project.folder), &line, ALWAYS, &stop, |_| {}).await;
        lock(&self.tries).take_if(|t| Arc::ptr_eq(t, &stop));
        let output = match &ran.ended {
            Some(Ended::Stopped) => "You stopped it.".into(),
            Some(Ended::NotStarted(why)) => why.clone(),
            _ => words::cut(ran.output.trim_end(), 60_000),
        };
        let (e, ok, ms) = (
            e.clone(),
            ran.code == Some(0) && ran.ended.is_none(),
            ran.ms,
        );
        blocking(move || {
            Ok(Reply::AutoLook {
                ok,
                output: hidden(&e, &project, &output)?,
                ms,
            })
        })
        .await
    }

    pub fn stop_try(&self) -> Result<Reply, Problem> {
        if let Some(stop) = &*lock(&self.tries) {
            stop.notify_one();
        }
        Ok(Reply::Done)
    }
}

impl Meter {
    /// What came on top since the last look is this run's. A plan that started again counts from zero.
    fn heard(&mut self, l: Limit) {
        if let Some(was) = self.plan {
            *self.used.get_or_insert(0.0) += if l.used >= was { l.used - was } else { l.used };
            self.used_of = Some(l.name);
        }
        self.plan = Some(l.used);
    }
}

impl Kept {
    /// It can start by itself.
    fn live(&self) -> bool {
        self.a.on && self.a.deleted.is_none()
    }

    /// What happened before this moment never starts anymore.
    fn starts_here(&mut self, now: i64) {
        (self.seen, self.moved) = (now, now);
        self.changed.clear();
        self.queue.clear();
        self.a.waiting = 0;
        (self.mark, self.a.github, self.chain) = (None, None, 0);
    }

    /// How asking GitHub goes, for the screen.
    fn github(&mut self) -> &mut AutoGitHub {
        self.a.github.get_or_insert(AutoGitHub {
            repo: None,
            every: 0,
            battery: false,
            looked: None,
            problem: None,
            strangers: 0,
        })
    }

    /// What its agent wants to say on GitHub goes there without a click.
    fn may_post(&self) -> bool {
        self.a.plan.posts && !self.meter.cause.as_ref().is_some_and(|c| c.tried)
    }

    fn begin(&mut self, now: i64, cause: Cause) {
        self.a.running = Some(AutoRun {
            id: time::new_id(),
            auto: self.a.id.clone(),
            task: None,
            began: text_of(now),
            ended: None,
            why: cause.why.clone(),
            late: cause.late.clone(),
            state: AutoState::Starting,
            text: String::new(),
            detail: None,
            lines: Lines::default(),
            ms: 0,
            used: None,
            used_of: None,
            tokens: 0,
            skipped: 0,
            left: vec![],
            decided: 0,
            comments: vec![],
        });
        self.chain = cause.chain;
        self.meter = Meter {
            cause: Some(cause),
            ..Meter::default()
        };
    }
}

fn gone() -> Problem {
    problem("This automation is gone.", None)
}

fn no_project() -> Problem {
    problem("Its project isn't in the list anymore.", None)
}

/// Only a time of ours gets into the command, so nothing in it can be a command itself.
fn with_last(command: &str, last: i64) -> String {
    let last = text_of(last);
    command
        .replace("%LAST_RUN%", &last)
        .replace("$LAST_RUN", &last)
}

/// Without the values of the project's `.env` files.
fn hidden(e: &Engine, p: &Project, text: &str) -> Result<String, Problem> {
    let chat = format!("auto{}", p.id);
    task::hide_env(e, p, &chat)?;
    Ok(e.store.hidden(&chat, text))
}

/// The limit of a plan that a run is measured by: the short one, such as "5 hours".
fn plan(e: &Engine, agent: AgentKind, account: &Id) -> Option<Limit> {
    let limits = e.limits(agent, account);
    let hours = limits
        .iter()
        .position(|l| l.name.to_lowercase().contains("hour"));
    limits.into_iter().nth(hours.unwrap_or(0))
}

fn one_line(command: &str) -> Result<(), Problem> {
    match command.trim().is_empty() || command.chars().any(char::is_control) {
        true => Err(problem(
            "Write the command on one line. Put several in one with &&.",
            None,
        )),
        false => Ok(()),
    }
}

fn check(e: &Engine, p: &mut AutoPlan) -> Result<(), Problem> {
    let no = |text: &str| Err(problem(text, None));
    if e.hub.project(&p.project).is_none() {
        return no("Choose a project first.");
    }
    if p.text.trim().is_empty() {
        return no("Write what the agent should do.");
    }
    if p.name.trim().is_empty() {
        p.name = task::title(&task::message(p.text.clone(), vec![], When::AfterStep)?);
    }
    p.first = p.first.take().filter(|c| !c.trim().is_empty());
    if let Some(c) = &p.first {
        one_line(c)?;
    }
    let percent_ok = p.limit.percent.is_none_or(|p| (1..=100).contains(&p));
    if p.limit.minutes == Some(0) || !percent_ok || p.pause_after == Some(0) {
        return no("A limit has to be more than nothing, and at most 100%.");
    }
    when::check(&p.starts)
}

/// Writes a run that is over. A later line about the same run counts instead.
fn add_run(dir: &Path, r: &AutoRun) -> std::io::Result<()> {
    use std::io::Write;
    let line = serde_json::to_string(r)?;
    std::fs::create_dir_all(dir.join("runs"))?;
    let mut f = std::fs::File::options()
        .create(true)
        .append(true)
        .open(runs_file(dir, &r.auto))?;
    // A line that was cut off by a crash ends here.
    f.write_all(format!("\n{line}\n").as_bytes())?;
    f.sync_all()
}

fn runs_file(dir: &Path, auto: &Id) -> PathBuf {
    dir.join("runs").join(format!("{auto}.jsonl"))
}

/// Oldest first. A line that can't be read is left out, and of one that is there twice the last counts.
fn read_runs(dir: &Path, auto: &Id) -> Vec<AutoRun> {
    let text = std::fs::read_to_string(runs_file(dir, auto)).unwrap_or_default();
    let mut runs: Vec<AutoRun> = vec![];
    for r in text
        .lines()
        .filter_map(|l| serde_json::from_str::<AutoRun>(l).ok())
    {
        // Nearly always the last one, and so this stays quick.
        match runs.iter_mut().rev().find(|old| old.id == r.id) {
            Some(old) => *old = r,
            None => runs.push(r),
        }
    }
    runs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_run_counts_only_what_came_on_top() {
        let mut m = Meter::default();
        let hear = |m: &mut Meter, used| {
            m.heard(Limit {
                name: "5 hours".into(),
                used,
                resets: None,
            })
        };
        // What was used before we knew anything isn't this run's.
        hear(&mut m, 90.0);
        assert_eq!((m.used, &m.used_of), (None, &None));
        hear(&mut m, 94.0);
        hear(&mut m, 94.0);
        assert_eq!((m.used, m.used_of.as_deref()), (Some(4.0), Some("5 hours")));
        // The five hours were over, and began again.
        hear(&mut m, 3.0);
        assert_eq!(m.used, Some(7.0));
    }

    #[test]
    fn only_our_time_gets_into_the_command() {
        assert_eq!(with_last("log --since=$LAST_RUN %LAST_RUN%", 0), {
            let t = "1970-01-01T00:00:00.000Z";
            format!("log --since={t} {t}")
        });
        assert!(one_line("a && b").is_ok());
        assert!(one_line(" ").is_err());
        assert!(one_line("a\nb").is_err());
    }
}
