//! The connection of the page with the engine. Messages go through as they are.

use crate::news::{News, Outside};
use crate::{frame, hidden, place};
use protocol::{Call, Change, Id, Outcome, Problem, ProblemKind, Push, Request};
use std::collections::{HashMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};
use tauri::ipc::{Channel, InvokeResponseBody};
use tauri_plugin_dialog::DialogExt;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::sync::oneshot;
use tokio::time::sleep;

#[cfg(windows)]
type Pipe = tokio::net::windows::named_pipe::NamedPipeClient;
#[cfg(unix)]
type Pipe = tokio::net::UnixStream;

/// The page counts its calls from 1. Ours, from the tray and from notifications, count from here.
const OURS: u64 = 1 << 50;
/// PageDone has no caller waiting for its acknowledgement, including in detached chats.
const PAGE_ACK: u64 = u64::MAX;

pub struct Link {
    to_engine: UnboundedSender<String>,
    from_page: Arc<tokio::sync::Mutex<UnboundedReceiver<String>>>,
    running: Mutex<Option<tauri::async_runtime::JoinHandle<()>>>,
    own: Arc<Own>,
    /// The connection that was begun while WebView2 was still starting.
    early: Mutex<Option<tauri::async_runtime::JoinHandle<Pipe>>>,
    /// The windows with one chat, by their name. Each has a connection of its own. The main one does the rest: starting
    /// the engine, notifications, and where the tasks work.
    others: Mutex<HashMap<String, Other>>,
}

struct Other {
    to_engine: UnboundedSender<String>,
    _running: Stops,
}

/// Ends with what holds it.
struct Stops(tauri::async_runtime::JoinHandle<()>);
impl Drop for Stops {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// What the window itself does with the engine.
#[derive(Default)]
struct Own {
    next: AtomicU64,
    waiting: Mutex<HashMap<u64, oneshot::Sender<Outcome>>>,
    news: Mutex<News>,
    told: Mutex<Vec<(Id, String)>>,
    outside: OnceLock<Arc<dyn Outside>>,
    /// The folder of every project, so that Explorer opens only there.
    projects: Mutex<HashMap<Id, String>>,
    /// Where a task works in a folder of the user. A task that isn't here has its own copy.
    places: Mutex<Folders>,
}

impl Link {
    pub fn new() -> Self {
        let (to_engine, from_page) = unbounded_channel();
        Self {
            to_engine,
            from_page: Arc::new(from_page.into()),
            running: Mutex::default(),
            own: Arc::default(),
            early: Mutex::default(),
            others: Mutex::default(),
        }
    }

    /// Starts the engine, or finds it, at the same time as the page loads. That can take seconds when it wasn't running.
    pub fn begin(&self, app: &tauri::AppHandle) {
        let app = app.clone();
        *lock(&self.early) = Some(tauri::async_runtime::spawn(
            async move { connect(&app).await },
        ));
    }

    pub fn outside(&self, outside: Arc<dyn Outside>) {
        let _ = self.own.outside.set(outside);
    }

    /// This window is gone, and its connection with it.
    pub fn leave(&self, window: &str) {
        lock(&self.others).remove(window);
    }

    /// Another window came or went.
    pub fn windows(&self) {
        if let Some(o) = self.own.outside.get() {
            o.windows();
        }
    }

    /// None: there is no engine now, or it went away before it answered.
    pub fn ask(&self, call: Call) -> impl Future<Output = Option<Outcome>> + use<> {
        let id = OURS + self.own.next.fetch_add(1, Ordering::SeqCst);
        let (tx, rx) = oneshot::channel();
        lock(&self.own.waiting).insert(id, tx);
        let sent = serde_json::to_string(&Request { id, call })
            .ok()
            .map(|m| self.to_engine.send(m));
        async move {
            match sent {
                Some(Ok(())) => rx.await.ok(),
                _ => None,
            }
        }
    }
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Own {
    /// True: it was for us and not for the page.
    fn hear(&self, json: &str) -> bool {
        if let Some(id) = reply_id(json).filter(|id| *id >= OURS) {
            if let (Some(to), Ok(Push::Reply { result, .. })) =
                (lock(&self.waiting).remove(&id), serde_json::from_str(json))
            {
                let _ = to.send(result);
            }
            return true;
        }
        if json.starts_with(r#"{"t":"snapshot""#) || json.contains(r#"{"is":"project"#) {
            self.projects(json);
        }
        // Only these can change what needs the user. The rest, such as text that is being written, is passed on unread.
        let push = task_push(json);
        if let Some(push) = &push {
            lock(&self.places).learn(push);
        }
        let Some(outside) = self.outside.get() else {
            return false;
        };
        if let Some(push) = push {
            let mut news = lock(&self.news);
            for notice in news.hear(&push) {
                match notice {
                    crate::news::Notice::Over { task } => outside.take_back(&task),
                    notice => outside.tell(&notice),
                }
            }
            let now = news.waiting();
            let mut told = lock(&self.told);
            if *told != now {
                outside.waiting(&now);
                *told = now;
            }
        }
        false
    }
}

fn task_push(json: &str) -> Option<Push> {
    if json.starts_with(r#"{"t":"snapshot""#) || json.contains(r#"{"is":"task"#) {
        serde_json::from_str(json).ok()
    } else {
        None
    }
}

#[derive(Default)]
pub struct Folders(HashMap<Id, String>);

impl Folders {
    fn learn(&mut self, push: &Push) {
        let learn = |known: &mut HashMap<Id, String>, t: &protocol::Task| match &t.folder {
            Some(folder) => drop(known.insert(t.id.clone(), folder.clone())),
            None => drop(known.remove(&t.id)),
        };
        match push {
            Push::Snapshot { snapshot } => {
                self.0.clear();
                snapshot.tasks.iter().for_each(|t| learn(&mut self.0, t));
            }
            Push::Changes { changes } => {
                for c in changes {
                    match c {
                        Change::Task { task } => learn(&mut self.0, task),
                        Change::TaskGone { id } => drop(self.0.remove(id)),
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }

    pub fn task_folder(&self, data: &Path, id: &str) -> Option<PathBuf> {
        if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric()) {
            return None;
        }
        let folder = self.0.get(id).map(PathBuf::from);
        Some(folder.unwrap_or_else(|| data.join("copies").join(id)))
    }
}

impl Own {
    fn projects(&self, json: &str) {
        let mut known = lock(&self.projects);
        match serde_json::from_str::<Push>(json) {
            Ok(Push::Snapshot { snapshot }) => {
                *known = snapshot
                    .projects
                    .into_iter()
                    .map(|p| (p.id, p.folder))
                    .collect();
            }
            Ok(Push::Changes { changes }) => {
                for c in changes {
                    match c {
                        Change::Project { project } => {
                            drop(known.insert(project.id, project.folder))
                        }
                        Change::ProjectGone { id } => drop(known.remove(&id)),
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
}

impl Link {
    /// The folder of a project, as the engine knows it.
    pub fn project_folder(&self, id: &str) -> Option<String> {
        lock(&self.own.projects).get(id).cloned()
    }

    /// The folder a task works in, as the engine knows it: one of the user, or its own copy. None: that is no task.
    pub fn task_folder(&self, data: &Path, id: &str) -> Option<PathBuf> {
        lock(&self.own.places).task_folder(data, id)
    }
}

/// From now on this page gets everything. Again after the page was loaded again.
#[tauri::command]
pub fn attach(
    ch: Channel<InvokeResponseBody>,
    window: tauri::WebviewWindow,
    link: tauri::State<'_, Link>,
    app: tauri::AppHandle,
) {
    // A page that begins again doesn't know of a browser tab that still stands above it.
    crate::browser::out(&app, window.label());
    if window.label() != "main" {
        return other(window.label(), ch, &link, app);
    }
    if window.is_visible().unwrap_or(false) {
        crate::chats::begin(&app);
    }
    let mut running = link.running.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(old) = running.take() {
        old.abort();
        // Its connection is gone, and with it the answers to our own calls.
        lock(&link.own.waiting).clear();
    }
    let from_page = link.from_page.clone();
    let own = link.own.clone();
    let mut early = lock(&link.early).take();
    *running = Some(tauri::async_runtime::spawn(async move {
        let mut from_page = from_page.lock().await;
        loop {
            let pipe = match early.take() {
                Some(begun) => match begun.await {
                    Ok(pipe) => pipe,
                    Err(_) => connect(&app).await,
                },
                None => connect(&app).await,
            };
            talk(&app, pipe, &ch, &mut from_page, Some(&own)).await;
            // Nobody will answer these anymore.
            lock(&own.waiting).clear();
        }
    }));
}

fn other(window: &str, ch: Channel<InvokeResponseBody>, link: &Link, app: tauri::AppHandle) {
    let (to_engine, mut from_page) = unbounded_channel();
    let running = Stops(tauri::async_runtime::spawn(async move {
        loop {
            // The main window starts the engine, and says what is wrong.
            match open(&place::data()).await {
                Ok(Ok(pipe)) => talk(&app, pipe, &ch, &mut from_page, None).await,
                _ => sleep(Duration::from_millis(100)).await,
            }
        }
    }));
    let one = Other {
        to_engine,
        _running: running,
    };
    lock(&link.others).insert(window.into(), one);
}

#[tauri::command]
pub fn send(m: String, window: tauri::WebviewWindow, link: tauri::State<'_, Link>) {
    if window.label() == "main" {
        let _ = link.to_engine.send(m);
    } else if let Some(o) = lock(&link.others).get(window.label()) {
        let _ = o.to_engine.send(m);
    }
}

/// A separate return path for this pipe. Unlike UI calls, a late answer must
/// disappear when the pipe closes, even if the same window connects again.
#[derive(Clone)]
pub struct PageReplies(UnboundedSender<Vec<u8>>);

fn page_replies() -> (PageReplies, UnboundedReceiver<Vec<u8>>) {
    let (tx, rx) = unbounded_channel();
    (PageReplies(tx), rx)
}

impl PageReplies {
    pub fn is_closed(&self) -> bool {
        self.0.is_closed()
    }

    pub fn send(&self, id: Id, said: protocol::PageSaid) {
        if self.is_closed() {
            return;
        }
        let reply = Request {
            id: PAGE_ACK,
            call: Call::PageDone { id, said },
        };
        if let Ok(frame) = serde_json::to_vec(&reply) {
            let _ = self.0.send(frame);
        }
    }
}

fn handled_here(own: Option<&Own>, json: &str) -> bool {
    reply_id(json) == Some(PAGE_ACK) || own.is_some_and(|own| own.hear(json))
}

/// Until the engine is gone. `own`: only for the main window.
async fn talk(
    app: &tauri::AppHandle,
    pipe: Pipe,
    page: &Channel<InvokeResponseBody>,
    from_page: &mut UnboundedReceiver<String>,
    own: Option<&Own>,
) {
    let (mut read, mut write) = tokio::io::split(pipe);
    let (replies, mut from_browser) = page_replies();
    // The engine sends the folder and then the page request on this pipe.
    // The main window may still be catching up, or reconnecting.
    let mut detached = own.is_none().then(Folders::default);
    let (tx, mut from_engine) = unbounded_channel();
    // Without this the engine would think that a window that closed is still there.
    let _reads = Stops(tauri::async_runtime::spawn(async move {
        while let Ok(json) = frame::read(&mut read).await {
            if tx.send(json).is_err() {
                return;
            }
        }
    }));
    let mut waiting = HashSet::new();
    loop {
        tokio::select! {
            got = from_engine.recv() => {
                let Some(Ok(json)) = got.map(String::from_utf8) else { break };
                if let Some(folders) = &mut detached && let Some(push) = task_push(&json) {
                    folders.learn(&push);
                }
                if crate::browser::agent::hear(app, &json, &replies, detached.as_ref())
                    || handled_here(own, &json) {
                    continue;
                }
                if let Some(id) = reply_id(&json) {
                    waiting.remove(&id);
                }
                let _ = page.send(InvokeResponseBody::Json(json));
            }
            Some(frame) = from_browser.recv() => {
                if frame::write(&mut write, &frame).await.is_err() {
                    break;
                }
            }
            Some(m) = from_page.recv() => {
                let id = serde_json::from_str(&m).ok().and_then(|m: serde_json::Value| m["id"].as_u64());
                waiting.extend(id.filter(|id| *id < OURS));
                if frame::write(&mut write, m.as_bytes()).await.is_err() {
                    break;
                }
            }
        }
    }
    from_browser.close();
    // Nobody will answer these anymore, and a button must not wait forever.
    for id in waiting {
        let text = "Savrion's engine was restarted before this was done. Try it again.";
        let problem = Problem {
            kind: ProblemKind::EngineRestarted,
            text: text.into(),
            detail: None,
        };
        let reply = serde_json::to_string(&Push::Reply {
            id,
            result: Outcome::Err(problem),
        });
        let _ = page.send(InvokeResponseBody::Json(reply.unwrap_or_default()));
    }
}

/// Without reading the whole message, which can be large.
fn reply_id(json: &str) -> Option<u64> {
    let rest = json.strip_prefix(r#"{"t":"reply","id":"#)?;
    rest[..rest.find(',')?].parse().ok()
}

/// Waits for the engine, and starts it if there is none.
async fn connect(app: &tauri::AppHandle) -> Pipe {
    let data = place::data();
    let began = Instant::now();
    let mut started: Option<Instant> = None;
    let mut told = false;
    // A newer Savrion kept the chats, and this one can't do anything with them.
    if let Some(text) =
        crate::format::newer(&data, crate::format::FORMAT, env!("CARGO_PKG_VERSION"))
    {
        if crate::seam(&text.replace('\n', " ")).is_none() {
            let done = app.clone();
            app.dialog()
                .message(text)
                .title("Savrion")
                .show(move |_| done.exit(0));
        }
        std::future::pending::<()>().await;
    }
    loop {
        let problem = match open(&data).await {
            Ok(Ok(pipe)) => return pipe,
            // An engine that still works with an older version goes away when its tasks are done.
            Ok(Err(p)) => Some(p.text),
            Err(_) if started.is_none_or(|s| s.elapsed() > Duration::from_secs(3)) => {
                started = Some(Instant::now());
                start(&data)
                    .err()
                    .map(|e| format!("Savrion's engine can't be started: {e}"))
            }
            Err(_) => None,
        };
        let slow = || {
            (began.elapsed() > Duration::from_secs(20))
                .then(|| "Savrion's engine doesn't answer.".to_owned())
        };
        if !told && let Some(text) = problem.or_else(slow) {
            told = true;
            let log = format!(
                "{text}\n\nDetails are in {}",
                data.join("engine.log").display()
            );
            if crate::seam(&text).is_none() {
                app.dialog().message(log).title("Savrion").show(|_| {});
            }
        }
        sleep(Duration::from_millis(if told { 500 } else { 5 })).await;
    }
}

/// The inner error is what the engine said.
async fn open(data: &Path) -> io::Result<Result<Pipe, Problem>> {
    let text = std::fs::read_to_string(place::address(data))?;
    let (name, secret) = text
        .trim()
        .split_once('\n')
        .ok_or(io::ErrorKind::InvalidData)?;
    #[cfg(windows)]
    let mut pipe = tokio::net::windows::named_pipe::ClientOptions::new().open(name)?;
    #[cfg(unix)]
    let mut pipe = tokio::net::UnixStream::connect(name).await?;
    // The page counts from 1.
    let call = protocol::Call::Hello {
        v: protocol::VERSION,
        secret: secret.trim().into(),
    };
    frame::write(
        &mut pipe,
        &serde_json::to_vec(&protocol::Request { id: 0, call })?,
    )
    .await?;
    match serde_json::from_slice(&frame::read(&mut pipe).await?)? {
        Push::Reply {
            result: Outcome::Err(p),
            ..
        } => Ok(Err(p)),
        _ => Ok(Ok(pipe)),
    }
}

fn start(data: &Path) -> io::Result<()> {
    let name = if cfg!(windows) {
        "savrion-engine.exe"
    } else {
        "savrion-engine"
    };
    let engine = std::env::current_exe()?.with_file_name(name);
    let command = || {
        let mut c = hidden::command(&engine);
        c.args(std::env::args().filter(|a| a == "--fake"))
            .current_dir(data);
        c.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        c
    };
    // The engine outlives the window. A terminal or editor that started the window may end all programs it started, so
    // the engine leaves that group. Not every group allows it.
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const BREAKAWAY: u32 = 0x0100_0000;
        if command()
            .creation_flags(hidden::NO_TERMINAL | BREAKAWAY)
            .spawn()
            .is_ok()
        {
            return Ok(());
        }
    }
    command().spawn().map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_detached_page_uses_the_folder_on_its_own_pipe() {
        let link = Link::new();
        let data = Path::new("test");
        let folder = data.join("chats made").join("Snake");
        let task = serde_json::from_value(serde_json::json!({
            "id": "t", "project": "", "chat": "c", "title": "Snake",
            "agent": protocol::AgentKind::Fake, "setting": protocol::Setting::AskMe,
            "state": protocol::TaskState::Working, "since": "", "created": "",
            "lines": protocol::Lines::default(), "queue": [], "seq": 1,
            "works": protocol::WorksIn::Alone, "folder": folder,
        }))
        .unwrap();
        let json = serde_json::to_string(&Push::Changes {
            changes: vec![Change::Task { task }],
        })
        .unwrap();
        // The detached pipe gets the update followed by a page request.
        // The main pipe hasn't received its update yet.
        assert!(!handled_here(None, &json));
        let mut detached = Folders::default();
        detached.learn(&task_push(&json).unwrap());
        assert_eq!(detached.task_folder(data, "t"), Some(folder));
        let copy = data.join("copies").join("t");
        assert_eq!(link.task_folder(data, "t"), Some(copy.clone()));
        assert_eq!(detached.task_folder(data, "../t"), None);
        detached.learn(&Push::Changes {
            changes: vec![Change::TaskGone { id: "t".into() }],
        });
        assert_eq!(detached.task_folder(data, "t"), Some(copy));
    }

    #[test]
    fn a_disconnected_page_stays_closed_after_reconnect() {
        let (original, mut pipe) = page_replies();
        let action = original.clone();
        assert!(!action.is_closed());
        pipe.close();
        let (new, _pipe) = page_replies();
        assert!(original.is_closed() && action.is_closed());
        assert!(!new.is_closed());
    }

    #[test]
    fn page_results_stay_with_their_original_pipe() {
        let (main, mut main_rx) = page_replies();
        let (detached, mut detached_rx) = page_replies();
        let said = || protocol::PageSaid {
            ok: true,
            line: "Opened.".into(),
            text: String::new(),
            url: String::new(),
            picture: None,
        };
        let late = detached.clone();
        detached.send("a".into(), said());
        let check = |frame: Vec<u8>, expected: &str| {
            let request: Request = serde_json::from_slice(&frame).unwrap();
            assert_eq!(request.id, PAGE_ACK);
            assert!(
                matches!(request.call, Call::PageDone { id, said } if id == expected && said.ok)
            );
        };
        check(detached_rx.try_recv().unwrap(), "a");
        assert!(main_rx.try_recv().is_err());
        drop(detached_rx);
        let (reopened, mut reopened_rx) = page_replies();
        late.send("late".into(), said());
        assert!(reopened_rx.try_recv().is_err());
        assert!(main_rx.try_recv().is_err());
        main.send("b".into(), said());
        reopened.send("c".into(), said());
        check(main_rx.try_recv().unwrap(), "b");
        check(reopened_rx.try_recv().unwrap(), "c");
    }

    fn reply(id: u64) -> String {
        serde_json::to_string(&Push::Reply {
            id,
            result: Outcome::Ok(protocol::Reply::Done),
        })
        .unwrap()
    }

    #[test]
    fn page_acknowledgements_stay_private_on_both_pipes() {
        let main = Own::default();
        for own in [None, Some(&main)] {
            assert!(handled_here(own, &reply(PAGE_ACK)));
            assert!(!handled_here(own, &reply(42)));
        }
        let (tx, mut rx) = oneshot::channel();
        lock(&main.waiting).insert(OURS, tx);
        assert!(handled_here(Some(&main), &reply(OURS)));
        assert!(matches!(
            rx.try_recv(),
            Ok(Outcome::Ok(protocol::Reply::Done))
        ));
    }

    #[test]
    fn replies_are_recognised() {
        assert_eq!(reply_id(&reply(0)), Some(0));
        assert_eq!(reply_id(&reply(1234)), Some(1234));
        assert_eq!(reply_id(r#"{"t":"changes","changes":[]}"#), None);
    }
}
