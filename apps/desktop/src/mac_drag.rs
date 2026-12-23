//! Taking the window of a Mac by our bar. The page decides what is bar and what is a button, but it lives in another program, and
//! AppKit doesn't wait for its answer. Tauri then drags with whatever event is the last one by that time, or not at all. So here the
//! press is kept, and used when the page has said that it was on the bar:
//!
//! - **still held:** macOS drags the window with that press, which is what `performWindowDragWithEvent:` asks for.
//! - **let go already**, as with a very quick pull: macOS can't drag anymore, so the window goes where the mouse took it.
//!
//! The answer says where the press was. One that comes after a second press somewhere else, or long after the button was let go, does
//! nothing.
//!
//! **A window behind another one:** AppKit asks a view whether it wants the first press (`acceptsFirstMouse:`). The answer stays no, so
//! that press never reaches the page and no button is pressed. But then the page is asked what is at that place, so a window behind
//! can be dragged by the same places as one in front.

use crate::mac_window::{address, bar, with};
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, Bool, Imp, Sel};
use objc2::{MainThreadMarker, Message, msg_send, sel};
use objc2_app_kit::{NSEvent, NSEventMask, NSEventType, NSScreen, NSWindow, NSWindowStyleMask};
use objc2_foundation::{NSPoint, NSRect, NSString};
use std::cell::RefCell;
use std::ptr::NonNull;
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use tauri::WebviewWindow;

/// Nobody expects a window to move anymore this long after letting it go.
const LATE: Duration = Duration::from_secs(1);

/// So close to the edge AppKit makes a window larger instead. Apple doesn't say how close; in front the page never hears those.
const EDGE: f64 = 5.0;

/// The last press of the left button in one of our windows, until it's used, the window closes or there is another one.
struct Press {
    /// Its address. A window that closes doesn't stay for this.
    window: usize,
    /// Only while the button is down. After that nothing of AppKit is kept.
    event: Option<Retained<NSEvent>>,
    when: f64,
    /// Not the second one of a double click.
    first: bool,
    /// From the top left corner of the window, as the page counts.
    spot: NSPoint,
    /// On the screen, so that a window that moves changes nothing.
    at: NSPoint,
    /// Where the window was.
    from: NSPoint,
    up: Option<(NSPoint, Instant)>,
    /// It was on the bar and the button is up, but AppKit hasn't told us where.
    waits: bool,
}

#[derive(Debug, PartialEq)]
enum Step {
    Drag,
    /// It was let go there.
    Put(NSPoint),
    Wait,
    Nothing,
}

/// What to do when we hear that the press was on the bar. `up`: where it was let go, and how long ago. `held`: the button is down now,
/// whatever AppKit still has to tell.
fn step(up: Option<(NSPoint, Duration)>, held: bool) -> Step {
    match (up, held) {
        (Some((_, ago)), _) if ago > LATE => Step::Nothing,
        (Some((up, _)), _) => Step::Put(up),
        (None, true) => Step::Drag,
        (None, false) => Step::Wait,
    }
}

/// Whether the page speaks of this press. It counts in parts of the width of the window, and in whole pixels of its own, which are
/// larger than a point when it's zoomed in.
fn same(spot: NSPoint, x: f64, y: f64, wide: f64) -> bool {
    (x * wide - spot.x).abs() <= 4.0 && (y * wide - spot.y).abs() <= 4.0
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
    let place = event.locationInWindow();
    let at = window.convertPointToScreen(place);
    if event.r#type() == NSEventType::LeftMouseDown {
        let frame = window.frame();
        let press = bar(&window).map(|_| Press {
            window: address(&window),
            event: Some(event.retain()),
            when: event.timestamp(),
            first: event.clickCount() == 1,
            spot: NSPoint::new(place.x, frame.size.height - place.y),
            at,
            from: frame.origin,
            up: None,
            waits: false,
        });
        // The old one goes after the borrow has ended.
        drop(PRESS.replace(press));
        return;
    }
    let (_event, waited) = PRESS.with_borrow_mut(|p| {
        let Some(one) = p.as_mut() else {
            return (None, None);
        };
        one.up = Some((at, Instant::now()));
        let event = one.event.take();
        (event, if one.waits { p.take() } else { None })
    });
    if let Some(p) = waited.filter(|p| p.window == address(&window)) {
        put(&window, &p, at);
    }
}

/// The page says that a press there was on the bar. Only once for each press.
fn take(window: &NSWindow, x: f64, y: f64) {
    let todo = PRESS.with_borrow_mut(|p| {
        let one = p.as_mut()?;
        let ours = one.window == address(window) && one.first;
        if !ours || !same(one.spot, x, y, window.frame().size.width) {
            return None;
        }
        let up = one.up.map(|(up, when)| (up, when.elapsed()));
        let step = step(up, NSEvent::pressedMouseButtons() & 1 == 1);
        if step == Step::Wait {
            one.waits = true;
            return None;
        }
        p.take().map(|p| (step, p))
    });
    let Some((step, press)) = todo else { return };
    match (step, &press.event) {
        (Step::Drag, Some(event)) if movable(window) => window.performWindowDragWithEvent(event),
        (Step::Put(up), _) => put(window, &press, up),
        _ => {}
    }
}

/// This window is closing.
pub fn forget(window: &NSWindow) {
    let _old = PRESS.with_borrow_mut(|p| p.take_if(|p| p.window == address(window)));
}

fn movable(window: &NSWindow) -> bool {
    !window.styleMask().contains(NSWindowStyleMask::FullScreen) && window.isMovable()
}

/// Puts the window where the mouse took it.
fn put(window: &NSWindow, press: &Press, up: NSPoint) {
    let frame = window.frame();
    // A click, or something else has moved it since.
    if up == press.at || frame.origin != press.from || !movable(window) {
        return;
    }
    // The screen where the mouse let go, which can be another one than it came from.
    let screens = MainThreadMarker::new().map(NSScreen::screens);
    let there = screens.and_then(|s| s.iter().find(|s| holds(s.frame(), up)));
    let top = there
        .map(|s| s.visibleFrame())
        .map(|r| r.origin.y + r.size.height);
    window.setFrameOrigin(place(frame, press.at, up, top));
}

/// A screen has its own edges, also the upper one, where the mouse stops.
fn holds(screen: NSRect, at: NSPoint) -> bool {
    let (x, y) = (at.x - screen.origin.x, at.y - screen.origin.y);
    (0.0..=screen.size.width).contains(&x) && (0.0..=screen.size.height).contains(&y)
}

/// As far as the mouse went, but never with our bar under the menu bar, which ends at `top`. AppKit counts from below.
fn place(frame: NSRect, from: NSPoint, to: NSPoint, top: Option<f64>) -> NSPoint {
    let y = frame.origin.y + to.y - from.y;
    let highest = top.map_or(y, |top| top - frame.size.height);
    NSPoint::new(frame.origin.x + to.x - from.x, y.min(highest))
}

/// A press was on a free place of the bar: there, in parts of the width of the window.
#[tauri::command]
pub fn title_taken(window: WebviewWindow, x: f64, y: f64) {
    with(&window, move |w| take(w, x, y));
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
        ask(page, event);
    }
    match FIRST.get() {
        // SAFETY: the method from before, with what AppKit gave.
        Some(was) => unsafe { was(page, name, event) },
        None => Bool::NO,
    }
}

/// The page looks what is at the place of this press, and says so with `title_taken`. It doesn't hear a press.
fn ask(page: &AnyObject, event: &NSEvent) {
    let Some(window) = MainThreadMarker::new().and_then(|m| event.window(m)) else {
        return;
    };
    let spot = PRESS.with_borrow(|p| {
        let p = p.as_ref()?;
        let ours = p.window == address(&window) && p.when == event.timestamp();
        ours.then_some(p.spot)
    });
    let Some(spot) = spot else { return };
    let wide = window.frame().size.width;
    if spot.y < EDGE || spot.x < EDGE || spot.x > wide - EDGE {
        return;
    }
    let (x, y) = (spot.x / wide, spot.y / wide);
    let code = NSString::from_str(&format!(
        "dispatchEvent(new CustomEvent('savrion:behind', {{ detail: [{x}, {y}] }}))"
    ));
    let nobody: Option<&block2::DynBlock<dyn Fn(*mut AnyObject, *mut AnyObject)>> = None;
    // SAFETY: `page` is the WKWebView of Tauri, on the main thread, and this method takes a string and a block that may be missing.
    let () = unsafe { msg_send![page, evaluateJavaScript: &*code, completionHandler: nobody] };
}

#[cfg(test)]
mod tests {
    use super::*;
    use objc2_foundation::NSSize;

    #[test]
    fn a_press_is_dragged_while_it_is_held_and_made_good_when_it_was_let_go() {
        let (up, now) = (NSPoint::new(180.0, 860.0), Duration::from_millis(3));
        assert_eq!(step(None, true), Step::Drag);
        // The button is up, and AppKit still has to say where.
        assert_eq!(step(None, false), Step::Wait);
        assert_eq!(step(Some((up, now)), false), Step::Put(up));
        assert_eq!(step(Some((up, now)), true), Step::Put(up));
        // The page was busy, and the user is doing something else by now.
        assert_eq!(step(Some((up, LATE + now)), false), Step::Nothing);
        assert_eq!(step(Some((up, LATE + now)), true), Step::Nothing);
    }

    #[test]
    fn a_quick_pull_ends_on_the_screen_of_the_mouse_and_under_its_menu_bar() {
        let rect = |x, y, w, h| NSRect::new(NSPoint::new(x, y), NSSize::new(w, h));
        let (first, above) = (
            rect(0.0, 0.0, 1920.0, 1080.0),
            rect(0.0, 1080.0, 1280.0, 720.0),
        );
        let up = NSPoint::new(300.0, 1500.0);
        assert!(!holds(first, up) && holds(above, up));
        // The mouse stops at the upper edge, which still belongs to the screen.
        assert!(holds(above, NSPoint::new(300.0, 1800.0)));
        let from = NSPoint::new(300.0, 680.0);
        let frame = rect(100.0, 60.0, 1100.0, 640.0);
        assert_eq!(
            place(frame, from, up, Some(1775.0)),
            NSPoint::new(100.0, 880.0)
        );
        let high = NSPoint::new(320.0, 1790.0);
        assert_eq!(
            place(frame, from, high, Some(1775.0)),
            NSPoint::new(120.0, 1135.0)
        );
        // Higher than the screen: the bar stays in view, and what doesn't fit is below.
        let tall = rect(100.0, 60.0, 1100.0, 900.0);
        assert_eq!(
            place(tall, from, high, Some(1775.0)),
            NSPoint::new(120.0, 875.0)
        );
    }

    #[test]
    fn an_answer_about_another_press_is_not_for_this_one() {
        let button = NSPoint::new(268.0, 20.0);
        assert!(same(button, 268.0 / 1100.0, 20.0 / 1100.0, 1100.0));
        assert!(!same(button, 190.0 / 1100.0, 20.0 / 1100.0, 1100.0));
        // Zoomed in to 150%, the page says 178 of 733 for 268 of 1100.
        assert!(same(button, 178.0 / 733.0, 13.0 / 733.0, 1100.0));
    }
}
