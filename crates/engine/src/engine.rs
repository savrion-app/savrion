//! Answers the calls of the windows, or gives them to the worker of a task.

use crate::hub::{Hub, Window, busy, lock};
use crate::subagents::{self, Subagents};
use crate::task::{self, Worker};
use crate::terms::Terms;
use crate::tree::Trees;
use crate::{checks, files, once};
use crate::{problem, recover, time};
use git::Git;
use protocol::*;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, SystemTime};
use store::{Extra, Store};
use tokio::sync::Notify;
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};

pub struct Engine {
    pub hub: Hub,
    pub store: Store,
    pub git: Git,
    pub data: PathBuf,
    pub fake: bool,
    pub hold_clock: tokio::sync::watch::Sender<()>,
    /// The last check left out an agent, because the shell of the user hadn't said yet where programs are.
    pub left_out: tokio::sync::watch::Sender<bool>,
    /// Someone asked the engine to end, and nothing worked at that moment.
    pub quit: Notify,
    /// What windows don't see of a task. Written together with the task itself.
    pub extras: Mutex<HashMap<Id, Extra>>,
    workers: Mutex<HashMap<Id, UnboundedSender<(Call, Asker)>>>,
    /// A task cannot join a project between the removal snapshot and ProjectGone.
    /// Also records user actions that can change files while the task looks idle.
    project_changes: Mutex<HashMap<Id, Action>>,
    count_saved: Condvar,
    /// Tells the worker of a task to count its changes again.
    pub differs: Mutex<HashMap<Id, Arc<Notify>>>,
    /// How long turns took, for the estimates in `AgentInfo`.
    pub turns: crate::turns::Turns,
    pub auto: crate::auto::Auto,
    /// Pull requests, issues and CI.
    pub pulls: crate::pulls::Pulls,
    /// Two tasks that change the same lines.
    pub clashes: crate::clashes::Clashes,
    /// Chats of Claude Code and Codex.
    pub bring: crate::bring::Bring,
    /// Questions to an agent beside a task, such as a look at its changes.
    pub errands: crate::errand::Errands,
    pub updates: crate::updates::Updates,
    /// Agents that are updated by themselves.
    pub renews: crate::self_update::Renews,
    /// Clones that run now, by the window's id, with their Stop.
    clones: Mutex<HashMap<Id, Arc<AtomicBool>>>,
    /// A sign-in of an agent that waits for the browser: its Stop, and where a code goes.
    signing: Mutex<Option<(Arc<Notify>, UnboundedSender<String>)>>,
    /// The folders that windows show.
    pub trees: crate::tree::Trees,
    /// The search in files that each window has going.
    pub searches: crate::search::Searches,
    /// What the user put in the Recycle Bin.
    pub binnings: crate::by_hand::Binnings,
    /// What agents do now with the page in the browser tab.
    pub pages: crate::page::Pages,
    /// What agents may do without a question, because the user said so.
    pub allowed: crate::allow::Allowed,
    /// The user's own rules for agents.
    pub house: crate::house::House,
    /// More than one account of Claude Code and Codex.
    pub accounts: crate::accounts::Accounts,
    /// Limits on use that the user set.
    pub caps: crate::caps::Caps,
    /// Saved resets of a plan, and the ones that were asked for.
    pub resets: crate::resets::Saved,
    /// OpenCode and the agents that the user added.
    pub own: crate::own_agents::OwnAgents,
    pub computers: crate::spot::Computers,
    /// One complete refresh at a time. Within a refresh the agents still answer in parallel.
    agent_refresh: tokio::sync::Mutex<()>,
    /// The names behind `@` in the message box.
    pub finder: crate::find::Finder,
    /// Skills, tool servers and plugins of the agents, and which of them are off.
    pub plugins: crate::plugins::Plugins,
    /// Services with a key of the user, for every agent.
    pub connect: crate::connect::Connect,
    pub terms: Terms,
    /// Keeps the computer awake, when the user wants that.
    pub awake: crate::awake::Keeper,
    /// Questions on the side that are being answered.
    pub asides: crate::aside::Asides,
    /// Work that a restart cut off and that goes on by itself, when the user wants that.
    pub again: crate::again::Again,
    pub serving: task::programs::Serving,
    /// An agent for the task that the user is writing now.
    pub spare: crate::spare::Spare,
    /// The plan of the test agent with `--fake`, as `SAVRION_FAKE_LIMITS` says.
    pub pretend: Vec<Limit>,
}

enum Action {
    Editing,
    SavingCount,
}

/// A file operation keeps its place without holding the mutex during I/O.
pub(crate) struct ProjectAction(Arc<Engine>, Id);

impl Drop for ProjectAction {
    fn drop(&mut self) {
        let finished = lock(&self.0.project_changes).remove(&self.1);
        if matches!(finished, Some(Action::SavingCount)) {
            self.0.count_saved.notify_all();
        }
    }
}

/// Who waits for a reply. Every request gets exactly one, also when a worker breaks.
pub struct Asker {
    pub window: Arc<Window>,
    pub id: u64,
    pub replied: bool,
}

impl Asker {
    pub fn reply(mut self, result: Result<Reply, Problem>) {
        self.send(result);
    }

    fn send(&mut self, result: Result<Reply, Problem>) {
        self.replied = true;
        let result = match result {
            Ok(reply) => Outcome::Ok(reply),
            Err(problem) => Outcome::Err(problem),
        };
        self.window.send(&Push::Reply {
            id: self.id,
            result,
        });
    }
}

impl Drop for Asker {
    fn drop(&mut self) {
        if !self.replied {
            self.send(Err(problem(
                "Savrion couldn't do this. Try it again.",
                None,
            )));
        }
    }
}

/// A problem with Savrion's own files.
pub fn disk(e: impl std::fmt::Display) -> Problem {
    problem(
        "Savrion can't read or write its own files. Is the disk full?",
        Some(format!("{e:#}")),
    )
}

/// How much work with Git or the disk is going on. The engine never ends in the middle of it.
static JOBS: AtomicUsize = AtomicUsize::new(0);

pub fn jobs() -> usize {
    JOBS.load(Ordering::SeqCst)
}

/// Names in the folders that `Engine::one_place` looks at. Asking the disk once per task takes long with thousands. None:
/// the folder couldn't be read, so each task asks.
struct There {
    data: PathBuf,
    tasks: Option<std::collections::HashSet<std::ffi::OsString>>,
    copies: Option<std::collections::HashSet<std::ffi::OsString>>,
}

impl There {
    fn read(data: &Path) -> There {
        let names = |dir: &str| match std::fs::read_dir(data.join(dir)) {
            Ok(all) => all
                .map(|f| f.map(|f| f.file_name()))
                .collect::<Result<_, _>>()
                .ok(),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some(Default::default()),
            Err(_) => None,
        };
        There {
            data: data.to_owned(),
            tasks: names("tasks"),
            copies: names("copies"),
        }
    }

    /// It may have a desk file. `Git::desk` reads it.
    fn desk(&self, task: &Id) -> bool {
        let name = format!("{task}.desk");
        self.tasks
            .as_ref()
            .is_none_or(|n| n.contains(std::ffi::OsStr::new(&name)))
    }

    fn copy(&self, task: &Id) -> bool {
        match &self.copies {
            Some(names) => names.contains(std::ffi::OsStr::new(task)),
            None => self.data.join("copies").join(task).exists(),
        }
    }
}

/// A task that does nothing by itself after the start. Only the window uses the number of its last event, until a worker
/// starts for it.
fn resting(t: &Task, x: &Extra) -> bool {
    use TaskState::*;
    matches!(t.state, Answered | Done | Failed | Stopped | Ready | Merged)
        && t.queue.is_empty()
        && t.moving.is_none()
        && t.goes_on.is_none()
        && t.solve.is_none()
        && t.running_checks.is_none()
        && x.pending_handoff.is_none()
        && x.going.is_none()
        && x.interrupted_chat.is_none()
}

/// One of [`jobs`] while it lives.
pub struct Job(u64);

/// Where each job of [`jobs`] began, for the log when the end waits long.
static WHERE: Mutex<Vec<(u64, &'static std::panic::Location<'static>)>> = Mutex::new(Vec::new());

impl Drop for Job {
    fn drop(&mut self) {
        lock(&WHERE).retain(|(n, _)| *n != self.0);
        JOBS.fetch_sub(1, Ordering::SeqCst);
    }
}

/// The engine doesn't end until this is dropped. For a job that has to wait before it can begin.
#[track_caller]
pub fn job() -> Job {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst) as u64;
    lock(&WHERE).push((n, std::panic::Location::caller()));
    JOBS.fetch_add(1, Ordering::SeqCst);
    Job(n)
}

/// Where the jobs that run now began.
pub fn jobs_where() -> Vec<String> {
    lock(&WHERE).iter().map(|(_, at)| at.to_string()).collect()
}

/// Runs work that blocks on a thread for that. A panic in it becomes a `Problem`. The engine doesn't end before it's done.
#[track_caller]
pub fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, Problem> + Send + 'static,
) -> impl Future<Output = Result<T, Problem>> + Send + 'static {
    let busy = job();
    run_blocking(move || {
        let _busy = busy;
        crate::waits::watched(work)
    })
}

/// Like [`blocking`], for work that the engine may leave when it ends: it only looks, or what it makes only counts once
/// it's whole, as a snapshot of Git.
pub async fn blocking_light<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, Problem> + Send + 'static,
) -> Result<T, Problem> {
    run_blocking(move || crate::waits::watched(work)).await
}

async fn run_blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, Problem> + Send + 'static,
) -> Result<T, Problem> {
    tokio::task::spawn_blocking(work)
        .await
        .unwrap_or_else(|e| Err(problem("Something in Savrion broke.", Some(e.to_string()))))
}

impl Engine {
    /// Everything as it was, with each task in a state that is true now.
    pub fn open(data: &Path, fake: bool) -> Result<Arc<Self>, Problem> {
        let e = Arc::new(Self {
            hub: Hub::default(),
            store: Store::open(data).map_err(disk)?,
            git: Git::new(data.to_owned())?,
            data: data.to_owned(),
            fake,
            hold_clock: tokio::sync::watch::Sender::new(()),
            left_out: tokio::sync::watch::Sender::new(false),
            quit: Notify::new(),
            extras: Mutex::default(),
            workers: Mutex::default(),
            project_changes: Mutex::default(),
            count_saved: Condvar::new(),
            differs: Mutex::default(),
            errands: Default::default(),
            updates: Default::default(),
            renews: crate::self_update::Renews::open(data),
            clones: Mutex::default(),
            signing: Mutex::default(),
            trees: Default::default(),
            searches: Default::default(),
            binnings: Default::default(),
            pages: Default::default(),
            allowed: crate::allow::Allowed::open(data),
            awake: crate::awake::Keeper::open(data),
            again: crate::again::Again::open(data),
            asides: Default::default(),
            house: crate::house::House::open(data),
            accounts: crate::accounts::Accounts::open(data),
            caps: crate::caps::Caps::open(data, fake),
            resets: crate::resets::Saved::open(data, fake),
            own: crate::own_agents::OwnAgents::open(data),
            computers: crate::spot::Computers::open(data),
            agent_refresh: Default::default(),
            finder: Default::default(),
            plugins: crate::plugins::Plugins::open(data, fake),
            connect: crate::connect::Connect::open(data, fake),
            terms: Terms::default(),
            serving: Default::default(),
            spare: Default::default(),
            turns: crate::turns::Turns::open(data),
            auto: crate::auto::Auto::open(data, fake),
            pulls: crate::pulls::Pulls::open(data, fake),
            clashes: crate::clashes::Clashes::open(data),
            bring: crate::bring::Bring::open(fake),
            pretend: match fake {
                true => {
                    crate::pretend::limits(std::env::var("SAVRION_FAKE_LIMITS").ok().as_deref())
                }
                false => vec![],
            },
        });
        for project in e.store.projects().map_err(disk)? {
            computer::keep_out(Path::new(&project.folder));
            e.hub.change(Change::Project { project });
        }
        e.load_tasks(|t| t.works == WorksIn::Alone || e.hub.has_project(&t.project))?;
        crate::plugins::show_skills(&e, None);
        e.connect.show(&e);
        crate::key::load(data);
        crate::allow::show(&e);
        e.clashes.show(&e);
        e.auto.show(&e);
        e.caps.show(&e);
        // A step without asking is kept on disk right away, so a restart before the next check can't forget it.
        let weak = Arc::downgrade(&e);
        agents::on_unasked(move |kind| {
            let Some(e) = weak.upgrade() else {
                return false;
            };
            e.own.keep_unasked();
            e.hub.update_agents(|all| {
                let ours = all.iter_mut().filter(|a| a.kind == kind);
                let acp = ours.filter_map(|a| a.acp.as_mut()).filter(|a| a.asks_first);
                acp.map(|a| a.asks_first = false).count() > 0
            });
            true
        });
        Ok(e)
    }

    /// Workers only start when someone asks for their task. These have something to do at a time of their own: a held
    /// message or a move that waits.
    pub fn wake(self: &Arc<Self>) {
        // First, so that a message that waits for the internet comes after the work that was cut off.
        for task in self.again.take() {
            self.call(Call::TaskGoesAgain { task }, nobody());
        }
        let half = lock(&self.extras)
            .iter()
            .filter(|(_, x)| x.going.is_some())
            .map(|(id, _)| id.clone())
            .collect::<Vec<_>>();
        for id in self.hub.waiting().into_iter().chain(half) {
            self.worker(&id);
        }
    }

    /// After the start: `Store::tasks_now` took the number of the last event of each task from the index or the list.
    /// This looks at the chat files themselves, newest task first, and corrects what differs. Opening a chat or starting
    /// its worker checks that one first. Not a counted job: stopping in the middle loses nothing.
    pub async fn check_chats(e: std::sync::Weak<Self>) {
        // The window comes first, also with the pretend agent, so that its timings count.
        tokio::time::sleep(Duration::from_secs(2)).await;
        // An engine that ended meanwhile keeps nothing open for this.
        let Some(e) = e.upgrade() else { return };
        let _ = tokio::task::spawn_blocking(move || e.check_all_chats()).await;
    }

    fn check_all_chats(&self) {
        let mut tasks: Vec<(Time, Id, Id)> = self
            .hub
            .tasks_where(|t| self.store.unchecked_chat(&t.chat))
            .into_iter()
            .map(|t| (t.since, t.chat, t.id))
            .collect();
        tasks.sort_by(|a, b| b.cmp(a));
        let owner: HashMap<&Id, &Id> = tasks.iter().map(|(_, chat, id)| (chat, id)).collect();
        let chats: Vec<Id> = tasks.iter().map(|(_, chat, _)| chat.clone()).collect();
        let found = |chat: &Id, seq| {
            if let Some(id) = owner.get(chat) {
                self.hub.set_seq(id, seq);
            }
        };
        // What the user opens meanwhile goes first.
        self.store.check_all(&chats, found, git::after_others);
    }

    /// Makes the number of this task's last event true to its chat file, if that didn't happen yet. See `check_chats`.
    fn check_seq(&self, id: &Id, chat: &Id) {
        // An error leaves the number as it was, as at the start before.
        let _ = self.store.check(chat, |seq| self.hub.set_seq(id, seq));
    }

    /// Savrion stopped while this task moved between a folder and its own copy. The place that was saved counts. `there`:
    /// what is in the folders of tasks and copies, read once for all tasks.
    fn one_place(&self, t: &Task, there: &There) {
        match t.works {
            WorksIn::Copy if there.desk(&t.id) && self.git.desk(&t.id).is_some() => {
                drop(self.git.stand(&t.id))
            }
            WorksIn::Copy => {}
            _ if there.copy(&t.id) => drop(self.git.drop_copy(&t.id)),
            _ => {}
        }
    }

    fn load_tasks(&self, wanted: impl Fn(&Task) -> bool) -> Result<Vec<Id>, Problem> {
        let mut wake = Vec::new();
        let there = There::read(&self.data);
        for (mut t, mut x) in self.store.tasks_now().map_err(disk)? {
            if wanted(&t) {
                // What goes on by itself after the start needs the true number now. The rest waits for `check_chats`.
                if !resting(&t, &x) {
                    let _ = self.store.check(&t.chat, |seq| t.seq = seq);
                }
                self.one_place(&t, &there);
                if x.pending_handoff.is_some() {
                    task::handoff::recover(self, &mut t, &mut x);
                }
                if task::schedule::repair_empty_revision(&mut t) {
                    self.store.put_task(&t, &x).map_err(disk)?;
                }
                // Checks that ran when Savrion closed ended with it.
                if t.running_checks.take().is_some() {
                    self.store.put_task(&t, &x).map_err(disk)?;
                }
                if task::programs::none_runs(&mut t) {
                    self.store.put_task(&t, &x).map_err(disk)?;
                }
                crate::setup::halt(&mut t);
                // Without this the task can't go on, and it says why.
                t.capped = None;
                let half = task::solve::after_restart(self, &mut t, &mut x);
                if busy(t.state) {
                    // One broken chat must not take the other tasks along.
                    if let Err(p) = recover::after_restart(self, &mut t, &mut x) {
                        (t.state, t.problem, t.question, t.merge) =
                            (TaskState::Failed, Some(p), None, None);
                    }
                    self.store.put_task(&t, &x).map_err(disk)?;
                }
                if let Err(p) = half {
                    (t.state, t.problem) = (TaskState::Failed, Some(p));
                }
                let _guard = lock(&self.project_changes);
                if !wanted(&t) {
                    continue;
                }
                if Hub::waits(&t) || x.going.is_some() {
                    wake.push(t.id.clone());
                }
                lock(&self.extras).insert(t.id.clone(), x);
                self.hub.change(Change::Task { task: t });
            }
        }
        Ok(wake)
    }

    pub fn call(self: &Arc<Self>, call: Call, to: Asker) {
        use Call::*;
        if let Some(p) = crate::spot::refuses(self, &call) {
            return to.reply(Err(p));
        }
        match call {
            Hello { .. } => to.reply(Err(problem("This window is already connected.", None))),
            ProjectAdd { folder } => self.later(to, move |e| e.add_project(&folder)),
            ProjectTrust {
                folder,
                stamp,
                trust,
            } => self.later(to, move |e| {
                e.git.allow_programs(Path::new(&folder), &stamp, trust)?;
                Ok(Reply::Done)
            }),
            ProjectMove { project, folder } => {
                self.later(to, move |e| crate::moved::go(e, &project, &folder))
            }
            ProjectExtras { project } => self.later(to, move |e| {
                let project = e.hub.project(&project).ok_or_else(project_gone)?;
                Ok(Reply::Extras {
                    extras: e.git.extras(&project)?,
                })
            }),
            ProjectExtrasGet { project, id } => {
                self.later(to, move |e| e.get_extras(&project, &id))
            }
            GitTrust { folder } => self.later(to, move |e| {
                e.git.trust(Path::new(&folder))?;
                Ok(Reply::Done)
            }),
            GitName {
                project,
                name,
                email,
                all,
            } => self.later(to, move |e| {
                let project = e.hub.project(&project).ok_or_else(project_gone)?;
                e.git
                    .call_me(Path::new(&project.folder), &name, &email, all)?;
                Ok(Reply::Done)
            }),
            GitCheck {} => self.later(to, |e| {
                crate::gitless::look(e);
                Ok(Reply::Done)
            }),
            WaitStop { id } => self.later(to, move |_| crate::waits::stop(&id)),
            ProjectRemove { project } => self.later(to, move |e| e.remove_project(&project)),
            ProjectClone { id, url, into } => {
                self.later(to, move |e| e.clone_project(&id, &url, &into))
            }
            ProjectCloneStop { id } => {
                let stop = lock(&self.clones).get(&id).cloned();
                match stop {
                    Some(stop) => {
                        stop.store(true, Ordering::Relaxed);
                        to.reply(Ok(Reply::Done));
                    }
                    None => to.reply(Err(problem("This clone has already ended.", None))),
                }
            }
            ProjectNew { into, name, commit } => self.later(to, move |e| {
                let folder = e.git.new_folder(Path::new(&into), &name, commit)?;
                e.add_project(&folder.to_string_lossy())
            }),
            TaskStart { .. } | TaskSchedule { .. } => {
                self.later(to, move |e| e.start_task(call, None))
            }
            AutoSet { id, plan, on } => self.later(to, move |e| e.auto.set(e, id, plan, on)),
            AutoOn { id, on } => self.later(to, move |e| e.auto.switch(e, &id, on)),
            AutoRunNow { id } => self.later(to, move |e| e.auto.run_now(e, &id)),
            AutoStop { id } => self.later(to, move |e| e.auto.stop(e, &id)),
            AutoCopy { id } => self.later(to, move |e| e.auto.copy(e, &id)),
            AutoDelete { id } => self.later(to, move |e| e.auto.delete(e, &id)),
            AutoBringBack { id } => self.later(to, move |e| e.auto.bring_back(e, &id)),
            AutoRuns { id, before, limit } => {
                self.later(to, move |e| e.auto.runs(id, before, limit))
            }
            AutoWeek { project, starts } => {
                self.later(to, move |e| e.auto.week(e, &project, &starts))
            }
            AutoLook { project, command } => {
                let e = self.clone();
                tokio::spawn(
                    async move { to.reply(e.auto.try_look(&e, &project, &command).await) },
                );
            }
            AutoLookStop {} => to.reply(self.auto.stop_try()),
            AutoPost { id, run, at, text } => {
                self.later(to, move |e| e.auto.post(e, &id, &run, at, text))
            }
            AutoPostDrop { id, run, at, back } => {
                self.later(to, move |e| e.auto.drop_comment(e, &id, &run, at, back))
            }
            AwakeRead {} => to.reply(Ok(Reply::Awake {
                awake: self.awake.show(),
            })),
            AsideAsk {
                id,
                task,
                text,
                before,
            } => {
                let q = crate::aside::Question {
                    id,
                    task,
                    text,
                    before,
                };
                tokio::spawn(crate::aside::ask(self.clone(), q, to));
            }
            AsideStop { id } => {
                self.asides.stop(&id);
                to.reply(Ok(Reply::Done));
            }
            AgainRead {} => to.reply(Ok(Reply::Again {
                on: self.again.is_on(),
            })),
            AgainSet { on } => self.later(to, move |e| e.again.set(on)),
            AgentsNewRead {} => to.reply(Ok(Reply::AgentsNew {
                new: self.renews.shown(),
            })),
            AgentsNewSet { on } => self.later(to, move |e| crate::self_update::set(e, on)),
            AwakeSet { on, battery } => self.later(to, move |e| e.awake.set(e, on, battery)),
            TaskTree { task, folder } => {
                let window = to.window.clone();
                self.later(to, move |e| {
                    let entries = Trees::read(e, &window, &task, &folder)?;
                    Ok(Reply::Tree { folder, entries })
                })
            }
            TaskTreeClose { task, folder } => {
                self.trees.close(&to.window, &task, &folder);
                to.reply(Ok(Reply::Done));
            }
            TaskFileWatch { task, path } => {
                let window = to.window.clone();
                // Right now, so that a close that comes after it also counts after it.
                self.trees.hold(&window, &task, &path);
                self.later(to, move |e| {
                    let at = Trees::watch(e, &window, &task, &path)?;
                    Ok(Reply::FileAt { at })
                })
            }
            TaskFileClose { task, path } => {
                self.trees.let_go(&to.window, &task, &path);
                to.reply(Ok(Reply::Done));
            }
            TaskText { .. }
            | TaskWrite { .. }
            | TaskMake { .. }
            | TaskRename { .. }
            | TaskRemove { .. }
            | TaskRemoveUndo { .. } => crate::by_hand::answer(self, call, to),
            TaskSearch {
                task,
                id,
                text,
                exact,
                word,
            } => {
                let want = crate::search::Want { text, exact, word };
                let began = crate::search::start(self, &to.window, task, id, want);
                to.reply(began);
            }
            TaskSearchStop {} => {
                self.searches.stop(&to.window);
                to.reply(Ok(Reply::Done));
            }
            TermOpen {
                task,
                cols,
                rows,
                runs,
            } => {
                let e = self.clone();
                tokio::spawn(
                    async move { to.reply(Terms::open(&e, &task, (cols, rows), runs).await) },
                );
            }
            // These answer here and now, so they keep their order.
            TermAttach { term } => {
                let text = self.terms.attach(&to.window, &term);
                to.reply(text)
            }
            TermAck { term, at } => {
                let done = self.terms.ack(&to.window, &term, at);
                to.reply(done)
            }
            TermInput { term, data } => self.terms.input(&term, data, to),
            TermResize { term, cols, rows } => to.reply(self.terms.resize(self, &term, cols, rows)),
            TermClose { term } => to.reply(self.terms.close(self, &term)),
            GithubRead {
                project,
                what,
                age,
                pages,
            } => self.later(to, move |e| {
                let github = e.pulls.read(e, &project, what, age, pages)?;
                Ok(Reply::GitHub { github })
            }),
            GithubPull {
                project,
                number,
                age,
            } => self.later(to, move |e| {
                let page = e.pulls.page(e, &project, number, age)?;
                Ok(Reply::Pull { page })
            }),
            GithubIssue { project, number } => self.later(to, move |e| {
                let page = e.pulls.issue(e, &project, number)?;
                Ok(Reply::Issue { page })
            }),
            GithubWhy { project, check } => self.later(to, move |e| {
                let why = e.pulls.why(e, &project, &check)?;
                Ok(Reply::Why { why })
            }),
            GithubLog { project, check } => {
                self.later(to, move |e| e.pulls.log(e, &project, &check))
            }
            GithubSeen {
                project,
                number,
                head,
                file,
                read,
            } => self.later(to, move |e| {
                Ok(e.pulls.seen(e, &project, number, head, file, read))
            }),
            GithubPost {
                project,
                repo,
                post,
            } => self.later(to, move |e| e.pulls.post(e, &project, &repo, post)),
            GithubMerge { .. } => self.later(to, move |e| e.pulls.merge(e, call)),
            GithubMergeUndo { project, number } => {
                self.later(to, move |e| e.pulls.undo(e, &project, number))
            }
            GithubQuote { project, part } => {
                self.later(to, move |e| e.pulls.quote(e, &project, part))
            }
            GithubTask { .. } => self.later(to, move |e| e.pulls.start(e, call)),
            ClashAnswer { id, first, text } => {
                self.later(to, move |e| e.clashes.answer(e, &id, first, text))
            }
            ProjectPull { project } => self.later(to, move |e| crate::clashes::bring(e, &project)),
            ProjectBranches { project } => {
                self.later(to, move |e| crate::branches::list(e, &project))
            }
            ProjectBranchOpen { project, branch } => self.later(to, move |e| {
                crate::branches::open(e, &project, git::Open::There(&branch))
            }),
            ProjectBranchNew { project, name } => self.later(to, move |e| {
                crate::branches::open(e, &project, git::Open::New(&name))
            }),
            GitLook { task } => {
                self.clashes.look_at(task);
                to.reply(Ok(Reply::Done));
            }
            GithubDraft { task } => self.later(to, move |e| {
                let draft = e.pulls.draft(e, &task)?;
                Ok(Reply::PullDraft { draft })
            }),
            GithubSignIn {} => self.later(to, |e| e.pulls.sign_in(e)),
            GithubSignInStop {} => {
                self.pulls.stop_sign_in();
                to.reply(Ok(Reply::Done));
            }
            AllowRemove { rule } => self.later(to, move |e| {
                e.allowed.remove(&rule)?;
                crate::allow::show(e);
                Ok(Reply::Done)
            }),
            AllowBringBack { rule } => self.later(to, move |e| {
                e.allowed.bring_back(&rule)?;
                crate::allow::show(e);
                Ok(Reply::Done)
            }),
            AwayRead {} => to.reply(Ok(Reply::Away {
                waits: self.allowed.waits(),
            })),
            AwaySet { waits } => self.later(to, move |e| {
                e.allowed.wait_always(waits).map(|()| Reply::Done)
            }),
            ProjectSetup { project } => self.later(to, move |e| e.setup(&project, None)),
            ProjectSetupSet { project, setup } => {
                self.later(to, move |e| e.setup(&project, Some(setup)))
            }
            ProjectChecks { project } => self.later(to, move |e| e.own_checks(&project, None)),
            ProjectChecksSet { project, checks } => {
                self.later(to, move |e| e.own_checks(&project, Some(checks)))
            }
            ChatRead {
                chat,
                before,
                limit,
                helper,
                main,
            } => self.later(to, move |e| {
                e.check_chat(&chat)?;
                if let Some(task) = e.hub.task_of_chat(&chat) {
                    e.check_seq(&task, &chat);
                    if before.is_none() {
                        crate::bring::need(e, &task)?;
                    }
                }
                let limit = limit.clamp(1, 5000);
                let (events, more) = if main || helper.is_some() {
                    subagents::read_part(&e.store, &chat, before, limit, helper.as_ref())?
                } else {
                    e.store.read(&chat, before, limit).map_err(disk)?
                };
                Ok(Reply::Events { events, more })
            }),
            SubagentsRead { task } => self.later(to, move |e| {
                let task = e
                    .hub
                    .task(&task)
                    .ok_or_else(|| problem("This task is gone.", None))?;
                let all = Subagents::read(&e.store, &task.chat, task.agent, e.fake)?;
                Ok(Reply::Subagents {
                    subagents: all.list(task.subagents > 0),
                })
            }),
            ChatOutput { chat, full } => self.later(to, move |e| {
                e.check_chat(&chat)?;
                Ok(Reply::Text {
                    text: e.store.output(&chat, &full).map_err(disk)?,
                })
            }),
            AgentsCheck {} => {
                let e = self.clone();
                tokio::spawn(async move {
                    to.reply(Ok(Reply::Agents {
                        agents: e.check_agents().await,
                    }))
                });
            }
            AgentsKnown {} => {
                // A pretend Savrion finds nothing, so that nothing real can be turned on in it.
                let fake = self.fake;
                tokio::spawn(async move {
                    let look = move || Ok(agents::known::look(!fake));
                    to.reply(blocking(look).await.map(|agents| Reply::Known { agents }))
                });
            }
            AgentKey { agent, used } => {
                if let Err(p) = crate::key::choose(&self.data, agent, used) {
                    return to.reply(Err(p));
                }
                let e = self.clone();
                tokio::spawn(async move {
                    let agents = e.check_agents().await;
                    to.reply(Ok(Reply::Agents { agents }))
                });
            }
            AgentSwitch { agent, on } => self.own_change(to, move |e| e.own.switch(agent, on)),
            AgentAdd { name, command } => self.own_change(to, move |e| e.own.add(&name, &command)),
            AgentRemove { agent } => self.own_change(to, move |e| e.own.remove(agent)),
            // The test engine never opens a browser.
            AgentSignIn { .. } if self.fake => to.reply(Err(problem(
                "This is a pretend Savrion, so there is nothing to sign in to.",
                None,
            ))),
            AgentSignIn { agent, account } => {
                let env = match self.accounts.find(agent, &account) {
                    Ok(one) => one
                        .map(|o| agents::account_env(agent, &o.folder))
                        .unwrap_or_default(),
                    Err(p) => return to.reply(Err(p)),
                };
                let stop = Arc::new(Notify::new());
                let (code, codes) = unbounded_channel();
                let before = lock(&self.signing).replace((stop.clone(), code));
                if let Some((before, _)) = before {
                    before.notify_one();
                }
                let e = self.clone();
                tokio::spawn(async move {
                    let hub = e.clone();
                    let heard = move |h: agents::Waits| {
                        hub.hub.change(Change::AgentSignIn {
                            agent,
                            account: account.clone(),
                            url: h.url,
                            code: h.code,
                            wrong: h.wrong,
                        })
                    };
                    to.reply(
                        match agents::sign_in(agent, &env, &stop, codes, heard).await {
                            Ok(()) => Ok(Reply::Agents {
                                agents: e.check_agents().await,
                            }),
                            Err(p) => Err(p),
                        },
                    )
                });
            }
            AgentSignInCode { code } => {
                if let Some((_, codes)) = &*lock(&self.signing) {
                    let _ = codes.send(code);
                }
                to.reply(Ok(Reply::Done));
            }
            AgentSignInStop {} => {
                if let Some((stop, _)) = lock(&self.signing).take() {
                    stop.notify_one();
                }
                to.reply(Ok(Reply::Done));
            }
            FilesFind {
                project,
                task,
                text,
                first,
                limit,
            } => self.later(to, move |e| {
                crate::find::Finder::find(e, &project, task.as_ref(), &text, &first, limit)
            }),
            PageDone { id, said } => {
                self.pages.done(&to.window, &id, said);
                to.reply(Ok(Reply::Done));
            }
            FileKeep { name, data } => self.later(to, move |e| {
                let path = files::keep(&e.data, &name, &data)?;
                Ok(Reply::Text {
                    text: path.to_string_lossy().into_owned(),
                })
            }),
            FileLook { file, password } => self.later(to, move |e| {
                let look = crate::look::look(&e.data, &file, password)?;
                Ok(Reply::Look { look })
            }),
            RulesRead {} => to.reply(Ok(Reply::Rules {
                rules: self.house.rules(),
            })),
            RulesSet { rules } => self.later(to, move |e| e.house.set(rules)),
            UsageRead { days } => self.later(to, move |e| crate::used::read(e, days)),
            ResourcesRead {} => self.later(to, |e| Ok(crate::load::now(e))),
            StorageRead {} => self.later(to, |e| crate::load::storage(e)),
            HeldRead {} => self.later(to, |e| Ok(crate::ground::held(e))),
            HeldBack { id, name } => self.later(to, move |e| {
                e.git.held_back(&id, name.as_deref()).map(|()| Reply::Done)
            }),
            HeldDelete { id } => {
                self.later(to, move |e| e.git.held_delete(&id).map(|()| Reply::Done))
            }
            EngineCalm {} => to.reply(Ok(Reply::Calm {
                calm: crate::calm::calm(self),
            })),
            EngineStop {} | EngineStopForUpdate {} => match self.working() {
                None => {
                    if matches!(call, EngineStopForUpdate {}) {
                        let calm = crate::calm::calm(self);
                        if !calm.runs.is_empty() {
                            return to.reply(Ok(Reply::Calm { calm }));
                        }
                    }
                    to.reply(Ok(Reply::Done));
                    self.quit.notify_one();
                }
                Some(text) => to.reply(Err(problem(&text, None))),
            },
            AgentWarm { .. } => {
                crate::spare::warm(self, call, to.window.clone());
                to.reply(Ok(Reply::Done));
            }
            // Only a wish: when it can't be, nothing is wrong and nothing changes.
            TaskWarm { ref task } => match crate::task::ahead::may(self, task) {
                true => self.to_worker(call, to),
                false => to.reply(Ok(Reply::Done)),
            },
            TaskPull { ref task, .. }
            | TaskPush { ref task, .. }
            | PullMerged { ref task, .. }
            | TaskSend { ref task, .. }
            | TaskAnswerUndo { ref task, .. }
            | QuestionWait { ref task, .. }
            | QueueEdit { ref task, .. }
            | QueueMove { ref task, .. }
            | QueueBack { ref task, .. }
            | QueueHold { ref task, .. }
            | TaskMove { ref task, .. }
            | TaskMoveCancel { ref task }
            | TaskChecksRun { ref task }
            | TaskChecksStop { ref task }
            | TaskSetupRun { ref task }
            | TaskSetupStop { ref task, .. }
            | TaskBringBack { ref task }
            | TaskRead { ref task, .. }
            | TaskDocument { ref task, .. }
            | TaskUnqueue { ref task, .. }
            | QueuePromote { ref task, .. }
            | QueueApprove { ref task, .. }
            | TaskAnswer { ref task, .. }
            | TaskStop { ref task }
            | SubagentStop { ref task, .. }
            | TaskContinue { ref task }
            | TaskSet { ref task, .. }
            | TaskRestore { ref task, .. }
            | TaskUndo { ref task, .. }
            | TaskPlace { ref task, .. }
            | TaskBack { ref task, .. }
            | TaskBackLook { ref task, .. }
            | TaskBackUndo { ref task, .. }
            | TaskHandover { ref task }
            | TaskGoesOn { ref task, .. }
            | TaskCommitDraft { ref task }
            | TaskCommit { ref task, .. }
            | TaskSave { ref task, .. }
            | TaskLost { ref task, .. }
            | TaskDelete { ref task }
            | TaskFiles { ref task, .. }
            | TaskDiff { ref task, .. }
            | TaskMerge { ref task, .. }
            | TaskMergeUndo { ref task }
            | ConnectAgain { ref task, .. }
            | TaskSolve { ref task, .. }
            | TaskSolveBack { ref task }
            | TaskClashes { ref task, .. }
            | TaskLifted { ref task, .. }
            | TaskGoesAgain { ref task }
            | TaskAsideUsed { ref task, .. }
            | TaskAside { ref task, .. }
            | TaskRest { ref task }
            | TaskProgramStart { ref task, .. }
            | TaskProgramStop { ref task, .. }
            | TaskProgramForget { ref task, .. }
            | TaskProgramLook { ref task }
            | TaskPin { ref task, .. }
            | TaskArchive { ref task, .. }
            | TaskLater { ref task, .. }
            | TaskTerminal { ref task, .. }
            | TaskMergeNow { ref task } => {
                let goes_on = matches!(
                    call,
                    TaskSend { .. } | TaskContinue { .. } | TaskMove { .. }
                );
                let old = lock(&self.extras).get(task).is_some_and(|x| {
                    x.is_old() && (goes_on || x.old.as_ref().is_some_and(|o| o.read.is_none()))
                });
                if !old {
                    return self.to_worker(call, to);
                }
                // Its messages come first, because its worker counts on from them.
                let (e, task) = (self.clone(), task.clone());
                tokio::spawn(async move {
                    let engine = e.clone();
                    match blocking(move || crate::bring::need(&engine, &task)).await {
                        Err(p) if goes_on => to.reply(Err(p)),
                        _ => e.to_worker(call, to),
                    }
                });
            }
            AccountAdd { .. }
            | AccountSet { .. }
            | AccountRemove { .. }
            | AccountBack { .. }
            | AccountWipe { .. }
            | AccountUse { .. } => crate::accounts::call(self, call, to),
            TaskStartAt { .. }
            | ComputersRead { .. }
            | ComputerAdd { .. }
            | ComputerChange { .. }
            | ComputerRemove { .. }
            | ComputerCheck { .. }
            | ComputerFolders { .. } => crate::spot::call(self, call, to),
            ResetLook { .. } | ResetUse { .. } | ResetBack { .. } => {
                crate::resets::call(self, call, to)
            }
            TaskReview { .. }
            | TaskReviewRead { .. }
            | TaskCommitWrite { .. }
            | TaskAsideStop { .. } => crate::errand::call(self, call, to),
            AgentUpdate { .. } | AgentUpdateStop {} => crate::updates::call(self, call, to),
            CapSet { cap } => self.later(to, move |e| e.caps.set(e, cap)),
            CapRemove { id } => self.later(to, move |e| e.caps.remove(e, &id)),
            PluginsRead { .. }
            | PluginsSwitch { .. }
            | PluginsCheck { .. }
            | PluginsSignIn { .. }
            | PluginsSignInStop {}
            | PluginsSignOut { .. }
            | PluginsLook { .. }
            | PluginsAdd { .. }
            | PluginsRemove { .. }
            | PluginsBack { .. }
            | SkillsLook { .. }
            | SkillsAdd { .. }
            | BroughtRead { .. }
            | BroughtAnswer { .. } => crate::plugins::call(self, call, to),
            ConnectRead {}
            | ConnectAdd { .. }
            | ConnectCheck { .. }
            | ConnectRemove { .. }
            | ConnectChoices { .. }
            | ConnectChoose { .. }
            | ConnectModels { .. }
            | ConnectLimit { .. }
            | ConnectPictures { .. }
            | ConnectMaking { .. }
            | ConnectStop { .. } => crate::connect::call(self, call, to),
            TaskBranch { task, upto } => {
                self.later(to, move |e| crate::branch::branch(e, &task, upto))
            }
            OldLook {} => self.later(to, |e| crate::bring::look(e)),
            OldBring { keys, setting } => {
                self.later(to, move |e| crate::bring::bring(e, &keys, setting))
            }
            SaidFind { text, limit } => {
                self.later(to, move |e| crate::bring::find(e, &text, limit))
            }
            // New calls whose engine side isn't built yet. Whoever builds one puts an arm for it above.
            #[allow(unreachable_patterns)]
            _ => to.reply(Err(problem("This doesn't work yet.", None))),
        }
    }

    fn to_worker(self: &Arc<Self>, call: Call, to: Asker) {
        let Some(task) = task_of(&call) else {
            return to.reply(Err(problem("This task is gone.", None)));
        };
        let mut sent = (call, to);
        // A worker that had nothing to do may end just now. Then a new one starts.
        for _ in 0..3 {
            match self.worker(&task) {
                Some(worker) => match worker.send(sent) {
                    Ok(()) => return,
                    Err(back) => sent = back.0,
                },
                None => return sent.1.reply(Err(problem("This task is gone.", None))),
            }
        }
        // Dropping the message still sends a reply.
    }

    /// The worker of a task ends by itself when it has nothing left to do. Only while nobody can send it anything, and
    /// only when no other call waits for it. True: it's gone, and the next call starts a new one.
    pub(crate) fn worker_ends(
        &self,
        id: &Id,
        calls: &tokio::sync::mpsc::UnboundedReceiver<(Call, Asker)>,
        differs: &Arc<Notify>,
    ) -> bool {
        // In the order of `let_go`.
        let active = lock(&self.project_changes);
        let mut workers = lock(&self.workers);
        if !calls.is_empty() || active.contains_key(id) {
            return false;
        }
        // A worker starts with its own `differs`, while `workers` is held: if that is still this one, so is the sender.
        let mut all = lock(&self.differs);
        if all.get(id).is_some_and(|d| Arc::ptr_eq(d, differs)) {
            all.remove(id);
            workers.remove(id);
        }
        true
    }

    /// Ends the worker of a task that has nothing to do, so that someone else can change the task. False: it's busy.
    pub fn let_go(&self, id: &Id) -> bool {
        let active = lock(&self.project_changes);
        if active.contains_key(id) {
            return false;
        }
        let mut workers = lock(&self.workers);
        let free = |t: Task| !busy(t.state) && t.queue.is_empty() && t.state != TaskState::Merging;
        let free = !workers.contains_key(id) || self.hub.task(id).is_some_and(free);
        if free {
            workers.remove(id);
            // A count from this worker may finish after the import replaces the chat.
            lock(&self.differs).remove(id);
        }
        free
    }

    /// A window could have opened one of these chats again after let_go.
    /// Keep a replacement worker from starting with pre-import state.
    pub(crate) fn register_import(&self, tasks: Vec<(Task, Extra)>) -> Result<(), Problem> {
        let workers = lock(&self.workers);
        if tasks
            .iter()
            .any(|(t, _)| workers.get(&t.id).is_some_and(|w| !w.is_closed()))
        {
            return Err(problem("A chat was opened during import. Try again.", None));
        }
        self.store.put_tasks(&tasks).map_err(disk)?;
        for (task, x) in tasks {
            lock(&self.extras).insert(task.id.clone(), x);
            // A known task keeps its number: its chat changes only when it is copied, and `check_chats` may have
            // corrected the number since the import read the task.
            let known = self.hub.edit_task(&task.id, |t| {
                *t = Task {
                    seq: t.seq,
                    ..task.clone()
                }
            });
            if known.is_none() {
                self.hub.change(Change::Task { task });
            }
        }
        Ok(())
    }

    /// What would be lost if the engine ended now, in words for the user.
    pub fn working(&self) -> Option<String> {
        if let Some(title) = self.hub.working() {
            return Some(format!(
                "“{title}” is still working. Stop it first, or wait until it's done."
            ));
        }
        if let Some((task, agent)) = self.errands.any() {
            let title = self.hub.task(&task).map(|t| t.title).unwrap_or_default();
            return Some(format!(
                "{} still looks at “{title}”. Stop it first, or wait until it's done.",
                agents::name(agent)
            ));
        }
        if let Some(agent) = self.updates.any() {
            return Some(format!(
                "{} is being updated. Wait until that's done.",
                agents::name(agent)
            ));
        }
        if let Some(task) = self.connect.is_making() {
            let title = self.hub.task(&task).map(|t| t.title).unwrap_or_default();
            return Some(format!(
                "A picture or a sound for “{title}” is still being made. Stop it first, or wait until it's there."
            ));
        }
        let (task, agent) = self.terms.working()?;
        let task = self.hub.task(&task)?;
        if agent {
            return Some(format!(
                "“{}” is open in its own terminal. Go back to the chat first.",
                task.title
            ));
        }
        Some(format!(
            "A program still runs in the terminal of “{}”. Close the terminal first, or wait until it's done.",
            task.title
        ))
    }

    fn later(
        self: &Arc<Self>,
        to: Asker,
        work: impl FnOnce(&Arc<Self>) -> Result<Reply, Problem> + Send + 'static,
    ) {
        let e = self.clone();
        tokio::spawn(async move { to.reply(blocking(move || work(&e)).await) });
    }

    /// Removes what was deleted long ago. What doesn't work is tried again the next day.
    pub fn clean(self: &Arc<Self>) {
        let now = time::millis(&time::now()).unwrap_or(0);
        for task in self.hub.deleted() {
            if task
                .deleted
                .as_deref()
                .and_then(time::millis)
                .is_some_and(|at| at + task::KEEP < now)
            {
                self.call(Call::TaskDelete { task: task.id }, nobody());
            }
        }
        // Also the tasks of projects that were taken out: they come back when the project does.
        // Only the ids: this runs at the start, and must not read thousands of chats.
        let tasks: Vec<Id> = self.store.listed().into_iter().map(|(t, _)| t.id).collect();
        self.house.clean(&tasks);
        self.again.clean(&tasks);
        crate::setup::spare::clean(&self.data);
        self.hold_files();
        let e = self.clone();
        // Also after it: it can take a while, and nobody waits for it.
        std::thread::spawn(move || e.git.desks_tidy());
        files::clean(
            &self.data,
            &tasks,
            SystemTime::now() - Duration::from_millis(task::KEEP),
        );
    }

    /// The files of tasks that Savrion 0.1.1 doesn't see stay when someone goes back to it. Also at the end, because after
    /// that an older Savrion can start.
    pub fn hold_files(&self) {
        let tasks = self.store.listed().into_iter().map(|(t, _)| t);
        let tasks: Vec<Id> = tasks.filter(store::placed).map(|t| t.id).collect();
        files::hold(&self.data, &tasks);
    }

    /// If the app ends in the 10 seconds before a merge, nothing merges.
    pub fn window_gone(self: &Arc<Self>, window: &Arc<Window>) {
        self.hub.remove_window(window);
        self.trees.window_gone(window);
        self.searches.stop(window);
        self.terms.window_gone(window);
        self.spare.window_gone(window);
        for task in self.hub.merges_nobody_sees() {
            self.call(Call::TaskMergeUndo { task }, nobody());
        }
        self.pages.closed(window);
        if !self.hub.watched() {
            self.pulls.nobody_sees(self);
            // A good moment: nobody waits for an agent now.
            self.renews.look_now();
        }
    }

    /// The worker of a task. It starts when it's first needed.
    /// If the task has a worker now: it did something since the engine started.
    pub(crate) fn has_worker(&self, id: &Id) -> bool {
        lock(&self.workers).get(id).is_some_and(|w| !w.is_closed())
    }

    /// `Task::head` and `Task::behind`, only shown. A task without a worker doesn't get one for this: the task in the hub
    /// changes, and a worker that starts later begins with that.
    pub(crate) fn stands(&self, id: &Id, head: Option<Head>, behind: Option<u32>) {
        let workers = lock(&self.workers);
        let call = Call::TaskStands {
            task: id.clone(),
            head: head.clone(),
            behind,
        };
        if let Some(w) = workers.get(id).filter(|w| !w.is_closed())
            && w.send((call, nobody())).is_ok()
        {
            return;
        }
        // While `workers` is held no worker can start with the task as it was. Only these change, so a number that
        // `check_chats` finds meanwhile stays.
        self.hub
            .edit_task(id, |task| (task.head, task.behind) = (head, behind));
    }

    fn worker(self: &Arc<Self>, id: &Id) -> Option<UnboundedSender<(Call, Asker)>> {
        let mut workers = lock(&self.workers);
        if let Some(w) = workers.get(id).filter(|w| !w.is_closed()) {
            return Some(w.clone());
        }
        // The worker goes on from the number in its task.
        let chat = self.hub.task(id)?.chat;
        self.check_seq(id, &chat);
        let task = self.hub.task(id)?;
        let extra = lock(&self.extras).get(id)?.clone();
        let (tx, rx) = unbounded_channel();
        workers.insert(id.clone(), tx.clone());
        let (e, id) = (self.clone(), id.clone());
        // Register this worker's notification handle before removal can disconnect it.
        let worker = Worker::new(e.clone(), task, extra);
        tokio::spawn(async move {
            let work = tokio::spawn(worker.run(rx));
            // One broken task never hurts another. Dropping its agent has stopped that too.
            if let Err(broke) = work.await {
                recover::worker_broke(&e, &id, broke.to_string());
            }
            lock(&e.workers).retain(|_, w| !w.is_closed());
        });
        Some(tx)
    }

    /// The window only gets files of chats that exist, so an id can never be a path to something else.
    fn check_chat(&self, chat: &Id) -> Result<(), Problem> {
        if self.hub.has_chat(chat) {
            Ok(())
        } else {
            Err(problem("This chat is gone.", None))
        }
    }

    pub async fn check_agents(&self) -> Vec<AgentInfo> {
        // A second probe must wait for session/new and its sign-in result before it can reuse the first.
        let _refresh = self.agent_refresh.lock().await;
        let known = self.hub.agents();
        // The real checks ask installed tools about accounts. Even a disabled
        // or missing tool in the fixture must not consult the user's profile.
        let built_in = async {
            if self.fake {
                Vec::new()
            } else {
                // It waits for the shell of the user, but not without end.
                agents::ready().await;
                let unsure = computer::unsure();
                let all = agents::check().await;
                let left_out = unsure && all.iter().any(|a| !a.found);
                self.left_out.send_replace(left_out);
                crate::known::sure(all, unsure)
            }
        };
        let (mut agents, own) = tokio::join!(built_in, self.own.check(self.fake));
        agents.extend(own);
        if self.fake {
            // Two, one with efforts, so that choosing a model and an effort can be tried too.
            let models = vec![
                Model {
                    id: "fake".into(),
                    name: "Recording".into(),
                    efforts: vec![],
                    default: true,
                },
                Model {
                    id: "fake-effort".into(),
                    name: "Recording with effort".into(),
                    efforts: vec![
                        Effort::Low,
                        Effort::Medium,
                        Effort::High,
                        Effort::Extra,
                        Effort::Max,
                    ],
                    default: false,
                },
            ];
            let version = Some(env!("CARGO_PKG_VERSION").into());
            // A pretend plan, so the sidebar can be tried. The real ones would mix real use into a pretend world.
            for a in &mut agents {
                a.limits.clear();
            }
            // First: a new task takes the first agent that is ready, and a test must never spend tokens.
            agents.insert(
                0,
                AgentInfo {
                    kind: AgentKind::Fake,
                    version,
                    found: true,
                    signed_in: Some(true),
                    models,
                    subagent_models: vec![],
                    limits: crate::pretend::now(&self.pretend),
                    resets: None,
                    estimates: vec![],
                    key: None,
                    old: None,
                    acp: None,
                    accounts: vec![],
                    usual: None,
                    counts: vec![CapUnit::Tokens],
                },
            );
            for kind in [AgentKind::Claude, AgentKind::Codex] {
                let mut stand_in = agents[0].clone();
                stand_in.kind = kind;
                stand_in.version = Some("pretend".into());
                stand_in.limits.clear();
                // For a test: its Claude is old until this command wrote the new version in the file `updated`.
                if kind == AgentKind::Claude
                    && let Ok(line) = std::env::var("SAVRION_FAKE_OLD")
                {
                    let new = std::fs::read_to_string(self.data.join("updated")).ok();
                    let newest = std::env::var("SAVRION_FAKE_NEWEST").ok();
                    let still = match (&new, newest) {
                        (Some(new), Some(newest)) => agents::update::newer(&newest, new.trim()),
                        (new, _) => new.is_none(),
                    };
                    stand_in.old = still.then_some(line);
                    let new = new.map(|n| n.trim().to_owned());
                    stand_in.version = new.or(stand_in.version);
                }
                agents.push(stand_in);
            }
            // The plan of a pretend Codex, when a test brings one.
            if let Some(exe) = self.resets.pretend()
                && let Some(codex) = agents.iter_mut().find(|a| a.kind == AgentKind::Codex)
            {
                let told = agents::check_codex_at(exe, &[]).await;
                (codex.limits, codex.resets) = (told.limits, told.resets);
            }
            // The Claude and Codex stand-ins must not inherit the recorder's capability.
            agents[0].subagent_models = agents::subagent_models(AgentKind::Fake)
                .iter()
                .map(|&id| id.to_owned())
                .collect();
        }
        // How much of a plan is used only comes while an agent works, so keep what we heard last.
        for a in &mut agents {
            a.estimates = self.turns.estimates(a.kind);
            let keep = match self.fake {
                true => a.kind == AgentKind::Fake,
                false => a.limits.is_empty(),
            };
            if let Some(old) = known.iter().find(|k| k.kind == a.kind) {
                crate::known::settle(a, old);
            }
            if let Some(old) = known
                .iter()
                .find(|k| keep && k.kind == a.kind && !k.limits.is_empty())
            {
                a.limits = match self.fake {
                    true => crate::pretend::now(&old.limits),
                    false => old.limits.clone(),
                };
            }
        }
        self.accounts.look(self, &mut agents, &known).await;
        self.resets.mark(&mut agents);
        // Said before a list that isn't whole and after one that is, so no window ever takes a slow shell for a removed agent.
        let looking = *self.left_out.borrow();
        if looking {
            self.hub.change(Change::Looking { on: true });
        }
        self.hub.checked_agents(&known, &mut agents);
        if !looking {
            self.hub.change(Change::Looking { on: false });
        }
        self.caps.show(self);
        agents
    }

    /// The limits of the plan that this account of an agent has, as it last said them.
    pub fn limits(&self, agent: AgentKind, account: &Id) -> Vec<Limit> {
        let Some(a) = self.hub.agents().into_iter().find(|a| a.kind == agent) else {
            return vec![];
        };
        match account.is_empty() {
            true => a.limits,
            false => a
                .accounts
                .into_iter()
                .find(|o| o.id == *account)
                .map(|o| o.limits)
                .unwrap_or_default(),
        }
    }

    /// A turn ended by itself. `ms` without the time questions waited for the user.
    pub fn turn_took(&self, agent: AgentKind, effort: Option<Effort>, ms: u64) {
        self.turns.add(agent, effort, ms);
        let estimates = self.turns.estimates(agent);
        self.hub.update_agents(|agents| {
            if let Some(a) = agents.iter_mut().find(|a| a.kind == agent)
                && a.estimates != estimates
            {
                a.estimates = estimates;
                return true;
            }
            false
        });
    }

    /// The project can move or go away while an import, task or move is being prepared.
    /// Check the folder and publish under the same lock as project removal.
    pub(crate) fn with_current_project<T>(
        &self,
        original: &Project,
        run: impl FnOnce(Project) -> Result<T, Problem>,
    ) -> Result<T, Problem> {
        let _guard = lock(&self.project_changes);
        run(self.checked_project(&original.id, Some(&original.folder))?)
    }

    /// Called while holding project_changes.
    fn checked_project(&self, id: &Id, folder: Option<&str>) -> Result<Project, Problem> {
        let current = self.hub.project(id).ok_or_else(project_gone)?;
        if folder != Some(current.folder.as_str()) {
            return Err(problem(
                "This project moved. Try again in its new folder.",
                None,
            ));
        }
        Ok(current)
    }

    pub(crate) fn add_project(self: &Arc<Self>, folder: &str) -> Result<Reply, Problem> {
        let found = self.git.look(Path::new(folder))?;
        self.git.ask_programs(&found.folder)?;
        let folder = found.folder.to_string_lossy().into_owned();
        // Made from the folder, so a project that was taken out gets its tasks back when you add it again.
        let guard = lock(&self.project_changes);
        let id = crate::moved::number_of(self, &folder)?;
        computer::keep_out(&found.folder);
        let works = self.hub.project(&id).and_then(|p| p.works);
        let name = found
            .folder
            .file_name()
            .map_or(folder.clone(), |n| n.to_string_lossy().into_owned());
        let project = Project {
            id,
            name,
            folder,
            base: found.base,
            tasks: 0,
            used: time::now(),
            works,
        };
        self.store.put_project(&project).map_err(disk)?;
        self.bring.invalidate(&project.id);
        self.hub.change(Change::Project {
            project: project.clone(),
        });
        drop(guard);
        let wake = self.load_tasks(|t| {
            t.project == project.id
                && !self.hub.has_task(&t.id)
                && self.hub.project(&project.id).is_some()
        })?;
        if let Ok(runtime) = tokio::runtime::Handle::try_current() {
            runtime.spawn(Self::check_chats(Arc::downgrade(self)));
        }
        for id in wake {
            self.worker(&id);
        }
        self.bring.resume();
        self.count_tasks(&project.id);
        Ok(Reply::Project {
            project: self.hub.project(&project.id).unwrap_or(project),
        })
    }

    /// The user's own checks of a project, and what its folder suggests. With `set`, that list is kept first.
    fn own_checks(&self, project: &Id, set: Option<CheckList>) -> Result<Reply, Problem> {
        let p = self
            .hub
            .project(project)
            .ok_or_else(|| problem("This project is gone.", None))?;
        if let Some(list) = &set {
            checks::save(&self.data, project, list)?;
        }
        Ok(Reply::Checks {
            saved: checks::saved(&self.data, project),
            suggested: checks::suggest(Path::new(&p.folder)),
        })
    }

    /// What gets new tasks of a project ready. With `set`, that list is kept first, as the user confirmed it.
    fn setup(self: &Arc<Self>, project: &Id, set: Option<SetupList>) -> Result<Reply, Problem> {
        let p = self
            .hub
            .project(project)
            .ok_or_else(|| problem("This project is gone.", None))?;
        if let Some(list) = &set {
            let folder = Path::new(&p.folder);
            let saved = crate::setup::allow(folder, folder, list)?;
            crate::setup::save(&self.data, project, &saved)?;
            crate::setup::answered(self, project, "");
        }
        Ok(Reply::Setup {
            setup: crate::setup::look(self, &p)?,
        })
    }

    /// Runs in its own thread. Progress goes to every window, at most when it changes.
    fn clone_project(self: &Arc<Self>, id: &Id, url: &str, into: &str) -> Result<Reply, Problem> {
        if !clone_name(id) {
            return Err(problem(
                "This clone needs a name of letters, digits, - and _.",
                Some(id.clone()),
            ));
        }
        let stop = Arc::new(AtomicBool::new(false));
        if lock(&self.clones)
            .insert(id.clone(), stop.clone())
            .is_some()
        {
            return Err(problem("A clone with this name already runs.", None));
        }
        let mut last = (String::new(), None);
        let cloned = self
            .git
            .clone_into(url, Path::new(into), &stop, |phase, percent| {
                if (&phase, percent) != (&last.0, last.1) {
                    last = (phase.clone(), percent);
                    self.hub.change(Change::Cloning {
                        id: id.clone(),
                        phase,
                        percent,
                    });
                }
            });
        lock(&self.clones).remove(id);
        self.add_project(&cloned?.to_string_lossy())
    }

    /// Runs in its own thread, and is shown and stopped like a clone.
    fn get_extras(&self, project: &Id, id: &Id) -> Result<Reply, Problem> {
        let project = self.hub.project(project).ok_or_else(project_gone)?;
        if !clone_name(id) {
            return Err(problem(
                "This needs a name of letters, digits, - and _.",
                Some(id.clone()),
            ));
        }
        let stop = Arc::new(AtomicBool::new(false));
        if lock(&self.clones)
            .insert(id.clone(), stop.clone())
            .is_some()
        {
            return Err(problem("This already runs.", None));
        }
        let mut last = (String::new(), None);
        let got = self.git.get_extras(&project, &stop, |phase, percent| {
            if (&phase, percent) != (&last.0, last.1) {
                last = (phase.clone(), percent);
                self.hub.change(Change::Cloning {
                    id: id.clone(),
                    phase,
                    percent,
                });
            }
        });
        lock(&self.clones).remove(id);
        Ok(Reply::Extras { extras: got? })
    }

    /// False: this task has no worker now.
    pub(crate) fn tell_worker(&self, task: &Id, call: Call, to: Asker) -> bool {
        let workers = lock(&self.workers);
        workers
            .get(task)
            .is_some_and(|w| w.send((call, to)).is_ok())
    }

    /// A task without a worker works in this folder from now on.
    pub(crate) fn along(&self, task: &Id, top: &Path) -> Result<(), Problem> {
        let mut extras = lock(&self.extras);
        let (Some(mut t), Some(x)) = (self.hub.task(task), extras.get_mut(task)) else {
            return Ok(());
        };
        if !x.copy.as_os_str().is_empty() {
            x.copy = top.to_owned();
        }
        let folder = top.to_string_lossy().into_owned();
        t.folder = Some(folder.clone());
        self.store.put_task(&t, x).map_err(disk)?;
        // Only the folder: `check_chats` may have corrected the number of `t` meanwhile.
        self.hub.edit_task(task, |t| t.folder = Some(folder));
        Ok(())
    }

    pub(crate) fn project_action(
        self: &Arc<Self>,
        task: &Id,
        worker: &Arc<Notify>,
        count: bool,
    ) -> Result<ProjectAction, Problem> {
        let mut active = lock(&self.project_changes);
        // Re-adding a folder restores the same IDs, but not the same worker.
        if !lock(&self.differs)
            .get(task)
            .is_some_and(|n| Arc::ptr_eq(n, worker))
            || !self.hub.has_task(task)
        {
            return Err(project_gone());
        }
        if active.contains_key(task) {
            return Err(problem("Wait for the current file change to finish.", None));
        }
        active.insert(
            task.clone(),
            if count {
                Action::SavingCount
            } else {
                Action::Editing
            },
        );
        Ok(ProjectAction(self.clone(), task.clone()))
    }

    /// An Undo or something like it changes files of this task now.
    pub fn files_change(&self, task: &Id) -> bool {
        let all = lock(&self.project_changes);
        matches!(all.get(task), Some(Action::Editing))
    }

    fn remove_project(&self, id: &Id) -> Result<Reply, Problem> {
        let mut guard = lock(&self.project_changes);
        let tasks = loop {
            let tasks = self.hub.tasks_of(id);
            // Only wait for an already finished count to be saved. A file scan
            // still in progress loses its worker identity below and is ignored.
            if !tasks
                .iter()
                .any(|t| matches!(guard.get(&t.id), Some(Action::SavingCount)))
            {
                break tasks;
            }
            guard = self
                .count_saved
                .wait(guard)
                .unwrap_or_else(|p| p.into_inner());
        };
        if tasks.iter().any(|t| guard.contains_key(&t.id)) {
            return Err(problem("Wait for the current file change to finish.", None));
        }
        // A branch defers setup until its first message, even when it has no worker.
        if tasks.iter().any(|t| {
            busy(t.state)
                || t.running_checks.is_some()
                || t.setup
                    .as_ref()
                    .is_some_and(|s| s.running || s.ask.is_some())
        }) {
            return Err(problem(
                "A task of this project is still working. Stop it first.",
                None,
            ));
        }
        self.store.drop_project(id).map_err(disk)?;
        for t in &tasks {
            let id = &t.id;
            // Nobody sees it anymore, so nobody could stop what its agent started. It ends with its worker.
            lock(&self.serving).remove(id);
            {
                // worker() looks up the task while holding this same lock. Do not let a
                // new worker attach between disconnecting the old one and TaskGone.
                let mut workers = lock(&self.workers);
                workers.remove(id);
                lock(&self.differs).remove(id);
                self.hub.change(Change::TaskGone { id: id.clone() });
            }
        }
        self.bring.invalidate(id);
        self.hub.change(Change::ProjectGone { id: id.clone() });
        drop(guard);
        self.pulls.forget(id);
        // The list stays, like the tasks do: both are there again when the project is added again.
        crate::setup::spare::forget(&self.data, id);
        for t in tasks {
            self.terms.close_task(self, &t.id);
            self.trees.forget(&t.id);
        }
        if self.allowed.forget(|r| r.project == *id) {
            crate::allow::show(self);
        }
        Ok(Reply::Done)
    }

    pub fn count_tasks(&self, project: &Id) {
        let _guard = lock(&self.project_changes);
        if let Some(mut project) = self.hub.project(project) {
            let tasks = self.hub.tasks_of(&project.id);
            project.tasks = tasks.iter().filter(|t| t.deleted.is_none()).count() as u64;
            project.used = time::now();
            // Only a number and a time, so a full disk is no reason to stop.
            let _ = self.store.put_project(&project);
            self.hub.change(Change::Project { project });
        }
    }

    /// The project of a new task. `picked`: where the user wants it to work.
    fn ready_for_task(
        &self,
        project: &Project,
        picked: Option<WorksIn>,
    ) -> Result<Project, Problem> {
        let found = if project.base.is_none() {
            // Maybe it got its first commit since it was added.
            self.git.base_now(Path::new(&project.folder))?
        } else {
            None
        };
        self.with_current_project(project, |mut current| {
            let works = picked.filter(|w| *w != WorksIn::Alone).or(current.works);
            if works != current.works || current.base.is_none() && found.is_some() {
                current.base = current.base.or(found);
                current.works = works;
                self.store.put_project(&current).map_err(disk)?;
                self.hub.change(Change::Project {
                    project: current.clone(),
                });
            }
            Ok(current)
        })
    }

    /// `own`: the id and title of a task that an automation starts.
    pub(crate) fn start_task(
        self: &Arc<Self>,
        call: Call,
        own: Option<(Id, String)>,
    ) -> Result<Reply, Problem> {
        self.start_on(call, own, None, None)
    }

    /// `on`: the issue or pull request that it's about.
    pub(crate) fn start_on(
        self: &Arc<Self>,
        call: Call,
        own: Option<(Id, String)>,
        on: Option<TaskGitHub>,
        solve: Option<Solve>,
    ) -> Result<Reply, Problem> {
        self.start_in(call, own, on, solve, None)
    }

    /// `spot`: it runs somewhere else than on this computer.
    pub(crate) fn start_in(
        self: &Arc<Self>,
        call: Call,
        own: Option<(Id, String)>,
        on: Option<TaskGitHub>,
        solve: Option<Solve>,
        spot: Option<Spot>,
    ) -> Result<Reply, Problem> {
        // First of all: what counted then, such as the time of a schedule, can be over now.
        if let Some(task) = self.started(&call)? {
            return Ok(Reply::Task { task });
        }
        let (call, scheduled) = match call {
            Call::TaskSchedule {
                project,
                text,
                files,
                agent,
                model,
                subagent_model,
                effort,
                setting,
                works,
                after_plan,
                account,
                at,
                send,
                from,
            } => {
                if account.is_none() {
                    return Err(problem(
                        "Choose the account for this scheduled message.",
                        None,
                    ));
                }
                let until = time::text(at);
                if until.len() != 24 || until <= time::now() {
                    return Err(problem(
                        "Choose a time in the future or select Don’t wait.",
                        None,
                    ));
                }
                let start = Call::TaskStart {
                    project,
                    text,
                    files,
                    agent,
                    model,
                    subagent_model,
                    effort,
                    setting,
                    works,
                    after_plan,
                    account,
                    send,
                    from,
                };
                (start, Some(at))
            }
            other => (other, None),
        };
        let Call::TaskStart {
            project,
            text,
            files,
            agent,
            model,
            subagent_model,
            effort,
            setting,
            works: wanted,
            after_plan,
            account,
            send,
            from,
        } = call
        else {
            return Err(problem("This isn't a new task.", None));
        };
        if agent == AgentKind::Fake && !self.fake {
            return Err(problem(
                "The test agent only works when Savrion is started with --fake.",
                None,
            ));
        }
        if let Some(p) = self.own.refuse(agent) {
            return Err(p);
        }
        subagents::check_model(
            self.fake,
            agent,
            account.as_deref(),
            subagent_model.as_deref(),
        )?;
        let account = account.unwrap_or_else(|| self.accounts.of_project(agent, &project));
        self.accounts.find(agent, &account)?;
        let (project, works) = match project.is_empty() {
            true => (None, WorksIn::Alone),
            false => {
                // What the user picks counts for the next task too. An automation or a pull request picks for itself.
                let picked = wanted.filter(|_| own.is_none() && on.is_none());
                let project = self.hub.project(&project).ok_or_else(project_gone)?;
                let project = self.ready_for_task(&project, picked)?;
                let works = wanted.or(project.works).unwrap_or(WorksIn::Folder);
                (Some(project), works)
            }
        };
        if works == WorksIn::Alone && project.is_some() {
            let text = "Choose if it works in the folder or in its own copy.";
            return Err(problem(text, None));
        }
        let send = once::number(send);
        let said = send.is_some().then(|| once::words(&text, &files));
        let first = task::message(text, files, When::AfterStep)?;
        let from = crate::branches::begin(self, project.as_ref(), works, from)?;
        let chat = time::new_id();
        if let Some(p) = &project {
            task::hide_files(self, p, &chat, &[])?;
        }
        let whole = |t: &String| self.store.hidden(&chat, t) == *t;
        let said = said.filter(|_| whole(&first.text) && first.files.iter().all(whole));
        let now = time::now();
        // Hide values before shortening the title. The agent still gets the original message.
        let (id, title) = match own {
            Some((id, title)) => (id, self.store.hidden(&chat, &title)),
            None if project.is_some() => {
                let mut display = first.clone();
                display.text = self.store.hidden(&chat, &first.text);
                for file in &mut display.files {
                    *file = self.store.hidden(&chat, file);
                }
                (time::new_id(), task::title(&display))
            }
            None => (time::new_id(), task::title(&first)),
        };
        let beside = match (&project, works) {
            (Some(p), WorksIn::Folder) => {
                let there =
                    |t: &Task| t.works == WorksIn::Folder && t.deleted.is_none() && busy(t.state);
                let all = self.hub.tasks_of(&p.id).into_iter();
                all.filter(there).map(|t| t.id).collect()
            }
            _ => vec![],
        };
        let folder = project.as_ref().map(|p| p.folder.as_str());
        let mut task = Task {
            id,
            project: project.as_ref().map(|p| p.id.clone()).unwrap_or_default(),
            chat,
            title,
            agent,
            model,
            effort,
            setting,
            state: if scheduled.is_some() {
                TaskState::Answered
            } else {
                TaskState::Starting
            },
            since: now.clone(),
            created: now,
            lines: Lines::default(),
            question: None,
            problem: None,
            queue: vec![first],
            context: None,
            merge: None,
            seq: 0,
            now: None,
            deleted: None,
            checks: vec![],
            moving: None,
            running_checks: None,
            keeping: None,
            github: on,
            // Only a copy has to be made ready.
            setup: (works == WorksIn::Copy).then(SetupNow::default),
            works,
            folder: folder
                .filter(|_| works == WorksIn::Folder)
                .map(str::to_owned),
            also: vec![],
            no_undo: vec![],
            beside,
            subagents: 0,
            subagent_model,
            asked_by: None,
            put: Put::default(),
            programs: vec![],
            solve,
            account,
            capped: None,
            kept: vec![],
            goes_on: None,
            head: None,
            behind: None,
            // Only to find the task again. A send ID is short, so anything else is left out.
            send,
            spot,
            from,
        };
        let extra = Extra {
            session: None,
            copy: Default::default(),
            start: String::new(),
            turn: 0,
            removing: vec![],
            interrupted_chat: None,
            handover: None,
            pending_handoff: None,
            merged: false,
            before_plan: after_plan.filter(|s| *s != Setting::PlanFirst),
            old: None,
            programs: vec![],
            cut: None,
            at: None,
            kept: vec![],
            going: None,
            said,
            gone: vec![],
        };
        // It waits from the first moment that it's saved, so nothing of it starts first.
        if scheduled.is_none()
            && crate::net::needs(self, &task).is_some_and(|n| crate::net::surely_none(self, &n))
        {
            task.queue[0].offline = Some(true);
            task.state = TaskState::Answered;
        }
        if let Some(at) = scheduled {
            task::schedule::prepare(self, &mut task, &extra, at)?;
        }
        let note = project.as_ref().and_then(|p| self.git.points_note(p));
        let note = match note {
            Some(text) => {
                let body = Body::Note { text };
                let event = self.store.append(&task.id, &task.chat, 0, None, body);
                let event = event.map_err(disk)?;
                task.seq = event.seq;
                Some(event)
            }
            None => None,
        };
        let there = self.register_task(&task, extra, folder);
        if !matches!(there, Ok(None)) && note.is_some() {
            let _ = self.store.drop_chat(&task.chat);
        }
        // The same send was a moment earlier, and this one was only getting ready.
        if let Some(task) = there? {
            return Ok(Reply::Task { task });
        }
        if let Some(event) = note {
            self.hub.change(Change::Event { event });
        }
        self.worker(&task.id);
        Ok(Reply::Task { task })
    }

    /// Preparing the folder or branch can take time. Recheck before claiming any attachments.
    /// Some: its number started that task meanwhile, and nothing was saved now.
    pub(crate) fn register_task(
        &self,
        task: &Task,
        extra: Extra,
        folder: Option<&str>,
    ) -> Result<Option<Task>, Problem> {
        let guard = lock(&self.project_changes);
        if let Some(there) = self.started_with(task.send.as_deref(), extra.said)? {
            return Ok(Some(there));
        }
        if task.works != WorksIn::Alone {
            self.checked_project(&task.project, folder)?;
        }
        once::end_at(self, "before a start is saved");
        self.store.put_task(task, &extra).map_err(disk)?;
        once::end_at(self, "after a start is saved");
        // A failed save must leave draft attachments unclaimed so cleanup keeps them for a retry.
        if let Some(first) = task.queue.first() {
            files::belongs_to(&self.data, task, &first.files);
        }
        lock(&self.extras).insert(task.id.clone(), extra);
        self.hub.change(Change::Task { task: task.clone() });
        drop(guard);
        self.count_tasks(&task.project);
        Ok(None)
    }
}

/// The task that a call is about.
fn task_of(call: &Call) -> Option<Id> {
    // These never leave the engine, so they can't be written down.
    if let Call::PullMerged { task, .. }
    | Call::TaskClashes { task, .. }
    | Call::TaskLifted { task, .. }
    | Call::TaskGoesAgain { task }
    | Call::TaskAsideUsed { task, .. }
    | Call::TaskAside { task, .. }
    | Call::TaskRest { task } = call
    {
        return Some(task.clone());
    }
    let call = serde_json::to_value(call).ok()?;
    Some(call["args"]["task"].as_str()?.into())
}

/// Who asks when no window does.
pub(crate) fn nobody() -> Asker {
    Asker {
        window: Arc::default(),
        id: 0,
        replied: false,
    }
}

fn project_gone() -> Problem {
    problem("This project is gone.", None)
}

/// The window names its clones, like `clone-m4x7k2a`. Only a plain name: it is only a key, but it shows in errors.
fn clone_name(id: &str) -> bool {
    (1..=64).contains(&id.len())
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// Always the same for the same folder.
pub(crate) fn project_id(folder: &str) -> Id {
    let folder = if cfg!(windows) {
        folder.to_lowercase().replace('/', "\\")
    } else {
        folder.into()
    };
    // FNV-1a with 128 bits.
    let hash = folder
        .bytes()
        .fold(0x6c62272e07bb014262b821756295c58d_u128, |h, b| {
            (h ^ u128::from(b)).wrapping_mul(0x0000000001000000000000000000013b)
        });
    time::ulid(hash)
}

#[cfg(test)]
mod tests {
    use super::*;

    impl Engine {
        pub(crate) fn remove_for_test(&self, id: &Id) -> Result<Reply, Problem> {
            self.remove_project(id)
        }
    }

    fn failed() -> Task {
        serde_json::from_value(serde_json::json!({
            "id": "t", "project": "p", "chat": "c", "title": "test", "agent": "fake",
            "setting": "ask_me", "state": "failed", "since": "", "created": "", "seq": 0,
            "lines": {"files":0, "added":0, "removed":0}, "queue": [], "works": "copy"
        }))
        .unwrap()
    }

    #[tokio::test]
    async fn the_start_reads_no_idle_chat_and_corrects_its_number_after() {
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path();
        let task = |id: &str| Task {
            id: id.into(),
            chat: format!("chat-{id}"),
            works: WorksIn::Alone,
            project: String::new(),
            ..failed()
        };
        let (idle, held) = (task("idle"), task("held"));
        let interrupted = Extra {
            interrupted_chat: Some(held.chat.clone()),
            ..Extra::default()
        };
        {
            let s = Store::open(data).unwrap();
            s.put_tasks(&[
                (idle.clone(), Extra::default()),
                (held.clone(), interrupted),
            ])
            .unwrap();
            for t in [&idle, &held] {
                for n in 0..3 {
                    let body = Body::Agent {
                        id: format!("m{n}"),
                        text: "said".into(),
                    };
                    s.append(&t.id, &t.chat, 1, None, body).unwrap();
                }
            }
        }
        // The index is thrown away, so only the list knows of these chats, and it says 0.
        for name in ["index.db", "index.db-wal", "index.db-shm"] {
            let _ = std::fs::remove_file(data.join(name));
        }
        let e = Engine::open(data, true).unwrap();
        let seq = |id: &str| e.hub.task(id).unwrap().seq;
        assert_eq!(seq("idle"), 0, "an idle chat waits for the check");
        assert_eq!(seq("held"), 3, "what goes on by itself is checked at once");
        e.check_all_chats();
        assert_eq!(seq("idle"), 3);

        // A worker always starts from the end of its chat, also before the check after the start.
        drop(e);
        for name in ["index.db", "index.db-wal", "index.db-shm"] {
            let _ = std::fs::remove_file(data.join(name));
        }
        let e = Engine::open(data, true).unwrap();
        assert_eq!(e.hub.task("idle").unwrap().seq, 0);
        assert!(e.worker(&"idle".to_string()).is_some());
        assert_eq!(e.hub.task("idle").unwrap().seq, 3);
    }

    /// A task without a worker, in a fresh engine.
    fn resting_task() -> (tempfile::TempDir, Arc<Engine>, Id) {
        let tmp = tempfile::tempdir().unwrap();
        let e = Engine::open(tmp.path(), true).unwrap();
        let task = failed();
        lock(&e.extras).insert(task.id.clone(), Extra::default());
        e.hub.change(Change::Task { task: task.clone() });
        (tmp, e, task.id)
    }

    /// `check_chats` finds the end of the chat right after the next read of a task on this thread, or else now.
    fn found_meanwhile(e: &Engine, id: &Id, seq: u64, change: impl FnOnce()) {
        let id = id.clone();
        let found = move |hub: &Hub| hub.set_seq(&id, seq);
        crate::hub::AFTER_READ.with(|m| *m.borrow_mut() = Some(Box::new(found)));
        change();
        if let Some(found) = crate::hub::AFTER_READ.with(|m| m.borrow_mut().take()) {
            found(&e.hub);
        }
    }

    #[tokio::test]
    async fn what_a_task_stands_on_keeps_a_number_found_meanwhile() {
        let (_tmp, e, id) = resting_task();
        let head = Head {
            branch: Some("main".into()),
            commit: None,
        };
        found_meanwhile(&e, &id, 3, || e.stands(&id, Some(head.clone()), Some(2)));
        let now = e.hub.task(&id).unwrap();
        assert_eq!((now.seq, now.head, now.behind), (3, Some(head), Some(2)));
    }

    #[tokio::test]
    async fn a_task_that_goes_along_keeps_a_number_found_meanwhile() {
        let (tmp, e, id) = resting_task();
        let top = tmp.path().join("moved");
        found_meanwhile(&e, &id, 3, || e.along(&id, &top).unwrap());
        let now = e.hub.task(&id).unwrap();
        let folder = top.to_string_lossy().into_owned();
        assert_eq!((now.seq, now.folder), (3, Some(folder)));
    }

    #[tokio::test]
    async fn an_import_of_a_known_task_keeps_a_number_found_meanwhile() {
        let (_tmp, e, id) = resting_task();
        let read = e.hub.task(&id).unwrap();
        e.hub.set_seq(&id, 3);
        let since = "2026-12-21T10:00:00.000Z".to_string();
        let import = Task {
            since: since.clone(),
            ..read
        };
        e.register_import(vec![(import, Extra::default())]).unwrap();
        let now = e.hub.task(&id).unwrap();
        assert_eq!((now.seq, now.since), (3, since));
    }

    #[tokio::test]
    async fn bulk_import_cannot_replace_a_reopened_chat_or_keep_its_old_worker() {
        let tmp = tempfile::tempdir().unwrap();
        let e = Engine::open(tmp.path(), true).unwrap();
        let task = failed();
        let id = task.id.clone();
        e.hub.change(Change::Task { task: task.clone() });
        let old = Arc::new(Notify::new());
        lock(&e.differs).insert(id.clone(), old.clone());
        let (sender, calls) = unbounded_channel();
        lock(&e.workers).insert(id.clone(), sender);
        let saving = e.project_action(&id, &old, true).unwrap();
        assert!(!e.let_go(&id));
        drop(saving);
        assert!(e.let_go(&id));
        assert!(calls.is_closed());
        assert!(e.project_action(&id, &old, true).is_err());

        let (sender, reopened) = unbounded_channel();
        lock(&e.workers).insert(id.clone(), sender);
        let mut stale = task.clone();
        stale.title = "Old title".into();
        assert!(e.register_import(vec![(stale, Extra::default())]).is_err());
        assert!(!reopened.is_closed());
        assert_eq!(e.hub.task(&id).unwrap().title, task.title);
        assert!(e.store.tasks().unwrap().is_empty());
    }

    #[tokio::test]
    async fn preparing_a_task_cannot_undo_a_project_move() {
        let data = tempfile::tempdir().unwrap();
        let from = tempfile::tempdir().unwrap();
        let to = tempfile::tempdir().unwrap();
        let e = Engine::open(data.path(), true).unwrap();
        let Reply::Project { project: old } =
            e.add_project(&from.path().to_string_lossy()).unwrap()
        else {
            panic!()
        };
        // The task has read the project, then another window moves it.
        crate::moved::go(&e, &old.id, &to.path().to_string_lossy()).unwrap();
        let moved = e.hub.project(&old.id).unwrap();
        let result = e.ready_for_task(&old, Some(WorksIn::Copy));
        assert_eq!(e.hub.project(&moved.id).unwrap(), moved);
        assert_eq!(e.store.projects().unwrap(), [moved]);
        assert!(result.is_err());
    }

    #[tokio::test]
    async fn registering_a_task_cannot_reuse_a_moved_project_folder() {
        let data = tempfile::tempdir().unwrap();
        let from = tempfile::tempdir().unwrap();
        let to = tempfile::tempdir().unwrap();
        let e = Engine::open(data.path(), true).unwrap();
        let Reply::Project { project } = e.add_project(&from.path().to_string_lossy()).unwrap()
        else {
            panic!()
        };
        let mut task = failed();
        task.project = project.id.clone();
        task.works = WorksIn::Folder;
        task.folder = Some(project.folder.clone());
        // The folder changed while the task was preparing its chat.
        crate::moved::go(&e, &project.id, &to.path().to_string_lossy()).unwrap();
        assert!(
            e.register_task(&task, Extra::default(), Some(&project.folder))
                .is_err()
        );
        assert!(e.hub.task(&task.id).is_none());
        assert!(e.store.tasks().unwrap().is_empty());
        assert!(lock(&e.extras).is_empty());
    }

    /// Savrion 0.2.0 gave a branch the number of its task.
    #[tokio::test]
    async fn a_branch_of_an_older_savrion_does_not_answer_for_its_task() {
        let data = tempfile::tempdir().unwrap();
        let e = Engine::open(data.path(), true).unwrap();
        let mut first = failed();
        (first.works, first.project) = (WorksIn::Alone, String::new());
        first.send = Some("one".into());
        first.created = "2026-12-20T10:00:00.000Z".into();
        let mut branch = first.clone();
        (branch.id, branch.chat) = ("branch".into(), "branch-chat".into());
        branch.created = "2026-12-21T10:00:00.000Z".into();
        for task in [branch, first.clone()] {
            e.hub.change(Change::Task { task });
        }
        assert_eq!(e.hub.task_of_send("one").map(|t| t.id), Some(first.id));
    }

    /// Both starts looked before the other one was saved.
    #[tokio::test]
    async fn two_starts_with_one_number_that_got_ready_together_are_one_task() {
        let data = tempfile::tempdir().unwrap();
        let e = Engine::open(data.path(), true).unwrap();
        let mut task = failed();
        task.works = WorksIn::Alone;
        task.project = String::new();
        task.send = Some("one".into());
        let said = |n| Extra {
            said: Some(n),
            ..Extra::default()
        };
        assert_eq!(e.register_task(&task, said(1), None).unwrap(), None);
        let mut second = task.clone();
        (second.id, second.chat) = ("second".into(), "second-chat".into());
        let there = e.register_task(&second, said(1), None).unwrap();
        assert_eq!(there.map(|t| t.id), Some(task.id.clone()));
        assert!(e.register_task(&second, said(2), None).is_err());
        assert!(e.hub.task(&second.id).is_none());
        assert_eq!(e.store.tasks().unwrap().len(), 1);
        assert_eq!(lock(&e.extras).len(), 1);
    }

    #[tokio::test]
    async fn project_removal_waits_for_checks_and_setup() {
        let tmp = tempfile::tempdir().unwrap();
        let e = Engine::open(tmp.path(), true).unwrap();
        let mut task = failed();
        task.running_checks = Some(ChecksRun {
            commands: vec!["check".into()],
            at: 0,
            began: time::now(),
        });
        e.hub.change(Change::Task { task: task.clone() });
        assert!(e.remove_project(&task.project).is_err());
        task.running_checks = None;
        task.setup = Some(SetupNow {
            running: true,
            ..Default::default()
        });
        e.hub.update_task(task.clone());
        assert!(e.remove_project(&task.project).is_err());
        assert!(e.hub.task(&task.id).is_some());
    }

    #[tokio::test]
    async fn project_removal_readd_wakes_waiting_tasks_only() {
        let data = tempfile::tempdir().unwrap();
        let folder = tempfile::tempdir().unwrap();
        let folder_name = folder.path().to_string_lossy();
        let e = Engine::open(data.path(), true).unwrap();
        let Reply::Project { project } = e.add_project(&folder_name).unwrap() else {
            panic!()
        };
        let mut task = failed();
        task.project = project.id.clone();
        task.works = WorksIn::Folder;
        let mut idle = task.clone();
        idle.id = "idle".into();
        idle.chat = "idle-chat".into();
        let mut q = task::message("later".into(), vec![], When::WhenDone).unwrap();
        q.until = Some(time::after(3_600_000));
        task.queue.push(q);
        for t in [task, idle] {
            e.store.put_task(&t, &Extra::default()).unwrap();
            e.hub.change(Change::Task { task: t });
        }
        e.remove_project(&project.id).unwrap();
        e.add_project(&folder_name).unwrap();
        assert!(e.hub.task("t").is_some());
        assert!(lock(&e.workers).contains_key("t"));
        assert!(!lock(&e.workers).contains_key("idle"));
    }

    #[tokio::test]
    async fn removing_a_project_disconnects_idle_workers_but_keeps_projectless_chats() {
        let tmp = tempfile::tempdir().unwrap();
        let e = Engine::open(tmp.path(), true).unwrap();
        let project = Project {
            id: "p".into(),
            name: "Example".into(),
            folder: tmp.path().to_string_lossy().into_owned(),
            base: None,
            tasks: 1,
            used: time::now(),
            works: None,
        };
        e.store.put_project(&project).unwrap();
        e.hub.change(Change::Project { project });
        let task = failed();
        let mut alone = task.clone();
        alone.id = "other".into();
        alone.chat = "different".into();
        alone.project.clear();
        alone.works = WorksIn::Alone;
        let (worker, calls) = unbounded_channel();
        let (other, other_calls) = unbounded_channel();
        lock(&e.workers).insert(task.id.clone(), worker);
        lock(&e.workers).insert(alone.id.clone(), other);
        e.hub.change(Change::Task { task });
        e.hub.change(Change::Task { task: alone });
        e.remove_project(&"p".into()).unwrap();
        assert!(calls.is_closed());
        assert!(!other_calls.is_closed());
        // A start or branch that finished preparing after the removal cannot register.
        assert!(e.register_task(&failed(), Extra::default(), None).is_err());
        assert!(e.store.tasks().unwrap().is_empty());
        assert!(e.hub.task("t").is_none());
        assert_eq!(e.hub.task("other").unwrap().works, WorksIn::Alone);
    }
}
