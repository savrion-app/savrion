//! Quit in the Dock, and signing out, restarting or shutting down. macOS calls `terminate:` for all of these, and without an
//! answer from us it ends Savrion at once: no question about agents that work, no look at what wasn't saved.
//!
//! **Quit** gets a no, and then goes the way of Cmd Q (`quit` in shell.rs), which ends Savrion itself after its questions.
//! **The end of the session** can't get a no first, because that stops the whole Mac from shutting down. It gets "later", the
//! drafts are saved, and only when agents work there is a question. Savrion always answers within [`PATIENCE`], and then it's yes:
//! somebody who walked away wanted the Mac off.

use crate::link::Link;
use objc2::ffi::class_addMethod;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Imp, Sel};
use objc2::{MainThreadMarker, class, msg_send, sel};
use objc2_app_kit::NSApplication;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};

/// Shorter than macOS waits before it says that Savrion stopped it from shutting down.
const PATIENCE: Duration = Duration::from_secs(25);

/// WebKit writes what a page keeps in localStorage to disk 500 ms after the change, in a process of its own that ends with us.
/// The page can't see when that is done. Without this wait the last words of a message box can be gone at the next start.
const WRITES: Duration = Duration::from_millis(700);

static APP: OnceLock<AppHandle> = OnceLock::new();
/// Savrion ends by its own choice now, so nothing is asked anymore.
static ENDS: AtomicBool = AtomicBool::new(false);
/// macOS waits for an answer.
static WAITS: AtomicBool = AtomicBool::new(false);

#[repr(usize)]
#[derive(Debug, Clone, Copy, PartialEq)]
enum Answer {
    No = 0,
    Yes = 1,
    Later = 2,
}

/// `session`: the user signs out, restarts or shuts down.
fn answer(ends: bool, session: bool, waits: bool) -> Answer {
    match (ends, session, waits) {
        (true, ..) => Answer::Yes,
        (_, true, false) => Answer::Later,
        // Quit, or a second time while the first one is being asked.
        _ => Answer::No,
    }
}

/// The delegate of Tauri has no answer, so it gets one more method.
pub fn begin(app: &AppHandle) {
    let (Some(main), Ok(())) = (MainThreadMarker::new(), APP.set(app.clone())) else {
        return;
    };
    let ns = NSApplication::sharedApplication(main);
    let Some(delegate) = ns.delegate() else {
        return;
    };
    let object: &AnyObject = delegate.as_ref();
    let from: extern "C-unwind" fn(&AnyObject, Sel, *mut AnyObject) -> usize = should_end;
    // SAFETY: the type of a method with one object that gives an NSUInteger, which is what AppKit expects of this one. The class
    // is that of a living object. It fails when there is one already, and then that one stays.
    let added = unsafe {
        class_addMethod(
            std::ptr::from_ref(object.class()).cast_mut(),
            sel!(applicationShouldTerminate:),
            std::mem::transmute::<
                extern "C-unwind" fn(&AnyObject, Sel, *mut AnyObject) -> usize,
                Imp,
            >(from),
            c"Q@:@".as_ptr(),
        )
    };
    if added.as_bool() {
        // AppKit may remember what a delegate can do from when it was set.
        ns.setDelegate(None);
        ns.setDelegate(Some(&delegate));
    }
}

/// From `end` in shell.rs.
pub fn ends() {
    ENDS.store(true, Ordering::SeqCst);
}

pub fn ending() -> bool {
    ENDS.load(Ordering::SeqCst)
}

/// The windows go at once, and Savrion a moment later. A page that hides also saves what still waited.
/// Nothing is asked here, so it ends whatever the windows do.
pub fn leave(app: &AppHandle) {
    let (hides, ends) = (app.clone(), app.clone());
    let _ = app.run_on_main_thread(move || {
        for window in hides.webview_windows().values() {
            let _ = window.hide();
        }
    });
    let later = std::thread::Builder::new().spawn(move || {
        std::thread::sleep(WRITES);
        ends.exit(0);
    });
    if later.is_err() {
        app.exit(0);
    }
}

extern "C-unwind" fn should_end(_: &AnyObject, _: Sel, _: *mut AnyObject) -> usize {
    let (ends, session) = (ENDS.load(Ordering::SeqCst), session_ends());
    let answer = answer(ends, session, WAITS.load(Ordering::SeqCst));
    if let Some(app) = APP.get() {
        match answer {
            Answer::No if !session => crate::shell::act(app, "quit|"),
            Answer::Later => {
                WAITS.store(true, Ordering::SeqCst);
                before_the_end(app.clone());
            }
            _ => {}
        }
    }
    answer as usize
}

/// The system says why in the event that asked for it: `kAEQuitReason`. Quit in the Dock has none.
fn session_ends() -> bool {
    // SAFETY: these exist since macOS 10.0, and take and give what is written here.
    unsafe {
        let center: Retained<AnyObject> =
            msg_send![class!(NSAppleEventManager), sharedAppleEventManager];
        let event: Option<Retained<AnyObject>> = msg_send![&center, currentAppleEvent];
        let Some(event) = event else { return false };
        let why = u32::from_be_bytes(*b"why?");
        let why: Option<Retained<AnyObject>> =
            msg_send![&event, attributeDescriptorForKeyword: why];
        why.is_some()
    }
}

fn before_the_end(app: AppHandle) {
    // On a thread of its own: this one answers whatever happens to the rest.
    std::thread::spawn(|| {
        std::thread::sleep(PATIENCE);
        reply(true);
    });
    tauri::async_runtime::spawn(async move {
        let check = app.clone();
        // It asks every window to save, and waits a moment for them. What can't be saved now can't be saved by waiting longer.
        let _ = tauri::async_runtime::spawn_blocking(move || crate::update::windows_drafts(&check))
            .await;
        let saved = Instant::now();
        // The engine stops when nothing works. Otherwise it says what does.
        let stop = app.state::<Link>().ask(protocol::Call::EngineStop {});
        let busy = match tokio::time::timeout(Duration::from_secs(5), stop).await {
            Ok(Some(protocol::Outcome::Err(p))) => p.text,
            _ => {
                tokio::time::sleep(WRITES.saturating_sub(saved.elapsed())).await;
                return reply(true);
            }
        };
        if crate::seam("the end of the session waits for active work").is_some() {
            return;
        }
        use tauri_plugin_dialog::{DialogExt, MessageDialogButtons};
        crate::shell::show(&app);
        app.dialog()
            .message(format!(
                "{busy}\n\nThis Mac is about to sign out or turn off, and that stops them. Without an answer it goes on in a moment."
            ))
            .title("Savrion")
            .buttons(MessageDialogButtons::OkCancelCustom(
                "Stop them".into(),
                "Stay signed in".into(),
            ))
            .show(reply);
    });
}

/// Once for each question. By the queue of the system itself, which also runs while AppKit waits for this.
fn reply(yes: bool) {
    if !WAITS.swap(false, Ordering::SeqCst) {
        return;
    }
    #[repr(C)]
    struct Queue {
        _nothing: [u8; 0],
    }
    unsafe extern "C" {
        static _dispatch_main_q: Queue;
        fn dispatch_async_f(
            queue: *const Queue,
            with: *mut std::ffi::c_void,
            then: extern "C" fn(*mut std::ffi::c_void),
        );
    }
    extern "C" fn then(yes: *mut std::ffi::c_void) {
        if let Some(main) = MainThreadMarker::new() {
            NSApplication::sharedApplication(main)
                .replyToApplicationShouldTerminate(!yes.is_null());
        }
    }
    // SAFETY: the main queue is always there, and the pointer is only a yes or a no.
    unsafe {
        dispatch_async_f(
            &raw const _dispatch_main_q,
            std::ptr::without_provenance_mut(usize::from(yes)),
            then,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quit_asks_first_and_the_end_of_the_session_is_never_refused_at_once() {
        assert_eq!(answer(false, false, false), Answer::No);
        assert_eq!(answer(false, true, false), Answer::Later);
        // Our own way out, also while the session ends.
        assert_eq!(answer(true, false, false), Answer::Yes);
        assert_eq!(answer(true, true, true), Answer::Yes);
        // One question at a time.
        assert_eq!(answer(false, true, true), Answer::No);
        assert_eq!(answer(false, false, true), Answer::No);
        assert_eq!(
            [
                Answer::No as usize,
                Answer::Yes as usize,
                Answer::Later as usize
            ],
            [0, 1, 2]
        );
    }

    #[test]
    fn no_event_means_that_the_session_goes_on() {
        assert!(!session_ends());
    }
}
