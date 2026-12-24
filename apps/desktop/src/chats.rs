//! Chats that have a window of their own. A chat is open in one place: here, or in the main window.
//!
//! Such a window shows the same interface as the main one (`index.html?chat=<task>`), in the same WebView2 environment, with a
//! connection to the engine of its own. It has no right that the main window lacks. `windows.json` keeps which ones there are and
//! where, so that they come back.

use crate::screen::{self, Kept, Screen};
use crate::{crash, link, place, shell, system};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use tauri::webview::{Color, NewWindowResponse};
use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder, WindowEvent,
};

/// The size of the first one.
const FIRST: (f64, f64) = (900.0, 780.0);
/// A slow save needs a decision, not an automatic discard.
const PATIENCE: Duration = Duration::from_secs(15);

/// What is kept for the next start.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Saved {
    task: String,
    kept: Option<Kept>,
    /// Stays above all other windows.
    #[serde(default)]
    top: bool,
    /// It was made narrow, and was this wide before.
    #[serde(default)]
    wide: Option<f64>,
}

struct One {
    label: String,
    saved: Saved,
    /// The detached window still owns the draft until its matching save succeeds.
    pending: Option<(u64, Then)>,
    /// The previous close was blocked. A second attempt can ask before discarding.
    blocked: bool,
    /// It's on its way out, and what comes after it.
    leaving: Option<Then>,
    crashes: crash::Crashes,
    /// The page was loaded again after a crash, and hasn't said so yet.
    back: bool,
}

/// What the main window does once this one is gone.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Then {
    Nothing,
    /// It shows the chat.
    Open,
    /// It shows the chat next to what is open there.
    Beside,
}

pub struct Chats {
    file: PathBuf,
    all: Mutex<Vec<One>>,
    next: AtomicU64,
    /// The windows of the last time are there, or being made.
    begun: AtomicBool,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum Do {
    List {},
    /// In a window of its own, or that window to the front. `mouse`: it was dragged out, so it comes where the pointer is.
    Open {
        task: String,
        #[serde(default)]
        mouse: bool,
    },
    /// Something for another window: the one of `task`, or else the main one. The page there knows what to do with `go`.
    Go {
        task: Option<String>,
        go: Value,
    },
    /// Away with this window, or with the one of `task`.
    Leave {
        task: Option<String>,
        then: Then,
    },
    /// Saving failed. Keep the window and its draft.
    Blocked {
        attempt: u64,
    },
    /// The page saved what wasn't sent, as it stands in its storage. Now the window can go.
    Done {
        attempt: u64,
        draft: HashMap<String, String>,
    },
    Top {
        on: bool,
    },
    Narrow {
        on: bool,
    },
    Title {
        text: String,
    },
}

impl Chats {
    pub fn new(data: &std::path::Path) -> Self {
        let file = data.join("windows.json");
        let saved: Vec<Saved> = fs::read(&file)
            .ok()
            .and_then(|json| serde_json::from_slice(&json).ok())
            .unwrap_or_default();
        let chats = Self {
            file,
            all: Mutex::default(),
            next: AtomicU64::new(1),
            begun: AtomicBool::new(false),
        };
        for s in saved {
            if is_task(&s.task) && chats.of(&s.task).is_none() {
                chats.add(s);
            }
        }
        chats
    }

    fn all(&self) -> MutexGuard<'_, Vec<One>> {
        self.all.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The name of a window is never used twice: the old one can still be closing.
    fn add(&self, saved: Saved) -> String {
        let label = format!("chat-{}", self.next.fetch_add(1, Ordering::SeqCst));
        self.all().push(One {
            label: label.clone(),
            saved,
            pending: None,
            blocked: false,
            leaving: None,
            crashes: crash::Crashes::default(),
            back: false,
        });
        label
    }

    fn with<T>(&self, label: &str, f: impl FnOnce(&mut One) -> T) -> Option<T> {
        self.all().iter_mut().find(|o| o.label == label).map(f)
    }

    /// The window of this chat, also while it's on its way out.
    fn of(&self, task: &str) -> Option<String> {
        let all = self.all();
        all.iter()
            .find(|o| o.saved.task == task)
            .map(|o| o.label.clone())
    }

    fn request(&self, label: &str, then: Then) -> Option<u64> {
        self.with(label, |o| {
            if o.pending.is_some() || o.leaving.is_some() {
                return None;
            }
            let attempt = self.next.fetch_add(1, Ordering::SeqCst);
            o.pending = Some((attempt, then));
            Some(attempt)
        })?
    }

    fn cancel(&self, label: &str, attempt: u64) -> bool {
        self.with(label, |o| {
            o.pending.take_if(|(id, _)| *id == attempt).is_some()
        }) == Some(true)
    }

    fn approve(&self, label: &str, attempt: u64) -> bool {
        self.with(label, |o| {
            if let Some((_, then)) = o.pending.take_if(|(id, _)| *id == attempt) {
                o.leaving = Some(then);
                return true;
            }
            false
        }) == Some(true)
    }

    fn labels(&self) -> Vec<String> {
        self.all().iter().map(|o| o.label.clone()).collect()
    }

    fn list(&self) -> Value {
        let one = |o: &One| json!({ "task": o.saved.task, "top": o.saved.top, "narrow": o.saved.wide.is_some() });
        let all = self.all();
        all.iter()
            .filter(|o| o.leaving.is_none())
            .map(one)
            .collect()
    }

    fn save(&self) {
        let all = self.all();
        let saved: Vec<&Saved> = all.iter().map(|o| &o.saved).collect();
        if let Ok(json) = serde_json::to_vec(&saved)
            && fs::read(&self.file).ok().as_ref() != Some(&json)
        {
            // Whole or not at all, also when the power goes.
            let _ = computer::save(&self.file, &json);
        }
    }

    pub fn any(&self) -> bool {
        self.all().iter().any(|o| o.leaving.is_none())
    }
}

/// Only letters and digits, so that it can stand in an address.
fn is_task(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.chars().all(|c| c.is_ascii_alphanumeric())
}

fn chats(app: &AppHandle) -> tauri::State<'_, Chats> {
    app.state::<Chats>()
}

/// The window in which this chat is, with its side panel: one of its own, or the main one.
pub fn label(app: &AppHandle, task: &str) -> String {
    let own = app.try_state::<Chats>().and_then(|c| c.of(task));
    own.unwrap_or_else(|| "main".into())
}

/// Every window has the list: which chats are somewhere else, and how those windows stand.
fn tell(app: &AppHandle) {
    let _ = app.emit("chats", chats(app).list());
    app.state::<link::Link>().windows();
}

/// The one command of the page for all this. It can only do something with its own window, or with those of chats.
#[tauri::command]
pub async fn windows(window: WebviewWindow, what: Do) -> Result<Value, String> {
    let (app, me) = (window.app_handle().clone(), window.label().to_owned());
    match what {
        Do::List {} => return Ok(chats(&app).list()),
        Do::Open { task, mouse } => {
            if !is_task(&task) {
                return Err("This task isn't there.".into());
            }
            open(&app, &window, task, mouse)?;
        }
        Do::Go { task, go } => {
            let to = task.map_or_else(|| "main".into(), |t| label(&app, &t));
            front(&app, &to);
            let _ = app.emit_to(to.as_str(), "savrion-go", go);
        }
        Do::Leave { task, then } => {
            let of = task.map_or(Some(me), |t| chats(&app).of(&t));
            leave(&app, &of.unwrap_or_default(), then);
        }
        Do::Blocked { attempt } => blocked(&app, &me, attempt, false),
        Do::Done { attempt, draft } => {
            if chats(&app).approve(&me, attempt) {
                finish(&app, &me, Some(draft));
            }
        }
        Do::Top { .. } if *crate::WAYLAND => {
            return Err("This desktop doesn’t let a window stay on top by itself. Try the menu of its title bar.".into());
        }
        Do::Top { on } if me != "main" => {
            window.set_always_on_top(on).map_err(|e| e.to_string())?;
            chats(&app).with(&me, |o| o.saved.top = on);
            chats(&app).save();
            tell(&app);
        }
        Do::Narrow { on } if me != "main" => {
            narrow(&app, &window, on).map_err(|e| e.to_string())?;
        }
        Do::Title { text } => {
            let text: String = text.chars().take(200).collect();
            let _ = window.set_title(&text);
            #[cfg(target_os = "macos")]
            crate::mac_window::again(&window);
        }
        _ => {}
    }
    Ok(Value::Null)
}

fn open(app: &AppHandle, from: &WebviewWindow, task: String, mouse: bool) -> Result<(), String> {
    if let Some(there) = chats(app).of(&task) {
        // It may just have been closed. Then it stays.
        chats(app).with(&there, |o| o.leaving = None);
        front(app, &there);
        tell(app);
        return Ok(());
    }
    let scale = from.scale_factor().unwrap_or(1.0);
    // As large as the last one, and a little further down, so that you see both.
    let last = chats(app).all().iter().rev().find_map(|o| o.saved.kept);
    let (width, height) = last.map_or(FIRST, |k| (k.width.max(640.0), k.height));
    // Wayland says that the mouse is at 0,0, and puts the window where it likes.
    let at = match app
        .cursor_position()
        .ok()
        .filter(|_| mouse && !*crate::WAYLAND)
    {
        // The title under the pointer, where you hold it.
        Some(p) => Some((
            p.x as i32 - (120.0 * scale) as i32,
            p.y as i32 - (20.0 * scale) as i32,
        )),
        None => {
            let step = (40.0 * scale) as i32;
            let near = last.map(|k| (k.x + step, k.y + step));
            near.or_else(|| {
                let (at, size) = (from.outer_position().ok()?, from.outer_size().ok()?);
                let free = size.width as i32 - (width * scale) as i32;
                Some((at.x + (free - step).max(step), at.y + step))
            })
        }
    };
    let kept = at.map(|(x, y)| Kept {
        x,
        y,
        width,
        height,
        maximised: false,
    });
    let label = chats(app).add(Saved {
        task,
        kept,
        top: false,
        wide: None,
    });
    if let Err(e) = build(app, &label, true) {
        chats(app).all().retain(|o| o.label != label);
        return Err(e.to_string());
    }
    chats(app).save();
    tell(app);
    Ok(())
}

fn build(app: &AppHandle, label: &str, focus: bool) -> tauri::Result<WebviewWindow> {
    let saved = chats(app)
        .with(label, |o| o.saved.clone())
        .ok_or(tauri::Error::WindowNotFound)?;
    let test = crate::test_place();
    let (one, other) = (app.clone(), app.clone());
    let (width, height) = screen::SMALLEST;
    let url = WebviewUrl::App(format!("index.html?chat={}", saved.task).into());
    let window = WebviewWindowBuilder::new(app, label, url)
        .title("Savrion")
        .decorations(false)
        .browser_accelerator_keys(false)
        .background_color(Color(0x13, 0x14, 0x16, 255))
        .min_inner_size(width, height)
        .visible(false)
        .focused(focus && test.is_none())
        .skip_taskbar(test.is_some())
        .always_on_top(saved.top)
        // The same folder as the main window: then they share the programs of WebView2.
        .data_directory(place::data().join("webview"));
    #[cfg(target_os = "macos")]
    let window =
        crate::mac_window::native(app.state::<crate::mac_profile::Profile>().apply(window));
    let window = window
        .on_navigation(move |url| {
            // The frame of a visual in an answer (ui/src/visual.ts). Mac and Linux ask here for a frame too.
            if url.as_str() == "about:srcdoc" {
                return true;
            }
            let ours = url.scheme() == "tauri"
                || url.host_str() == Some("tauri.localhost")
                || crate::see::is_frame(url);
            if !ours {
                crate::open_link(&one, url);
            }
            ours
        })
        .on_new_window(move |url, _| {
            crate::open_link(&other, &url);
            NewWindowResponse::Deny
        })
        .on_permission_request(|page, kind| crate::dictation::allow(&page, kind))
        .build()?;
    #[cfg(target_os = "linux")]
    crate::linux_drawing::ready(&window);
    crate::dictation::ready(&window);
    #[cfg(target_os = "macos")]
    crate::mac_window::begin(&window);
    let screens: Vec<Screen> = window
        .available_monitors()?
        .iter()
        .map(crate::to_screen)
        .collect();
    let main = window.primary_monitor()?.as_ref().map(crate::to_screen);
    if let Some(main) = main.or(screens.first().copied()) {
        let mut a = screen::open(saved.kept.as_ref(), main, &screens);
        let (x, y, w, h) = (a.x, a.y, a.width, a.height);
        let _ = crate::seam(&format!("window {} {x},{y} {w}x{h}", saved.task));
        if let Some(at) = test {
            (a.x, a.y) = at;
        }
        // First to the right screen, because that decides the scaling.
        let at = PhysicalPosition::new(a.x, a.y);
        window.set_position(at)?;
        window.set_size(PhysicalSize::new(a.width, a.height))?;
        window.set_position(at)?;
    }
    system::own_menu(&window);
    let w = window.clone();
    system::on_gone(&window, move |what| gone(&w, what));
    crate::icon::dress(&window);
    let w = window.clone();
    window.on_window_event(move |e| on_event(&w, e));
    if saved.kept.is_some_and(|k| k.maximised) && test.is_none() {
        window.maximize()?;
    }
    window.show()?;
    if focus && test.is_none() {
        let _ = window.set_focus();
    }
    Ok(window)
}

/// The windows of the last time, once the main one is on the screen.
pub fn begin(app: &AppHandle) {
    if chats(app).begun.swap(true, Ordering::SeqCst) {
        return;
    }
    let all = chats(app).labels();
    if all.is_empty() {
        return;
    }
    let app = app.clone();
    // A window can't be made in a call of another window.
    std::thread::spawn(move || {
        for label in all {
            if app.get_webview_window(&label).is_none() && build(&app, &label, false).is_err() {
                chats(&app).all().retain(|o| o.label != label);
            }
        }
        tell(&app);
    });
}

/// Brings it forward, the main window too.
pub fn front(app: &AppHandle, label: &str) {
    if label == "main" {
        return shell::show(app);
    }
    let Some(w) = app.get_webview_window(label) else {
        // Not made yet: Savrion began in the tray.
        return begin(app);
    };
    chats(app).with(label, |o| o.pending = None);
    let _ = w.show();
    let _ = w.unminimize();
    if crate::seam(&format!("front {label}")).is_none() {
        let _ = w.set_focus();
    }
    system::page_visible(&w, true);
}

/// All windows with a chat to the front.
pub fn all_front(app: &AppHandle) {
    for label in chats(app).labels() {
        front(app, &label);
    }
}

/// All of them away. The chats are in the sidebar of the main window.
pub fn all_back(app: &AppHandle) {
    shell::show(app);
    for label in chats(app).labels() {
        leave(app, &label, Then::Nothing);
    }
}

/// Keep ownership here until the detached page has handed over its message box.
fn leave(app: &AppHandle, label: &str, then: Then) {
    let Some(attempt) = chats(app).request(label, then) else {
        return;
    };
    let Some(w) = app.get_webview_window(label) else {
        // A saved window that was never created has no live draft to flush.
        if chats(app).approve(label, attempt) {
            finish(app, label, None);
        }
        return;
    };
    if w.hide().is_err() || app.emit_to(label, "savrion-close", attempt).is_err() {
        return blocked(app, label, attempt, false);
    }
    let (app, label) = (app.clone(), label.to_owned());
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(PATIENCE).await;
        blocked(&app, &label, attempt, true);
    });
}

/// A stale timeout, prompt or save reply must not affect a newer close request.
fn blocked(app: &AppHandle, label: &str, attempt: u64, timed_out: bool) {
    use tauri_plugin_dialog::{DialogExt, MessageDialogButtons};
    let state = chats(app);
    let Some((ask, prompt)) = state
        .with(label, |o| {
            let (_, then) = o.pending.filter(|(id, _)| *id == attempt)?;
            let ask = timed_out || o.blocked;
            o.blocked = true;
            // Retire this attempt before opening a dialog, even if the save later finishes.
            let prompt = state.next.fetch_add(1, Ordering::SeqCst);
            o.pending = Some((prompt, then));
            Some((ask, prompt))
        })
        .flatten()
    else {
        return;
    };
    if !ask || crate::test_place().is_some() {
        if state.cancel(label, prompt) {
            front(app, label);
        }
        return;
    }
    let (done, label) = (app.clone(), label.to_owned());
    app.dialog()
        .message("The chat hasn’t confirmed that it saved your draft. Closing now could lose text or attachments.")
        .title("Close this chat window?")
        .buttons(MessageDialogButtons::OkCancelCustom("Close anyway".into(), "Keep open".into()))
        .show(move |close| {
            if close {
                if chats(&done).approve(&label, prompt) {
                    finish(&done, &label, None);
                }
            } else if chats(&done).cancel(&label, prompt) {
                front(&done, &label);
            }
        });
}

fn finish(app: &AppHandle, label: &str, draft: Option<HashMap<String, String>>) {
    let one = {
        let state = chats(app);
        let mut all = state.all();
        let at = all
            .iter()
            .position(|o| o.label == label && o.leaving.is_some());
        at.map(|i| all.remove(i))
    };
    // It was opened again meanwhile, or it's gone already.
    let Some(one) = one else { return };
    chats(app).save();
    app.state::<link::Link>().leave(label);
    let (task, then) = (one.saved.task, one.leaving.unwrap_or(Then::Nothing));
    let draft = draft.map(|d| only_of(&task, d));
    let (a, l, t) = (app.clone(), label.to_owned(), task.clone());
    let _ = app.run_on_main_thread(move || {
        // A page in the browser tab stands in this window. It goes to the main one before this one ends.
        crate::browser::home(&a, &t);
        crate::icon::forget(&a, &l);
        if let Some(w) = a.get_webview_window(&l) {
            let _ = w.destroy();
        }
    });
    if then != Then::Nothing {
        shell::show(app);
    }
    tell(app);
    let left = json!({ "task": task, "draft": draft, "then": then });
    let _ = app.emit_to("main", "chats-left", left);
}

/// What belongs to the message box of this chat, and nothing else of the storage.
fn only_of(task: &str, draft: HashMap<String, String>) -> HashMap<String, String> {
    let mine = format!("draft:{task}");
    let own = |k: &str| {
        k.strip_prefix(&mine)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with(':'))
    };
    draft.into_iter().filter(|(k, _)| own(k)).collect()
}

fn narrow(app: &AppHandle, window: &WebviewWindow, on: bool) -> tauri::Result<()> {
    if window.is_maximized()? {
        window.unmaximize()?;
    }
    let scale = window.scale_factor()?;
    let size = window.inner_size()?.to_logical::<f64>(scale);
    let was = chats(app).with(window.label(), |o| {
        let was = o.saved.wide;
        o.saved.wide = on.then(|| was.unwrap_or(size.width));
        was
    });
    let width = match on {
        true => screen::SMALLEST.0,
        false => was.flatten().filter(|w| *w > 560.0).unwrap_or(FIRST.0),
    };
    window.set_size(tauri::LogicalSize::new(width, size.height))?;
    chats(app).save();
    tell(app);
    Ok(())
}

fn on_event(window: &WebviewWindow, event: &WindowEvent) {
    let (app, label) = (window.app_handle(), window.label());
    match event {
        WindowEvent::CloseRequested { api, .. } => {
            api.prevent_close();
            leave(app, label, Then::Nothing);
        }
        WindowEvent::Resized(_) | WindowEvent::Moved(_) => {
            let minimised = window.is_minimized().unwrap_or(false);
            if let WindowEvent::Resized(_) = event {
                system::page_visible(window, !minimised);
            }
            if minimised {
                return;
            }
            // Not while the list is held: this asks the window itself.
            let mut kept = chats(app).with(label, |o| o.saved.kept).flatten();
            crate::remember(window, &mut kept);
            let pulled = chats(app).with(label, |o| {
                o.saved.kept = kept;
                // Made wider by hand: then it isn't narrow anymore.
                let wider = kept.is_some_and(|k| k.width > screen::SMALLEST.0 + 60.0);
                let stale = o.saved.wide.is_some() && wider;
                stale && o.saved.wide.take().is_some()
            });
            if pulled == Some(true) {
                tell(app);
            }
        }
        WindowEvent::Focused(true) => system::page_visible(window, true),
        // Windows may end it without asking.
        WindowEvent::Focused(false) => chats(app).save(),
        WindowEvent::DragDrop(tauri::DragDropEvent::Drop { paths, .. }) => {
            crate::dropped(window, paths);
        }
        WindowEvent::ScaleFactorChanged { .. } => crate::icon::dress(window),
        #[cfg(target_os = "macos")]
        WindowEvent::ThemeChanged(_) => crate::mac_window::again(window),
        _ => {}
    }
}

/// Before Savrion ends.
pub fn keep(app: &AppHandle) {
    chats(app).save();
}

/// Dock Quit can skip shell::end. Don't rewrite an unopened profile during startup.
#[cfg(target_os = "macos")]
pub fn keep_on_exit(app: &AppHandle) {
    let c = chats(app);
    if c.begun.load(Ordering::SeqCst) && c.any() {
        c.save();
    }
}

/// Its page crashed. It's loaded again, and when that keeps happening the chat goes back to the main window.
pub fn gone(window: &WebviewWindow, what: crash::Gone) {
    // When all of WebView2 is gone, the main window makes everything new.
    if what == crash::Gone::Everything {
        return;
    }
    let (app, label) = (window.app_handle().clone(), window.label().to_owned());
    crate::browser::out(&app, &label);
    let wait = chats(&app).with(&label, |o| {
        o.back = true;
        o.crashes.next(Instant::now())
    });
    let window = window.clone();
    std::thread::spawn(move || match wait.flatten() {
        Some(wait) => {
            std::thread::sleep(wait);
            let w = window.clone();
            let _ = window.run_on_main_thread(move || drop(w.reload()));
        }
        None => {
            chats(&app).with(&label, |o| o.leaving = Some(Then::Open));
            finish(&app, &label, None);
        }
    });
}

/// Whether the page of this window is here again after a crash. Said once.
pub fn came_back(app: &AppHandle, label: &str) -> Option<&'static str> {
    let back = chats(app).with(label, |o| std::mem::take(&mut o.back));
    back.filter(|b| *b).map(|_| "page")
}

/// Which window the user looks at, when something happens in a task.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Looks {
    /// At none of them, or at the window of another chat.
    Away,
    /// At the window of this chat.
    AtChat,
    /// At the main one. Only its page knows whether the task is on the screen there.
    AtMain,
}

pub fn looks(app: &AppHandle, task: &str) -> Looks {
    let at = |label: &str| {
        app.get_webview_window(label).is_some_and(|w| {
            w.is_visible().unwrap_or(false)
                && w.is_focused().unwrap_or(false)
                && !w.is_minimized().unwrap_or(false)
        })
    };
    if at("main") {
        Looks::AtMain
    } else if chats(app).of(task).is_some_and(|l| at(&l)) {
        Looks::AtChat
    } else {
        Looks::Away
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("savrion-chats-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }
    fn saved(task: &str) -> Saved {
        Saved {
            task: task.into(),
            kept: Some(Kept {
                x: -1800,
                y: 40,
                width: 700.0,
                height: 600.0,
                maximised: false,
            }),
            top: true,
            wide: Some(900.0),
        }
    }

    #[test]
    fn windows_come_back_as_they_were() {
        let d = folder("back");
        let c = Chats::new(&d);
        c.add(saved("one"));
        c.add(saved("two"));
        c.save();
        let again = Chats::new(&d);
        let all: Vec<Saved> = again.all().iter().map(|o| o.saved.clone()).collect();
        assert_eq!(all, [saved("one"), saved("two")]);
        assert!(again.of("two").is_some() && again.of("three").is_none());
        let _ = fs::remove_dir_all(d);
    }

    #[test]
    fn a_chat_has_one_window_and_a_broken_file_none() {
        let d = folder("broken");
        let json = r#"[{"task":"a","kept":null},{"task":"a","kept":null},{"task":"../x","kept":null},{"task":"b?c=1","kept":null}]"#;
        fs::write(d.join("windows.json"), json).unwrap();
        assert_eq!(Chats::new(&d).labels().len(), 1);
        fs::write(d.join("windows.json"), "{half").unwrap();
        assert!(!Chats::new(&d).any());
        let _ = fs::remove_dir_all(d);
    }

    #[test]
    fn one_that_leaves_is_not_in_the_list_but_still_found() {
        let d = folder("leaves");
        let c = Chats::new(&d);
        let label = c.add(saved("one"));
        c.with(&label, |o| o.leaving = Some(Then::Open));
        assert_eq!(c.list(), json!([]));
        assert!(!c.any());
        assert_eq!(c.of("one"), Some(label.clone()));
        // Its name isn't given again.
        c.all().clear();
        assert_ne!(c.add(saved("one")), label);
        let _ = fs::remove_dir_all(d);
    }

    #[test]
    fn closing_waits_for_a_matching_save_and_keeps_ownership_until_then() {
        let d = folder("handover");
        let c = Chats::new(&d);
        let label = c.add(saved("one"));
        let first = c.request(&label, Then::Nothing).unwrap();
        assert!(c.any());
        assert_eq!(c.list().as_array().unwrap().len(), 1);
        assert!(c.request(&label, Then::Open).is_none());
        assert!(c.cancel(&label, first));
        let next = c.request(&label, Then::Beside).unwrap();
        assert_ne!(first, next);
        assert!(!c.approve(&label, first));
        assert!(!c.cancel(&label, first));
        assert!(c.any());
        assert!(c.approve(&label, next));
        assert!(!c.any());
        assert_eq!(c.with(&label, |o| o.leaving), Some(Some(Then::Beside)));
        assert!(!c.approve(&label, next));
        let _ = fs::remove_dir_all(d);
    }

    #[test]
    fn a_window_hands_over_only_its_own_message_box() {
        let draft = ["draft:a", "draft:a:files", "draft:ab", "settings"]
            .map(|k| (k.to_owned(), "x".to_owned()))
            .into();
        let mut left: Vec<String> = only_of("a", draft).into_keys().collect();
        left.sort();
        assert_eq!(left, ["draft:a", "draft:a:files"]);
    }

    #[test]
    fn the_page_speaks_this() {
        let says = |j: &str| serde_json::from_str::<Do>(j).unwrap();
        let open = says(r#"{"do":"open","task":"a"}"#);
        assert!(matches!(open, Do::Open { mouse: false, .. }));
        let leave = says(r#"{"do":"leave","then":"beside"}"#);
        assert!(matches!(
            leave,
            Do::Leave {
                task: None,
                then: Then::Beside
            }
        ));
        let go = says(r#"{"do":"go","go":{"new":true}}"#);
        assert!(matches!(go, Do::Go { task: None, .. }));
    }
}
