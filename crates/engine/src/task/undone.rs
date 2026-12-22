//! Undo in a copy, and taking that Undo back.
//!
//! What it will do is saved before the first file changes, in `Extra::going`, as for going back in a chat. So after a crash it's
//! finished, and the chat gets its line, with which it can be taken back.
//!
//! The line (`files.undone`) names the files as they were just before, and right after it comes a snapshot of how they are then.
//! With those two, taking it back knows which files somebody changed since. Those stay as they are.

use super::*;
use store::Going;

/// An Undo from before, that this one takes back.
struct Before {
    /// How the files were right after it.
    after: String,
    did: Vec<String>,
}

impl Worker {
    pub(super) fn undo_in_copy(
        &mut self,
        from: String,
        files: Option<Vec<String>>,
        look: bool,
        to: Asker,
    ) {
        let (e, task, ground) = (self.e.clone(), self.task.clone(), self.ground());
        let merged = self.extra.merged || self.task.state == TaskState::Merged;
        let live = self.programs.live();
        let (at, only) = (from.clone(), files.clone());
        let work = move || {
            let _still: Vec<_> = live.iter().filter(|_| !look).map(|p| p.pause()).collect();
            if e.git.before_solving(&task.id, &from)? {
                let text = "This is from before the newest code came into this task. Press \"Put it back\" first.";
                return Err(problem(text, None));
            }
            let undo = match before(&e, &task, &from)? {
                Some(_) if merged => {
                    let text = "This work was merged, so its files stay as they are now.";
                    return Err(problem(text, None));
                }
                Some(b) => e
                    .git
                    .swap(&task.id, b.swap(&from, files.as_deref(), false), true)?,
                None => ground.undo(&e, &task.id, &from, files.as_deref(), true)?.0,
            };
            let commit = match look || undo.back.is_empty() {
                true => String::new(),
                false => e.git.mark(&task.id)?,
            };
            Ok((undo, commit))
        };
        if look {
            return self.work(work, move |r| Done::Undone(to, direct::How::Look, r));
        }
        // Programs the agent left running could write in between.
        self.close();
        self.work_alone(work, move |r| Done::Planned(to, at, only, r));
    }

    /// Nothing changed yet. From here on it's done, also when Savrion stops halfway.
    pub(super) fn planned(
        &mut self,
        to: Asker,
        from: String,
        files: Option<Vec<String>>,
        plan: Result<(Undo, String), Problem>,
    ) {
        let (undo, commit) = match plan {
            Ok(plan) => plan,
            Err(p) => return to.reply(Err(p)),
        };
        if commit.is_empty() {
            return to.reply(Ok(Reply::Undo { undo }));
        }
        let line = Body::Undone { undo, commit };
        self.extra.going = Some(Going {
            from: Some(from),
            line,
            files,
        });
        if let Err(p) = self.publish() {
            self.extra.going = None;
            return to.reply(Err(p));
        }
        self.files_follow(Some(to));
    }

    /// The files are there. `commit`: how they were just before.
    pub(super) fn undone_in_copy(
        &mut self,
        to: Option<Asker>,
        commit: String,
        done: Result<Option<(Undo, String)>, Problem>,
    ) {
        let (undo, after) = match done {
            Ok(Some(done)) => done,
            Ok(None) => return,
            Err(p) => {
                let _ = self.publish();
                self.count_if_copied();
                match to {
                    Some(to) => to.reply(Err(p)),
                    None => {
                        let text = format!(
                            "Savrion stopped while it put files back, and couldn't finish that. {}",
                            p.text
                        );
                        self.add(None, Body::Note { text });
                    }
                }
                return;
            }
        };
        // Savrion can also have stopped after it wrote the line, or after the first of the two.
        let (line, snapshot) = match &to {
            Some(_) => (false, false),
            None => told(&self.e, &self.task.chat, &commit),
        };
        if !undo.back.is_empty() || !undo.left.is_empty() {
            self.files_went(&undo);
            let body = Body::Undone {
                undo: undo.clone(),
                commit,
            };
            if !line && !self.add(None, body)
                || !snapshot && !self.add(None, Body::Snapshot { commit: after })
            {
                return;
            }
        }
        self.changed();
        Trees::touched(&self.e, &self.task.id);
        let saved = self.publish();
        self.count_if_copied();
        if let Some(to) = to {
            to.reply(saved.map(|()| Reply::Undo { undo }));
        }
    }
}

impl Before {
    fn swap<'a>(&'a self, to: &'a str, only: Option<&'a [String]>, again: bool) -> git::Swap<'a> {
        git::Swap {
            was: &self.after,
            goal: to,
            only,
            back: Some(&self.did),
            again,
        }
    }
}

/// The Undo that `from` is the moment just before of. One of an older Savrion has no snapshot after it. Then it isn't known what
/// changed since, and all of it goes back to that moment.
fn before(e: &Engine, task: &Task, from: &str) -> Result<Option<Before>, Problem> {
    let (events, _) = e.store.read(&task.chat, None, u32::MAX).map_err(disk)?;
    let found = events
        .windows(2)
        .rev()
        .find_map(|two| match (&two[0].body, &two[1].body) {
            (Body::Undone { undo, commit }, Body::Snapshot { commit: after }) if commit == from => {
                Some(Before {
                    after: after.clone(),
                    did: undo.back.iter().chain(&undo.part).cloned().collect(),
                })
            }
            _ => None,
        });
    Ok(found)
}

/// Whether the chat has the line of this Undo, and the snapshot after it.
fn told(e: &Engine, chat: &Id, commit: &str) -> (bool, bool) {
    let (events, _) = e.store.read(chat, None, 20).unwrap_or_default();
    let line = events
        .iter()
        .rposition(|ev| matches!(&ev.body, Body::Undone { commit: c, .. } if c == commit));
    let after = |i: usize| events.get(i + 1);
    let snapshot = |ev: &Event| matches!(ev.body, Body::Snapshot { .. });
    (line.is_some(), line.and_then(after).is_some_and(snapshot))
}

/// Changes the files. `commit`: how they are now, or were when Savrion stopped halfway (`again`). Gives how they are after it.
/// When it can't be finished, everything goes back to how it was.
pub(super) fn go(
    e: &Engine,
    task: &Task,
    from: &str,
    commit: &str,
    files: Option<&[String]>,
    again: bool,
) -> Result<(Undo, String), Problem> {
    let id = &task.id;
    let before = before(e, task, from)?;
    let plain = git::Swap {
        was: commit,
        goal: from,
        only: files,
        back: None,
        again,
    };
    let how = before
        .as_ref()
        .map_or(plain, |b| b.swap(from, files, again));
    let done = e.git.swap(id, how, false).and_then(|mut undo| {
        if before.is_none() && files.is_none() {
            // What a command would have deleted outside the copy.
            let (back, left) = crate::ground::outside(e, id, from, false)?;
            undo.back.extend(back);
            undo.left.extend(left);
        }
        Ok((undo, e.git.snapshot(id)?))
    });
    if done.is_err() {
        let _ = e.git.swap(
            id,
            git::Swap {
                was: from,
                goal: commit,
                only: files,
                back: None,
                again: true,
            },
            false,
        );
    }
    done
}
