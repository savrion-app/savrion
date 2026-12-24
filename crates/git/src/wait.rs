//! Work that doesn't end. Git can hang on a drive that doesn't answer, and a folder can be held by another Git that hangs
//! itself. Neither has a time limit: in a large project a minute can be right. But the engine can see what a piece of work
//! waits for, say so after a while, and end that.

use crate::others::{self, Tree};
use crate::{problem, sys};
use protocol::{Problem, ProblemKind};
use std::cell::RefCell;
use std::path::Path;
use std::process::Child;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

/// How long a Git that was asked to end may take for that.
pub(crate) const PATIENCE: Duration = Duration::from_secs(3);

/// One piece of work of the engine, and what it waits for at this moment.
#[derive(Default)]
pub struct Work(Mutex<(u64, Vec<One>)>);

struct One {
    number: u64,
    began: Instant,
    /// None: it waits for its turn.
    pid: Option<u32>,
    text: String,
    stopped: bool,
}

thread_local! {
    static NOW: RefCell<Option<Arc<Work>>> = const { RefCell::new(None) };
}

/// What `work` starts on this thread belongs to `to`.
pub fn during<T>(to: Option<Arc<Work>>, work: impl FnOnce() -> T) -> T {
    struct Back(Option<Arc<Work>>);
    impl Drop for Back {
        fn drop(&mut self) {
            NOW.with(|n| *n.borrow_mut() = self.0.take());
        }
    }
    let _back = Back(NOW.with(|n| n.replace(to)));
    work()
}

pub(crate) fn now() -> Option<Arc<Work>> {
    NOW.with(|n| n.borrow().clone())
}

impl Work {
    /// What it waits for, when that takes longer than `most`, and since when.
    pub fn slow(&self, most: Duration) -> Option<(String, Instant)> {
        let it = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        it.1.iter().find(|o| !o.stopped && o.began.elapsed() >= most).map(|o| (o.text.clone(), o.began))
    }

    /// Ends what it waits for now. The work gets an error there, and puts back what it has to: for that it may use Git
    /// again. Git gets a few seconds to end by itself, because then it leaves nothing behind.
    pub fn stop(&self) {
        // With the list in hand: whoever waits for a process lets go of it only after it's off the list, and until then
        // no other process gets its number.
        let list = || self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let mut asked = vec![];
        for one in &mut list().1 {
            one.stopped = true;
            let Some(pid) = one.pid else { continue };
            let tree = Tree::of(pid);
            if others::gently(pid) {
                asked.push((one.number, tree));
            } else {
                sys::end_tree(pid);
            }
        }
        let began = Instant::now();
        let waits = |asked: &[(u64, Tree)]| {
            asked.iter().any(|(n, tree)| tree.runs() || list().1.iter().any(|o| o.number == *n))
        };
        while began.elapsed() < PATIENCE && waits(&asked) {
            std::thread::sleep(Duration::from_millis(20));
        }
        for (number, tree) in &asked {
            if let Some(pid) = list().1.iter().find(|o| o.number == *number).and_then(|o| o.pid) {
                sys::end_tree(pid);
            }
            tree.end();
        }
    }
}

/// Something that goes on, until it's dropped.
pub(crate) struct Going(Option<(Arc<Work>, u64)>);

impl Going {
    /// On Unix a child keeps its process group number reserved only until wait
    /// collects it. Retire both ways to stop it under the same locks as Stop and
    /// the silence timer. Neither lock may be held while Git is still working.
    pub fn wait(&self, child: &mut Child, timer: Option<&Mutex<bool>>) -> std::io::Result<std::process::ExitStatus> {
        if cfg!(windows) || (self.0.is_none() && timer.is_none()) {
            let status = child.wait();
            if let Some(timer) = timer {
                *timer.lock().unwrap_or_else(PoisonError::into_inner) = true;
            }
            return status;
        }
        loop {
            {
                let mut tasks =
                    self.0.as_ref().map(|(work, n)| (work.0.lock().unwrap_or_else(PoisonError::into_inner), n));
                let mut over = timer.map(|m| m.lock().unwrap_or_else(PoisonError::into_inner));
                match child.try_wait() {
                    Ok(None) => {}
                    result => {
                        if let Some((list, n)) = &mut tasks
                            && let Some(one) = list.1.iter_mut().find(|o| o.number == **n)
                        {
                            one.pid = None;
                        }
                        if let Some(done) = &mut over {
                            **done = true;
                        }
                        return result.map(Option::unwrap);
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn new(pid: Option<u32>, text: impl FnOnce() -> String) -> Going {
        let Some(work) = now() else { return Going(None) };
        let mut it = work.0.lock().unwrap_or_else(PoisonError::into_inner);
        it.0 += 1;
        let number = it.0;
        it.1.push(One { number, began: Instant::now(), pid, text: text(), stopped: false });
        drop(it);
        Going(Some((work, number)))
    }

    /// An error when someone stopped it.
    pub fn check(&self) -> Result<(), Problem> {
        let Some((work, number)) = &self.0 else { return Ok(()) };
        let it = work.0.lock().unwrap_or_else(PoisonError::into_inner);
        match it.1.iter().any(|o| o.number == *number && o.stopped) {
            true => Err(problem(ProblemKind::Other, "You stopped this, because it took too long.", None)),
            false => Ok(()),
        }
    }

    /// The same, when it's over. From here on its process can't be ended anymore: the number can be of another.
    pub fn ended(self) -> Result<(), Problem> {
        self.check()
    }
}

impl Drop for Going {
    fn drop(&mut self) {
        if let Some((work, number)) = self.0.take() {
            work.0.lock().unwrap_or_else(PoisonError::into_inner).1.retain(|o| o.number != number);
        }
    }
}

/// `what`: the arguments of Git.
pub(crate) fn git(child: &Child, what: &str, folder: Option<&Path>) -> Going {
    Going::new(Some(child.id()), || {
        let does = what.split_whitespace().find(|w| !w.starts_with('-'));
        if matches!(does, Some("fetch" | "push" | "ls-remote" | "submodule" | "lfs")) {
            return "Git has been waiting for an answer from the internet for a while.".into();
        }
        // A folder of ours has only a number for a name.
        let name = folder.and_then(Path::file_name).map(|n| n.to_string_lossy().into_owned());
        match name.filter(|n| !n.ends_with(".git") && n.len() != 26) {
            Some(name) => format!("Git has been busy in “{name}” for a while. Maybe its drive doesn't answer."),
            None => "Git has been busy with a project for a while. Maybe its drive doesn't answer.".into(),
        }
    })
}

/// For changes that a Git reads behind the scenes.
pub(crate) fn reads() -> Going {
    Going::new(None, || "Git has been busy with a project for a while. Maybe its drive doesn't answer.".into())
}

pub(crate) fn turn() -> Going {
    Going::new(None, || "Waiting for other work in the same project, and that takes long.".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::run::Hold;

    #[test]
    fn a_wait_for_another_git_is_seen_and_ends_with_stop() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("project-a");
        let held = Hold::wait(&file).unwrap();
        let work = Arc::new(Work::default());
        let (w, f) = (work.clone(), file.clone());
        let waits = std::thread::spawn(move || during(Some(w), || Hold::wait(&f).map(drop)));
        let began = Instant::now();
        while work.slow(Duration::from_millis(100)).is_none() {
            assert!(began.elapsed() < Duration::from_secs(10));
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(work.slow(Duration::from_secs(60)).is_none());
        work.stop();
        assert!(waits.join().unwrap().unwrap_err().text.contains("stopped"));
        assert!(work.slow(Duration::ZERO).is_none());
        drop(held);
        // And the next one gets its turn.
        during(Some(work), || Hold::wait(&file)).map(drop).unwrap();
    }
}
