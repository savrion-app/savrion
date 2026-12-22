//! Going back to an earlier message, and bringing the newer part back.
//!
//! The chat that goes on is a new file with the first part. The old one stays as it is, with everything after it, and its
//! number goes in `Extra::kept`. So nothing is ever taken out of a chat, and bringing it back only swaps the two. The swap
//! is one line in the list of tasks. The files follow after it, and `Extra::going` says so until that is done: after a
//! crash it's done again, which changes nothing when it was done already.

use super::*;
use crate::back::{self, Part, Rest};
use crate::ground::Ground;
use store::{Going, Kept};

/// What the user asked for, until it can begin.
pub(super) enum Want {
    Back {
        message: Id,
        files: bool,
        seen: Vec<String>,
        leave: Vec<String>,
    },
    Bring {
        kept: Id,
    },
}

/// Both chats are ready. Only the swap is left.
pub(super) struct Swap {
    /// The chat that the task gets. None: the one of this part, which is there already.
    new: Option<(Id, u64, Part, Rest)>,
    /// The part that comes back.
    bring: Option<Id>,
    /// The files just before they change.
    commit: Option<String>,
    /// Only these files, when the user left some out.
    only: Option<Vec<String>>,
    /// This one has everything that the chat of now has, so that one can go.
    same: Option<Id>,
    /// What was said here, for when this chat is kept.
    newer: (u32, String),
}

pub(super) enum Prepared {
    /// Other files than the user saw.
    Look(BackLook),
    Swap(Box<Swap>),
}

impl Worker {
    fn cannot_go_back(&self) -> Option<Problem> {
        let no = |text: &str| Some(problem(text, None));
        if self.task.state == TaskState::Merging || self.merge.is_some() || self.checking {
            return no("This task is being merged. Press Undo first, or wait until it's done.");
        }
        if self.checker.is_some() {
            return no("The checks still run. Stop them first.");
        }
        if self.getter.is_some() || self.task.setup.as_ref().is_some_and(|s| s.ask.is_some()) {
            return no(GETTING_READY);
        }
        if self.moving.is_some()
            || self.undoing.is_some()
            || self.backing.is_some()
            || self.extra.going.is_some()
        {
            return no("This task is busy with something else. Try again in a moment.");
        }
        None
    }

    /// What it would do. Also while the agent works.
    pub(super) fn look_back(&self, message: Id, to: Asker) {
        let (e, task, extra, ground) = (
            self.e.clone(),
            self.task.clone(),
            self.extra.clone(),
            self.ground(),
        );
        let busy = busy(self.task.state);
        let work = move || {
            let (events, _) = e.store.read(&task.chat, None, u32::MAX).map_err(disk)?;
            let (part, rest) = back::before(&events, &task, &message)?;
            Ok(Reply::Back {
                look: look(&e, &task, &extra, &ground, &part, rest, busy),
            })
        };
        tokio::spawn(async move { to.reply(blocking(work).await) });
    }

    pub(super) fn go_back(&mut self, want: Want, to: Asker) {
        if let Some(p) = self.cannot_go_back() {
            return to.reply(Err(p));
        }
        if let Want::Bring { kept } = &want
            && !self.task.kept.iter().any(|k| k.id == *kept)
        {
            return to.reply(Err(problem("This part is back already.", None)));
        }
        if busy(self.task.state) || self.busy() {
            // `stopped` goes on with it.
            self.backing = Some((want, to));
            return self.stop();
        }
        self.prepare(want, to);
    }

    /// The agent stopped for it. What still waited stays where it is, because it goes along with the newer part.
    pub(super) fn back_goes_on(&mut self) -> bool {
        let Some((want, to)) = self.backing.take() else {
            return false;
        };
        self.stop_solving();
        self.close();
        self.state(TaskState::Stopped, None);
        self.prepare(want, to);
        true
    }

    fn prepare(&mut self, want: Want, to: Asker) {
        // Nothing of the agent may write in between.
        self.close();
        self.past.clear();
        let (e, task, extra, ground) = (
            self.e.clone(),
            self.task.clone(),
            self.extra.clone(),
            self.ground(),
        );
        let going = self.programs.live();
        let work = move || {
            let _still: Vec<_> = going.iter().map(|p| p.pause()).collect();
            let (events, _) = e.store.read(&task.chat, None, u32::MAX).map_err(disk)?;
            let (same, newer) = (
                back::nothing_new(&events, &task),
                back::newer(&events, &task),
            );
            match want {
                Want::Back {
                    message,
                    files,
                    seen,
                    leave,
                } => {
                    let (part, rest) = back::before(&events, &task, &message)?;
                    let (mut commit, mut only) = (None, None);
                    if files {
                        let look = look(&e, &task, &extra, &ground, &part, rest.clone(), false);
                        let Some(undo) = &look.undo else {
                            return Ok(Prepared::Look(look));
                        };
                        if undo
                            .back
                            .iter()
                            .chain(&undo.part)
                            .any(|f| !seen.contains(f))
                        {
                            return Ok(Prepared::Look(look));
                        }
                        if !leave.is_empty() {
                            // What can't go back is named too, so that the line in the chat still says it.
                            let all = undo
                                .back
                                .iter()
                                .chain(&undo.part)
                                .chain(undo.left.iter().map(|l| &l.path));
                            only = Some(all.filter(|f| !leave.contains(f)).cloned().collect());
                        }
                        commit = Some(ground.snapshot(&e, &task.id)?);
                    }
                    let chat = time::new_id();
                    let seq = make(&e, &task, &chat, &part)?;
                    let new = Some((chat, seq, part, rest));
                    Ok(Prepared::Swap(Box::new(Swap {
                        new,
                        bring: None,
                        commit,
                        only,
                        same,
                        newer,
                    })))
                }
                Want::Bring { kept } => {
                    let files = extra
                        .kept
                        .iter()
                        .any(|k| k.id == kept && k.commit.is_some());
                    let commit = files.then(|| ground.snapshot(&e, &task.id)).transpose()?;
                    Ok(Prepared::Swap(Box::new(Swap {
                        new: None,
                        bring: Some(kept),
                        commit,
                        only: None,
                        same,
                        newer,
                    })))
                }
            }
        };
        self.work_alone(work, move |r| Done::Back(to, r));
    }

    pub(super) fn prepared(&mut self, to: Asker, done: Result<Prepared, Problem>) {
        let swap = match done {
            Ok(Prepared::Swap(swap)) => *swap,
            Ok(Prepared::Look(look)) => {
                self.count_if_copied();
                return to.reply(Ok(Reply::Back { look }));
            }
            Err(p) => {
                self.count_if_copied();
                return to.reply(Err(p));
            }
        };
        // As it was, for when it can't be saved.
        let was = (self.task.clone(), self.extra.clone());
        let old = self.task.chat.clone();
        let mut now = self.kept_now(&swap);
        let line = match swap.new {
            Some((chat, seq, part, rest)) => {
                let files = swap.commit.is_some();
                let from = rest.commit.clone().filter(|_| files);
                let kept = match swap
                    .same
                    .as_ref()
                    .and_then(|s| self.task.kept.iter().position(|k| k.id == *s))
                {
                    // Back again without a word in between: there is still one newer part, and it's larger now.
                    Some(i) => {
                        let (known, own) = (&mut self.task.kept[i], &mut self.extra.kept[i]);
                        known.messages += rest.messages;
                        known.text = back::short(&rest.text);
                        known.at = time::now();
                        own.commit = own.commit.take().or(swap.commit);
                        own.id.clone()
                    }
                    None => {
                        now.0.messages = rest.messages;
                        now.0.text = back::short(&rest.text);
                        self.task.kept.push(now.0);
                        self.extra.kept.push(now.1);
                        old.clone()
                    }
                };
                self.task.chat = chat;
                self.task.seq = seq;
                self.take_part(&part);
                if !files {
                    self.note_for_next(back::FILES);
                }
                let line = Body::Back {
                    kept: Some(kept),
                    messages: rest.messages,
                    undo: None,
                    forgets: part.forgets,
                    brought: false,
                    problem: None,
                };
                Going {
                    from,
                    line,
                    files: swap.only,
                }
            }
            None => {
                let place = swap
                    .bring
                    .and_then(|b| self.task.kept.iter().position(|k| k.id == b));
                let Some(i) = place else {
                    return to.reply(Err(problem("This part is back already.", None)));
                };
                let (known, own) = (self.task.kept.remove(i), self.extra.kept.remove(i));
                let kept = match swap.same.as_ref() == Some(&own.id) {
                    true => None,
                    false => {
                        self.task.kept.push(now.0);
                        self.extra.kept.push(now.1);
                        Some(old.clone())
                    }
                };
                let from = own.commit.clone();
                let messages = known.messages;
                self.take_kept(own);
                let line = Body::Back {
                    kept,
                    messages,
                    undo: None,
                    forgets: Forgets::Cut,
                    brought: true,
                    problem: None,
                };
                Going {
                    from,
                    line,
                    files: None,
                }
            }
        };
        if self.task.agent != was.0.agent || self.task.account != was.0.account {
            self.task.subagent_model = None;
        }
        self.extra.going = Some(line);
        // From here on everything is about the other chat.
        (self.subagents, self.renewed, self.undone, self.nudge) = (None, None, None, None);
        (self.cut_off, self.reopened) = (false, None);
        self.questions.clear();
        self.held.clear();
        self.auto.clear();
        self.unsure.clear();
        self.given_up.clear();
        lock(&self.looks).whys = None;
        self.e.house.forgot(&self.task);
        let end = self.ended(self.task.lines);
        (self.task.problem, self.task.question) = (None, None);
        self.task.state = end;
        self.task.since = time::now();
        if let Err(p) = self.publish() {
            // The list still has the old chat, so that is what counts.
            (self.task, self.extra) = was;
            return to.reply(Err(p));
        }
        // Nothing points to it anymore.
        if !self.task.kept.iter().any(|k| k.id == old) && self.task.chat != old {
            let e = self.e.clone();
            tokio::spawn(blocking(move || e.store.drop_chat(&old).map_err(disk)));
        }
        self.files_follow(Some(to));
    }

    /// This chat as it is now, to keep it.
    fn kept_now(&self, swap: &Swap) -> (KeptPart, Kept) {
        let (t, x) = (&self.task, &self.extra);
        let hide = |text: &str| self.e.store.hidden(&t.chat, text);
        let queue = t.queue.iter().map(|q| Queued {
            text: hide(&q.text),
            ..q.clone()
        });
        let known = KeptPart {
            id: t.chat.clone(),
            at: time::now(),
            text: back::short(&hide(&swap.newer.1)),
            messages: swap.newer.0,
            files: 0,
        };
        let own = Kept {
            id: t.chat.clone(),
            session: x.session.clone(),
            cut: x.cut.clone(),
            at: x.at.clone(),
            turn: x.turn,
            handover: x.handover.clone(),
            old: x.old.clone(),
            agent: t.agent,
            account: t.account.clone(),
            model: t.model.clone(),
            effort: t.effort,
            context: t.context,
            queue: queue.collect(),
            commit: swap.commit.clone(),
        };
        (known, own)
    }

    fn take_part(&mut self, part: &Part) {
        let (t, x) = (&mut self.task, &mut self.extra);
        (t.agent, t.account, t.model, t.effort) = (
            part.agent,
            part.account.clone(),
            part.model.clone(),
            part.effort,
        );
        (t.context, t.queue) = (part.context, vec![]);
        t.checks.retain(|c| part.steps.contains(&c.step));
        (x.session, x.old, x.turn) = (None, None, part.turn);
        (x.cut, x.at) = (
            part.cut.clone(),
            part.cut.as_ref().map(|c| (c.1.clone(), true)),
        );
        x.handover = words_for(&self.e, &t.id, part);
    }

    fn take_kept(&mut self, own: Kept) {
        let (t, x) = (&mut self.task, &mut self.extra);
        (t.chat, t.agent, t.account, t.model, t.effort) =
            (own.id, own.agent, own.account, own.model, own.effort);
        t.seq = self
            .e
            .store
            .read(&t.chat, None, 1)
            .ok()
            .and_then(|(e, _)| e.last().map(|e| e.seq))
            .unwrap_or(0);
        (t.context, t.queue) = (own.context, own.queue);
        (x.session, x.cut, x.at, x.old) = (own.session, own.cut, own.at, own.old);
        (x.turn, x.handover) = (own.turn, own.handover);
    }

    /// For the agent, in front of the next message. Unlike `tell_next` it's still there after a restart.
    pub(super) fn note_for_next(&mut self, words: &str) {
        let (before, file) = self.extra.handover.take().unwrap_or_default();
        let before = if before.is_empty() {
            before
        } else {
            format!("{}\n\n", before.trim_end())
        };
        self.extra.handover = Some((format!("{before}{words}\n"), file));
    }

    // ---------- the files

    /// The chat is swapped. Now its files. Also after a crash, and then nobody waits for it.
    pub(super) fn files_follow(&mut self, to: Option<Asker>) {
        let Some(going) = self.extra.going.clone() else {
            return;
        };
        let Some(from) = going.from else {
            return self.followed(to, Ok(None));
        };
        let (e, id, ground) = (self.e.clone(), self.task.id.clone(), self.ground());
        let live = self.programs.live();
        if let Body::Undone { commit, .. } = going.line {
            let (task, again) = (self.task.clone(), to.is_none());
            let work = move || {
                let _still: Vec<_> = live.iter().map(|p| p.pause()).collect();
                super::undone::go(&e, &task, &from, &commit, going.files.as_deref(), again)
                    .map(Some)
            };
            return self.work_alone(work, move |r| Done::Followed(to, r));
        }
        let work = move || {
            let _still: Vec<_> = live.iter().map(|p| p.pause()).collect();
            ground
                .undo(&e, &id, &from, going.files.as_deref(), false)
                .map(Some)
        };
        self.work_alone(work, move |r| Done::Followed(to, r));
    }

    pub(super) fn followed(
        &mut self,
        to: Option<Asker>,
        done: Result<Option<(Undo, String)>, Problem>,
    ) {
        let Some(going) = self.extra.going.take() else {
            return;
        };
        if let Body::Undone { commit, .. } = going.line {
            return self.undone_in_copy(to, commit, done);
        }
        let Body::Back {
            kept,
            messages,
            forgets,
            brought,
            ..
        } = going.line
        else {
            return;
        };
        let (undo, problem) = match done {
            Ok(done) => (done.map(|(undo, _)| undo), None),
            Err(p) => (None, Some(p)),
        };
        let changed = undo.as_ref().map_or(0, |u| u.back.len() + u.part.len());
        if problem.is_some() {
            self.note_for_next(back::FILES);
        } else if let Some(left) = undo.as_ref().map(|u| &u.left).filter(|l| !l.is_empty()) {
            let names: Vec<String> = left
                .iter()
                .take(20)
                .map(|f| agents::one_line(&f.path))
                .collect();
            self.note_for_next(&format!(
                "The user went back to an earlier moment of this chat, with the files. These couldn't go back, so look at them again before \
                 you change them: {}.",
                names.join(", ")
            ));
        }
        if changed > 0 {
            self.checks_old();
            self.changed();
            Trees::touched(&self.e, &self.task.id);
        }
        if let Some(k) = kept
            .as_ref()
            .and_then(|id| self.task.kept.iter_mut().find(|k| k.id == *id))
        {
            k.files = k.files.max(changed as u32);
        }
        self.add(
            None,
            Body::Back {
                kept,
                messages,
                undo,
                forgets,
                brought,
                problem,
            },
        );
        // What still waited when the user went back was never read, so its text goes back to the user.
        for q in std::mem::take(&mut self.task.queue) {
            self.add(
                None,
                Body::Unsent {
                    id: q.id,
                    text: q.text,
                    files: q.files,
                },
            );
        }
        let saved = self.publish();
        self.count_if_copied();
        if let Some(to) = to {
            let task = self.task.clone();
            to.reply(saved.map(|()| Reply::Task { task }));
        }
    }

    // ---------- the agent

    /// It couldn't go back in its own chat, so a new one begins with what was said until there.
    pub(super) fn cut_lost(&mut self) {
        (self.extra.cut, self.extra.session, self.extra.at) = (None, None, None);
        let name = crate::bring::name_of(self.task.agent);
        let text = format!(
            "{name} couldn't go back in its own chat. So a new one began, and it got everything that was said until here."
        );
        if !self.add(None, Body::Note { text }) {
            return;
        }
        let events = self
            .e
            .store
            .read(&self.task.chat, None, u32::MAX)
            .map(|(e, _)| e)
            .unwrap_or_default();
        let words = crate::lost::words(&events);
        let said = file_of(
            &self.e,
            &self.task.id,
            format!("{}{}\n", back::NEW, words.0),
            words.1,
        );
        self.extra.handover = Some(said);
        // The first message took this along already, and it goes out again.
        self.note_for_next(back::FILES);
        let _ = self.publish();
        self.state(TaskState::Starting, None);
    }

    /// Where the agent was when it read this message, for going back to it.
    pub(super) fn mark_place(&mut self, id: &Id) {
        let at = self.points.remove(id).unwrap_or_default();
        let (t, x) = (&self.task, &self.extra);
        let (at, whole) = at.map_or((None, true), |(at, whole)| (Some(at), whole));
        let point = Body::Point {
            agent: t.agent,
            account: t.account.clone(),
            model: t.model.clone(),
            effort: t.effort,
            session: x.session.clone(),
            at,
            whole,
        };
        self.add(None, point);
    }

    /// The agent has another chat now, or the same one.
    pub(super) fn has_session(&mut self, id: Id) {
        let x = &mut self.extra;
        if let Some((_, at)) = x.cut.take() {
            x.at = Some((at, true));
        } else if x.session.as_ref().is_some_and(|s| *s != id) {
            x.at = None;
        }
        x.session = Some(id);
        let _ = self.publish();
    }
}

/// What the agent gets with the next message, and the file with all of it.
pub fn words_for(e: &Engine, task: &Id, part: &Part) -> Option<(String, PathBuf)> {
    let (words, all) = part.words.clone()?;
    Some(file_of(e, task, words, all))
}

fn file_of(e: &Engine, task: &Id, words: String, all: Option<String>) -> (String, PathBuf) {
    let Some(all) = all else {
        return (words, PathBuf::new());
    };
    let file = files::keep_for(&e.data, task, "whole chat.md", &all).ok();
    (
        words + &crate::lost::pointer(file.as_deref()) + "\n",
        file.unwrap_or_default(),
    )
}

/// Makes the new chat with this part. Nothing uses it yet. Gives its last number.
fn make(e: &Engine, task: &Task, chat: &Id, part: &Part) -> Result<u64, Problem> {
    let mut seq = e.store.branch(&task.chat, chat, part.upto).map_err(disk)?;
    for body in &part.closing {
        seq = e
            .store
            .append(&task.id, chat, part.turn, None, body.clone())
            .map_err(disk)?
            .seq;
    }
    Ok(seq)
}

fn look(
    e: &Engine,
    task: &Task,
    extra: &Extra,
    ground: &Ground,
    part: &Part,
    mut rest: Rest,
    busy: bool,
) -> BackLook {
    if extra.merged && rest.stay.is_none() {
        rest.stay = Some("This work was merged, so the files stay as they are now.".into());
    }
    let undo = match (&rest.commit, &rest.stay) {
        (Some(from), None) => {
            let solved =
                ground == &Ground::Copy && e.git.before_solving(&task.id, from).unwrap_or(false);
            match ground.undo(e, &task.id, from, None, true) {
                _ if solved => {
                    rest.stay = Some("The newest code came into this task after this message, so the files stay as they are now.".into());
                    None
                }
                Ok((undo, _)) => Some(undo),
                Err(p) => {
                    rest.stay = Some(format!("The files can't go back. {}", p.text));
                    None
                }
            }
        }
        _ => None,
    };
    BackLook {
        messages: rest.messages,
        undo,
        stay: rest.stay,
        notes: rest.notes,
        forgets: part.forgets,
        agent: part.agent,
        busy,
    }
}
