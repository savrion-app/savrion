//! A task that works in a folder of the user, with nothing in between: who changed what there, taking it back, and a
//! commit of it. Undo is for a task with a copy too.

use super::*;
use crate::ground::{self, Ground, HERE, Seen};

/// What a look at the folder told besides the changed files. `Looks` keeps it until the count is done.
#[derive(Clone, Copy, PartialEq)]
pub enum How {
    /// Only says what would happen.
    Look,
    Undo,
    /// `task.restore`, from before there was `task.undo`.
    Restore,
}

pub type Around = (Vec<AlsoChanged>, Vec<LeftAlone>);

impl Worker {
    pub(super) fn ground(&self) -> Ground {
        Ground::of(&self.task, &self.extra)
    }

    pub(super) fn direct(&self) -> bool {
        self.task.works != WorksIn::Copy
    }

    /// How a task ends that isn't stopped.
    pub(super) fn ended(&self, lines: Lines) -> TaskState {
        end_state(lines, self.task.works)
    }

    /// A chat without a project has none, and that is fine.
    pub(super) fn project(&self) -> Result<Option<Project>, Problem> {
        match self.task.works {
            WorksIn::Alone => Ok(None),
            _ => self.e.project_of(&self.task).map(Some).ok_or_else(gone),
        }
    }

    // ---------- working there

    /// Begins to work in the folder. Nothing is copied, so this takes no time.
    pub(super) fn sit(&mut self) {
        self.state(TaskState::Starting, None);
        let (e, task) = (self.e.clone(), self.task.clone());
        self.work(move || crate::loose::sit(&e, &task), Done::Sat);
    }

    pub(super) fn sat(&mut self, top: PathBuf) {
        (self.extra.copy, self.extra.start) = (top, HERE.into());
        let _ = self.publish();
    }

    /// Looks at the folder while the agent starts. The message goes once both are done.
    pub(super) fn look_ahead(&mut self) {
        let ground = self.ground();
        if ground.desk().is_none() {
            return;
        }
        let next = self.task.queue.iter().find(|q| self.can_go(q));
        let Some(id) = next
            .map(|q| q.id.clone())
            .filter(|id| !self.snaps.contains_key(id))
        else {
            return;
        };
        let (e, task) = (self.e.clone(), self.task.id.clone());
        // What an agent that is gone began is over.
        let look = move || {
            if let Some(desk) = ground.desk() {
                e.git.desk_over(desk, &task, true)?;
            }
            ground.snapshot(&e, &task)
        };
        self.looking = Some((id, tokio::spawn(blocking(look))));
        // An agent that tells late hears nothing before every file has a copy: `keep_first` sees to that. The first time in a
        // folder that is most of the wait, so it begins now, and then finds little to do.
        if self.tells_late() {
            self.keep_ahead();
        }
    }

    /// The files as they are just before this message.
    pub(super) fn snap(&mut self, id: Id) {
        let ahead = self.looking.take().filter(|(of, _)| *of == id);
        let (ground, e, task) = (self.ground(), self.e.clone(), self.task.id.clone());
        let first = self.keep_first();
        self.job = Some(tokio::spawn(async move {
            if let Err(p) = first.await {
                return Done::Snapped(id, Err(p));
            }
            let saved = match ahead {
                Some((_, look)) => look.await.unwrap_or_else(|e| {
                    Err(problem("Something in Savrion broke.", Some(e.to_string())))
                }),
                None => blocking(move || ground.snapshot(&e, &task)).await,
            };
            Done::Snapped(id, saved)
        }));
    }

    /// What a step can change in the folder. None: nothing there.
    fn can(&self, step: &Step) -> Option<Can> {
        // It changes nothing on this computer.
        if self.task.spot.is_some() {
            return None;
        }
        let mut can = Can {
            step: step.id.clone(),
            files: vec![],
            names: vec![],
        };
        match (step.kind, step.file.as_deref()) {
            (
                StepKind::Read | StepKind::Plan | StepKind::Web | StepKind::Page | StepKind::Make,
                _,
            ) => return None,
            (StepKind::Edit, Some(f)) => {
                let name = f.replace('\\', "/");
                let full = self.extra.copy.join(f);
                // Through a link it's somewhere else too.
                let outside = Path::new(f).is_absolute()
                    || agents::place(&self.extra.copy, f) == Place::Outside;
                can.files.push(match outside {
                    true => full.to_string_lossy().replace('\\', "/"),
                    false => name,
                });
            }
            (StepKind::Command, _) => {
                let agent = self.e.plays(self.task.agent);
                let plain = crate::allow::plain(&self.extra.copy, agent, step);
                if plain.reads {
                    return None;
                }
                can.names = plain.names;
            }
            _ => {}
        }
        Some(can)
    }

    /// Lets these steps go. In a folder of the user we first keep what is in the files: for an edit that file, and for a
    /// command that can write all of them. So what they typed a moment ago can't be lost, and is never taken for the work of
    /// the agent. Without a copy nothing goes.
    pub(super) fn let_steps_go(
        &self,
        yes: In,
        steps: &[(Step, Place)],
        rescue: Option<super::rescue::Rescue>,
    ) {
        let begins: Vec<Can> = match self.ground() {
            Ground::Desk(_) => steps.iter().filter_map(|(s, _)| self.can(s)).collect(),
            Ground::Copy => vec![],
        };
        let (Ground::Desk(desk), Some(agent), false) =
            (self.ground(), &self.agent, begins.is_empty())
        else {
            let (Some(rescue), Some(agent)) = (rescue, &self.agent) else {
                return self.tell(yes);
            };
            let tx = agent.tx.clone();
            return drop(tokio::task::spawn_blocking(move || {
                tx.send(rescue.run(yes))
            }));
        };
        let (e, task, tx) = (self.e.clone(), self.task.id.clone(), agent.tx.clone());
        let (keeps, said) = (self.keeps.clone(), self.letting.moved.clone());
        let alone = matches!(self.task.setting, Setting::OnItsOwn | Setting::Automatic);
        // Before it waits: a Stop from here on counts.
        let run = keeps.run();
        tokio::spawn(async move {
            let any = begins.iter().find(|c| c.files.is_empty());
            let kept = match any {
                Some(c) => {
                    let at = (&e, &desk, &task);
                    keeps.before(at, &c.step, run, alone).await
                }
                None => {
                    let files: Vec<String> = begins.iter().flat_map(|c| c.files.clone()).collect();
                    let (looker, at) = (e.clone(), desk.clone());
                    let done = blocking(move || looker.git.desk_before(&at, &files)).await;
                    match crate::gitless::or_without(&desk, &task, done, ()) {
                        Ok(()) => super::keeping::Kept {
                            say: None,
                            no: None,
                        },
                        Err(p) => super::keeping::nothing(&begins[0].step, &p),
                    }
                }
            };
            // The agent that asked for this was stopped while it waited.
            if keeps.run() != run {
                return;
            }
            lock(&said).extend(kept.say);
            if let (Some(why), In::Allow { ask }) = (kept.no, &yes) {
                let ask = ask.clone();
                return drop(tx.send(In::Deny { ask, why }));
            }
            for c in &begins {
                let _ = c.begin(&e, &desk, &task);
            }
            let Some(rescue) = rescue else {
                return drop(tx.send(yes));
            };
            let _ = tokio::task::spawn_blocking(move || tx.send(rescue.run(yes))).await;
        });
    }

    /// A step that Savrion didn't have to let go.
    pub(super) fn step_began(&self, step: &Step) {
        if self.is_going(&step.id) {
            return;
        }
        if let (Ground::Desk(desk), Some(can)) = (self.ground(), self.can(step)) {
            let _ = can.begin(&self.e, &desk, &self.task.id);
        }
    }

    pub(super) fn step_ended(&self, step: &Step, ok: bool) {
        let (Ground::Desk(desk), Some(can)) = (self.ground(), self.can(step)) else {
            return;
        };
        let (id, files) = (can.step, can.files);
        let (e, task, differs) = (self.e.clone(), self.task.id.clone(), self.differs.clone());
        // An edit that failed changed nothing. If it did after all, the next look sees it.
        let files = if ok { files } else { vec![] };
        tokio::spawn(blocking(move || {
            e.git.desk_end(&desk, &task, &id, &files)?;
            // Someone else works on the same file: both hear that now, and not only at the end.
            if e.git.desk_shared(&desk, &task, &files)? {
                differs.notify_one();
            }
            Ok(())
        }));
    }

    /// Nothing of this task goes on there anymore.
    pub(super) fn steps_over(&self) {
        if let Ground::Desk(desk) = self.ground()
            && !self.extra.start.is_empty()
            // Their steps end one by one.
            && !self.subagents_work()
        {
            // Also what still waited for a copy.
            self.keeps.stop();
            let _ = self.e.git.desk_over(&desk, &self.task.id, false);
            // The agent has the next message already, and can begin with it.
            if !self.sent.is_empty() {
                self.cover();
            }
        }
    }

    /// What the last count found besides the files.
    pub(super) fn around(&mut self) {
        let Some((also, no_undo)) = lock(&self.looks).around.take() else {
            return;
        };
        let others: HashSet<Id> = also
            .iter()
            .chain(&self.task.also)
            .map(|a| a.task.clone())
            .collect();
        let new = also != self.task.also;
        (self.task.also, self.task.no_undo) = (also, no_undo);
        if self.task.works == WorksIn::Alone {
            // Only once there is something to show.
            let some = crate::loose::show(&self.extra.copy);
            self.task.folder = some.then(|| self.extra.copy.to_string_lossy().into_owned());
        }
        if new {
            // Their line about it changes too.
            let differs = lock(&self.e.differs);
            others
                .iter()
                .filter_map(|t| differs.get(t))
                .for_each(|d| d.notify_one());
        }
    }

    // ---------- Undo

    fn cannot_undo(&self) -> Option<&'static str> {
        match self.task.state {
            TaskState::Merging => Some("This task is being merged."),
            s if busy(s) => Some("The agent is still working. Stop it first."),
            _ if self.checker.is_some() => Some("The checks still run. Stop them first."),
            _ if self.getter.is_some() => Some(GETTING_READY),
            _ if self.extra.start.is_empty() => Some("This task has no files yet."),
            _ if self.extra.going.is_some() => {
                Some("This task is busy with something else. Try again in a moment.")
            }
            _ => None,
        }
    }

    pub(super) fn undo(
        &mut self,
        from: Option<String>,
        files: Option<Vec<String>>,
        how: How,
        to: Asker,
    ) {
        let look = how == How::Look;
        if let Some(text) = self.cannot_undo() {
            return to.reply(Err(problem(text, None)));
        }
        let (e, id, ground) = (self.e.clone(), self.task.id.clone(), self.ground());
        let from = from.unwrap_or_else(|| self.extra.start.clone());
        let copy = !self.direct();
        if copy && how != How::Restore {
            return self.undo_in_copy(from, files, look, to);
        }
        let going = self.programs.live();
        let work = move || {
            // What goes on doesn't write in between. It stands still for this moment.
            let _still: Vec<_> = going.iter().filter(|_| !look).map(|p| p.pause()).collect();
            if copy && e.git.before_solving(&id, &from)? {
                let text = "This is from before the newest code came into this task. Press \"Put it back\" first.";
                return Err(problem(text, None));
            }
            ground.undo(&e, &id, &from, files.as_deref(), look)
        };
        if look {
            return self.work(work, move |r| Done::Undone(to, how, r));
        }
        // Programs the agent left running could write in between.
        self.close();
        self.work_alone(work, move |r| Done::Undone(to, how, r));
    }

    pub(super) fn undone(&mut self, to: Asker, how: How, done: Result<(Undo, String), Problem>) {
        let (undo, commit) = match done {
            Ok(done) => done,
            Err(p) => return to.reply(Err(p)),
        };
        let files: Vec<&String> = undo.back.iter().chain(&undo.part).collect();
        if how != How::Look && !files.is_empty() {
            self.files_went(&undo);
            let undo = undo.clone();
            let body = match how {
                How::Restore => Body::Snapshot { commit },
                _ => Body::Undone { undo, commit },
            };
            if !self.add(None, body) {
                return;
            }
            self.count_if_copied();
        }
        to.reply(Ok(if how == How::Restore {
            Reply::Done
        } else {
            Reply::Undo { undo }
        }));
    }

    /// What the agent and the checks remember of these files is old now.
    pub(super) fn files_went(&mut self, undo: &Undo) {
        self.checks_old();
        let files: Vec<&String> = undo.back.iter().chain(&undo.part).collect();
        let mut names: Vec<String> = files.iter().take(20).map(|f| agents::one_line(f)).collect();
        if files.len() > names.len() {
            names.push(format!("and {} more", files.len() - names.len()));
        }
        self.tell_next(format!(
            "The user took back changes of yours in these files: {}. Read them again before you change them.",
            names.join(", ")
        ));
    }

    // ---------- a commit of exactly this

    pub(super) fn commit_draft(&self, to: Asker) {
        let ground = self.ground();
        let desk = match ground::git_of(ground.desk(), self.task.works) {
            Ok(desk) => desk.clone(),
            Err(p) => return to.reply(Err(p)),
        };
        if self.extra.start.is_empty() {
            return to.reply(Err(problem("This task has no files yet.", None)));
        }
        let (e, task) = (self.e.clone(), self.task.clone());
        let work = move || {
            let d = e.git.desk_draft(&desk, &task.id)?;
            let (events, _) = e.store.read(&task.chat, None, u32::MAX).map_err(disk)?;
            let message = crate::pulls::commit_message(&task, &events, &d.did.files);
            Ok(Reply::CommitDraft {
                draft: CommitDraft {
                    message: e.store.hidden(&task.chat, &message),
                    branch: d.branch,
                    files: d.did.files,
                    left: d.left,
                    state: d.did.state,
                },
            })
        };
        tokio::spawn(async move { to.reply(blocking(work).await) });
    }

    pub(super) fn commit(&mut self, seen: String, message: String, leave: Vec<String>, to: Asker) {
        let ground = self.ground();
        let desk = match ground::git_of(ground.desk(), self.task.works) {
            Ok(desk) => desk.clone(),
            Err(p) => return to.reply(Err(p)),
        };
        let wrong = match () {
            () if message.trim().is_empty() => Some("Write what this commit is about."),
            () if busy(self.task.state) => Some("The agent is still working. Stop it first."),
            () => None,
        };
        if let Some(text) = wrong {
            return to.reply(Err(problem(text, None)));
        }
        let (e, id) = (self.e.clone(), self.task.id.clone());
        let work = move || {
            let done = e
                .git
                .desk_commit(&desk, &id, &seen, message.trim(), &leave)?;
            Ok((done, message.trim().to_string()))
        };
        self.work(work, move |r| Done::Committed(to, r));
    }

    pub(super) fn committed(&mut self, to: Asker, done: Result<(git::Committed, String), Problem>) {
        let reply = done.and_then(|(c, message)| {
            let (commit, branch, lines) = (c.commit, c.branch, c.lines);
            let body = Body::Committed {
                commit,
                branch,
                message,
                lines,
            };
            if !self.add(None, body) {
                return Err(problem(
                    "It's committed, but Savrion couldn't save that in the chat.",
                    None,
                ));
            }
            self.publish()?;
            Ok(Reply::Task {
                task: self.task.clone(),
            })
        });
        to.reply(reply);
    }

    /// What couldn't come back if it went away now.
    pub(super) fn lost(&self, paths: Vec<String>, to: Asker) {
        let (ground, e) = (self.ground(), self.e.clone());
        let Some(desk) = ground
            .desk()
            .filter(|_| !self.extra.start.is_empty())
            .cloned()
        else {
            // The folder of the user isn't touched by a copy.
            return to.reply(Ok(Reply::Lost {
                lost: Lost::default(),
            }));
        };
        // Seen by someone who waits for the answer, so it keeps first what changed since the last look.
        let work = move || {
            e.git.desk_ready(&desk, &mut |_, _| false)?;
            Ok(Reply::Lost {
                lost: e.git.desk_lost(&desk, &paths)?,
            })
        };
        tokio::spawn(async move { to.reply(blocking(work).await) });
    }

    pub(super) fn save_as(&self, path: String, to_file: String, over: bool, to: Asker) {
        // What a connection made is among our own files.
        let made = files::made(&self.e.data, &self.task.id, &path);
        if self.extra.start.is_empty() && made.is_none() {
            return to.reply(Err(problem("This task has no files yet.", None)));
        }
        let (top, path) = made.unwrap_or_else(|| (self.extra.copy.clone(), path));
        let work = move || ground::save(&top, &path, &to_file, over).map(|()| Reply::Done);
        tokio::spawn(async move { to.reply(blocking(work).await) });
    }
}

impl Looks {
    pub(super) fn keep_around(&mut self, seen: &Seen) {
        self.around = Some((seen.also.clone(), seen.no_undo.clone()));
    }
}

/// A step that can change something in the folder.
struct Can {
    step: Id,
    /// Only these files, from the top of the folder or with their whole path. Empty: any.
    files: Vec<String>,
    /// What a command names itself.
    names: Vec<String>,
}

impl Can {
    fn begin(&self, e: &Engine, desk: &git::Desk, task: &Id) -> Result<(), Problem> {
        match self.files.is_empty() {
            true => e
                .git
                .desk_begin_command(desk, task, &self.step, &self.names),
            false => e.git.desk_begin(desk, task, &self.step, &self.files),
        }
    }
}
