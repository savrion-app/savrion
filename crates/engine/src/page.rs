//! The page in the browser tab, for the agent of a task. The window has that page, so every use goes there and its answer
//! comes back here. Only the task whose agent asked can be meant: the agent never says which page. The same tool reads the
//! terminals of the user in that task, and those are here.

use crate::engine::{Engine, blocking};
use crate::files;
use crate::hub::{Window, lock};
use protocol::*;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::mpsc::UnboundedSender;
use tokio::sync::oneshot;
use tokio::time::timeout;

/// Longer than the window itself waits for a page.
const PATIENCE: Duration = Duration::from_secs(60);
const CLOSED: &str = "Savrion's window is closed. An action already sent may have happened. Do not retry it automatically. Go on without the page and mention this at the end.";
const SILENT: &str =
    "The page didn't answer in time. It can show a question that only the user can answer.";

struct Pending {
    window: Arc<Window>,
    to: oneshot::Sender<PageSaid>,
}

#[derive(Default)]
pub struct Pages(Mutex<HashMap<Id, Pending>>);

impl Pages {
    /// What the window says about one use.
    pub fn done(&self, window: &Arc<Window>, id: &Id, said: PageSaid) {
        let mut pages = lock(&self.0);
        if pages
            .get(id)
            .is_some_and(|p| Arc::ptr_eq(&p.window, window))
            && let Some(p) = pages.remove(id)
        {
            let _ = p.to.send(said);
        }
    }

    /// Another window may already be connected. It did not receive these requests.
    pub fn closed(&self, window: &Arc<Window>) {
        lock(&self.0).retain(|_, p| !Arc::ptr_eq(&p.window, window));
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
    if what == (PageDo::Terminal {}) {
        tokio::spawn(async move {
            let read = blocking(move || crate::terms::Terms::read(&e, &task)).await;
            let said = match read {
                Ok(text) => PageSaid {
                    ok: true,
                    text,
                    ..no("The end of what it shows:")
                },
                Err(p) => no(&p.text),
            };
            let said = Box::new(said);
            let _ = to.send(agents::In::Page { id, said });
        });
        return;
    }
    let (tx, rx) = oneshot::channel();
    tokio::spawn(async move {
        let push = Push::Page {
            id: id.clone(),
            task: task.clone(),
            project,
            what,
        };
        // Register before a quick reply or disconnect can take the request away.
        let sent = {
            let mut pages = lock(&e.pages.0);
            if let Some(window) = e.hub.one_window(&push) {
                pages.insert(id.clone(), Pending { window, to: tx });
                true
            } else {
                false
            }
        };
        let said = match sent {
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
