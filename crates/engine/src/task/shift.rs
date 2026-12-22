//! A task goes on somewhere else, in the same chat: a chat gets a folder or loses it, and a task goes from the folder to a
//! copy of its own or back.
//!
//! First everything is in the new place, then the task is saved there, and only then it goes from the old one. So after a
//! crash the work is in both places, and never in none.

use super::*;
use crate::ground::{Ground, HERE};
use crate::loose;
use git::{Desk, Put};

/// Where it goes on.
pub struct New {
    works: WorksIn,
    project: Id,
    top: PathBuf,
    start: String,
    /// What its new copy can't do.
    notes: Vec<String>,
    brought: Vec<String>,
    stayed: Vec<LeftAlone>,
}

impl Worker {
    fn cannot_move(&self) -> Option<Problem> {
        let no = |text: &str| Some(problem(text, None));
        if self.task.state == TaskState::Question {
            return no("The agent waits for your answer. Answer it first, or stop it.");
        }
        if self.task.state == TaskState::Merging || self.merge.is_some() || self.checking {
            return no("This task is being merged. Press Undo first, or wait until it's done.");
        }
        if self.checker.is_some() {
            return no("The checks still run. Wait until they're done, or stop them.");
        }
        if self.own_runs() {
            return no(GETTING_READY);
        }
        let goes = self.task.queue.iter().any(|q| self.can_go(q));
        if self.busy()
            || busy(self.task.state)
            || goes
            || self.moving.is_some()
            || self.undoing.is_some()
        {
            return no("The agent is still working. Stop it first.");
        }
        if let Some(n) = self
            .task
            .github
            .as_ref()
            .filter(|g| !g.merged)
            .and_then(|g| g.pull)
        {
            let text = format!(
                "Pull request #{n} belongs to the copy of this task. Merge or close that first."
            );
            return no(&text);
        }
        None
    }

    pub(super) fn place(&mut self, project: Id, works: WorksIn, bring: bool, to: Asker) {
        let works = if project.is_empty() {
            WorksIn::Alone
        } else {
            works
        };
        if let Some(p) = self.cannot_move().or_else(|| self.unsolved()) {
            return to.reply(Err(p));
        }
        if (works, &project) == (self.task.works, &self.task.project) {
            return to.reply(Ok(Reply::Task {
                task: self.task.clone(),
            }));
        }
        let new = match works {
            WorksIn::Alone => None,
            _ => match self.e.hub.project(&project) {
                Some(p) => Some(p),
                None => return to.reply(Err(gone())),
            },
        };
        if !project.is_empty() && works == WorksIn::Alone {
            return to.reply(Err(problem(
                "Choose if it works in the folder or in its own copy.",
                None,
            )));
        }
        // Nothing of the agent may write in the old place anymore, and its answers there can't be taken back.
        self.close();
        self.end_programs();
        self.past.clear();
        let (e, task, extra) = (self.e.clone(), self.task.clone(), self.extra.clone());
        let work = move || shift(&e, &task, &extra, works, new, bring);
        self.work_alone(work, move |r| Done::Placed(to, r));
    }

    pub(super) fn placed(&mut self, to: Asker, new: Result<New, Problem>) {
        let new = match new {
            Ok(new) => new,
            Err(p) => return to.reply(Err(p)),
        };
        let (old, was) = (self.ground(), self.task.clone());
        let before = self.extra.copy.clone();
        let began = !self.extra.start.is_empty();
        (self.task.works, self.task.project) = (new.works, new.project.clone());
        // A new copy begins at the project's own branch, and in the folder the one that is open counts.
        self.task.from = None;
        (self.extra.copy, self.extra.start, self.extra.merged) =
            (new.top.clone(), new.start, false);
        self.task.folder =
            (new.works == WorksIn::Folder).then(|| new.top.to_string_lossy().into_owned());
        (self.task.also, self.task.no_undo) = (vec![], vec![]);
        self.no_programs();
        // What they said was about the files of the old place.
        self.task.checks.clear();
        self.solve_over();
        self.task.github.take_if(|g| g.pull.is_some());
        self.task.setup = (new.works == WorksIn::Copy).then(|| {
            // What the user confirmed for every copy of this project, before the next message.
            let saved = crate::setup::saved(&self.e.data, &new.project).map(|s| s.list);
            let list = saved.filter(|_| began).unwrap_or_default();
            SetupNow {
                waits: list != SetupList::default(),
                list,
                over: began,
                ..SetupNow::default()
            }
        });
        self.looks = Arc::default();
        self.snaps.clear();
        self.e.house.forgot(&self.task);
        self.e.trees.forget(&self.task.id);
        if was.works == WorksIn::Copy {
            // A shell in there would hold on to it.
            self.e.terms.close_task(&self.e, &self.task.id);
        }
        let folder = (new.works != WorksIn::Copy).then(|| new.top.to_string_lossy().into_owned());
        let project = Some(new.project.clone()).filter(|p| !p.is_empty());
        let (brought, stayed) = (new.brought.clone(), new.stayed);
        if began {
            let body = Body::Placed {
                from: was.works,
                to: new.works,
                project,
                folder,
                brought,
                stayed,
            };
            if !self.add(None, body) {
                return;
            }
            for text in new.notes {
                self.add(None, Body::Note { text });
            }
            self.tell_next(words(&before, &new.top, new.works, &new.brought));
        }
        if matches!(
            self.task.state,
            TaskState::Ready | TaskState::Answered | TaskState::Done | TaskState::Merged
        ) {
            self.state(self.ended(self.task.lines), None);
        }
        let saved = self.publish();
        for p in [&was.project, &new.project] {
            self.e.count_tasks(p);
        }
        to.reply(saved.clone().map(|()| Reply::Task {
            task: self.task.clone(),
        }));
        // When it couldn't be saved it's still in the old place after a restart, so everything stays there.
        if began && saved.is_ok() {
            let (e, id, brought) = (self.e.clone(), self.task.id.clone(), new.brought);
            let same = was.project == self.task.project;
            let now = self.ground();
            let work = move || {
                leave(&e, &id, &old, &now, was.works, same, &brought);
                Ok(())
            };
            self.work(work, |_| Done::Left);
        }
    }

    /// The folder of the project is in another place now, with the same files.
    pub(super) fn along(&mut self, top: PathBuf) {
        self.task.folder = Some(top.to_string_lossy().into_owned());
        if !self.extra.copy.as_os_str().is_empty() {
            let before = std::mem::replace(&mut self.extra.copy, top.clone());
            // Nothing of the agent may go on in the old place.
            self.close();
            self.no_programs();
            self.snaps.clear();
            self.tell_next(words(&before, &top, WorksIn::Folder, &[]));
        }
        self.e.trees.forget(&self.task.id);
        let _ = self.publish();
        self.differs.notify_one();
    }

    /// For the agent, in front of the next message of the user.
    pub(super) fn tell_next(&mut self, words: String) {
        self.renewed = Some(match self.renewed.take() {
            Some(before) => format!("{before}\n\n{words}"),
            None => words,
        });
    }
}

fn words(old: &Path, new: &Path, works: WorksIn, brought: &[String]) -> String {
    let mut text = format!(
        "The user moved this chat to another folder. You now work in {}, and not in {} anymore. Look at the files there again: what \
         you remember of them can be different here.",
        new.display(),
        old.display()
    );
    text += match works {
        WorksIn::Copy => {
            " It's a copy of the project for only this task. The user merges your work into the project later."
        }
        WorksIn::Folder => " It's the user's own project folder, so every change counts at once.",
        WorksIn::Alone => " It belongs to no project.",
    };
    if !brought.is_empty() {
        let names: Vec<String> = brought
            .iter()
            .take(20)
            .map(|b| agents::one_line(b))
            .collect();
        text += &format!(" These files of yours came along: {}", names.join(", "));
        if brought.len() > names.len() {
            text += &format!(" and {} more", brought.len() - names.len());
        }
        text.push('.');
    }
    text
}

/// Says which files are the reason that it can't be done.
fn because(text: &str, left: &[LeftAlone]) -> Problem {
    let names: Vec<&str> = left.iter().take(3).map(|l| l.path.as_str()).collect();
    let more = if left.len() > 3 {
        format!(" and {} more", left.len() - 3)
    } else {
        String::new()
    };
    let all: Vec<String> = left
        .iter()
        .map(|l| format!("{}: {}", l.path, l.why))
        .collect();
    problem(
        &format!("{text} {}{more}.", names.join(", ")),
        Some(all.join("\n")),
    )
}

fn shift(
    e: &Engine,
    task: &Task,
    extra: &Extra,
    works: WorksIn,
    project: Option<Project>,
    bring: bool,
) -> Result<New, Problem> {
    let mut new = New {
        works,
        project: project.as_ref().map(|p| p.id.clone()).unwrap_or_default(),
        top: PathBuf::new(),
        start: String::new(),
        notes: vec![],
        brought: vec![],
        stayed: vec![],
    };
    if extra.start.is_empty() {
        // It never began, so there is nothing to bring. The next message begins in the new place.
        return Ok(new);
    }
    let old = Ground::of(task, extra);
    let same = task.works != WorksIn::Alone && task.project == new.project;
    let puts = pack(e, task, extra, &old, same, bring, &mut new.stayed)?;
    let done = match (&project, works) {
        (Some(p), WorksIn::Copy) => to_copy(e, task, p, puts, same, &mut new),
        _ => to_folder(e, task, project, puts, same, &mut new),
    };
    if let Err(p) = done {
        // Nothing changed for the task.
        let back = match &old {
            Ground::Copy => e.git.stand(&task.id),
            Ground::Desk(desk) => {
                let _ = e.git.drop_copy(&task.id);
                e.git.sit(desk, &task.id)
            }
        };
        return Err(back.err().unwrap_or(p));
    }
    Ok(new)
}

/// What goes along.
fn pack(
    e: &Engine,
    task: &Task,
    extra: &Extra,
    old: &Ground,
    same: bool,
    bring: bool,
    stayed: &mut Vec<LeftAlone>,
) -> Result<Vec<Put>, Problem> {
    if *old == Ground::Copy && extra.merged {
        return Ok(vec![]);
    }
    if !bring {
        // A copy goes away, so nothing may be left in it.
        if *old == Ground::Copy && !e.git.files(&task.id, &extra.start)?.0.is_empty() {
            let text = "Its copy has changes that aren't in your folder yet. Merge them first, or take them along.";
            return Err(problem(text, None));
        }
        return Ok(vec![]);
    }
    let (mut puts, left) = match old {
        Ground::Copy => e.git.take(&task.id, &extra.start)?,
        Ground::Desk(desk) => e.git.desk_take(desk, &task.id, !same)?,
    };
    if same {
        if let Ground::Desk(desk) = old {
            // All of it has to come out of the folder again, or the same work would be in two places.
            let away = e.git.desk_away(desk, &task.id)?;
            let (undo, _) = e.git.desk_undo(desk, &task.id, None, None, true)?;
            let stays =
                |l: &LeftAlone| left.iter().any(|n| n.path == l.path) || away.contains(&l.path);
            let stuck: Vec<LeftAlone> = undo.left.into_iter().filter(|l| !stays(l)).collect();
            if !stuck.is_empty() {
                let text =
                    "Its work can't move to a copy, because these files changed again afterwards:";
                return Err(because(text, &stuck));
            }
        } else if !left.is_empty() {
            return Err(because(
                "Its work can't move to your folder. Savrion can't move links:",
                &left,
            ));
        }
    } else {
        // Only what it made itself. A change of a file of one project says nothing in another.
        let (made, changed): (Vec<Put>, Vec<Put>) =
            puts.into_iter().partition(|p| p.before.is_none());
        puts = made;
        if let Ground::Desk(desk) = old {
            // With what the user changed in it since.
            for p in &mut puts {
                let full = desk.top.join(&p.path);
                let real = std::fs::symlink_metadata(&full).is_ok_and(|m| m.is_file());
                p.after = std::fs::read(&full)
                    .ok()
                    .filter(|_| real)
                    .or(p.after.take());
            }
        }
        let why = "It was there before this task, so its change stays there.";
        let changed: Vec<LeftAlone> = changed
            .into_iter()
            .map(|p| LeftAlone {
                path: p.path,
                why: why.into(),
            })
            .collect();
        if *old == Ground::Copy && !(changed.is_empty() && left.is_empty()) {
            return Err(because(
                "Merge its work first. Its copy has changes in files of the project:",
                &changed,
            ));
        }
        stayed.extend(changed);
    }
    stayed.extend(left);
    Ok(puts)
}

fn to_folder(
    e: &Engine,
    task: &Task,
    project: Option<Project>,
    puts: Vec<Put>,
    same: bool,
    new: &mut New,
) -> Result<(), Problem> {
    let mut goes = task.clone();
    (goes.works, goes.project) = (new.works, new.project.clone());
    if new.works == WorksIn::Alone {
        e.git.desk_anew(&task.id)?;
    }
    let top = loose::sit(e, &goes)?;
    let key = project.map_or_else(|| task.id.clone(), |p| p.id);
    let desk = Desk {
        key,
        top: top.clone(),
    };
    // A successful move removes the old copy, so it cannot keep any files left behind.
    let all = same || task.works == WorksIn::Copy;
    let (came, left) = e.git.desk_put(&desk, &task.id, puts, all, false)?;
    if all && !left.is_empty() {
        let text = "Its work can't go to your folder yet, because these files changed there too:";
        return Err(because(text, &left));
    }
    (new.top, new.start, new.brought) = (top, HERE.into(), came);
    new.stayed.extend(left);
    Ok(())
}

fn to_copy(
    e: &Engine,
    task: &Task,
    project: &Project,
    mut puts: Vec<Put>,
    same: bool,
    new: &mut New,
) -> Result<(), Problem> {
    if task.works == WorksIn::Copy {
        return Err(problem(
            "This task has a copy of another project. Put it in the folder first.",
            None,
        ));
    }
    // From before, when it had a copy too.
    e.git.drop_copy(&task.id)?;
    let copy = e.git.copy(project, &task.id)?;
    let again = |p: &Put| Put {
        path: p.path.clone(),
        before: p.before.clone(),
        after: p.after.clone(),
        program: p.program,
    };
    if !same {
        let left = e
            .git
            .give(&task.id, puts.iter().map(again).collect(), true)?;
        puts.retain(|p| !left.iter().any(|l| l.path == p.path));
        new.stayed.extend(left);
    }
    new.brought = puts.iter().map(|p| p.path.clone()).collect();
    let left = e.git.give(&task.id, puts, false)?;
    if !left.is_empty() {
        let text = "Its work can't move to a copy, because a copy begins from your last commit, and these files are different there:";
        return Err(because(text, &left));
    }
    (new.top, new.start, new.notes) = (copy.folder, copy.start, copy.notes);
    Ok(())
}

/// The task is saved in its new place. What went along goes from the old one. What doesn't work leaves something twice, and
/// never nothing.
fn leave(
    e: &Engine,
    id: &Id,
    old: &Ground,
    now: &Ground,
    was: WorksIn,
    same: bool,
    brought: &[String],
) {
    match old {
        Ground::Copy => drop(e.git.drop_copy(id)),
        Ground::Desk(desk) => {
            let mut back = brought.to_vec();
            if same {
                // What it moved away never left the folder of the user for this task.
                back.extend(e.git.desk_away(desk, id).unwrap_or_default());
            }
            if !back.is_empty() {
                // Only these. What stayed behind, such as `.env`, isn't in the new place.
                let _ = e.git.desk_undo(desk, id, None, Some(&back), false);
            }
            if *now == Ground::Copy {
                let _ = e.git.stand(id);
            }
            if was == WorksIn::Alone {
                loose::tidy(&desk.top);
            }
        }
    }
}
