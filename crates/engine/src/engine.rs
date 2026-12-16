//! Answers the calls of the windows, or gives them to the worker of a task.

use crate::hub::{Hub, Window, busy, lock};
use crate::subagents::{self, Subagents};
use crate::task::{self, Worker};
use crate::terms::Terms;
use crate::tree::Trees;
use crate::{checks, files};
use crate::{problem, recover, time};
use git::Git;
use protocol::*;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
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
    /// Someone asked the engine to end, and nothing worked at that moment.
    pub quit: Notify,
    /// What windows don't see of a task. Written together with the task itself.
    pub extras: Mutex<HashMap<Id, Extra>>,
    workers: Mutex<HashMap<Id, UnboundedSender<(Call, Asker)>>>,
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
    /// Clones that run now, by the window's id, with their Stop.
    clones: Mutex<HashMap<Id, Arc<AtomicBool>>>,
    /// A sign-in of an agent that waits for the browser: its Stop, and where a code goes.
    signing: Mutex<Option<(Arc<Notify>, UnboundedSender<String>)>>,
    /// The folders that windows show.
    pub trees: crate::tree::Trees,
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
    /// OpenCode and the agents that the user added.
    pub own: crate::own_agents::OwnAgents,
    /// The names behind `@` in the message box.
    pub finder: crate::find::Finder,
    /// Skills, tool servers and plugins of the agents, and which of them are off.
    pub plugins: crate::plugins::Plugins,
    pub terms: Terms,
    /// Keeps the computer awake, when the user wants that.
    pub awake: crate::awake::Keeper,
    pub serving: task::programs::Serving,
    /// The plan of the test agent with `--fake`, as `SAVRION_FAKE_LIMITS` says.
    pub pretend: Vec<Limit>,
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

/// Runs work that blocks on a thread for that. A panic in it becomes a `Problem`.
pub async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, Problem> + Send + 'static,
) -> Result<T, Problem> {
    struct Busy;
    impl Drop for Busy {
        fn drop(&mut self) {
            JOBS.fetch_sub(1, Ordering::SeqCst);
        }
    }
    JOBS.fetch_add(1, Ordering::SeqCst);
    let busy = Busy;
    let work = move || {
        let _busy = busy;
        crate::waits::watched(work)
    };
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
            quit: Notify::new(),
            extras: Mutex::default(),
            workers: Mutex::default(),
            differs: Mutex::default(),
            clones: Mutex::default(),
            signing: Mutex::default(),
            trees: Default::default(),
            pages: Default::default(),
            allowed: crate::allow::Allowed::open(data),
            awake: crate::awake::Keeper::open(data),
            house: crate::house::House::open(data),
            accounts: crate::accounts::Accounts::open(data),
            caps: crate::caps::Caps::open(data, fake),
            own: crate::own_agents::OwnAgents::open(data),
            finder: Default::default(),
            plugins: crate::plugins::Plugins::open(data, fake),
            terms: Terms::default(),
            serving: Default::default(),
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
        e.load_tasks(|t| t.works == WorksIn::Alone || e.hub.project(&t.project).is_some())?;
        crate::plugins::show_skills(&e, None);
        crate::key::load(data);
        crate::allow::show(&e);
        e.clashes.show(&e);
        e.auto.show(&e);
        e.caps.show(&e);
        Ok(e)
    }

    /// Workers only start when someone asks for their task. These have something to do at a time of their own: a held
    /// message or a move that waits.
    pub fn wake(self: &Arc<Self>) {
        let half = lock(&self.extras)
            .iter()
            .filter(|(_, x)| x.going.is_some())
            .map(|(id, _)| id.clone())
            .collect::<Vec<_>>();
        for id in self.hub.waiting().into_iter().chain(half) {
            self.worker(&id);
        }
    }

    /// Savrion stopped while this task moved between a folder and its own copy. The place that was saved counts.
    fn one_place(&self, t: &Task) {
        match t.works {
            WorksIn::Copy if self.git.desk(&t.id).is_some() => drop(self.git.stand(&t.id)),
            WorksIn::Copy => {}
            _ if self.data.join("copies").join(&t.id).exists() => drop(self.git.drop_copy(&t.id)),
            _ => {}
        }
    }

    fn load_tasks(&self, wanted: impl Fn(&Task) -> bool) -> Result<(), Problem> {
        for (mut t, mut x) in self.store.tasks().map_err(disk)? {
            if wanted(&t) {
                self.one_place(&t);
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
                lock(&self.extras).insert(t.id.clone(), x);
                self.hub.change(Change::Task { task: t });
            }
        }
        Ok(())
    }

    pub fn call(self: &Arc<Self>, call: Call, to: Asker) {
        use Call::*;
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
            TaskStart { .. } => self.later(to, move |e| e.start_task(call, None)),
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
            TermOpen { task, cols, rows } => {
                let e = self.clone();
                tokio::spawn(async move { to.reply(Terms::open(&e, &task, cols, rows).await) });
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
                if before.is_none()
                    && let Some(task) = e.hub.task_of_chat(&chat)
                {
                    crate::bring::need(e, &task)?;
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
                let all = Subagents::read(&e.store, &task.chat)?;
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
                self.pages.done(&id, said);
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
            EngineStop {} => match self.working() {
                None => {
                    to.reply(Ok(Reply::Done));
                    self.quit.notify_one();
                }
                Some(text) => to.reply(Err(problem(&text, None))),
            },
            TaskPull { ref task, .. }
            | TaskPush { ref task, .. }
            | PullMerged { ref task, .. }
            | TaskSend { ref task, .. }
            | TaskAnswerUndo { ref task, .. }
            | QuestionWait { ref task, .. }
            | QueueEdit { ref task, .. }
            | QueueMove { ref task, .. }
            | QueueHold { ref task, .. }
            | TaskMove { ref task, .. }
            | TaskMoveCancel { ref task }
            | TaskChecksRun { ref task }
            | TaskChecksStop { ref task }
            | TaskSetupRun { ref task }
            | TaskSetupStop { ref task, .. }
            | TaskBringBack { ref task }
            | TaskRead { ref task, .. }
            | TaskUnqueue { ref task, .. }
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
            | TaskSolve { ref task, .. }
            | TaskSolveBack { ref task }
            | TaskClashes { ref task, .. }
            | TaskProgramStart { ref task, .. }
            | TaskProgramStop { ref task, .. }
            | TaskProgramForget { ref task, .. }
            | TaskProgramLook { ref task }
            | TaskPin { ref task, .. }
            | TaskArchive { ref task, .. }
            | TaskLater { ref task, .. }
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
            CapSet { cap } => self.later(to, move |e| e.caps.set(e, cap)),
            CapRemove { id } => self.later(to, move |e| e.caps.remove(e, &id)),
            PluginsRead { .. }
            | PluginsSwitch { .. }
            | PluginsCheck { .. }
            | PluginsLook { .. }
            | PluginsAdd { .. }
            | PluginsRemove { .. }
            | PluginsBack { .. }
            | BroughtRead { .. }
            | BroughtAnswer { .. } => crate::plugins::call(self, call, to),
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
        match task_of(&call).and_then(|task| self.worker(&task)) {
            Some(worker) => {
                // If the worker just ended, dropping the message still sends a reply.
                let _ = worker.send((call, to));
            }
            None => to.reply(Err(problem("This task is gone.", None))),
        }
    }

    /// Ends the worker of a task that has nothing to do, so that someone else can change the task. False: it's busy.
    pub fn let_go(&self, id: &Id) -> bool {
        let mut workers = lock(&self.workers);
        let free = |t: Task| !busy(t.state) && t.queue.is_empty() && t.state != TaskState::Merging;
        let free = !workers.contains_key(id) || self.hub.task(id).is_some_and(free);
        if free {
            workers.remove(id);
        }
        free
    }

    /// What would be lost if the engine ended now, in words for the user.
    pub fn working(&self) -> Option<String> {
        if let Some(title) = self.hub.working() {
            return Some(format!(
                "“{title}” is still working. Stop it first, or wait until it's done."
            ));
        }
        let task = self.hub.task(&self.terms.working()?)?;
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
        if let Ok(tasks) = self.store.tasks() {
            let tasks: Vec<Id> = tasks.into_iter().map(|(t, _)| t.id).collect();
            self.house.clean(&tasks);
            crate::setup::spare::clean(&self.data);
            let e = self.clone();
            // Also after it: it can take a while, and nobody waits for it.
            std::thread::spawn(move || e.git.desks_tidy());
            files::clean(
                &self.data,
                &tasks,
                SystemTime::now() - Duration::from_millis(task::KEEP),
            );
        }
    }

    /// If the app ends in the 10 seconds before a merge, nothing merges.
    pub fn window_gone(self: &Arc<Self>, window: &Arc<Window>) {
        self.hub.remove_window(window);
        self.trees.window_gone(window);
        self.terms.window_gone(window);
        for task in self.hub.merges_nobody_sees() {
            self.call(Call::TaskMergeUndo { task }, nobody());
        }
        if !self.hub.watched() {
            self.pages.closed();
            self.pulls.nobody_sees(self);
        }
    }

    /// The worker of a task. It starts when it's first needed.
    fn worker(self: &Arc<Self>, id: &Id) -> Option<UnboundedSender<(Call, Asker)>> {
        let mut workers = lock(&self.workers);
        if let Some(w) = workers.get(id).filter(|w| !w.is_closed()) {
            return Some(w.clone());
        }
        let task = self.hub.task(id)?;
        let extra = lock(&self.extras).get(id)?.clone();
        let (tx, rx) = unbounded_channel();
        workers.insert(id.clone(), tx.clone());
        let (e, id) = (self.clone(), id.clone());
        tokio::spawn(async move {
            let work = tokio::spawn(Worker::new(e.clone(), task, extra).run(rx));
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
        let known = self.hub.agents();
        // The real checks ask installed tools about accounts. Even a disabled
        // or missing tool in the fixture must not consult the user's profile.
        let built_in = async {
            if self.fake {
                Vec::new()
            } else {
                agents::check().await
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
                    limits: crate::pretend::now(&self.pretend),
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
                agents.push(stand_in);
            }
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
        self.hub.change(Change::Agents {
            agents: agents.clone(),
        });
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
        let mut agents = self.hub.agents();
        if let Some(a) = agents.iter_mut().find(|a| a.kind == agent) {
            let estimates = self.turns.estimates(agent);
            if a.estimates != estimates {
                a.estimates = estimates;
                self.hub.change(Change::Agents { agents });
            }
        }
    }

    pub(crate) fn add_project(&self, folder: &str) -> Result<Reply, Problem> {
        let found = self.git.look(Path::new(folder))?;
        self.git.ask_programs(&found.folder)?;
        let folder = found.folder.to_string_lossy().into_owned();
        // Made from the folder, so a project that was taken out gets its tasks back when you add it again.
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
        self.hub.change(Change::Project {
            project: project.clone(),
        });
        self.load_tasks(|t| t.project == project.id && self.hub.task(&t.id).is_none())?;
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
    fn clone_project(&self, id: &Id, url: &str, into: &str) -> Result<Reply, Problem> {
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
        t.folder = Some(top.to_string_lossy().into_owned());
        self.store.put_task(&t, x).map_err(disk)?;
        self.hub.change(Change::Task { task: t });
        Ok(())
    }

    fn remove_project(&self, id: &Id) -> Result<Reply, Problem> {
        let tasks = self.hub.tasks_of(id);
        if tasks.iter().any(|t| busy(t.state)) {
            return Err(problem(
                "A task of this project is still working. Stop it first.",
                None,
            ));
        }
        self.store.drop_project(id).map_err(disk)?;
        self.pulls.forget(id);
        // The list stays, like the tasks do: both are there again when the project is added again.
        crate::setup::spare::forget(&self.data, id);
        for t in tasks {
            let id = t.id.clone();
            // Nobody sees it anymore, so nobody could stop what its agent started. It ends with its worker.
            if lock(&self.serving).remove(&id).is_some() {
                lock(&self.workers).remove(&id);
            }
            self.hub.change(Change::TaskGone { id: t.id });
            self.terms.close_task(self, &id);
            self.trees.forget(&id);
        }
        self.hub.change(Change::ProjectGone { id: id.clone() });
        if self.allowed.forget(|r| r.project == *id) {
            crate::allow::show(self);
        }
        Ok(Reply::Done)
    }

    pub fn count_tasks(&self, project: &Id) {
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
    fn ready_for_task(&self, id: &Id, picked: Option<WorksIn>) -> Result<Project, Problem> {
        let gone = || problem("This project is gone.", None);
        let mut project = self.hub.project(id).ok_or_else(gone)?;
        let before = (project.base.clone(), project.works);
        if project.base.is_none() {
            // Maybe it got its first commit since it was added.
            project.base = self.git.look(Path::new(&project.folder))?.base;
        }
        project.works = picked.filter(|w| *w != WorksIn::Alone).or(project.works);
        if before != (project.base.clone(), project.works) {
            self.store.put_project(&project).map_err(disk)?;
            let project = project.clone();
            self.hub.change(Change::Project { project });
        }
        Ok(project)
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
        let Call::TaskStart {
            project,
            text,
            files,
            agent,
            model,
            effort,
            setting,
            works: wanted,
            after_plan,
            account,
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
        let account = account.unwrap_or_else(|| self.accounts.of_project(agent, &project));
        self.accounts.find(agent, &account)?;
        let (project, works) = match project.is_empty() {
            true => (None, WorksIn::Alone),
            false => {
                // What the user picks counts for the next task too. An automation or a pull request picks for itself.
                let picked = wanted.filter(|_| own.is_none() && on.is_none());
                let project = self.ready_for_task(&project, picked)?;
                let works = wanted.or(project.works).unwrap_or(WorksIn::Folder);
                (Some(project), works)
            }
        };
        if works == WorksIn::Alone && project.is_some() {
            let text = "Choose if it works in the folder or in its own copy.";
            return Err(problem(text, None));
        }
        let first = task::message(text, files, When::AfterStep)?;
        let chat = time::new_id();
        if let Some(p) = &project {
            task::hide_files(self, p, &chat, &[])?;
        }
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
        let task = Task {
            id,
            project: project.as_ref().map(|p| p.id.clone()).unwrap_or_default(),
            chat,
            title,
            agent,
            model,
            effort,
            setting,
            state: TaskState::Starting,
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
            folder: project
                .filter(|_| works == WorksIn::Folder)
                .map(|p| p.folder),
            also: vec![],
            no_undo: vec![],
            beside,
            subagents: 0,
            asked_by: None,
            put: Put::default(),
            programs: vec![],
            solve,
            account,
            capped: None,
            kept: vec![],
            goes_on: None,
        };
        let extra = Extra {
            session: None,
            copy: Default::default(),
            start: String::new(),
            turn: 0,
            handover: None,
            merged: false,
            before_plan: after_plan.filter(|s| *s != Setting::PlanFirst),
            old: None,
            programs: vec![],
            cut: None,
            at: None,
            kept: vec![],
            going: None,
        };
        self.store.put_task(&task, &extra).map_err(disk)?;
        // A failed save must leave draft attachments unclaimed so cleanup keeps them for a retry.
        files::belongs(&self.data, &task.id, &task.queue[0].files);
        lock(&self.extras).insert(task.id.clone(), extra);
        self.hub.change(Change::Task { task: task.clone() });
        self.count_tasks(&task.project);
        self.worker(&task.id);
        Ok(Reply::Task { task })
    }
}

/// The task that a call is about.
fn task_of(call: &Call) -> Option<Id> {
    // These two never leave the engine, so they can't be written down.
    if let Call::PullMerged { task, .. } | Call::TaskClashes { task, .. } = call {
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
