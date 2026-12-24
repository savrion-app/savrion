//! When the program that draws the page crashes (a graphics driver, too little memory), the window would stay empty: the one of
//! WebView2 on Windows, of WebKit on a Mac and on Linux.
//! So the page is loaded again, each time after a longer wait. When it keeps crashing, that stops, and a page without any
//! program of ours (`ui/public/stopped.html`) has the way out. The engine and the agents notice nothing of all this.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager, Url, WebviewWindow};

/// The plain page is made for Windows. Elsewhere it doesn't tell you to start Windows again, and a Mac has its own cross. When this
/// doesn't run, the page still works.
#[cfg(unix)]
pub const PLAIN: &str = if cfg!(target_os = "macos") {
    r#"if (window === window.top && location.pathname === '/stopped.html') addEventListener('DOMContentLoaded', () => {
  document.querySelector('header .x')?.remove()
  const p = document.querySelector('main p'); if (p) p.textContent = p.textContent.replace(/Starting Windows .*/, 'Starting this Mac again often helps.')
})"#
} else {
    r#"if (window === window.top && location.pathname === '/stopped.html') addEventListener('DOMContentLoaded', () => {
  const p = document.querySelector('main p'); if (p) p.textContent = p.textContent.replace('Starting Windows', 'Starting this computer')
})"#
};

/// Said by a window that took the place of one whose WebView2 was gone: how many times that happened in a row.
const AGAIN: &str = "SAVRION_AGAIN";
/// A crash that long ago has nothing to do with this one.
const OLD: Duration = Duration::from_secs(120);
const WAITS: [Duration; 3] = [
    Duration::ZERO,
    Duration::from_secs(1),
    Duration::from_secs(4),
];

#[derive(Default)]
pub struct Crashes(Vec<Instant>);

impl Crashes {
    /// How long to wait before the next try. None: it keeps crashing, so stop.
    pub fn next(&mut self, now: Instant) -> Option<Duration> {
        self.0.retain(|t| now.duration_since(*t) < OLD);
        self.0.push(now);
        WAITS.get(self.0.len() - 1).copied()
    }
}

#[derive(Default)]
pub struct Crash {
    crashes: Mutex<Crashes>,
    /// The page that has the way out is there now, or on its way.
    stopped: AtomicBool,
    /// The page that comes now tells what happened, once.
    back: AtomicBool,
    /// This window took the place of another one, and hasn't said so yet.
    heir: AtomicBool,
    /// Only one window may keep Savrion's data. Given back before another one takes our place.
    lock: Mutex<Option<std::fs::File>>,
}

/// What of WebView2 went away.
#[derive(Clone, Copy, PartialEq)]
pub enum Gone {
    Page,
    /// All of it, so nothing can be loaded in this window anymore. Only WebView2 has a program above that of the page.
    #[cfg_attr(not(windows), allow(dead_code))]
    Everything,
}

pub fn new(lock: Option<std::fs::File>) -> Crash {
    let times = again();
    Crash {
        crashes: Mutex::new(Crashes(vec![Instant::now(); times])),
        back: AtomicBool::new(times > 0),
        heir: AtomicBool::new(times > 0),
        lock: Mutex::new(lock),
        ..Default::default()
    }
}

fn again() -> usize {
    let times = std::env::var(AGAIN).ok().and_then(|n| n.parse().ok());
    times.unwrap_or(0).min(WAITS.len())
}

pub fn gone(window: &WebviewWindow, what: Gone) {
    crate::browser::out(window.app_handle(), "main");
    let crash = window.state::<Crash>();
    let wait = crash
        .crashes
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .next(Instant::now());
    let had_stopped = crash.stopped.load(Ordering::SeqCst);
    // Windows has its own tests for this, which read every line.
    #[cfg(not(windows))]
    let _ = crate::seam(&format!("the page is gone, again after {wait:?}"));
    let window = window.clone();
    match (what, wait) {
        (Gone::Page, Some(wait)) if !had_stopped => {
            crash.back.store(true, Ordering::SeqCst);
            after(window, wait, |w| {
                let _ = w.reload();
            });
        }
        (Gone::Page, _) if !had_stopped => {
            crash.stopped.store(true, Ordering::SeqCst);
            after(window, Duration::ZERO, |w| {
                if let Some(url) = plain_page(w.url().ok()) {
                    let _ = w.navigate(url);
                }
            });
        }
        (Gone::Everything, Some(wait)) => after(window, wait, |w| replace(w.app_handle(), None)),
        // Even the plain page can't be shown.
        _ => ask(window.app_handle()),
    }
}

/// Where the plain page is. WebKit forgets its address when the page crashes, so then it's the one that our pages always have.
fn plain_page(now: Option<Url>) -> Option<Url> {
    let beside = |u: Url| u.join("/stopped.html").ok();
    now.and_then(beside)
        .or_else(|| Url::parse(crate::files::OUR_PAGE).ok().and_then(beside))
}

/// Not in the call that told us, because WebView2 is still busy with it there.
fn after(window: WebviewWindow, wait: Duration, then: fn(&WebviewWindow)) {
    std::thread::spawn(move || {
        std::thread::sleep(wait);
        let w = window.clone();
        let _ = window.run_on_main_thread(move || then(&w));
    });
}

/// Another window in our place, with the same data. `times`: how many crashes it has to count already.
fn replace(app: &AppHandle, times: Option<usize>) {
    let crash = app.state::<Crash>();
    let times = times.unwrap_or_else(|| {
        let crashes = crash.crashes.lock();
        crashes.unwrap_or_else(PoisonError::into_inner).0.len()
    });
    let hidden = app
        .get_webview_window("main")
        .is_some_and(|w| !w.is_visible().unwrap_or(true));
    // A new process asks for the lock at once.
    *crash.lock.lock().unwrap_or_else(PoisonError::into_inner) = None;
    if let Ok(exe) = crate::startup::program() {
        let quiet = crate::startup::QUIET;
        let mut c = crate::hidden::command(exe);
        c.args(std::env::args_os().skip(1).filter(|a| a != quiet))
            .args(hidden.then_some(quiet))
            .env(AGAIN, times.to_string());
        let _ = c.spawn();
    }
    crate::shell::end_at_once(app);
}

fn ask(app: &AppHandle) {
    use tauri_plugin_dialog::{DialogExt, MessageDialogButtons};
    if crate::seam("the window keeps stopping").is_some() {
        return;
    }
    let buttons = MessageDialogButtons::OkCancelCustom("Try again".into(), "Quit Savrion".into());
    let done = app.clone();
    app.dialog()
        .message(format!(
            "Savrion's window keeps stopping. Your chats and files are safe, and agents go on.\n\nStarting {} again or updating the graphics driver often helps.",
            if cfg!(windows) { "Windows" } else { "this computer" }
        ))
        .title("Savrion")
        .buttons(buttons)
        .show(move |yes| match yes {
            // One more try, and not again from the beginning.
            true => {
                let app = done.clone();
                let _ = done.run_on_main_thread(move || replace(&app, Some(WAITS.len())));
            }
            false => crate::shell::act(&done, "quit|"),
        });
}

/// The buttons of the plain page are links, because nothing of ours runs there. True: this was one of them.
pub fn button(app: &AppHandle, url: &Url) -> bool {
    let Some(crash) = app.try_state::<Crash>() else {
        return false;
    };
    if !crash.stopped.load(Ordering::SeqCst) {
        return false;
    }
    match url.path() {
        "/quit" => crate::shell::act(app, "quit|"),
        "/close" => drop(app.get_webview_window("main").map(|w| w.close())),
        // The whole interface again. The crashes still count, so one more is enough to come back here.
        "/" | "/index.html" => {
            crash.stopped.store(false, Ordering::SeqCst);
            return false;
        }
        _ => return false,
    }
    true
}

/// Whether the page is here again after a crash: "page", or "window" when all of WebView2 was gone, with the last minutes of what it
/// had to keep. Said only once.
#[tauri::command]
pub fn came_back(window: WebviewWindow, crash: tauri::State<'_, Crash>) -> Option<&'static str> {
    if window.label() != "main" {
        return crate::chats::came_back(window.app_handle(), window.label());
    }
    let back = crash.back.swap(false, Ordering::SeqCst);
    let whole = crash.heir.swap(false, Ordering::SeqCst);
    #[cfg(not(windows))]
    if back {
        let _ = crate::seam("the page is back");
    }
    back.then_some(if whole { "window" } else { "page" })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The script changes these words and this cross, so they have to be there.
    #[cfg(unix)]
    #[test]
    fn the_plain_page_has_what_the_script_changes() {
        let page = include_str!("../../../ui/public/stopped.html");
        assert!(page.contains(r#"<header data-tauri-drag-region><a class="x""#));
        assert!(
            page.contains("<p>Your chats and files are safe, and agents go on. Starting Windows ")
        );
        assert!(PLAIN.contains("Starting Windows"));
    }

    #[test]
    fn the_plain_page_is_found_without_an_address() {
        let of = |u: &str| plain_page(Url::parse(u).ok()).unwrap().to_string();
        let ours = format!("{}/stopped.html", crate::files::OUR_PAGE);
        assert_eq!(
            of(&format!("{}/index.html?full", crate::files::OUR_PAGE)),
            ours
        );
        // What WebKitGTK and WKWebView say after a crash.
        assert_eq!(of(""), ours);
        assert_eq!(of("about:blank"), ours);
        assert_eq!(plain_page(None).unwrap().as_str(), ours);
    }

    #[test]
    fn waits_longer_each_time_and_then_stops() {
        let (mut c, t) = (Crashes::default(), Instant::now());
        let at = |s| t + Duration::from_secs(s);
        assert_eq!(c.next(at(0)), Some(WAITS[0]));
        assert_eq!(c.next(at(1)), Some(WAITS[1]));
        assert_eq!(c.next(at(3)), Some(WAITS[2]));
        assert_eq!(c.next(at(8)), None);
        // "Load the window again" gives one try, not three.
        assert_eq!(c.next(at(20)), None);
    }

    #[test]
    fn an_old_crash_does_not_count() {
        let (mut c, t) = (Crashes::default(), Instant::now());
        for n in 0..10 {
            let now = t + (OLD + Duration::from_secs(1)) * n;
            assert_eq!(c.next(now), Some(WAITS[0]));
        }
    }
}
