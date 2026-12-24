//! Looks by itself if finished work still fits: every task against the project, and two tasks against each other. So the
//! user hears about a clash before a merge goes wrong. It only reads. Solving begins with a click.

use crate::branches::seen_by;
use crate::engine::{Engine, blocking_light, nobody};
use crate::hub::{busy, lock};
use crate::task::solve;
use crate::{problem, time};
use protocol::*;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::Notify;
use tokio::time::{sleep, timeout};

/// A commit of the user doesn't tell us anything, so this looks now and then.
const EVERY: Duration = Duration::from_secs(30);
/// Often more than one task is done at the same moment.
const SETTLE: Duration = Duration::from_millis(700);

pub struct Clashes {
    file: PathBuf,
    list: Mutex<Vec<TaskClash>>,
    poked: Notify,
    seen: Mutex<Seen>,
    /// For `stands.rs`, which looks in the same round.
    stands: Mutex<crate::stands::Seen>,
}

/// What was looked at last, so that nothing is looked at twice.
#[derive(Default)]
struct Seen {
    /// Per task, or two of them: how they were, with the newest commit of the project.
    before: HashMap<String, String>,
    /// The files that a task changed, and how the task was then.
    files: HashMap<Id, (String, HashSet<String>)>,
}

/// A task with work of its own that isn't merged yet.
struct Work {
    task: Task,
    start: String,
    /// Other work gives another text.
    now: String,
}

impl Clashes {
    /// A file that can't be read starts empty: the next look finds them again.
    pub fn open(data: &Path) -> Self {
        let file = data.join("clashes.json");
        let list = std::fs::read(&file).ok();
        let list = list.and_then(|b| serde_json::from_slice(&b).ok());
        Self {
            file,
            list: Mutex::new(list.unwrap_or_default()),
            poked: Notify::new(),
            seen: Mutex::default(),
            stands: Mutex::default(),
        }
    }

    pub fn show(&self, e: &Engine) {
        let clashes = lock(&self.list).clone();
        e.hub.change(Change::Clashes { clashes });
    }

    /// Something changed in a task or in a project.
    pub fn poke(&self) {
        self.poked.notify_one();
    }

    /// `git.look`: a window came to the front, or opened this task.
    pub fn look_at(&self, task: Option<Id>) {
        if let Some(task) = task {
            crate::stands::asked(&self.stands, task);
        }
        self.poke();
    }

    /// Changes the list, and tells the windows if it's another one.
    fn change(&self, e: &Engine, change: impl FnOnce(&mut Vec<TaskClash>)) {
        let mut list = lock(&self.list);
        let before = list.clone();
        change(&mut list);
        if *list == before {
            return;
        }
        if let Ok(bytes) = serde_json::to_vec(&*list) {
            let _ = computer::save(&self.file, &bytes);
        }
        let clashes = list.clone();
        drop(list);
        e.hub.change(Change::Clashes { clashes });
    }

    /// `clash.answer`
    pub fn answer(
        &self,
        e: &Arc<Engine>,
        id: &Id,
        first: Option<Id>,
        text: Option<String>,
    ) -> Result<Reply, Problem> {
        let gone = || problem("These two fit together again.", None);
        let found = lock(&self.list).iter().find(|c| c.id == *id).cloned();
        let clash = found.ok_or_else(gone)?;
        if first.as_ref().is_some_and(|f| !clash.tasks.contains(f)) {
            return Err(problem("This task isn't one of both.", None));
        }
        let text = text.filter(|t| !t.trim().is_empty());
        if let (None, Some(text)) = (&first, &text) {
            // Both are told, and each goes on in its own copy.
            for task in &clash.tasks {
                let send = Call::TaskSend {
                    task: task.clone(),
                    text: text.clone(),
                    files: vec![],
                    when: When::AfterStep,
                    until: None,
                    limit: None,
                    send: None,
                };
                e.call(send, nobody());
            }
        }
        self.change(e, |list| {
            if let Some(c) = list.iter_mut().find(|c| c.id == *id) {
                (c.first, c.words) = (first, text);
            }
        });
        self.poke();
        Ok(Reply::Done)
    }

    fn look(&self, e: &Arc<Engine>) {
        for project in e.hub.projects() {
            self.follow(e, &project.id);
            let mut tasks = e.hub.tasks_of(&project.id);
            // Each branch that tasks began at is looked at by itself: what goes into another one can't clash.
            let mut from: Vec<Option<String>> = tasks.iter().map(|t| t.from.clone()).collect();
            from.push(None);
            from.sort();
            from.dedup();
            for from in from {
                let these;
                (these, tasks) = tasks.into_iter().partition(|t| t.from == from);
                self.look_at_branch(e, &seen_by(project.clone(), from.as_ref()), &these);
            }
        }
        // What was about a task that is merged or gone.
        self.change(e, |list| {
            list.retain(|c| {
                c.tasks.iter().all(|id| {
                    let Some(t) = e.hub.task(id).filter(|t| t.deleted.is_none()) else {
                        return false;
                    };
                    // The second waits for its turn.
                    let first = c.first.as_ref() == Some(id) && merged(e, id);
                    let over = t.state == TaskState::Merged;
                    // In the 10 seconds before a merge, and while both are put together, the answer stays.
                    let still = c.first.is_some() || t.state == TaskState::Merging;
                    first || !over && (still || open(e, &t).is_some())
                })
            })
        });
        // And what was looked at for them, or that would grow with every task for as long as the engine runs.
        let live = |id: &str| {
            e.hub.task(id).is_some_and(|t| {
                t.deleted.is_none() && t.put.archived.is_none() && t.state != TaskState::Merged
            })
        };
        let mut seen = lock(&self.seen);
        seen.before.retain(|key, _| key.split(' ').all(live));
        seen.files.retain(|id, _| live(id));
    }

    /// `tasks`: those that go into `project.base`.
    fn look_at_branch(&self, e: &Arc<Engine>, project: &Project, tasks: &[Task]) {
        let all = works(e, tasks);
        let shown = crate::stands::tasks(e, &self.stands, tasks);
        let wants = !all.is_empty() || crate::stands::wants_tip(e, &shown);
        let newest = wants.then(|| e.git.newest_commit(project));
        // Cheap, so first: the branch in the folder, and how far each copy is behind.
        let tip = newest.as_ref().and_then(|n| n.as_deref().ok());
        crate::stands::look(e, &self.stands, project, tasks, &shown, tip);
        let Some(newest) = newest.filter(|_| !all.is_empty()) else {
            return;
        };
        // The folder can be away for a moment, such as on a USB stick.
        let Ok(newest) = newest else { return };
        for w in &all {
            self.with_project(e, project, w, &newest);
        }
        for (i, a) in all.iter().enumerate() {
            for b in &all[i + 1..] {
                self.two(e, project, a, b, &newest);
            }
        }
    }

    /// The user said which one goes first. Once that one is merged, the other is put on top of it.
    fn follow(&self, e: &Arc<Engine>, project: &Id) {
        let answered: Vec<TaskClash> = lock(&self.list)
            .iter()
            .filter(|c| c.project == *project && c.first.as_ref().is_some_and(|f| merged(e, f)))
            .cloned()
            .collect();
        for c in answered {
            let other = c.tasks.iter().find(|t| c.first.as_ref() != Some(t));
            let Some(task) = other.and_then(|t| e.hub.task(t)) else {
                continue;
            };
            if busy(task.state) || task.state == TaskState::Merging {
                continue;
            }
            self.change(e, |list| list.retain(|l| l.id != c.id));
            if task.state == TaskState::Ready {
                let call = Call::TaskSolve {
                    task: task.id,
                    text: c.words,
                };
                e.call(call, nobody());
            }
        }
    }

    /// True: it was looked at like this before.
    fn same(&self, key: &str, now: String) -> bool {
        let mut seen = lock(&self.seen);
        seen.before.insert(key.into(), now.clone()).as_ref() == Some(&now)
    }

    fn with_project(&self, e: &Arc<Engine>, project: &Project, w: &Work, newest: &str) {
        let on = w.task.github.as_ref();
        // A pull request merges on GitHub, and that says by itself if it fits.
        let there = on.is_some_and(|g| g.pull.is_some() && !g.merged);
        if w.task.state != TaskState::Ready || there {
            return;
        }
        if self.same(&w.task.id, format!("{} {newest}", w.now)) {
            return;
        }
        match e.git.clashes(project, &w.task.id, &w.start) {
            Ok((files, commits)) => {
                let found = (!files.is_empty()).then(|| Solve {
                    files,
                    commits,
                    ..solve::first(String::new())
                });
                let task = w.task.id.clone();
                e.call(Call::TaskClashes { task, found }, nobody());
            }
            Err(_) => drop(lock(&self.seen).before.remove(&w.task.id)),
        }
    }

    fn two(&self, e: &Arc<Engine>, project: &Project, a: &Work, b: &Work, newest: &str) {
        // One that is ready goes before one that still works, and then the oldest.
        let place = |w: &Work| (w.task.state != TaskState::Ready, w.task.created.clone());
        let (a, b) = if place(a) <= place(b) { (a, b) } else { (b, a) };
        let mut ids = [a.task.id.clone(), b.task.id.clone()];
        ids.sort();
        let key = ids.join(" ");
        if self.same(&key, format!("{} {} {newest}", a.now, b.now)) {
            return;
        }
        let files = match self.apart(e, a, b) {
            Ok(true) => Ok(vec![]),
            Ok(false) => {
                e.git
                    .clash_of_two(project, (&a.task.id, &a.start), (&b.task.id, &b.start))
            }
            Err(p) => Err(p),
        };
        let Ok(files) = files else {
            return drop(lock(&self.seen).before.remove(&key));
        };
        // One of them was merged during this look, so this compared old with new. An answer of the user has to stay.
        let changed = |w: &Work| {
            e.hub
                .task(&w.task.id)
                .is_none_or(|t| t.state != w.task.state)
        };
        if changed(a) || changed(b) {
            return drop(lock(&self.seen).before.remove(&key));
        }
        self.change(e, |list| {
            let this = |c: &TaskClash| ids.iter().all(|id| c.tasks.contains(id));
            let at = list.iter().position(this);
            match (at, files.is_empty()) {
                (Some(i), true) => drop(list.remove(i)),
                (Some(i), false) => {
                    list[i].files = files;
                    if list[i].first.is_none() {
                        list[i].tasks = vec![a.task.id.clone(), b.task.id.clone()];
                    }
                }
                (None, true) => {}
                (None, false) => list.push(TaskClash {
                    id: time::new_id(),
                    project: project.id.clone(),
                    tasks: vec![a.task.id.clone(), b.task.id.clone()],
                    files,
                    since: time::now(),
                    first: None,
                    words: None,
                }),
            }
        });
    }

    /// If both changed other files. Nearly always they did, and this costs next to nothing.
    fn apart(&self, e: &Engine, a: &Work, b: &Work) -> Result<bool, Problem> {
        for w in [a, b] {
            let old = lock(&self.seen)
                .files
                .get(&w.task.id)
                .map(|(now, _)| now.clone());
            if old.as_ref() != Some(&w.now) {
                let files = e.git.touched(&w.task.id, &w.start)?;
                let new = (w.now.clone(), files.into_iter().collect());
                lock(&self.seen).files.insert(w.task.id.clone(), new);
            }
        }
        let seen = lock(&self.seen);
        let (Some((_, a)), Some((_, b))) = (seen.files.get(&a.task.id), seen.files.get(&b.task.id))
        else {
            return Ok(false);
        };
        // A file of one can be a folder of the other.
        let inside = |x: &str, y: &str| x.strip_prefix(y).is_some_and(|r| r.starts_with('/'));
        Ok(!a
            .iter()
            .any(|x| b.iter().any(|y| x == y || inside(x, y) || inside(y, x))))
    }
}

fn works(e: &Engine, tasks: &[Task]) -> Vec<Work> {
    tasks.iter().filter_map(|t| open(e, t)).collect()
}

/// Some: it has work in a copy of its own that isn't in the project yet.
fn open(e: &Engine, t: &Task) -> Option<Work> {
    use SolveStage::*;
    let extra = lock(&e.extras).get(&t.id).cloned()?;
    let solving = t
        .solve
        .as_ref()
        .is_some_and(|s| matches!(s.stage, Fitting | Working | Left));
    let over = matches!(t.state, TaskState::Merged | TaskState::Merging) || extra.merged;
    let none = t.works != WorksIn::Copy || t.deleted.is_some() || t.lines.files == 0;
    if none || over || solving || extra.start.is_empty() {
        return None;
    }
    let now = format!("{} {} {:?} {:?}", extra.start, t.seq, t.lines, t.state);
    Some(Work {
        task: t.clone(),
        start: extra.start,
        now,
    })
}

/// Into the user's own folder. What is merged on GitHub isn't there yet.
fn merged(e: &Engine, id: &Id) -> bool {
    let there = |t: Task| t.github.is_some_and(|g| g.merged);
    e.hub
        .task(id)
        .is_some_and(|t| t.state == TaskState::Merged && !there(t))
}

pub async fn run(e: Arc<Engine>) {
    loop {
        let _ = timeout(EVERY, e.clashes.poked.notified()).await;
        sleep(SETTLE).await;
        // Nobody looks, so nobody has to know yet.
        if !e.hub.watched() {
            continue;
        }
        let looker = e.clone();
        // Only looks, and saves its list whole: the engine can end before it's done.
        let _ = blocking_light(move || {
            looker.clashes.look(&looker);
            Ok(())
        })
        .await;
    }
}

/// `project.pull`: what is new on GitHub comes into the branch that is open in the user's folder.
pub fn bring(e: &Engine, id: &Id) -> Result<Reply, Problem> {
    let gone = || problem("This project is gone.", None);
    let project = e.hub.project(id).ok_or_else(gone)?;
    let there = |t: &Task| t.works == WorksIn::Folder && t.deleted.is_none() && busy(t.state);
    if let Some(t) = e.hub.tasks_of(id).into_iter().find(there) {
        let text = format!(
            "\"{}\" works in this folder now. Wait until it's done, or stop it.",
            t.title
        );
        return Err(Problem {
            kind: ProblemKind::FolderBusy,
            text,
            detail: None,
        });
    }
    let b = e.git.bring(&project, &e.pulls.net())?;
    e.clashes.poke();
    Ok(Reply::Pulled {
        commits: b.commits,
        files: b.files,
        from: b.from,
    })
}
