//! Work with Git that doesn't end: a drive that doesn't answer, or another Git that holds the folder. After a while the
//! windows say what Savrion waits for, with Stop. Nothing is ended by itself: in a large project it can be right.

use crate::hub::lock;
use crate::{engine::Engine, problem, time};
use git::Work;
use protocol::*;
use std::sync::{Arc, Mutex};
use std::time::Duration;

static ALL: Mutex<Vec<(Id, Arc<Work>)>> = Mutex::new(vec![]);

struct Listed(Id);

impl Drop for Listed {
    fn drop(&mut self) {
        lock(&ALL).retain(|(id, _)| *id != self.0);
    }
}

/// Does this on this thread, and keeps what it waits for.
pub fn watched<T>(work: impl FnOnce() -> T) -> T {
    let (id, it) = (time::new_id(), Arc::new(Work::default()));
    lock(&ALL).push((id.clone(), it.clone()));
    let _listed = Listed(id);
    git::during(Some(it), work)
}

/// How long it may take before we say it. `SAVRION_SLOW` (milliseconds) is for tests.
fn slow() -> Duration {
    let said = std::env::var("SAVRION_SLOW")
        .ok()
        .and_then(|s| s.parse().ok());
    Duration::from_millis(said.unwrap_or(20_000))
}

fn now(most: Duration) -> Vec<Wait> {
    let all = lock(&ALL).clone();
    let wait = |(id, work): &(Id, Arc<Work>)| {
        let (text, since) = work.slow(most)?;
        Some(Wait {
            id: id.clone(),
            text,
            at: time::ago(since.elapsed().as_millis() as u64),
        })
    };
    all.iter().filter_map(wait).collect()
}

pub async fn run(e: Arc<Engine>) {
    let most = slow();
    let mut shown: Vec<Wait> = vec![];
    loop {
        tokio::time::sleep(
            (most / 4)
                .min(Duration::from_secs(1))
                .max(Duration::from_millis(20)),
        )
        .await;
        let new = now(most);
        // The time is counted back from now, so it's never quite the same.
        let same = |a: &Wait, b: &Wait| (&a.id, &a.text) == (&b.id, &b.text);
        if new.len() == shown.len() && new.iter().zip(&shown).all(|(a, b)| same(a, b)) {
            continue;
        }
        shown = new;
        e.hub.change(Change::Waits {
            waits: shown.clone(),
        });
    }
}

pub fn stop(id: &Id) -> Result<Reply, Problem> {
    let work = lock(&ALL)
        .iter()
        .find(|(i, _)| i == id)
        .map(|(_, w)| w.clone());
    let work = work.ok_or_else(|| problem("This has already ended.", None))?;
    work.stop();
    Ok(Reply::Done)
}
