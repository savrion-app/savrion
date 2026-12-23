//! The icon of the program: in the taskbar, Alt Tab, the window and the tray. The page draws it in the user's own colour
//! and hands over the pixels; here they are checked, kept for the next start and given to Windows. The page always
//! gives two sets, one for a dark taskbar and one for a light one, so that a change of Windows needs no page.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
#[cfg(not(target_os = "macos"))]
use tauri::image::Image;
use tauri::{AppHandle, Manager, WebviewWindow};

/// Side by side in this order, RGBA, and that twice: for a dark taskbar and then for a light one.
const SIZES: [u32; 7] = [16, 20, 24, 32, 48, 64, 256];
/// One set. Anything else than two of these is refused unread.
const SET: usize = {
    let (mut sum, mut i) = (0, 0);
    while i < SIZES.len() {
        sum += (SIZES[i] * SIZES[i] * 4) as usize;
        i += 1;
    }
    sum
};
const KEPT: &str = "appicon.bin";

pub struct Icons {
    data: PathBuf,
    now: Mutex<Now>,
    /// One write at a time, and the last one wins.
    disk: Mutex<()>,
}

#[derive(Default)]
struct Now {
    /// Empty: the page never gave one, so it's the icon in the program.
    pixels: Vec<u8>,
    light: bool,
    waiting: usize,
    /// What each window has now. They are thrown away after the next ones are there.
    #[cfg(windows)]
    given: std::collections::HashMap<String, Vec<isize>>,
}

/// The smallest that is at least `want`, so that Windows only ever makes one smaller.
#[cfg(any(not(target_os = "macos"), test))]
fn fit(want: u32) -> u32 {
    SIZES.into_iter().find(|s| *s >= want).unwrap_or(256)
}

fn pixels(both: &[u8], light: bool, size: u32) -> Option<&[u8]> {
    let mut at = if light { SET } else { 0 };
    for s in SIZES {
        let len = (s * s * 4) as usize;
        if s == size {
            return both.get(at..at + len);
        }
        at += len;
    }
    None
}

impl Icons {
    /// Reads the last one, so that the right icon is there before the page is drawn.
    pub fn new(data: &Path) -> Self {
        let pixels = fs::metadata(data.join(KEPT))
            .ok()
            .filter(|m| m.len() == 2 * SET as u64)
            .and_then(|_| fs::read(data.join(KEPT)).ok())
            .filter(|b| b.len() == 2 * SET)
            .unwrap_or_default();
        Self {
            data: data.into(),
            now: Mutex::new(Now {
                pixels,
                light: light(),
                ..Now::default()
            }),
            disk: Mutex::new(()),
        }
    }

    fn now(&self) -> std::sync::MutexGuard<'_, Now> {
        self.now.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn keep(&self) {
        let _one = self.disk.lock().unwrap_or_else(PoisonError::into_inner);
        let both = self.now().pixels.clone();
        let file = self.data.join(KEPT);
        if both.is_empty() || fs::read(&file).is_ok_and(|old| old == both) {
            return;
        }
        // Whole or not at all, also when the power goes.
        let _ = computer::save(&file, &both);
    }
}

/// From the page. It's the only one that can ask this, and only with exactly the pixels that are expected.
#[tauri::command]
pub fn app_icon(request: tauri::ipc::Request<'_>, app: AppHandle) -> Result<(), String> {
    let tauri::ipc::InvokeBody::Raw(both) = request.body() else {
        return Err("The icon has to come as pixels".into());
    };
    if both.len() != 2 * SET {
        return Err("The icon has the wrong size".into());
    }
    app.state::<Icons>().now().pixels = both.clone();
    show(&app);
    std::thread::spawn(move || app.state::<Icons>().keep());
    Ok(())
}

/// Gives the icon to the window and the tray. Also after another screen with another scale.
pub fn show(app: &AppHandle) {
    let here = app.clone();
    // Windows wants this from the thread of the window.
    let _ = app.run_on_main_thread(move || {
        here.webview_windows().values().for_each(window);
        tray(&here);
    });
}

/// A window that came later, or that came to a screen with another scale.
pub fn dress(w: &WebviewWindow) {
    let n = w.state::<Icons>().now().waiting;
    count(w, n);
    let one = w.clone();
    let _ = w.run_on_main_thread(move || window(&one));
}

/// How many tasks wait, on its icon in the taskbar. The Dock of a Mac and those of Linux have one number for all windows, see
/// `waiting`.
pub fn count(w: &WebviewWindow, n: usize) {
    #[cfg(windows)]
    let _ = w.set_overlay_icon(
        (n > 0).then(|| Image::new_owned(crate::news::badge(n, 32, None), 32, 32)),
    );
    #[cfg(not(windows))]
    let _ = (w, n);
}

/// This window ends now, and its icons with it.
pub fn forget(app: &AppHandle, label: &str) {
    #[cfg(windows)]
    {
        let old = app.state::<Icons>().now().given.remove(label);
        for icon in old.unwrap_or_default() {
            // SAFETY: ours, and nobody uses them anymore.
            unsafe { windows_sys::Win32::UI::WindowsAndMessaging::DestroyIcon(icon as _) };
        }
    }
    #[cfg(not(windows))]
    let _ = (app, label);
}

/// How many tasks wait, which stands on the icon in the tray, and on the one in the Dock.
pub fn waiting(app: &AppHandle, n: usize) {
    app.state::<Icons>().now().waiting = n;
    #[cfg(target_os = "macos")]
    if let Some(w) = app.webview_windows().values().next() {
        let _ = w.set_badge_label((n > 0).then(|| n.to_string()));
    }
    #[cfg(target_os = "linux")]
    crate::linux_desktop::count(n);
    tray(app);
}

/// The menu bar of a Mac has icons in one colour, and room for the number beside it.
#[cfg(target_os = "macos")]
fn tray(app: &AppHandle) {
    let (Some(tray), Some(shape)) = (app.tray_by_id("savrion"), app.default_window_icon()) else {
        return;
    };
    let n = app.state::<Icons>().now().waiting;
    let _ = tray.set_icon_templated(Some(shape.clone()));
    let _ = tray.set_title(Some(match n {
        0 => String::new(),
        n => n.to_string(),
    }));
}

#[cfg(not(target_os = "macos"))]
fn tray(app: &AppHandle) {
    let Some(tray) = app.tray_by_id("savrion") else {
        return;
    };
    let scale = app
        .primary_monitor()
        .ok()
        .flatten()
        .map_or(1.0, |m| m.scale_factor());
    let icons = app.state::<Icons>();
    let picture = {
        let now = icons.now();
        let size = fit((16.0 * scale).round() as u32);
        let own = pixels(&now.pixels, now.light, size).map(|p| (size, p.to_vec()));
        let plain = || {
            let i = app.default_window_icon()?;
            Some((i.width(), i.rgba().to_vec()))
        };
        own.or_else(plain).map(|(size, p)| {
            let p = match now.waiting {
                0 => p,
                n => crate::news::badge(n, size, Some(&p)),
            };
            Image::new_owned(p, size, size)
        })
    };
    let _ = tray.set_icon(picture);
}

/// An icon of Windows. Whoever asks for it throws it away.
#[cfg(windows)]
fn made(rgba: &[u8], size: u32) -> Option<isize> {
    use windows_sys::Win32::UI::WindowsAndMessaging::CreateIconFromResourceEx;
    let (one, z) = (entry(rgba, size), size as i32);
    // SAFETY: `one` is one picture as in an .ico file, and Windows copies it.
    let icon = unsafe {
        CreateIconFromResourceEx(one.as_ptr(), one.len() as u32, 1, 0x0003_0000, z, z, 0)
    };
    (!icon.is_null()).then_some(icon as isize)
}

#[cfg(windows)]
fn window(w: &WebviewWindow) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        DestroyIcon, ICON_BIG, ICON_SMALL, SendMessageW, WM_SETICON,
    };
    let (Ok(hwnd), icons) = (w.hwnd(), w.state::<Icons>()) else {
        return;
    };
    let scale = w.scale_factor().unwrap_or(1.0);
    let (mut new, old) = (vec![], {
        let mut now = icons.now();
        if now.pixels.is_empty() {
            return;
        }
        now.given.remove(w.label()).unwrap_or_default()
    });
    for (which, want) in [(ICON_SMALL, 16.0), (ICON_BIG, 32.0)] {
        let size = fit((want * scale).round() as u32);
        let one = {
            let now = icons.now();
            pixels(&now.pixels, now.light, size).and_then(|p| made(p, size))
        };
        if let Some(icon) = one {
            // SAFETY: a message to our own window, on its own thread. The icon stays until `given` is emptied.
            unsafe { SendMessageW(hwnd.0 as _, WM_SETICON, which as usize, icon) };
            new.push(icon);
        }
    }
    // When Windows has no room for a new one, the old one stays.
    if new.len() < 2 {
        let both = [old, new].concat();
        icons.now().given.insert(w.label().into(), both);
        return;
    }
    icons.now().given.insert(w.label().into(), new);
    for icon in old {
        // SAFETY: ours, and the window has another one now.
        unsafe { DestroyIcon(icon as _) };
    }
}
/// A Mac has one icon for all windows, in the Dock.
#[cfg(target_os = "macos")]
fn window(w: &WebviewWindow) {
    if w.label() != "main" || std::env::var_os("SAVRION_POS").is_some() {
        return;
    }
    let icons = w.state::<Icons>();
    let now = icons.now();
    if let Some(p) = pixels(&now.pixels, now.light, 256) {
        crate::mac_window::dock_icon(p, 256);
    }
}
#[cfg(not(any(windows, target_os = "macos")))]
fn window(w: &WebviewWindow) {
    let icons = w.state::<Icons>();
    let now = icons.now();
    if let Some(p) = pixels(&now.pixels, now.light, 256) {
        let _ = w.set_icon(Image::new(p, 256, 256));
    }
}

#[cfg(windows)]
/// One picture as in an .ico file: from the bottom up, blue first, and then a mask that nothing uses anymore.
fn entry(rgba: &[u8], size: u32) -> Vec<u8> {
    let mask = size.div_ceil(32) * 4 * size;
    let mut out = Vec::with_capacity(40 + rgba.len() + mask as usize);
    for n in [40, size, size * 2] {
        out.extend(n.to_le_bytes());
    }
    out.extend([1, 0, 32, 0]);
    for n in [0, rgba.len() as u32 + mask, 0, 0, 0, 0] {
        out.extend(n.to_le_bytes());
    }
    for row in rgba.chunks_exact(size as usize * 4).rev() {
        for p in row.chunks_exact(4) {
            out.extend([p[2], p[1], p[0], p[3]]);
        }
    }
    out.resize(out.len() + mask as usize, 0);
    out
}

#[cfg(windows)]
const THEME: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";

/// Whether the taskbar is light. Only read. Without the value it's dark, as Windows does.
#[cfg(windows)]
fn light() -> bool {
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (key, name) = (wide(THEME), wide("SystemUsesLightTheme"));
    let (mut value, mut len) = (0u32, 4u32);
    // SAFETY: both names end with a 0, and `len` is the size of `value`.
    let r = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            (&raw mut value).cast(),
            &mut len,
        )
    };
    r == 0 && value != 0
}
#[cfg(not(windows))]
fn light() -> bool {
    false
}

/// Waits for the user to change the colours of Windows. The thread sleeps until Windows wakes it, so it costs nothing.
#[cfg(windows)]
pub fn follow(app: &AppHandle) {
    use windows_sys::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_NOTIFY, REG_NOTIFY_CHANGE_LAST_SET, RegNotifyChangeKeyValue,
        RegOpenKeyExW,
    };
    let app = app.clone();
    std::thread::spawn(move || {
        let name: Vec<u16> = THEME.encode_utf16().chain([0]).collect();
        let mut key: HKEY = std::ptr::null_mut();
        // SAFETY: the name ends with a 0. The key stays open as long as Savrion runs.
        if unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, name.as_ptr(), 0, KEY_NOTIFY, &mut key) } != 0
        {
            return;
        }
        // SAFETY: an open key, and no event, so the call itself waits.
        while unsafe {
            RegNotifyChangeKeyValue(key, 0, REG_NOTIFY_CHANGE_LAST_SET, std::ptr::null_mut(), 0)
        } == 0
        {
            // Windows writes several values in a row.
            std::thread::sleep(std::time::Duration::from_millis(150));
            let (icons, light) = (app.state::<Icons>(), light());
            if std::mem::replace(&mut icons.now().light, light) != light {
                show(&app);
            }
        }
    });
}
#[cfg(not(windows))]
pub fn follow(_: &AppHandle) {}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every size in a colour of its own, the light ones brighter.
    fn both() -> Vec<u8> {
        let mut out = vec![];
        for light in [0u8, 100] {
            for (i, s) in SIZES.into_iter().enumerate() {
                (0..s * s).for_each(|_| out.extend([light + i as u8, 1, 2, 255]));
            }
        }
        out
    }

    #[test]
    fn every_size_is_found_for_both_taskbars() {
        let b = both();
        assert_eq!(b.len(), 2 * SET);
        for (i, s) in SIZES.into_iter().enumerate() {
            for (light, first) in [(false, 0), (true, 100)] {
                let p = pixels(&b, light, s).unwrap();
                assert_eq!(p.len(), (s * s * 4) as usize);
                assert!(p.chunks(4).all(|c| c == [first + i as u8, 1, 2, 255]));
            }
        }
        assert!(pixels(&[], false, 16).is_none() && pixels(&b, false, 17).is_none());
        assert_eq!(
            [16, 17, 28, 40, 65, 400].map(fit),
            [16, 20, 32, 48, 256, 256]
        );
    }

    #[test]
    fn only_a_whole_one_is_taken_from_the_last_time() {
        let dir = tempfile::tempdir().unwrap();
        let has = || !Icons::new(dir.path()).now().pixels.is_empty();
        assert!(!has());
        fs::write(dir.path().join(KEPT), vec![0; SET]).unwrap();
        assert!(!has(), "half of one is none");
        let icons = Icons::new(dir.path());
        icons.now().pixels = both();
        icons.keep();
        assert!(has());
    }

    #[cfg(windows)]
    #[test]
    fn windows_takes_every_size() {
        use windows_sys::Win32::UI::WindowsAndMessaging::DestroyIcon;
        let b = both();
        for s in SIZES {
            let icon = made(pixels(&b, false, s).unwrap(), s).expect("an icon");
            // SAFETY: made just now, and nothing else has it.
            assert!(unsafe { DestroyIcon(icon as _) } != 0);
            // From the bottom up, and blue first.
            let e = entry(pixels(&b, false, s).unwrap(), s);
            assert_eq!(e.len() as u32, 40 + s * s * 4 + s.div_ceil(32) * 4 * s);
            assert_eq!(
                e[40 + 1..44],
                [1, SIZES.iter().position(|x| *x == s).unwrap() as u8, 255]
            );
        }
    }
}
