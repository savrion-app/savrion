//! The page in the browser tab, for the agent of a task. The window has that page, so every use goes there and its answer
//! comes back here. Only the task whose agent asked can be meant: the agent never says which page.

use crate::engine::Engine;
use crate::files;
use crate::hub::lock;
use protocol::*;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::mpsc::UnboundedSender;
use tokio::sync::oneshot;
use tokio::time::timeout;

/// Longer than the window itself waits for a page.
const PATIENCE: Duration = Duration::from_secs(60);
const CLOSED: &str = "Savrion's window is closed, so there is no page now. Go on without it, and name it at the end.";
const SILENT: &str =
    "The page didn't answer in time. It can show a question that only the user can answer.";

#[derive(Default)]
pub struct Pages(Mutex<HashMap<Id, oneshot::Sender<PageSaid>>>);

impl Pages {
    /// What the window says about one use.
    pub fn done(&self, id: &Id, said: PageSaid) {
        if let Some(to) = lock(&self.0).remove(id) {
            let _ = to.send(said);
        }
    }

    /// No window is there to answer anymore.
    pub fn closed(&self) {
        lock(&self.0).clear();
    }
}

fn no(why: &str) -> PageSaid {
    PageSaid {
        ok: false,
        line: why.into(),
        text: String::new(),
        url: String::new(),
        picture: None,
    }
}

/// `file`: where the chat looks for the picture.
pub fn ask(
    e: &Arc<Engine>,
    task: &Task,
    id: Id,
    file: Option<String>,
    what: PageDo,
    to: UnboundedSender<agents::In>,
) {
    let (e, task, project) = (e.clone(), task.id.clone(), task.project.clone());
    let (tx, rx) = oneshot::channel();
    lock(&e.pages.0).insert(id.clone(), tx);
    tokio::spawn(async move {
        let push = Push::Page {
            id: id.clone(),
            task: task.clone(),
            project,
            what,
        };
        let said = match e.hub.one_window(&push) {
            false => no(CLOSED),
            true => match timeout(PATIENCE, rx).await {
                Ok(Ok(said)) => said,
                Ok(Err(_)) => no(CLOSED),
                Err(_) => no(SILENT),
            },
        };
        lock(&e.pages.0).remove(&id);
        if let (Some(file), Some(picture)) = (file, &said.picture) {
            let (picture, data) = (picture.clone(), e.data.clone());
            let _ = tokio::task::spawn_blocking(move || {
                files::keep_page(&data, &task, &file, &picture)
            })
            .await;
        }
        let _ = to.send(agents::In::Page {
            id,
            said: Box::new(said),
        });
    });
}
