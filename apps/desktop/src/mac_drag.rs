//! Taking the window of a Mac by our bar. The page decides what is bar and what is a button, but it lives in another program, and
//! AppKit doesn't wait for its answer. Tauri then drags with whatever event is the last one by that time, or not at all. So here the
//! press is kept, and used when the page has said that it was on the bar:
//!
//! - **still held:** macOS drags the window with that press, which is what `performWindowDragWithEvent:` asks for.
//! - **let go already**, as with a very quick pull: macOS can't drag anymore, so the window goes where the mouse took it.
//!
//! **A window behind another one:** AppKit asks a view whether it wants the first press (`acceptsFirstMouse:`), which may depend on the
//! place. The answer stays no, so that press never reaches the page and no button is pressed. When it was on our bar, the window
//! can be dragged with it, as with every title bar.

use crate::mac_window::{bar, with};
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, Bool, Imp, Sel};
use objc2::{MainThreadMarker, Message, sel};
use objc2_app_kit::{NSEvent, NSEventMask, NSEventType, NSWindow, NSWindowStyleMask};
use objc2_foundation::{NSOperationQueue, NSPoint};
use std::cell::RefCell;
use std::ptr::NonNull;
use std::sync::OnceLock;
use tauri::WebviewWindow;

/// The last press of the left button in one of our windows.
struct Press {
    window: Retained<NSWindow>,
    event: Retained<NSEvent>,
    /// On the screen, so that a window that moves changes nothing.
    at: NSPoint,
    up: Option<NSPoint>,
    now: Now,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Now {
    /// Nobody said yet that it was on the bar.
    Open,
    /// It was on the bar and the button is up, but AppKit hasn't told us where.
    Late,
    Done,
}

#[derive(Debug, PartialEq)]
enum Step {
    Drag,
    Put(NSPoint),
    Wait,
}

/// What to do when we hear that the press was on the bar. `held`: the button is down now, whatever AppKit still has to tell.
fn step(at: NSPoint, up: Option<NSPoint>, held: bool) -> Step {
    match (up, held) {
        (Some(up), _) => Step::Put(NSPoint::new(up.x - at.x, up.y - at.y)),
        (None, true) => Step::Drag,
        (None, false) => Step::Wait,
    }
}

thread_local! {
    /// Only the main thread has windows and the mouse.
    static PRESS: RefCell<Option<Press>> = const { RefCell::new(None) };
}

/// `window` is about to be shown for the first time. On the main thread.
pub fn begin(window: &WebviewWindow) {
    listen();
    let _ = window.with_webview(|v| {
        if let Some(page) = NonNull::new(v.inner().cast::<AnyObject>()) {
            // SAFETY: Tauri gives its own view, which lives during this call.
            first_press(unsafe { page.as_ref() }.class());
        }
    });
}

/// Every press and release before AppKit gives it to a window. AppKit still gets all of them.
fn listen() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let block = block2::RcBlock::new(|e: NonNull<NSEvent>| -> *mut NSEvent {
            // SAFETY: AppKit gives an event that lives until this returns.
            heard(unsafe { e.as_ref() });
            e.as_ptr()
        });
        let mask = NSEventMask::LeftMouseDown | NSEventMask::LeftMouseUp;
        // SAFETY: the block gives back the event that it got.
        let kept = unsafe { NSEvent::addLocalMonitorForEventsMatchingMask_handler(mask, &block) };
        // For as long as Savrion runs.
        std::mem::forget(kept);
    });
}

fn heard(event: &NSEvent) {
    let Some(window) = MainThreadMarker::new().and_then(|m| event.window(m)) else {
        return;
    };
    let at = window.convertPointToScreen(event.locationInWindow());
    if event.r#type() == NSEventType::LeftMouseDown {
        let press = bar(&window).map(|_| Press {
            window,
            event: event.retain(),
            at,
            up: None,
            now: Now::Open,
        });
        PRESS.set(press);
        return;
    }
    let late = PRESS.with_borrow_mut(|p| {
        let p = p.as_mut()?;
        p.up = Some(at);
        (p.now == Now::Late).then(|| p.window.clone())
    });
    if let Some(window) = late {
        PRESS.with_borrow_mut(|p| {
            if let Some(p) = p {
                p.now = Now::Open;
            }
        });
        take(&window);
    }
}

/// The last press was on the bar of this window. Only once for each press.
fn take(window: &NSWindow) {
    let todo = PRESS.with_borrow_mut(|p| {
        let p = p.as_mut()?;
        if p.now != Now::Open || !std::ptr::eq::<NSWindow>(&*p.window, window) {
            return None;
        }
        let step = step(p.at, p.up, NSEvent::pressedMouseButtons() & 1 == 1);
        p.now = if step == Step::Wait {
            Now::Late
        } else {
            Now::Done
        };
        Some((step, p.event.clone()))
    });
    match todo {
        Some((Step::Drag, event)) => window.performWindowDragWithEvent(&event),
        Some((Step::Put(by), _)) if by.x != 0.0 || by.y != 0.0 => put(window, by),
        _ => {}
    }
}

/// Where macOS would have let it go: never under the menu bar.
fn put(window: &NSWindow, by: NSPoint) {
    if window.styleMask().contains(NSWindowStyleMask::FullScreen) || !window.isMovable() {
        return;
    }
    let mut frame = window.frame();
    frame.origin.x += by.x;
    frame.origin.y += by.y;
    let place = window.constrainFrameRect_toScreen(frame, window.screen().as_deref());
    window.setFrameOrigin(place.origin);
}

/// The page heard a press on a free place of the bar.
#[tauri::command]
pub fn title_taken(window: WebviewWindow) {
    with(&window, take);
}

type First = unsafe extern "C-unwind" fn(&AnyObject, Sel, *mut NSEvent) -> Bool;
static FIRST: OnceLock<First> = OnceLock::new();

/// Listens in on what AppKit asks the page about the first press in a window behind another one. The answer stays the same.
fn first_press(page: &AnyClass) {
    if FIRST.get().is_some() {
        return;
    }
    let name = sel!(acceptsFirstMouse:);
    let Some(method) = page.instance_method(name) else {
        return;
    };
    let ours: First = asked;
    // SAFETY: both have the type of this method, one object to a BOOL, as AppKit has it. The view of Tauri has one of its own, and if a
    // later version doesn't, the page's class gets one and that of WebKit stays as it is.
    unsafe {
        let _ = FIRST.set(std::mem::transmute::<Imp, First>(method.implementation()));
        let ours = std::mem::transmute::<First, Imp>(ours);
        let types = objc2::ffi::method_getTypeEncoding(method);
        let class = std::ptr::from_ref(page).cast_mut();
        if !objc2::ffi::class_addMethod(class, name, ours, types).as_bool() {
            method.set_implementation(ours);
        }
    }
}

unsafe extern "C-unwind" fn asked(page: &AnyObject, name: Sel, event: *mut NSEvent) -> Bool {
    // SAFETY: AppKit gives an event that lives during this call, or none.
    if let Some(event) = unsafe { event.as_ref() } {
        on_bar(event);
    }
    match FIRST.get() {
        // SAFETY: the method from before, with what AppKit gave.
        Some(was) => unsafe { was(page, name, event) },
        None => Bool::NO,
    }
}

fn on_bar(event: &NSEvent) {
    let window = PRESS.with_borrow(|p| {
        let p = p.as_ref()?;
        let from_top = p.window.frame().size.height - event.locationInWindow().y;
        let ours = p.event.timestamp() == event.timestamp() && p.now == Now::Open;
        (ours && bar(&p.window).is_some_and(|bar| from_top <= bar)).then(|| p.window.clone())
    });
    let Some(window) = window else { return };
    // After AppKit has brought the window forward, which it does with this same press.
    let then = block2::RcBlock::new(move || take(&window));
    // SAFETY: the main queue runs it on this thread, so the window never goes to another one.
    unsafe { NSOperationQueue::mainQueue().addOperationWithBlock(&then) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_press_is_dragged_while_it_is_held_and_made_good_when_it_was_let_go() {
        let at = NSPoint::new(100.0, 900.0);
        assert_eq!(step(at, None, true), Step::Drag);
        // The button is up, and AppKit still has to say where.
        assert_eq!(step(at, None, false), Step::Wait);
        let up = Some(NSPoint::new(180.0, 860.0));
        assert_eq!(step(at, up, false), Step::Put(NSPoint::new(80.0, -40.0)));
        // A press after it doesn't make the first one longer.
        assert_eq!(step(at, up, true), Step::Put(NSPoint::new(80.0, -40.0)));
        assert_eq!(step(at, Some(at), false), Step::Put(NSPoint::ZERO));
    }
}
