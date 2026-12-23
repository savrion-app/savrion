//! What differs per system.

use tauri::WebviewWindow;

#[cfg(windows)]
mod here {
    use super::*;
    use crate::crash::Gone;
    use std::sync::{Mutex, OnceLock, PoisonError};
    use tauri::Emitter;
    use webview2_com::Microsoft::Web::WebView2::Win32::*;
    use webview2_com::{ContextMenuRequestedEventHandler, ProcessFailedEventHandler, take_pwstr};
    use windows_core::{Interface, PWSTR};
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        TME_LEAVE, TME_NONCLIENT, TRACKMOUSEEVENT, TrackMouseEvent,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::*;

    /// A page goes on drawing in a window that is minimised, until WebView2 is told.
    pub fn page_visible(window: &WebviewWindow, visible: bool) {
        let _ = window.with_webview(move |v| {
            let level = if visible {
                COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL
            } else {
                COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW
            };
            // SAFETY: calls on the thread of the window, with objects that Tauri keeps alive.
            unsafe {
                let controller = v.controller();
                let _ = controller.SetIsVisible(visible);
                let core = controller
                    .CoreWebView2()
                    .and_then(|c| c.cast::<ICoreWebView2_19>());
                let _ = core.and_then(|c| c.SetMemoryUsageTargetLevel(level));
            }
        });
    }

    /// Never the menu of the browser on a right click: the page makes its own where one fits. In a box to type in, the page lets
    /// the question through to here, and gets what the spelling check would put right (`savrion-spelling`).
    pub fn own_menu(window: &WebviewWindow) {
        let page = window.clone();
        let _ = window.with_webview(move |v| {
            // SAFETY: on the thread of the window, with objects that Tauri keeps alive.
            unsafe {
                let Ok(core) = v.controller().CoreWebView2() else {
                    return;
                };
                let asked = ContextMenuRequestedEventHandler::create(Box::new(move |_, args| {
                    if let Some(args) = args {
                        args.SetHandled(true)?;
                        let wrong = wrong_word(&args);
                        let page = page.clone();
                        // Windows reads a list of words for this. The window doesn't wait for it.
                        std::thread::spawn(move || {
                            let words = wrong.map(|w| crate::spelling::better(&w));
                            let words = words.unwrap_or_default();
                            let _ = page.emit_to(page.label(), "savrion-spelling", words);
                        });
                    }
                    Ok(())
                }));
                let mut token = 0;
                let listens = core
                    .cast::<ICoreWebView2_11>()
                    .and_then(|c| c.add_ContextMenuRequested(&asked, &mut token));
                // Without it the browser would show its own menu.
                let _ = core
                    .Settings()
                    .and_then(|s| s.SetAreDefaultContextMenusEnabled(listens.is_ok()));
            }
        });
    }

    /// The word under the pointer, when the spelling check drew a line under it. WebView2 selects that word, and has lines named
    /// `spellcheck` in its menu then. Those never get their text here, so Windows is asked for the words (`spelling.rs`).
    unsafe fn wrong_word(args: &ICoreWebView2ContextMenuRequestedEventArgs) -> Option<String> {
        // SAFETY: the caller has these from WebView2, on its thread. `take_pwstr` frees each text.
        unsafe {
            let items = args.MenuItems().ok()?;
            let mut n = 0;
            items.Count(&mut n).ok()?;
            let mut names = (0..n).filter_map(|i| {
                let mut name = PWSTR::null();
                items.GetValueAtIndex(i).ok()?.Name(&mut name).ok()?;
                Some(take_pwstr(name))
            });
            if !names.any(|n| n.eq_ignore_ascii_case("spellcheck")) {
                return None;
            }
            let mut word = PWSTR::null();
            let target = args.ContextMenuTarget().ok()?;
            target.SelectionText(&mut word).ok()?;
            Some(take_pwstr(word)).filter(|w| !w.is_empty())
        }
    }

    /// Says when a process of WebView2 crashed that it doesn't start again by itself.
    pub fn on_gone(window: &WebviewWindow, tell: impl Fn(Gone) + Send + 'static) {
        let _ = window.with_webview(move |v| {
            // SAFETY: on the thread of the window, with objects that Tauri keeps alive.
            unsafe {
                let Ok(core) = v.controller().CoreWebView2() else {
                    return;
                };
                let failed = ProcessFailedEventHandler::create(Box::new(move |_, args| {
                    let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND_UNKNOWN_PROCESS_EXITED;
                    if let Some(args) = args {
                        args.ProcessFailedKind(&mut kind)?;
                    }
                    match kind {
                        COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED => {
                            tell(Gone::Everything)
                        }
                        COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED => tell(Gone::Page),
                        _ => {}
                    }
                    Ok(())
                }));
                let mut token = 0;
                let _ = core.add_ProcessFailed(&failed, &mut token);
            }
        });
    }

    // ---------- the snap layouts of Windows 11 above our own maximise button
    //
    // Windows shows them when the mouse rests on a place where the window says "maximise button". The page covers the
    // whole window, so a see-through window of our own lies above the button and says it, like Windows Terminal does.

    /// The numbers of the windows, which Windows checks itself.
    struct Snap {
        area: isize,
        top: isize,
        /// Tells the page: "hover", "press" or "".
        tell: Box<dyn Fn(&str) + Send + Sync>,
        state: &'static str,
    }

    static SNAP: OnceLock<Mutex<Snap>> = OnceLock::new();

    fn snap() -> Option<std::sync::MutexGuard<'static, Snap>> {
        SNAP.get()
            .map(|s| s.lock().unwrap_or_else(PoisonError::into_inner))
    }

    pub fn snap_area(window: &WebviewWindow) {
        let Ok(top) = window.hwnd() else { return };
        let top = top.0 as HWND;
        let page = window.clone();
        let tell = Box::new(move |state: &str| {
            let _ = page.eval(format!(
                "dispatchEvent(new CustomEvent('savrion-snap', {{ detail: '{state}' }}))"
            ));
        });
        let name: Vec<u16> = "SavrionSnapArea\0".encode_utf16().collect();
        // SAFETY: the class and the window belong to this thread, which runs the windows of Tauri.
        let area = unsafe {
            let class = WNDCLASSW {
                lpfnWndProc: Some(area_proc),
                hInstance: GetModuleHandleW(std::ptr::null()),
                lpszClassName: name.as_ptr(),
                ..std::mem::zeroed()
            };
            RegisterClassW(&class);
            let area = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_NOREDIRECTIONBITMAP,
                name.as_ptr(),
                std::ptr::null(),
                WS_CHILD,
                0,
                0,
                0,
                0,
                top,
                std::ptr::null_mut(),
                class.hInstance,
                std::ptr::null(),
            );
            // Fully transparent, but the mouse still finds it.
            SetLayeredWindowAttributes(area, 0, 255, LWA_ALPHA);
            area
        };
        if !area.is_null() {
            let _ = SNAP.set(Mutex::new(Snap {
                area: area as isize,
                top: top as isize,
                tell,
                state: "",
            }));
        }
    }

    /// Where the page has its maximise button, in pixels of the window. Zero: it has none now.
    pub fn place_snap_area(x: i32, y: i32, width: i32, height: i32) {
        let Some(s) = snap() else { return };
        // SAFETY: our own window, on the thread of the windows.
        unsafe {
            if width <= 0 || height <= 0 {
                ShowWindow(s.area as HWND, SW_HIDE);
            } else {
                SetWindowPos(
                    s.area as HWND,
                    HWND_TOP,
                    x,
                    y,
                    width,
                    height,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
            }
        }
    }

    fn show_state(state: &'static str) {
        if let Some(mut s) = snap()
            && s.state != state
        {
            s.state = state;
            (s.tell)(state);
        }
    }

    unsafe extern "system" fn area_proc(area: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        match message {
            WM_NCHITTEST => HTMAXBUTTON as LRESULT,
            WM_NCMOUSEMOVE => {
                let mut track = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE | TME_NONCLIENT,
                    hwndTrack: area,
                    dwHoverTime: 0,
                };
                // SAFETY: a struct of the right size, for our own window.
                unsafe { TrackMouseEvent(&mut track) };
                if snap().is_some_and(|s| s.state != "press") {
                    show_state("hover");
                }
                0
            }
            WM_NCMOUSELEAVE => {
                show_state("");
                0
            }
            WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK => {
                show_state("press");
                0
            }
            WM_NCLBUTTONUP => {
                let pressed = snap().is_some_and(|s| s.state == "press");
                show_state("hover");
                let top = snap().map(|s| s.top as HWND);
                if let (true, Some(top)) = (pressed, top) {
                    // SAFETY: the window of Savrion, which owns this one.
                    unsafe {
                        let how = if IsZoomed(top) != 0 {
                            SW_RESTORE
                        } else {
                            SW_MAXIMIZE
                        };
                        ShowWindow(top, how);
                    }
                }
                0
            }
            // A right click opens the menu of the window, as on a real button.
            WM_NCRBUTTONUP => {
                let top = snap().map(|s| s.top as HWND);
                // SAFETY: as above.
                top.map_or(0, |top| unsafe {
                    DefWindowProcW(top, WM_NCRBUTTONUP, HTCAPTION as WPARAM, l)
                })
            }
            // SAFETY: what Windows gave us, unchanged.
            _ => unsafe { DefWindowProcW(area, message, w, l) },
        }
    }

    /// What another start of Savrion needs to find this window.
    pub fn name(window: &WebviewWindow) -> String {
        format!(
            "{} {}",
            std::process::id(),
            window.hwnd().map_or(0, |h| h.0 as isize)
        )
    }

    /// False: there is no such window.
    pub fn bring_to_front(name: &str) -> bool {
        let Some((Ok(process), Ok(window))) = name
            .split_once(' ')
            .map(|(p, w)| (p.parse::<u32>(), w.parse::<isize>()))
        else {
            return false;
        };
        // SAFETY: Windows checks the number of the window itself, and we check that it still belongs to Savrion.
        unsafe {
            let window = window as *mut _;
            let mut owner = 0;
            GetWindowThreadProcessId(window, &mut owner);
            if owner == process {
                if IsIconic(window) != 0 {
                    ShowWindowAsync(window, SW_RESTORE);
                } else if IsWindowVisible(window) == 0 {
                    // Closed to the tray.
                    ShowWindowAsync(window, SW_SHOW);
                }
                SetForegroundWindow(window);
            }
            owner == process
        }
    }
}

#[cfg(not(windows))]
mod here {
    use super::*;

    pub fn page_visible(_: &WebviewWindow, _: bool) {}

    pub fn name(_: &WebviewWindow) -> String {
        String::new()
    }

    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    pub fn bring_to_front(_: &str) -> bool {
        true
    }

    pub fn own_menu(_: &WebviewWindow) {}

    /// Says when the program of WebKit that draws the page crashed, or was stopped for its memory.
    #[cfg(target_os = "linux")]
    pub fn on_gone(window: &WebviewWindow, tell: impl Fn(crate::crash::Gone) + Send + 'static) {
        use webkit2gtk::{WebProcessTerminationReason, WebViewExt};
        let _ = window.with_webview(move |v| {
            v.inner().connect_web_process_terminated(move |_, why| {
                // `TerminatedByApi`: this program ended it itself.
                if why != WebProcessTerminationReason::TerminatedByApi {
                    tell(crate::crash::Gone::Page);
                }
            });
        });
    }

    /// A Mac says it once for all windows: `on_web_content_process_terminate` in main.rs.
    #[cfg(not(target_os = "linux"))]
    pub fn on_gone(_: &WebviewWindow, _: impl Fn(crate::crash::Gone) + Send + 'static) {}

    pub fn snap_area(_: &WebviewWindow) {}

    pub fn place_snap_area(_: i32, _: i32, _: i32, _: i32) {}
}

pub use here::*;
