//! What Git has to say of a folder before an agent may start there: whether the user allows its own programs, and which
//! settings start one. Each question starts a Git, and that takes longer than all the rest of a start. So both are asked
//! as soon as the folder is known, while the message is saved. The start then waits for the answers, as it always did.

use crate::engine::{Engine, blocking_light};
use crate::hub::lock;
use protocol::Problem;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::task::JoinHandle;

/// An older answer isn't used: the folder can have changed since.
const FRESH: Duration = Duration::from_secs(2);

type Answer = JoinHandle<Result<bool, Problem>>;

#[derive(Default)]
pub struct Early(Mutex<Vec<(PathBuf, Instant, Answer)>>);

/// Asks both now. `real`: a program of its own starts there, so not the test agent.
fn ask(e: &Arc<Engine>, top: &Path, real: bool) -> Answer {
    if real {
        agents::ask_early(top);
    }
    let (e, top) = (e.clone(), top.to_owned());
    tokio::spawn(blocking_light(move || Ok(e.git.programs_allowed(&top))))
}

impl Early {
    /// An agent starts in this folder in a moment, and nothing of that task runs there yet.
    pub fn ask(&self, e: &Arc<Engine>, top: &Path, real: bool) {
        if tokio::runtime::Handle::try_current().is_err() {
            return;
        }
        let one = (top.to_owned(), Instant::now(), ask(e, top, real));
        let mut all = lock(&self.0);
        all.retain(|a| a.1.elapsed() < FRESH);
        all.push(one);
    }

    /// Whether the user allows the programs of this folder: asked before, or now. One start uses an answer. When it can't
    /// be told, they stay off.
    pub fn allowed(
        &self,
        e: &Arc<Engine>,
        top: &Path,
        real: bool,
    ) -> impl Future<Output = bool> + Send + use<> {
        let early = {
            let mut all = lock(&self.0);
            all.retain(|a| a.1.elapsed() < FRESH);
            let i = all.iter().position(|a| a.0 == top);
            i.map(|i| all.swap_remove(i).2)
        };
        let answer = early.unwrap_or_else(|| ask(e, top, real));
        async move { matches!(answer.await, Ok(Ok(true))) }
    }

    /// The user just decided about a folder, so what was asked before that counts no more.
    pub fn forget(&self) {
        lock(&self.0).clear();
    }
}
