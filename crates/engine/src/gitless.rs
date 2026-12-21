//! Savrion without Git. Everything starts, and a chat without a project works: only Undo and the list of changed files need
//! Git there. A project needs it. The window says what is missing, and we look again by ourselves until it's there.

use crate::engine::{Engine, blocking_light};
use git::Desk;
use protocol::*;
use std::sync::Arc;
use std::time::Duration;

/// `snapshot` of a message that went out while there was no Git. Nothing can go back to it.
pub const NONE: &str = "none";

/// What a chat without a project does when Git isn't there: `other`, and no error. The folder of such a chat has the
/// number of the chat.
pub fn or_without<T>(
    desk: &Desk,
    task: &Id,
    done: Result<T, Problem>,
    other: T,
) -> Result<T, Problem> {
    match done {
        Err(p) if p.kind == ProblemKind::GitMissing && desk.key == *task => Ok(other),
        done => done,
    }
}

/// Looks if Git is there, and tells the windows when that is different.
pub fn look(e: &Engine) {
    let problem = e.git.ready().err();
    if e.hub.git() != problem {
        e.hub.change(Change::Git { problem });
    }
}

/// Until Git is there. Somebody who installs it doesn't have to tell us.
pub async fn run(e: Arc<Engine>) {
    loop {
        let engine = e.clone();
        // Only looks: the engine can end before it's done.
        let _ = blocking_light(move || {
            look(&engine);
            Ok(())
        })
        .await;
        if e.hub.git().is_none() {
            return;
        }
        tokio::time::sleep(Duration::from_secs(10)).await;
    }
}
