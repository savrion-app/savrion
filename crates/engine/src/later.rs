//! Tasks that the user put away until a moment. Here they come back. `Put::later` says what each of them waits for.

use crate::engine::{Engine, blocking, nobody};
use crate::time;
use protocol::*;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::Notify;

/// One of them got another moment.
pub static CHANGED: Notify = Notify::const_new();

/// CI is done when we saw that twice. Where no CI ever starts, the task comes back after this many looks.
const ENOUGH: u32 = 10;

pub async fn run(e: Arc<Engine>) {
    let look = Duration::from_millis(if e.fake { 200 } else { 30_000 });
    // A check that another one starts can come a moment later, so one look isn't enough.
    let mut done: HashMap<Id, u32> = HashMap::new();
    loop {
        let now = time::now();
        let mut next = Duration::from_secs(3600);
        for t in e.hub.tasks_where(|t| t.put.later.is_some()) {
            let Some(l) = t
                .put
                .later
                .as_ref()
                .filter(|_| t.deleted.is_none() && t.put.archived.is_none())
            else {
                continue;
            };
            let mut back = false;
            if let Some(until) = &l.until {
                let ms = time::millis(until)
                    .unwrap_or(0)
                    .saturating_sub(time::millis(&now).unwrap_or(0));
                back = ms == 0;
                next = next.min(Duration::from_millis(ms + 5));
            }
            if l.ci && !back {
                next = next.min(look);
                let n = done.entry(t.id.clone()).or_default();
                *n = match ci(&e, &t).await {
                    Some(true) => *n + ENOUGH / 2,
                    None => *n + 1,
                    Some(false) => 0,
                };
                back = *n >= ENOUGH;
            }
            if back {
                done.remove(&t.id);
                e.call(
                    Call::TaskLater {
                        task: t.id,
                        later: None,
                    },
                    nobody(),
                );
            }
        }
        let _ = tokio::time::timeout(next, CHANGED.notified()).await;
    }
}

/// Whether its CI is done. None: there is none. Merged or closed counts as done: then nothing comes anymore.
async fn ci(e: &Arc<Engine>, t: &Task) -> Option<bool> {
    let Some(number) = t.github.as_ref().and_then(|g| g.pull) else {
        return Some(true);
    };
    let (engine, project) = (e.clone(), t.project.clone());
    let page = blocking(move || {
        engine
            .pulls
            .page(&engine, &project, number, GitHubAge::Looked)
    })
    .await;
    // Without an answer of GitHub nobody knows, and the next look asks again.
    let Ok(page) = page else { return Some(false) };
    let pull = page.pull;
    if !matches!(pull.state, PullState::Open | PullState::Draft) {
        return Some(true);
    }
    let goes = |c: &Ci| matches!(c.state, CiState::Running | CiState::Waiting);
    (!pull.ci.is_empty()).then(|| !pull.ci.iter().any(goes))
}
