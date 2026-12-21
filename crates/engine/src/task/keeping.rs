//! Before a command can change any file of the user, every file has a copy. Without one, what the command writes over would
//! be gone for good. This has no time limit. Commands that only read never come here.
//!
//! Most of the work is done before anybody waits: it begins as soon as a message goes out, next to the agent.

use super::*;
use crate::ground::Ground;
use git::Desk;
use protocol::{Keeping, LeftAlone};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// A wait shorter than this isn't worth a word.
const SHOW: Duration = Duration::from_secs(1);
/// Files in one event, and names in what the agent hears.
const FILES: usize = 200;
const NAMES: usize = 20;

#[derive(Default)]
pub struct Keeps {
    waits: std::sync::Mutex<Waits>,
    /// There's something else to show.
    pub changed: Notify,
    /// Goes up when the agent stops. What waited for that agent then never runs.
    run: AtomicU64,
    /// It goes on next to the agent.
    ahead: AtomicBool,
    /// How far anyone was who looked last.
    far: std::sync::Mutex<Keeping>,
}

#[derive(Default)]
struct Waits {
    /// The commands that wait long enough to show it.
    shown: Vec<(Id, Keeping)>,
    /// Files without a copy that this task heard of.
    told: HashSet<String>,
}

/// What became of it, for one command.
pub struct Kept {
    /// In the chat, just before the step.
    pub say: Option<Body>,
    /// What the agent hears instead of a yes.
    pub no: Option<String>,
}

impl Keeps {
    pub fn run(&self) -> u64 {
        self.run.load(Ordering::SeqCst)
    }

    pub fn stop(&self) {
        self.run.fetch_add(1, Ordering::SeqCst);
        lock(&self.waits).shown.clear();
        self.changed.notify_one();
    }

    /// The one that has the most left to do.
    pub fn now(&self) -> Option<Keeping> {
        let waits = lock(&self.waits);
        let all = waits.shown.iter().map(|w| w.1);
        all.max_by_key(|k| k.of.saturating_sub(k.done))
    }

    fn show(&self, step: &Id, run: u64, now: Keeping) {
        let mut waits = lock(&self.waits);
        if self.run() != run {
            return;
        }
        match waits.shown.iter_mut().find(|w| w.0 == *step) {
            Some(w) => w.1 = now,
            None => waits.shown.push((step.clone(), now)),
        }
        self.changed.notify_one();
    }

    fn over(&self, step: &Id) {
        let mut waits = lock(&self.waits);
        let before = waits.shown.len();
        waits.shown.retain(|w| w.0 != *step);
        if waits.shown.len() != before {
            self.changed.notify_one();
        }
    }

    /// Waits until every file that can have a copy has one. An error when nothing could be kept, or when the agent stopped.
    pub(super) async fn wait(
        self: &Arc<Self>,
        e: &Arc<Engine>,
        desk: &Desk,
        step: &Id,
        run: u64,
    ) -> Result<Vec<LeftAlone>, Problem> {
        let (keeps, at, engine) = (self.clone(), desk.clone(), e.clone());
        let (id, begun) = (step.clone(), Instant::now());
        let mut work = tokio::spawn(blocking(move || {
            engine.git.desk_ready(&at, &mut |done, of| {
                *lock(&keeps.far) = Keeping { done, of };
                if begun.elapsed() >= SHOW && done < of {
                    keeps.show(&id, run, Keeping { done, of });
                }
                keeps.run() == run
            })
        }));
        let broke =
            |e: tokio::task::JoinError| problem("Something in Savrion broke.", Some(e.to_string()));
        let done = match tokio::time::timeout(SHOW, &mut work).await {
            Ok(done) => done,
            Err(_) => {
                let far = *lock(&self.far);
                self.show(step, run, far);
                work.await
            }
        };
        self.over(step);
        done.unwrap_or_else(|e| Err(broke(e)))
    }

    /// Everything that has to be safe before this command runs. `alone`: nobody looks at it, so the agent has to know which
    /// files it can't change without losing them. In the other settings the user said yes to this command.
    pub async fn before(
        self: &Arc<Self>,
        (e, desk, task): (&Arc<Engine>, &Desk, &Id),
        step: &Id,
        run: u64,
        alone: bool,
    ) -> Kept {
        let done = self.wait(e, desk, step, run).await;
        let without = match crate::gitless::or_without(desk, task, done, vec![]) {
            Ok(without) => without,
            Err(p) => return nothing(step, &p),
        };
        let new: Vec<LeftAlone> = {
            let told = &mut lock(&self.waits).told;
            let new = without.into_iter();
            new.filter(|f| told.insert(f.path.clone())).collect()
        };
        if new.is_empty() {
            return Kept {
                say: None,
                no: None,
            };
        }
        let no = alone.then(|| without_a_copy(&new));
        let say = Body::StepUnkept {
            step: step.clone(),
            count: new.len() as u32,
            files: new.into_iter().take(FILES).collect(),
            why: None,
            ran: !alone,
        };
        Kept { say: Some(say), no }
    }
}

/// Not one copy could be made. Then nothing of this agent may write: the last thing the user saved would be gone.
pub fn nothing(step: &Id, p: &Problem) -> Kept {
    let say = Body::StepUnkept {
        step: step.clone(),
        files: vec![],
        count: 0,
        why: Some(p.text.clone()),
        ran: false,
    };
    let no = format!(
        "Savrion didn't run this step. Before anything changes in this folder it keeps a copy of the user's files, and that \
         didn't work: {} Nothing was changed. Try it once more. If it stays like this, don't change files in another way: go \
         on with what only reads, and tell the user what is left and why.",
        p.text
    );
    Kept {
        say: Some(say),
        no: Some(no),
    }
}

fn without_a_copy(files: &[LeftAlone]) -> String {
    let mut names: Vec<String> = files
        .iter()
        .take(NAMES)
        .map(|f| format!("- {}: {}", agents::one_line(&f.path), f.why))
        .collect();
    if files.len() > NAMES {
        names.push(format!("- and {} more", files.len() - NAMES));
    }
    format!(
        "Savrion didn't run this command yet. Before a command it keeps a copy of every file in this folder, so that the user \
         can undo everything. These files have no copy, so what changes in them is gone for good:\n{}\nIf this command leaves \
         them alone, run it again as it is: it goes now, and you won't hear this again about these files. If it changes them, \
         let it write to new files instead, or copy them first. Don't wait for the user.",
        names.join("\n")
    )
}

impl Worker {
    /// Goes on with copies next to the agent, so the first command that writes has little to wait for.
    pub(super) fn keep_ahead(&self) {
        let Ground::Desk(desk) = self.ground() else {
            return;
        };
        if self.keeps.ahead.swap(true, Ordering::SeqCst) {
            return;
        }
        // The task can go meanwhile, and then this ends too.
        let (e, keeps) = (self.e.clone(), Arc::downgrade(&self.keeps));
        tokio::task::spawn_blocking(move || {
            // Whoever waits for it hears what is wrong.
            let _ = e.git.desk_ready(&desk, &mut |done, of| {
                let there = keeps.upgrade();
                there
                    .map(|k| *lock(&k.far) = Keeping { done, of })
                    .is_some()
            });
            if let Some(k) = keeps.upgrade() {
                k.ahead.store(false, Ordering::SeqCst);
            }
        });
    }

    pub(super) fn show_keeping(&mut self) {
        let now = self.keeps.now();
        if self.task.keeping != now {
            self.task.keeping = now;
            self.e.hub.update_task(self.task.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_agent_hears_which_files_and_what_to_do() {
        let one = |n: usize| LeftAlone {
            path: format!("film {n}.mov"),
            why: "It's larger than 100 MB, so Savrion keeps no copy of it.".into(),
        };
        let says = without_a_copy(&(1..=25).map(one).collect::<Vec<_>>());
        assert!(
            says.contains("- film 1.mov: It's larger") && says.contains("- and 5 more\n"),
            "{says}"
        );
        assert!(
            !says.contains("film 21") && says.contains("run it again as it is"),
            "{says}"
        );
        let kept = nothing(&"s".into(), &problem("The disk is full.", None));
        assert!(kept.no.unwrap().contains("The disk is full. Nothing"));
        assert!(matches!(
            kept.say,
            Some(Body::StepUnkept { ran: false, .. })
        ));
    }

    /// A chat without a folder of its own often edits files somewhere else. Those come back too.
    #[tokio::test(flavor = "multi_thread")]
    async fn an_edit_outside_the_folder_comes_back_with_undo() {
        let tmp = tempfile::tempdir().unwrap();
        let (data, copy, away) = (
            tmp.path().join("data"),
            tmp.path().join("chat"),
            tmp.path().join("away"),
        );
        for dir in [&data, &copy, &away] {
            std::fs::create_dir(dir).unwrap();
        }
        let full = away.join("letter.txt").to_string_lossy().into_owned();
        for named in ["../away/letter.txt", full.as_str()] {
            std::fs::write(&full, "Dear aunt,\n").unwrap();
            let (mut w, mut orders, _says) = super::super::tests::worker(&data);
            w.task.works = WorksIn::Alone;
            w.task.setting = Setting::OnItsOwn;
            w.extra.copy = copy.clone();
            let ground = w.ground();
            let (e, task) = (w.e.clone(), w.task.id.clone());
            let start = ground.snapshot(&e, &task).unwrap();
            let step = Step {
                id: format!("edit {named}"),
                kind: StepKind::Edit,
                title: "letter.txt".into(),
                why: None,
                file: Some(named.into()),
                diff: None,
                more: vec![],
            };
            let yes = In::Allow { ask: "a".into() };
            w.let_steps_go(yes.clone(), &[(step.clone(), Place::Outside)], None);
            assert_eq!(orders.recv().await, Some(yes));
            std::fs::write(&full, "Goodbye.\n").unwrap();
            w.step_ended(&step, true);
            // What ends a step runs next to it.
            let begun = Instant::now();
            let undo = loop {
                let (undo, _) = ground.undo(&e, &task, &start, None, false).unwrap();
                if !undo.back.is_empty() || begun.elapsed() > Duration::from_secs(20) {
                    break undo;
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            };
            let now = std::fs::read_to_string(&full).unwrap();
            assert_eq!(now, "Dear aunt,\n", "{named}: {undo:?}");
            assert!(undo.back[0].ends_with("away/letter.txt"), "{undo:?}");
        }
    }

    /// Whatever comes first after Stop: the end of the turn, the word that something changed, or a late look of the thread
    /// that still waits. The line never stays.
    #[tokio::test(flavor = "multi_thread")]
    async fn after_stop_the_line_goes_in_every_order() {
        for order in ["the end first", "the word first", "a late look"] {
            let tmp = tempfile::tempdir().unwrap();
            let (mut w, _orders, _says) = super::super::tests::worker(tmp.path());
            let (keeps, e) = (w.keeps.clone(), w.e.clone());
            let id = w.task.id.clone();
            let task = w.task.clone();
            e.hub.change(Change::Task { task });
            let shown = || e.hub.task(&id).unwrap().keeping;
            let (step, run) = ("s".to_string(), keeps.run());
            keeps.show(&step, run, Keeping { done: 1, of: 9 });
            keeps.changed.notified().await;
            w.show_keeping();
            assert!(shown().is_some());
            keeps.show(&step, run, Keeping { done: 2, of: 9 });
            w.tell(In::Stop);
            if order == "a late look" {
                keeps.show(&step, run, Keeping { done: 3, of: 9 });
            }
            if order == "the word first" {
                keeps.changed.notified().await;
                w.show_keeping();
                assert!(shown().is_none(), "{order}");
            }
            w.state(TaskState::Stopped, None);
            assert!(shown().is_none(), "{order}");
            keeps.over(&step);
            w.show_keeping();
            assert!(shown().is_none(), "{order}");
        }
    }

    #[test]
    fn it_shows_the_command_that_waits_longest() {
        let k = Keeps::default();
        assert!(k.now().is_none());
        k.show(&"a".into(), 0, Keeping { done: 5, of: 10 });
        k.show(&"b".into(), 0, Keeping { done: 1, of: 10 });
        assert_eq!(k.now().unwrap().done, 1);
        k.over(&"b".into());
        assert_eq!(k.now().unwrap().done, 5);
        k.stop();
        // What the old agent asked for shows nothing anymore.
        k.show(&"a".into(), 0, Keeping { done: 6, of: 10 });
        assert!(k.now().is_none());
    }
}
