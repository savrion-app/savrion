//! The window as a Mac has it: its own red, yellow and green buttons, round corners and full screen, with our title bar under
//! them. The page keeps the corner free (`Lights` in ui/src/frame.tsx) and says how high its bar is, which grows with the size
//! of the text and the zoom. Here the buttons go in the middle of that bar.

use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_app_kit::{NSWindow, NSWindowButton, NSWindowStyleMask};
use objc2_foundation::{
    NSDictionary, NSNotification, NSNotificationCenter, NSNumber, NSPoint, NSString, NSUserDefaults,
};
use std::cell::RefCell;
use std::collections::HashMap;
use std::ptr::NonNull;
use tauri::{Manager, Runtime, TitleBarStyle, WebviewWindow, WebviewWindowBuilder};

/// The bar of the page at the normal size of the text, in points.
const BAR: f64 = 40.0;
/// Where the red button begins. As far from the left as it is from the top in a normal bar.
const LEFT: f64 = 13.0;

/// Says how high the bar is, and leaves a double click on it to the setting of the Mac. Tauri itself always makes the window
/// large then. It listens before Tauri does, on the same elements.
const PAGE: &str = r#"(() => {
  if (window !== window.top) return
  const tell = (what, args) => void window.__TAURI_INTERNALS__?.invoke(what, args).catch(() => {})
  let last = '', queued = false
  const look = () => {
    queued = false
    const height = document.querySelector('.lights')?.getBoundingClientRect().height, across = innerWidth
    if (!(height > 0) || `${height} ${across}` === last) return
    last = `${height} ${across}`
    tell('title_bar', { height, across })
  }
  const soon = () => { if (!queued) { queued = true; requestAnimationFrame(look) } }
  addEventListener('resize', soon)
  let at = null
  const bar = (e) => e.button === 0 && e.detail === 2 && e.target instanceof HTMLElement && ['', 'true'].includes(e.target.getAttribute('data-tauri-drag-region'))
  addEventListener('mousedown', (e) => { at = bar(e) ? [e.clientX, e.clientY] : null }, true)
  addEventListener('mouseup', (e) => {
    if (!at || !bar(e)) return
    e.stopImmediatePropagation()
    if (at[0] === e.clientX && at[1] === e.clientY) tell('title_pressed')
  }, true)
  addEventListener('DOMContentLoaded', () => {
    new MutationObserver(soon).observe(document.documentElement, { attributes: true, attributeFilter: ['style'] })
    const first = new MutationObserver(() => { if (document.querySelector('.lights')) { first.disconnect(); soon() } })
    first.observe(document.body, { childList: true, subtree: true })
    soon()
  })
})()"#;

pub fn native<'a, R: Runtime, M: Manager<R>>(
    window: WebviewWindowBuilder<'a, R, M>,
) -> WebviewWindowBuilder<'a, R, M> {
    window
        .decorations(true)
        .title_bar_style(TitleBarStyle::Overlay)
        .hidden_title(true)
        .initialization_script(PAGE)
}

/// A Mac makes curly quotes of straight ones while you type, one long dash of two short ones, and one sign of three dots. In a
/// command or a piece of code that breaks it, so our pages leave them as they are. WebKit asks for these two the first time
/// somebody types. They are only starting values of this program, for as long as it runs: nothing is written down, the
/// settings of the Mac stay as they are, and so do your own text replacements.
pub fn plain_typing() {
    let off = NSNumber::numberWithBool(false);
    let names = [
        "WebAutomaticQuoteSubstitutionEnabled",
        "WebAutomaticDashSubstitutionEnabled",
    ]
    .map(NSString::from_str);
    let values: [&AnyObject; 2] = [&off, &off];
    let all = NSDictionary::from_slices(&[&*names[0], &*names[1]], &values);
    // SAFETY: the names are strings, and a number is a value that a setting can have.
    unsafe { NSUserDefaults::standardUserDefaults().registerDefaults(&all) };
}

thread_local! {
    /// How high the bar of each window is, by the address of the window. Only the main thread has windows.
    static BARS: RefCell<HashMap<usize, f64>> = RefCell::default();
}

fn address(window: &NSWindow) -> usize {
    std::ptr::from_ref(window) as usize
}

/// Runs this on the main thread with the real window.
fn with(window: &WebviewWindow, then: impl FnOnce(&NSWindow) + Send + 'static) {
    let w = window.clone();
    let _ = window.run_on_main_thread(move || {
        let Some(native) = w.ns_window().ok().and_then(|p| NonNull::new(p.cast())) else {
            return;
        };
        // SAFETY: Tauri gives its own NSWindow, which lives as long as `w`, and this is the main thread.
        then(unsafe { native.as_ref() });
    });
}

/// Before the window shows for the first time, so that the buttons don't jump.
pub fn begin(window: &WebviewWindow) {
    with(window, |w| {
        BARS.with_borrow_mut(|b| b.insert(address(w), BAR));
        listen();
        arrange(w);
    });
}

/// AppKit puts the buttons back in their own place after these. One set of listeners for all windows, for as long as Savrion runs.
fn listen() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let center = NSNotificationCenter::defaultCenter();
        let on = |name: &str, f: fn(&NSWindow)| {
            let block = block2::RcBlock::new(move |n: NonNull<NSNotification>| {
                // SAFETY: AppKit gives a notification that lives until this returns.
                let of: Option<Retained<AnyObject>> = unsafe { n.as_ref() }.object();
                if let Some(w) = of.and_then(|o| o.downcast::<NSWindow>().ok()) {
                    f(&w);
                }
            });
            // SAFETY: AppKit posts these on the main thread, and the block has nothing that belongs to a thread.
            let token = unsafe {
                center.addObserverForName_object_queue_usingBlock(
                    Some(&NSString::from_str(name)),
                    None,
                    None,
                    &block,
                )
            };
            std::mem::forget(token);
        };
        for name in [
            "NSWindowDidResizeNotification",
            "NSWindowDidExitFullScreenNotification",
            "NSWindowDidBecomeKeyNotification",
            "NSWindowDidResignKeyNotification",
            "NSWindowDidDeminiaturizeNotification",
            "NSWindowDidChangeBackingPropertiesNotification",
        ] {
            on(name, arrange);
        }
        on("NSWindowWillCloseNotification", |w| {
            BARS.with_borrow_mut(|b| b.remove(&address(w)));
        });
    });
}

/// After something else that makes AppKit draw its title bar again: another title, other colours.
pub fn again(window: &WebviewWindow) {
    with(window, arrange);
}

/// The red, yellow and green button in the middle of our bar. In full screen the Mac has them in a bar of its own.
fn arrange(window: &NSWindow) {
    let Some(bar) = BARS.with_borrow(|b| b.get(&address(window)).copied()) else {
        return;
    };
    let full = window.styleMask().contains(NSWindowStyleMask::FullScreen);
    let buttons = [
        NSWindowButton::CloseButton,
        NSWindowButton::MiniaturizeButton,
        NSWindowButton::ZoomButton,
    ]
    .map(|b| window.standardWindowButton(b));
    let [Some(close), Some(small), Some(zoom)] = buttons else {
        return;
    };
    if full {
        return;
    }
    // SAFETY: the views of a window that is there, on the main thread. They are only moved.
    let (title, holder) = unsafe {
        let Some(title) = close.superview() else {
            return;
        };
        let Some(holder) = title.superview() else {
            return;
        };
        (title, holder)
    };
    let (size, step) = (
        close.frame().size,
        small.frame().origin.x - close.frame().origin.x,
    );
    let mut place = holder.frame();
    place.size.height = bar;
    place.origin.y = window.frame().size.height - bar;
    if holder.frame() != place {
        holder.setFrame(place);
    }
    let mut inner = title.frame();
    (inner.origin.y, inner.size.height) = (0.0, bar);
    if title.frame() != inner {
        title.setFrame(inner);
    }
    // In the middle it's the same whether this view counts from the top or from the bottom.
    let y = (bar - size.height) / 2.0;
    for (i, b) in [&close, &small, &zoom].into_iter().enumerate() {
        b.setFrameOrigin(NSPoint::new(LEFT + i as f64 * step, y));
    }
    said(window, bar);
}

/// Tests read what AppKit made of it.
fn said(window: &NSWindow, bar: f64) {
    thread_local!(static LAST: RefCell<String> = RefCell::default());
    if crate::test_place().is_none() {
        return;
    }
    let mask = window.styleMask();
    let has = |m: NSWindowStyleMask| mask.contains(m);
    let shown = [
        NSWindowButton::CloseButton,
        NSWindowButton::MiniaturizeButton,
        NSWindowButton::ZoomButton,
    ]
    .map(|b| window.standardWindowButton(b))
    .iter()
    .flatten()
    .filter(|b| !b.isHidden())
    .map(|b| {
        let r = b.convertRect_toView(b.bounds(), None);
        // From the top left corner of the window, as the page counts.
        let top = window.frame().size.height - r.origin.y - r.size.height;
        format!("{},{} {}x{}", r.origin.x, top, r.size.width, r.size.height)
    })
    .collect::<Vec<_>>()
    .join(" ");
    let line = format!(
        "lights wide {} bar {bar} titled {} closes {} small {} sizes {} whole {} at {shown}",
        window.frame().size.width,
        has(NSWindowStyleMask::Titled),
        has(NSWindowStyleMask::Closable),
        has(NSWindowStyleMask::Miniaturizable),
        has(NSWindowStyleMask::Resizable),
        has(NSWindowStyleMask::FullSizeContentView),
    );
    LAST.with_borrow_mut(|last| {
        if *last != line {
            let _ = crate::seam(&line);
            *last = line;
        }
    });
}

/// How high the bar of the page is now, in its own pixels, and how many of those the window is wide.
#[tauri::command]
pub fn title_bar(window: WebviewWindow, height: f64, across: f64) {
    with(&window, move |w| {
        let bar = height * w.frame().size.width / across;
        // Anything else is no bar: the page was between two sizes, or it isn't ours.
        if bar.is_finite() && (20.0..=200.0).contains(&bar) {
            BARS.with_borrow_mut(|b| b.insert(address(w), (bar * 2.0).round() / 2.0));
            arrange(w);
        }
    });
}

/// What the user wants from a double click on a title bar: System Settings, Desktop & Dock.
#[derive(Debug, PartialEq)]
enum Double {
    Zoom,
    Small,
    Nothing,
}

fn double(set: Option<&str>) -> Double {
    match set {
        Some("Minimize") => Double::Small,
        Some("None") => Double::Nothing,
        _ => Double::Zoom,
    }
}

#[tauri::command]
pub fn title_pressed(window: WebviewWindow) {
    with(&window, |w| {
        let set = NSUserDefaults::standardUserDefaults()
            .stringForKey(&NSString::from_str("AppleActionOnDoubleClick"))
            .map(|s| s.to_string());
        match double(set.as_deref()) {
            Double::Zoom => w.zoom(None),
            Double::Small => w.miniaturize(None),
            Double::Nothing => {}
        }
    });
}

/// The icon in the Dock, in the colour and with the ground that the user chose: `rgba` of `size` by `size`. A Mac leaves a
/// margin of about a tenth around an icon. The one in Finder stays the one of the app.
pub fn dock_icon(rgba: &[u8], size: usize) {
    use objc2::AnyThread;
    use objc2_app_kit::{NSApplication, NSBitmapImageRep, NSDeviceRGBColorSpace, NSImage};
    use objc2_foundation::NSSize;
    let Some(main) = MainThreadMarker::new() else {
        return;
    };
    let edge = size / 8;
    let whole = size + 2 * edge;
    if rgba.len() != size * size * 4 {
        return;
    }
    // SAFETY: AppKit makes room for `whole` rows of `whole` times four bytes itself, and gives the address of it.
    unsafe {
        let Some(picture) = NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
            NSBitmapImageRep::alloc(),
            std::ptr::null_mut(),
            whole as isize,
            whole as isize,
            8,
            4,
            true,
            false,
            NSDeviceRGBColorSpace,
            (whole * 4) as isize,
            32,
        ) else {
            return;
        };
        let to = picture.bitmapData();
        if to.is_null() {
            return;
        }
        let to = std::slice::from_raw_parts_mut(to, whole * whole * 4);
        framed(rgba, size, edge, to);
        let points = NSSize::new(128.0, 128.0);
        let image = NSImage::initWithSize(NSImage::alloc(), points);
        picture.setSize(points);
        image.addRepresentation(&picture);
        NSApplication::sharedApplication(main).setApplicationIconImage(Some(&image));
    }
}

/// Puts the picture in the middle of a larger one that is empty. AppKit wants colours that are multiplied by their alpha.
fn framed(rgba: &[u8], size: usize, edge: usize, to: &mut [u8]) {
    let whole = size + 2 * edge;
    to.fill(0);
    for (y, row) in rgba.chunks_exact(size * 4).enumerate() {
        let at = ((y + edge) * whole + edge) * 4;
        for (from, into) in row.chunks_exact(4).zip(to[at..].chunks_exact_mut(4)) {
            let alpha = u16::from(from[3]);
            for c in 0..3 {
                into[c] = (u16::from(from[c]) * alpha / 255) as u8;
            }
            into[3] = from[3];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_double_click_does_what_the_mac_is_set_to() {
        assert_eq!(double(None), Double::Zoom);
        assert_eq!(double(Some("Maximize")), Double::Zoom);
        assert_eq!(double(Some("Fill")), Double::Zoom);
        assert_eq!(double(Some("Minimize")), Double::Small);
        assert_eq!(double(Some("None")), Double::Nothing);
    }

    #[test]
    fn the_dock_icon_has_an_empty_edge_and_multiplied_colours() {
        let mut to = vec![9; 4 * 4 * 4];
        framed(&[200, 100, 0, 128].repeat(4), 2, 1, &mut to);
        let at = |x: usize, y: usize| &to[(y * 4 + x) * 4..(y * 4 + x) * 4 + 4];
        assert_eq!(at(0, 0), [0; 4]);
        assert_eq!(at(3, 2), [0; 4]);
        assert_eq!(at(1, 1), [100, 50, 0, 128]);
        assert_eq!(at(2, 2), [100, 50, 0, 128]);
    }
}
