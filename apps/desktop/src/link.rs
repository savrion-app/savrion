//! The connection of the page with the engine. Messages go through as they are.

use crate::news::{News, Outside};
use crate::{frame, hidden, old_engine, place};
use protocol::{Call, Change, Id, Outcome, Problem, ProblemKind, Push, Request};
use std::collections::{HashMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};
use tauri::Emitter;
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
        // Read once: the first list of a long history is megabytes.
        let projects = json.starts_with(r#"{"t":"snapshot""#) || json.contains(r#"{"is":"project"#);
        let tasks = about_tasks(json);
        let push: Option<Push> = (projects || tasks)
            .then(|| serde_json::from_str(json).ok())
            .flatten();
        if projects && let Some(push) = &push {
            self.projects(push);
        }
        // Only these can change what needs the user. The rest, such as text that is being written, is passed on unread.
        let push = push.filter(|_| tasks);
        if let Some(push) = &push {
            lock(&self.places).learn(push);
        }
        let Some(outside) = self.outside.get() else {
            return false;
        };
        if let Some(push) = push {
            let mut news = lock(&self.news);
            for (notice, first) in news.announcements(&push) {
                match notice {
                    crate::news::Notice::Over { task } => outside.take_back(&task),
                    notice => outside.tell(&notice, first),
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

fn about_tasks(json: &str) -> bool {
    json.starts_with(r#"{"t":"snapshot""#)
        || json.contains(r#"{"is":"task"#)
        || json.contains(r#"{"is":"auto"#)
        || json.contains(r#""type":"turn.done""#)
}

fn task_push(json: &str) -> Option<Push> {
    about_tasks(json)
        .then(|| serde_json::from_str(json).ok())
        .flatten()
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
    fn projects(&self, push: &Push) {
        let mut known = lock(&self.projects);
        match push {
            Push::Snapshot { snapshot } => {
                *known = snapshot
                    .projects
                    .iter()
                    .map(|p| (p.id.clone(), p.folder.clone()))
                    .collect();
            }
            Push::Changes { changes } => {
                for c in changes {
                    match c {
                        Change::Project { project } => {
                            drop(known.insert(project.id.clone(), project.folder.clone()))
                        }
                        Change::ProjectGone { id } => drop(known.remove(id)),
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
            let data = place::data();
            tokio::select! {
                () = talk(&app, pipe, &ch, &mut from_page, Some(&own)) => {}
                () = old_engine::later(&data) => {}
            }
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

fn still_requested(own: Option<&Own>, id: Option<u64>) -> bool {
    let Some(id) = id.filter(|id| *id >= OURS && *id != PAGE_ACK) else {
        return true;
    };
    let Some(own) = own else { return false };
    let mut waiting = lock(&own.waiting);
    if waiting.get(&id).is_some_and(|tx| !tx.is_closed()) {
        return true;
    }
    waiting.remove(&id);
    false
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
                // The page needs the first list most, and it's never a reply. What this window learns from it can wait.
                if own.is_some() && json.starts_with(r#"{"t":"snapshot""#) {
                    let _ = page.send(InvokeResponseBody::Json(json.clone()));
                    handled_here(own, &json);
                    continue;
                }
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
                // A timed-out quit must not stop a replacement engine after reconnecting.
                if !still_requested(own, id) {
                    continue;
                }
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
pub(crate) fn reply_id(json: &str) -> Option<u64> {
    let rest = json.strip_prefix(r#"{"t":"reply","id":"#)?;
    rest[..rest.find(',')?].parse().ok()
}

/// Waits for the engine, and starts it if there is none.
async fn connect(app: &tauri::AppHandle) -> Pipe {
    let data = place::data();
    // Since when nothing answers and no backup runs: after a long backup the engine still needs a moment before it
    // listens, and that isn't 20 s of silence.
    let mut quiet = Instant::now();
    let mut started: Option<Instant> = None;
    let mut first_start: Option<std::time::SystemTime> = None;
    let (mut told, mut asked) = (false, false);
    let mut backup = Backup::default();
    // A newer Savrion kept the chats, and this one can't do anything with them.
    if let Some(text) =
        crate::format::newer(&data, crate::format::FORMAT, env!("CARGO_PKG_VERSION"))
    {
        if crate::seam(&text.replace('\n', " ")).is_none() {
            let done = app.clone();
            if crate::format::is_damaged(&text) {
                // The way out is a file in there: show where.
                use tauri_plugin_dialog::MessageDialogButtons;
                use tauri_plugin_opener::OpenerExt;
                let buttons =
                    MessageDialogButtons::OkCancelCustom("Open data folder".into(), "Close".into());
                let folder = data.clone();
                app.dialog()
                    .message(text)
                    .title("Savrion")
                    .buttons(buttons)
                    .show(move |open| {
                        if open {
                            let _ = done
                                .opener()
                                .open_path(folder.to_string_lossy(), None::<&str>);
                        }
                        done.exit(0)
                    });
            } else {
                app.dialog()
                    .message(text)
                    .title("Savrion")
                    .show(move |_| done.exit(0));
            }
        }
        std::future::pending::<()>().await;
    }
    loop {
        crate::shell::wait_for_quit_decision().await;
        let problem = match open(&data).await {
            Ok(Ok(pipe)) => {
                // After an update it can be the one of the version before.
                if !std::mem::replace(&mut asked, true) && old_engine::made_room(&data).await {
                    (quiet, started) = (Instant::now(), None);
                    continue;
                }
                // The page leaves the backup screen when the list comes.
                if let Some(how) = backup.next(false, || None) {
                    let _ = app.emit_to("main", "backing-up", how);
                }
                return pipe;
            }
            // An engine that speaks another way goes away when its tasks are done.
            Ok(Err(text)) => Some(text),
            // One that is ending still has the data, and a new one would give up at once.
            Err(_)
                if started.is_none_or(|s| s.elapsed() > Duration::from_secs(3))
                    && !old_engine::lives(&data) =>
            {
                started = Some(Instant::now());
                first_start.get_or_insert_with(std::time::SystemTime::now);
                start(&data)
                    .err()
                    .map(|e| format!("Savrion's engine can't be started: {e}"))
            }
            Err(_) => None,
        };
        // The engine stops before it changes the data format when it can't back up the data first.
        let waits = first_start.and_then(|since| crate::format::waits(&data, since));
        let busy = crate::format::backing_up(&data);
        quiet = still_quiet(quiet, busy, Instant::now());
        if let Some(how) = backup.next(busy, || crate::format::backup_progress(&data)) {
            let _ = app.emit_to("main", "backing-up", how);
        }
        if let Some((text, last)) = say(problem, waits, busy, quiet.elapsed(), told) {
            told = true;
            let log = format!(
                "{text}\n\nDetails are in {}",
                data.join("engine.log").display()
            );
            if crate::seam(&text).is_none() {
                let done = app.clone();
                app.dialog().message(log).title("Savrion").show(move |_| {
                    if last {
                        done.exit(0)
                    }
                });
            }
            if last {
                // Each start would copy the data again. Opening Savrion again tries once more.
                std::future::pending::<()>().await;
            }
        }
        sleep(Duration::from_millis(if told { 500 } else { 5 })).await;
    }
}

/// What the page shows while the engine backs up the data before it changes how it is saved: that it does, and how far
/// it is. With many chats that takes minutes, and without it the window would look as if it hangs.
#[derive(Default)]
struct Backup {
    shown: Option<Instant>,
}

#[derive(serde::Serialize, Clone, Copy, Debug, PartialEq)]
struct BackingUp {
    /// False: it ended, and what comes next is the app or a message about the backup.
    on: bool,
    /// How far it is: (done, of). None while it counts the files.
    done: Option<(u64, u64)>,
}

impl Backup {
    /// What to tell the page now, if anything: while the backup runs twice a second, because the page may come later,
    /// and once when it ends.
    fn next(
        &mut self,
        busy: bool,
        progress: impl FnOnce() -> Option<(u64, u64)>,
    ) -> Option<BackingUp> {
        if !busy {
            return self.shown.take().map(|_| BackingUp {
                on: false,
                done: None,
            });
        }
        if self
            .shown
            .is_some_and(|t| t.elapsed() < Duration::from_millis(500))
        {
            return None;
        }
        self.shown = Some(Instant::now());
        Some(BackingUp {
            on: true,
            done: progress(),
        })
    }
}

/// The moment from which the silence counts: a running backup starts it again.
fn still_quiet(quiet: Instant, busy: bool, now: Instant) -> Instant {
    if busy { now } else { quiet }
}

/// What the window says while no engine answers, once: a problem, or that the engine is slow. Not while the engine
/// still backs up the data. Why a backup failed is said also after that, and is the last word (true): then nothing
/// starts the engine again until Savrion is opened again.
fn say(
    problem: Option<String>,
    waits: Option<String>,
    busy: bool,
    waited: Duration,
    told: bool,
) -> Option<(String, bool)> {
    if let Some(text) = waits {
        return Some((text, true));
    }
    let slow = (!busy && waited > Duration::from_secs(20))
        .then(|| "Savrion's engine doesn't answer.".to_owned());
    (!told)
        .then(|| problem.or(slow))
        .flatten()
        .map(|text| (text, false))
}

/// Only an outer error prompts connect to start an engine.
pub(crate) async fn open(data: &Path) -> io::Result<Result<Pipe, String>> {
    let text = std::fs::read_to_string(place::address(data))?;
    let (name, secret) = text
        .trim()
        .split_once('\n')
        .ok_or(io::ErrorKind::InvalidData)?;
    let pipe = async {
        #[cfg(windows)]
        {
            tokio::net::windows::named_pipe::ClientOptions::new().open(name)
        }
        #[cfg(unix)]
        {
            place::local_socket(data, name)?;
            tokio::net::UnixStream::connect(name).await
        }
    };
    handshake(pipe, secret.trim(), Duration::from_secs(5)).await
}

async fn handshake<T: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin>(
    pipe: impl Future<Output = io::Result<T>>,
    secret: &str,
    wait: Duration,
) -> io::Result<Result<T, String>> {
    let attempt = async {
        let mut pipe = pipe.await?;
        // The page counts from 1.
        let call = protocol::Call::Hello {
            v: protocol::VERSION,
            secret: secret.into(),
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
            } => Ok(Err(p.text)),
            _ => Ok(Ok(pipe)),
        }
    };
    // A stalled connection is not evidence that the engine is missing.
    tokio::time::timeout(wait, attempt)
        .await
        .unwrap_or_else(|_| Ok(Err("Savrion's engine doesn't answer.".into())))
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
        // A relative override would otherwise resolve inside the data folder a second time.
        #[cfg(unix)]
        if std::env::var_os("SAVRION_DATA").is_some_and(|p| !p.is_empty()) {
            c.env("SAVRION_DATA", data);
        }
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
    // The same on Linux: a group of its own, so a terminal's Ctrl+C or hangup for the window's group passes it by.
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::process::CommandExt;
        if command().process_group(0).spawn().is_ok() {
            return Ok(());
        }
    }
    command().spawn().map(|_| ())
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_silence_counts_from_the_end_of_the_backup() {
        use super::{say, still_quiet};
        use std::time::{Duration, Instant};
        let began = Instant::now();
        let later = began + Duration::from_secs(30);
        // A backup that ran until 30 s: the silence counts from there, not from the start of the window.
        let quiet = still_quiet(began, true, later);
        assert_eq!(quiet, later);
        assert_eq!(
            still_quiet(quiet, false, later + Duration::from_secs(5)),
            later
        );
        let waited = (later + Duration::from_secs(5)) - quiet;
        assert_eq!(
            say(None, None, false, waited, false),
            None,
            "5 s after a 30 s backup isn't silence"
        );
        assert!(say(None, None, false, Duration::from_secs(21), false).is_some());
        assert_eq!(
            still_quiet(began, false, later),
            began,
            "without a backup it counts from the start"
        );
    }

    #[test]
    fn the_page_hears_how_far_the_backup_is_and_when_it_ends() {
        use super::{BackingUp, Backup};
        use std::time::{Duration, Instant};
        let mut b = Backup::default();
        assert_eq!(
            b.next(false, || unreachable!()),
            None,
            "no backup, nothing to say"
        );
        let on = |done| Some(BackingUp { on: true, done });
        assert_eq!(b.next(true, || None), on(None), "still counting the files");
        assert_eq!(
            b.next(true, || Some((1, 4))),
            None,
            "not more than twice a second"
        );
        b.shown = Some(Instant::now() - Duration::from_secs(1));
        assert_eq!(b.next(true, || Some((1, 4))), on(Some((1, 4))));
        let end = Some(BackingUp {
            on: false,
            done: None,
        });
        assert_eq!(b.next(false, || unreachable!()), end);
        assert_eq!(b.next(false, || unreachable!()), None, "the end once");
        assert_eq!(
            serde_json::to_value(BackingUp {
                on: true,
                done: Some((3, 8))
            })
            .unwrap(),
            serde_json::json!({ "on": true, "done": [3, 8] })
        );
    }

    #[test]
    fn a_backup_is_waited_for_and_its_failure_is_the_last_word() {
        use super::say;
        use std::time::Duration;
        let long = Duration::from_secs(60);
        // A long backup isn't an engine that doesn't answer.
        assert_eq!(say(None, None, true, long, false), None);
        assert!(
            say(None, None, false, long, false)
                .is_some_and(|(t, last)| t.contains("doesn't answer") && !last)
        );
        // Its failure comes through after that, and stops the starts.
        let why = Some("That backup didn't work.".to_owned());
        assert_eq!(
            say(None, why.clone(), false, long, true),
            Some(("That backup didn't work.".to_owned(), true))
        );
        assert_eq!(say(None, None, false, long, true), None);
    }

    use super::*;

    #[test]
    fn quit_timeout_cannot_stop_a_new_engine() {
        let link = Link::new();
        let pending = link.ask(Call::EngineStop {});
        let own = Some(link.own.as_ref());
        assert!(still_requested(own, Some(OURS)));
        drop(pending);
        assert!(!still_requested(own, Some(OURS)));
        assert!(lock(&link.own.waiting).is_empty());
        assert!(!still_requested(own, Some(OURS + 1)));
        assert!(still_requested(own, Some(1)));
        assert!(still_requested(None, Some(PAGE_ACK)));
    }

    #[tokio::test]
    async fn stalled_handshake_retries_without_starting_another_engine() {
        // One byte blocks the hello write. A larger pipe accepts it but gives no reply.
        for capacity in [1, 4096] {
            let (client, _silent) = tokio::io::duplex(capacity);
            let attempt = handshake(
                std::future::ready(Ok(client)),
                "test",
                Duration::from_millis(10),
            );
            let result = tokio::time::timeout(Duration::from_secs(2), attempt)
                .await
                .expect("a stalled engine left the window waiting")
                .expect("only a missing engine should trigger a start");
            assert!(matches!(result, Err(text) if text == "Savrion's engine doesn't answer."));
        }
    }

    #[tokio::test]
    async fn handshake_accepts_an_answer_but_distinguishes_a_missing_engine() {
        let (client, mut engine) = tokio::io::duplex(4096);
        let reply = Push::Reply {
            id: 0,
            result: Outcome::Ok(protocol::Reply::Done),
        };
        frame::write(&mut engine, &serde_json::to_vec(&reply).unwrap())
            .await
            .unwrap();
        let wait = Duration::from_secs(2);
        let connected = handshake(std::future::ready(Ok(client)), "test", wait).await;
        assert!(matches!(connected, Ok(Ok(_))));
        let missing = std::future::ready(Err::<Pipe, _>(io::ErrorKind::NotFound.into()));
        assert!(
            matches!(handshake(missing, "test", wait).await, Err(e) if e.kind() == io::ErrorKind::NotFound)
        );
    }

    #[test]
    fn automation_changes_reach_desktop_notifications_without_a_task() {
        let json = r#"{"t":"changes","changes":[{"is":"auto_gone","id":"a"}]}"#;
        assert!(matches!(task_push(json), Some(Push::Changes { .. })));
    }

    #[test]
    fn one_reading_of_the_first_list_learns_projects_and_task_folders() {
        use protocol::{Lines, Task, TaskState};
        let link = Link::new();
        let main = Some(link.own.as_ref());
        let task: Task = serde_json::from_value(serde_json::json!({
            "id": "T1", "project": "p", "chat": "c", "title": "t",
            "agent": protocol::AgentKind::Fake, "setting": protocol::Setting::AskMe,
            "state": TaskState::Answered, "since": "", "created": "",
            "lines": Lines::default(), "queue": [], "seq": 1, "folder": "C:/work",
        }))
        .unwrap();
        let project = serde_json::json!({"id": "p", "name": "P", "folder": "C:/p", "base": null, "tasks": 1, "used": ""});
        let snapshot = serde_json::to_string(&Push::Snapshot {
            snapshot: serde_json::from_value(serde_json::json!({
                "projects": [project], "agents": [], "tasks": [task]
            }))
            .unwrap(),
        })
        .unwrap();
        assert!(!handled_here(main, &snapshot));
        assert_eq!(link.project_folder("p").as_deref(), Some("C:/p"));
        let data = Path::new("C:/data");
        assert_eq!(link.task_folder(data, "T1"), Some(PathBuf::from("C:/work")));
        assert_eq!(
            link.task_folder(data, "T2"),
            Some(data.join("copies").join("T2"))
        );
        let gone = r#"{"t":"changes","changes":[{"is":"project_gone","id":"p"}]}"#;
        assert!(!handled_here(main, gone));
        assert_eq!(link.project_folder("p"), None);
    }

    #[test]
    fn only_the_main_pipe_announces_quick_answers_after_reconnect() {
        use crate::news::Notice;
        use protocol::{Body, Event, Lines, Task, TaskState};

        #[derive(Default)]
        struct Log(Mutex<Vec<(Id, bool)>>);
        impl Outside for Log {
            fn tell(&self, n: &Notice, first: bool) {
                let Notice::Done { task, .. } = n else {
                    panic!("unexpected notice {n:?}");
                };
                lock(&self.0).push((task.clone(), first));
            }
            fn take_back(&self, _: &Id) {}
            fn waiting(&self, _: &[(Id, String)]) {}
            fn still_here(&self) {}
        }
        let link = Link::new();
        let log = Arc::new(Log::default());
        link.outside(log.clone());
        let main = Some(link.own.as_ref());
        let task = |id: &str, seq: u64| -> Task {
            serde_json::from_value(serde_json::json!({
                "id": id, "project": "", "chat": id, "title": id,
                "agent": protocol::AgentKind::Fake, "setting": protocol::Setting::AskMe,
                "state": TaskState::Answered, "since": "", "created": "",
                "lines": Lines::default(), "queue": [], "seq": seq,
            }))
            .unwrap()
        };
        let snapshot = serde_json::to_string(&Push::Snapshot {
            snapshot: serde_json::from_value(serde_json::json!({
                "projects": [], "agents": [], "tasks": [task("a", 1), task("b", 1)]
            }))
            .unwrap(),
        })
        .unwrap();
        let answer = |id: &str| {
            let event = Event {
                v: 1,
                seq: 4,
                at: String::new(),
                task: id.into(),
                chat: id.into(),
                turn: 2,
                helper: None,
                body: Body::TurnDone {
                    ms: 10,
                    lines: Lines::default(),
                },
            };
            serde_json::to_string(&Push::Changes {
                changes: vec![Change::Event { event }, Change::Task { task: task(id, 4) }],
            })
            .unwrap()
        };
        // A pipe flush can separate the receipt and its task. Exercise the
        // real JSON filter as well as delivery to the main and detached windows.
        let (a, b) = (answer("a"), answer("b"));
        let Push::Changes { changes } = serde_json::from_str::<Push>(&a).unwrap() else {
            unreachable!()
        };
        let split = Link::new();
        let split_log = Arc::new(Log::default());
        split.outside(split_log.clone());
        let owner = Some(split.own.as_ref());
        for first in [true, false] {
            assert!(!handled_here(owner, &snapshot));
            for change in changes.clone() {
                let frame = serde_json::to_string(&Push::Changes {
                    changes: vec![change],
                })
                .unwrap();
                assert!(!handled_here(None, &frame));
                assert!(!handled_here(owner, &frame));
            }
            assert_eq!(
                std::mem::take(&mut *lock(&split_log.0)),
                vec![("a".to_owned(), first)]
            );
        }
        assert!(!handled_here(main, &snapshot));
        // A detached chat gets this receipt first. The main window alone tells Windows.
        assert!(!handled_here(None, &a));
        assert!(lock(&log.0).is_empty());
        assert!(!handled_here(main, &a));
        assert!(!handled_here(None, &a));
        assert!(!handled_here(main, &a));
        assert_eq!(*lock(&log.0), vec![("a".to_owned(), true)]);

        // A reconnect replays A. The exact same sequence on B is independently eligible.
        assert!(!handled_here(main, &snapshot));
        for json in [&a, &b] {
            assert!(!handled_here(None, json));
            assert!(!handled_here(main, json));
            assert!(!handled_here(None, json));
        }
        assert_eq!(
            *lock(&log.0),
            vec![
                ("a".to_owned(), true),
                ("a".to_owned(), false),
                ("b".to_owned(), true)
            ]
        );
    }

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
