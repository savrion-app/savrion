//! The window. Shows the page from `ui/dist` and connects it with the engine, which goes on when the window closes.
//!
//! `--tray` starts without a window (see startup.rs). `--fake` is passed on to the engine. `SAVRION_POS=x,y` is for tests: it opens there and leaves the focus alone.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod browser;
mod chats;
mod clock;
mod crash;
mod dictation;
mod editors;
mod files;
#[path = "../../../crates/engine/src/format.rs"]
mod format;
#[path = "../../../crates/engine/src/frame.rs"]
mod frame;
#[path = "../../../crates/engine/src/hidden.rs"]
mod hidden;
mod icon;
mod link;
#[cfg(target_os = "linux")]
mod linux_desktop;
#[cfg(target_os = "linux")]
mod linux_drawing;
#[cfg(target_os = "linux")]
mod linux_notify;
#[cfg(target_os = "linux")]
mod linux_reopen;
#[cfg(target_os = "macos")]
mod mac_menu;
#[cfg(target_os = "macos")]
mod mac_notify;
#[cfg(target_os = "macos")]
mod mac_profile;
#[cfg(target_os = "macos")]
mod mac_quit;
#[cfg(target_os = "macos")]
mod mac_reopen;
#[cfg(target_os = "macos")]
mod mac_window;
mod news;
mod old_engine;
#[cfg(any(target_os = "macos", test))]
mod older_mac;
#[path = "../../../crates/engine/src/place.rs"]
mod place;
mod quitting;
mod screen;
mod see;
mod shell;
mod sound;
mod sounds;
#[cfg(windows)]
mod spelling;
mod startup;
mod system;
#[cfg(windows)]
mod toast;
mod update;

use news::Outside;
use screen::{Area, Kept, Screen};
use std::fs::{self, File};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::{Mutex, PoisonError};
use tauri::webview::{Color, NewWindowResponse};
use tauri::{
    Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder, WindowEvent,
};
use tauri_plugin_opener::OpenerExt;

struct Remembered {
    file: PathBuf,
    kept: Mutex<Option<Kept>>,
}

/// Under Wayland the system places the windows. Read by the window's own thread when it begins, see `open`.
static WAYLAND: std::sync::LazyLock<bool> = std::sync::LazyLock::new(|| {
    #[cfg(target_os = "linux")]
    return linux_desktop::wayland();
    #[cfg(not(target_os = "linux"))]
    false
});

fn startup_problem(text: &str) {
    #[cfg(unix)]
    {
        let _ = seam(text);
        no_start(text);
    }
    #[cfg(windows)]
    if seam(text).is_none() {
        use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MessageBoxW};
        let message: Vec<_> = text.encode_utf16().chain([0]).collect();
        let title: Vec<_> = "Savrion".encode_utf16().chain([0]).collect();
        // SAFETY: both zero-terminated buffers live until the dialog closes.
        unsafe {
            MessageBoxW(
                std::ptr::null_mut(),
                message.as_ptr(),
                title.as_ptr(),
                MB_ICONERROR,
            );
        }
    }
}

/// Before Tauri runs there is no window for this. Ask the system for a dialog,
/// so starting from the desktop doesn't fail without a word.
#[cfg(unix)]
fn no_start(text: &str) {
    eprintln!("{text}");
    // Tests run off screen and never open a window.
    if std::env::var_os("SAVRION_POS").is_some() {
        return;
    }
    let shown = |program: &str, args: &[&str]| hidden::command(program).args(args).status().is_ok();
    #[cfg(target_os = "macos")]
    let _ = shown(
        "osascript",
        &[
            "-e",
            "on run argv",
            "-e",
            "display alert \"Savrion can’t start\" message (item 1 of argv) as critical",
            "-e",
            "end run",
            text,
        ],
    );
    #[cfg(target_os = "linux")]
    if linux_desktop::message(text) {
        return;
    }
    #[cfg(not(target_os = "macos"))]
    let _ = shown(
        "zenity",
        &[
            "--error",
            "--no-markup",
            "--title=Savrion",
            format!("--text={text}").as_str(),
        ],
    ) || shown("kdialog", &["--title", "Savrion", "--error", text])
        || shown("notify-send", &["Savrion can’t start", text]);
}

fn main() {
    // The helper of an update on macOS and Linux: it waits until Savrion is gone, then swaps the new version in. No window.
    #[cfg(unix)]
    {
        let args: Vec<String> = std::env::args().skip(1).collect();
        if args.first().map(String::as_str) == Some(update::FINISH) {
            std::process::exit(update::finish(&args[1..]));
        }
        // The part of a .deb update that runs as root, started by pkexec. Before anything reads a setting of the user.
        if args.first().map(String::as_str) == Some(update::ROOT) {
            std::process::exit(update::install_as_root());
        }
    }
    #[cfg(target_os = "macos")]
    if !older_mac::goes_on() {
        return;
    }
    #[cfg(unix)]
    if let Err(why) = place::checked_data() {
        no_start(&why);
        std::process::exit(1);
    }
    let data = place::data();
    // A launcher may repeat our main profile in the environment. WebView2
    // would then force the page browser into it too, despite its own path.
    #[cfg(windows)]
    if std::env::var_os("WEBVIEW2_USER_DATA_FOLDER")
        .is_some_and(|p| std::path::Path::new(&p) == data.join("webview"))
    {
        // SAFETY: Windows supports environment changes. Do this before
        // starting Tauri or any child, within this process only.
        unsafe { std::env::remove_var("WEBVIEW2_USER_DATA_FOLDER") };
    }
    let says = |what: &str| std::env::args().skip(1).any(|a| a == what);
    let (quiet, at_start) = (says(startup::QUIET), startup::kept(&data));
    if let (Some(k), Ok(exe)) = (&at_start, startup::program()) {
        if says(startup::CLEAN) {
            let _ = startup::set(&**k, &exe, false);
            return;
        }
        startup::follow(&**k, &exe);
    }
    #[cfg(not(unix))]
    let _ = fs::create_dir_all(&data);
    #[cfg(target_os = "macos")]
    let profile = match mac_profile::Profile::new(&data) {
        Ok(profile) => profile,
        Err(why) => {
            no_start(&format!(
                "Savrion couldn't open a separate window profile. {why}"
            ));
            std::process::exit(1);
        }
    };
    let name = data.join("window.name");
    // One window per account. Windows gives the lock back when this process ends, however it ends.
    let Ok(one) = File::options()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(data.join("window.lock"))
    else {
        return startup_problem(
            "Savrion can't open its data folder. Check your permissions and try again.",
        );
    };
    #[cfg(target_os = "linux")]
    let reopen = linux_reopen::watch(&data);
    #[cfg(target_os = "macos")]
    let reopen = test_place().is_none().then(|| mac_reopen::watch(&one));
    if one.try_lock().is_err() {
        if quiet {
            return;
        }
        #[cfg(target_os = "linux")]
        let restored = linux_reopen::request(&one).is_ok();
        #[cfg(target_os = "macos")]
        let restored = test_place().is_none() && mac_reopen::request(&one).is_ok();
        #[cfg(not(any(target_os = "linux", target_os = "macos")))]
        let restored = system::bring_to_front(&fs::read_to_string(&name).unwrap_or_default());
        if restored {
            return;
        }
        // No window has it, so it can be setup, which is done in a moment.
        if !update::at_work(&data) || !waits_for(&one) {
            return;
        }
    }
    #[cfg(windows)]
    if let Some(program) = std::env::current_exe()
        .ok()
        .as_deref()
        .and_then(|p| p.parent())
        && update::mend(program).is_err()
    {
        return startup_problem(
            "Savrion couldn't finish restoring the previous version. Close any programs using its files and open Savrion again.",
        );
    }

    let file = data.join("window.json");
    let pictures = data.clone();
    let kept = fs::read(&file)
        .ok()
        .and_then(|json| serde_json::from_slice(&json).ok());
    let builder = tauri::Builder::default();
    #[cfg(target_os = "macos")]
    let builder = mac_menu::install(builder);
    // The program of WebKit that draws a page is gone. Tauri would load it again at once and without end.
    #[cfg(target_os = "macos")]
    let builder = builder.on_web_content_process_terminate(|page| {
        let Some(w) = page.app_handle().get_webview_window(page.label()) else {
            return;
        };
        match w.label() {
            "main" => crash::gone(&w, crash::Gone::Page),
            _ => chats::gone(&w, crash::Gone::Page),
        }
    });
    builder
        .plugin(tauri_plugin_dialog::init())
        // On Windows it reaches frames as well (see `SNAP`), so what knows the way to our commands leaves them out by itself.
        .invoke_system(include_str!(concat!(env!("OUT_DIR"), "/ipc.js")))
        // Its script would take the click on a link of a web page before see/page.js does. The page and `on_new_window` open links.
        .plugin(
            tauri_plugin_opener::Builder::new()
                .open_js_links_on_click(false)
                .build(),
        )
        .manage(link::Link::new())
        .manage(shell::Later::default())
        .manage(icon::Icons::new(&data))
        .manage(crash::new(Some(one)))
        .manage(chats::Chats::new(&data))
        .manage(update::Updates::new(&data))
        .manage(dictation::Dictation::new(&data))
        .manage(Remembered {
            file,
            kept: Mutex::new(kept),
        })
        .invoke_handler(tauri::generate_handler![
            link::attach,
            link::send,
            crash::came_back,
            sounds::notification_sounds,
            sounds::news_sound,
            snap_area,
            #[cfg(target_os = "macos")]
            mac_window::title_bar,
            #[cfg(target_os = "macos")]
            mac_window::title_pressed,
            show_in_folder,
            open_in_editor,
            editors::editors,
            pick_files,
            save_picture,
            see::see_file,
            see::see_page,
            save_text,
            data_folder,
            clock::clock_hours,
            starts_with_windows,
            start_with_windows,
            icon::app_icon,
            browser::browser,
            chats::windows,
            update::updates,
            dictation::dictation,
            dictation::dictation_listen,
            dictation::dictation_sound
        ])
        // Pictures for the page, from what was pasted and from where the tasks work. Read only.
        .register_asynchronous_uri_scheme_protocol("pic", move |at, request, responder| {
            let (data, path) = (pictures.clone(), request.uri().path().to_owned());
            let get = request.method() == tauri::http::Method::GET;
            let app = at.app_handle().clone();
            let range = request.headers().get("range");
            let range = range.and_then(|r| r.to_str().ok()).map(String::from);
            std::thread::spawn(move || {
                let found = files::picture(&data, &path, |task| {
                    app.try_state::<link::Link>()?.task_folder(&data, task)
                })
                .filter(|_| get);
                let response = match found {
                    // A player asks for a part when the user goes to another moment.
                    Some((bytes, kind @ "audio/mpeg")) => {
                        sound::answer(bytes, kind, range.as_deref())
                    }
                    Some((bytes, kind)) => {
                        let r = tauri::http::Response::builder()
                            .header("Content-Type", kind)
                            .header("X-Content-Type-Options", "nosniff")
                            .header("Cache-Control", "no-store")
                            // Only our own page may read what is in it, to copy it.
                            .header("Access-Control-Allow-Origin", files::OUR_PAGE);
                        let r = match kind {
                            files::SVG => r.header("Content-Security-Policy", files::SVG_RULES),
                            _ => r,
                        };
                        r.body(bytes)
                    }
                    None => tauri::http::Response::builder().status(404).body(vec![]),
                };
                if let Ok(response) = response {
                    responder.respond(response);
                }
            });
        })
        // A page that is read again has forgotten that it was listening. Only the window itself comes here, not its frames.
        .on_page_load(|page, load| {
            if let tauri::webview::PageLoadEvent::Started = load.event() {
                dictation::leave(page.app_handle(), page.label());
            }
        })
        // PDF and web pages in a frame, sound and film. See see.rs.
        .manage(see::Pages::default())
        .register_asynchronous_uri_scheme_protocol("doc", |at, request, responder| {
            let app = at.app_handle().clone();
            std::thread::spawn(move || responder.respond(see::answer(&app, &request, false)));
        })
        .register_asynchronous_uri_scheme_protocol("run", |at, request, responder| {
            let app = at.app_handle().clone();
            std::thread::spawn(move || responder.respond(see::answer(&app, &request, true)));
        })
        .setup(move |app| {
            #[cfg(target_os = "macos")]
            app.manage(profile);
            #[cfg(target_os = "macos")]
            mac_quit::begin(app.handle());
            let test = test_place().is_some();
            app.state::<link::Link>().begin(app.handle());
            let window = open(app, &data, kept, quiet)?;
            let _ = fs::write(&name, system::name(&window));
            system::own_menu(&window);
            let w = window.clone();
            system::on_gone(&window, move |what| crash::gone(&w, what));
            system::snap_area(&window);
            // Tests see what would be shown in a file, and nothing appears on the screen.
            let outside: Option<Arc<dyn Outside>> = if test {
                Some(Arc::new(shell::Seam(data.join("outside.txt"))))
            } else {
                shell::Real::new(app.handle()).map(|r| Arc::new(r) as Arc<dyn Outside>)
            };
            icon::show(app.handle());
            icon::follow(app.handle());
            // On Mac a Dock click can restore the main window even without a menu bar icon.
            let closes_to_tray = cfg!(target_os = "macos") || outside.is_some();
            #[cfg(target_os = "linux")]
            let closes_to_tray = linux_reopen::listen(app.handle(), reopen) && closes_to_tray;
            if quiet {
                // A quiet start needs somewhere to restore the window from.
                match closes_to_tray {
                    true => system::page_visible(&window, false),
                    false => shell::show(app.handle()),
                }
                #[cfg(target_os = "linux")]
                if closes_to_tray && !test {
                    shell::show_without_a_tray(app.handle());
                }
            }
            // Without a tray there are still notifications.
            #[cfg(not(windows))]
            let outside = outside.or_else(|| {
                Some(Arc::new(shell::Notify(app.handle().clone())) as Arc<dyn Outside>)
            });
            if let Some(o) = &outside {
                app.state::<link::Link>().outside(o.clone());
            }
            #[cfg(target_os = "macos")]
            if !test {
                shell::begin_notifications(app.handle());
            }
            update::begin(app.handle());
            let told = data.join("closed.once");
            let w = window.clone();
            // Agents go on, and the window comes back from the tray or Dock.
            let away = {
                let w = w.clone();
                move || {
                    let _ = w.hide();
                    system::page_visible(&w, false);
                    if !told.exists()
                        && fs::write(&told, "").is_ok()
                        && let Some(o) = &outside
                    {
                        o.still_here();
                    }
                }
            };
            window.on_window_event(move |e| {
                #[cfg(target_os = "linux")]
                if let (WindowEvent::CloseRequested { api, .. }, false) = (e, test) {
                    api.prevent_close();
                    match closes_to_tray {
                        true => shell::hide_or_quit(w.app_handle(), away.clone()),
                        false => shell::act(w.app_handle(), "quit|"),
                    }
                    return on_event(&w, e);
                }
                if let (WindowEvent::CloseRequested { api, .. }, true) = (e, closes_to_tray) {
                    api.prevent_close();
                    away();
                }
                if let WindowEvent::DragDrop(tauri::DragDropEvent::Drop { paths, .. }) = e {
                    dropped(&w, paths);
                }
                // The window is on a screen with another scale, so another size fits better.
                if let WindowEvent::ScaleFactorChanged { .. } = e {
                    icon::show(w.app_handle());
                }
                on_event(&w, e)
            });
            #[cfg(target_os = "macos")]
            if let Some(events) = reopen
                && events
                    .and_then(|queue| mac_reopen::listen(app.handle(), queue))
                    .is_err()
            {
                eprintln!("Use the Dock to reopen Savrion on this Mac.");
            }
            Ok(())
        })
        .build(tauri::generate_context!())
        .unwrap_or_else(|e| {
            #[cfg(unix)]
            no_start(&format!("The window can't open. {e}"));
            panic!("the window can't open: {e:?}")
        })
        .run(|_app, _event| {
            if let (tauri::RunEvent::Exit, Some(d)) =
                (&_event, _app.try_state::<dictation::Dictation>())
            {
                d.quit();
            }
            #[cfg(target_os = "macos")]
            {
                let app = _app;
                if let tauri::RunEvent::Reopen {
                    has_visible_windows,
                    ..
                } = _event
                    && test_place().is_none()
                    && mac_menu::restore(app, has_visible_windows)
                {
                    shell::show(app);
                }
                // The end of the session goes through applicationWillTerminate in the native runtime.
                // Exit is the last synchronous notification. A prompt here would arrive too late, so mac_quit.rs has it.
                if let tauri::RunEvent::Exit = _event {
                    chats::keep_on_exit(app);
                }
            }
        });
}

/// At most two minutes, as long as setup itself waits.
fn waits_for(lock: &File) -> bool {
    (0..600).any(|_| {
        std::thread::sleep(std::time::Duration::from_millis(200));
        lock.try_lock().is_ok()
    })
}

/// Tests open their windows there, out of sight, and leave the focus alone.
fn test_place() -> Option<(i32, i32)> {
    let place = std::env::var("SAVRION_POS").ok()?;
    let (x, y) = place.split_once(',')?;
    Some((x.parse().ok()?, y.parse().ok()?))
}

/// Dropped pictures are kept before the page hears of them, so it can show them. Only the window they fell on hears it.
fn dropped(w: &WebviewWindow, paths: &[PathBuf]) {
    let (w, paths) = (w.clone(), paths.to_vec());
    std::thread::spawn(move || {
        let me = w.label();
        // One folder is said apart: a chat without one can work in it.
        if let [one] = paths.as_slice()
            && one.is_dir()
        {
            let _ = w.emit_to(me, "dropped_folder", one.to_string_lossy());
            return;
        }
        let _ = w.emit_to(me, "dropped", files::keep_chosen(&place::data(), &paths));
    });
}

fn open(
    app: &tauri::App,
    data: &std::path::Path,
    kept: Option<Kept>,
    quiet: bool,
) -> tauri::Result<WebviewWindow> {
    let test = test_place();
    let (new, other) = (app.handle().clone(), app.handle().clone());
    let (width, height) = screen::SMALLEST;
    let window = WebviewWindowBuilder::new(app, "main", WebviewUrl::default())
        .title("Savrion")
        .decorations(false)
        // Print, reload, find, caret browsing and the zoom of the browser. The page has its own keys.
        .browser_accelerator_keys(false)
        .initialization_script(SNAP)
        .background_color(Color(0x13, 0x14, 0x16, 255))
        .min_inner_size(width, height)
        // It's put in the right place first.
        .visible(false)
        .focused(test.is_none())
        .skip_taskbar(test.is_some())
        .data_directory(data.join("webview"));
    #[cfg(unix)]
    let window = window.initialization_script(crash::PLAIN);
    #[cfg(target_os = "macos")]
    let window = mac_window::native(app.state::<mac_profile::Profile>().apply(window));
    let window = window
        // A link never replaces the interface. It opens in the normal browser.
        .on_navigation(move |url| {
            if crash::button(&new, url) {
                return false;
            }
            // The frame of a visual in an answer (ui/src/visual.ts). Mac and Linux ask here for a frame too.
            if url.as_str() == "about:srcdoc" {
                return true;
            }
            let ours = url.scheme() == "tauri"
                || url.host_str() == Some("tauri.localhost")
                || see::is_frame(url);
            if !ours {
                open_link(&new, url);
            }
            ours
        })
        .on_new_window(move |url, _| {
            open_link(&other, &url);
            NewWindowResponse::Deny
        })
        .on_permission_request(|page, kind| dictation::allow(&page, kind))
        .build()?;
    #[cfg(target_os = "linux")]
    linux_drawing::ready(&window);
    dictation::ready(&window);
    std::sync::LazyLock::force(&WAYLAND);
    #[cfg(target_os = "macos")]
    mac_window::begin(&window);

    let screens: Vec<Screen> = window.available_monitors()?.iter().map(to_screen).collect();
    let main = window
        .primary_monitor()?
        .as_ref()
        .map(to_screen)
        .or(screens.first().copied());
    if let Some(main) = main {
        let mut a = screen::open(kept.as_ref(), main, &screens);
        if let Some((x, y)) = test {
            (a.x, a.y) = (x, y);
        }
        // First to the right screen, because that decides the scaling, and that changes the size and the place.
        let place = PhysicalPosition::new(a.x, a.y);
        window.set_position(place)?;
        window.set_size(PhysicalSize::new(a.width, a.height))?;
        window.set_position(place)?;
    }
    let large = kept.is_some_and(|k| k.maximised) && test.is_none();
    if quiet {
        // Making it large would show it, so that waits until the user asks for it.
        app.state::<shell::Later>()
            .0
            .store(large, std::sync::atomic::Ordering::SeqCst);
        return Ok(window);
    }
    if large {
        window.maximize()?;
    }
    window.show()?;
    Ok(window)
}

/// Tells the window where the maximise button of the page is, and shows the mouse on it, because the window covers it
/// to get the snap layouts of Windows. `data-snap` marks the button; without it, the middle one of the window buttons.
/// WebView2 gives a start script to every frame too, whatever Tauri is asked for (wry 0.58). A web page in one has no say in this.
const SNAP: &str = r#"(() => {
  if (window !== window.top) return
  const find = () => document.querySelector('[data-snap]') ?? document.querySelector('.wins > .win:nth-child(2)')
  let last = '', queued = false
  const look = () => {
    queued = false
    const b = find(), r = b?.getBoundingClientRect(), d = devicePixelRatio
    const box = r && r.width > 0 ? [r.left * d, r.top * d, r.width * d, r.height * d].map(Math.round) : [0, 0, 0, 0]
    if (box.join() === last) return
    last = box.join()
    window.__TAURI_INTERNALS__?.invoke('snap_area', { x: box[0], y: box[1], width: box[2], height: box[3] })
  }
  const soon = () => { if (!queued) { queued = true; requestAnimationFrame(look) } }
  addEventListener('resize', soon)
  // Another screen with another scale doesn't always resize the page.
  const scale = () => matchMedia(`(resolution: ${devicePixelRatio}dppx)`).addEventListener('change', () => { soon(); scale() }, { once: true })
  scale()
  addEventListener('DOMContentLoaded', () => {
    new MutationObserver(soon).observe(document.body, { childList: true, subtree: true })
    const style = document.createElement('style')
    style.textContent = '[data-snap-state=hover], [data-snap-state=press] { background: var(--h); color: var(--t) }'
    document.head.append(style)
    soon()
  })
  addEventListener('savrion-snap', (e) => { const b = find(); if (b) b.dataset.snapState = e.detail })
})()"#;

/// Where the page has its maximise button now, in pixels of the window. Windows shows its snap layouts there.
/// Explorer at a file or folder of a project, or of a task's copy, with it selected. `path` goes from the top of that
/// folder; without it the folder itself opens. Nothing outside these, and no link that leads out.
/// Where Savrion keeps its data, so the page can tell its own pictures by their path.
#[tauri::command]
fn data_folder() -> String {
    place::data().to_string_lossy().into_owned()
}

/// Null: this system can't do it.
#[tauri::command]
fn starts_with_windows() -> Option<bool> {
    startup::kept(&place::data()).map(|k| startup::on(&*k))
}

#[tauri::command]
fn start_with_windows(on: bool) -> Result<(), String> {
    let k = startup::kept(&place::data()).ok_or("This system can’t do that yet")?;
    let exe = startup::program().map_err(|e| e.to_string())?;
    startup::set(&*k, &exe, on)
}

/// The + button: the user picks files in the dialog of Windows. Pictures come back kept in our own folder (see
/// `files::keep_chosen`), so the page can show them.
#[tauri::command]
async fn pick_files(app: tauri::AppHandle) -> Vec<String> {
    use tauri_plugin_dialog::DialogExt;
    let pick = move || {
        let picked = app
            .dialog()
            .file()
            .blocking_pick_files()
            .unwrap_or_default();
        let paths: Vec<PathBuf> = picked
            .into_iter()
            .filter_map(|p| p.into_path().ok())
            .collect();
        files::keep_chosen(&place::data(), &paths)
    };
    tauri::async_runtime::spawn_blocking(pick)
        .await
        .unwrap_or_default()
}

/// Save as for a picture that the page shows. `src`: its address, judged again the way it was to show it. Where it goes is
/// only what the user picks in the dialog, never something the page says. Gives the name it got; null when they cancel.
#[tauri::command]
async fn save_picture(
    src: tauri::Url,
    window: WebviewWindow,
) -> Result<Option<String>, protocol::Problem> {
    use tauri_plugin_dialog::DialogExt;
    let no = |text: &str, detail: Option<String>| protocol::Problem {
        kind: protocol::ProblemKind::Other,
        text: text.into(),
        detail,
    };
    let save = move || {
        let (app, data) = (window.app_handle(), place::data());
        let found = files::picture(&data, src.path(), |task| {
            app.try_state::<link::Link>()?.task_folder(&data, task)
        });
        let (Some((bytes, _)), Some(name)) = (found, files::name_in(src.path())) else {
            return Err(no("This picture isn't there anymore.", None));
        };
        if let Some(seen) = seam(&format!("save {name}")) {
            return seen.map(|()| Some(name));
        }
        let kind = std::path::Path::new(&name)
            .extension()
            .and_then(|e| e.to_str());
        let dialog = app.dialog().file().set_parent(&window);
        let to = dialog
            .add_filter("Picture", &[kind.unwrap_or_default()])
            .set_file_name(&name)
            .blocking_save_file()
            .and_then(|p| p.into_path().ok());
        let Some(to) = to else { return Ok(None) };
        files::put(&bytes, &to).map_err(|e| {
            let text = "Savrion can't save it there. Is the file open in another program?";
            no(text, Some(e.to_string()))
        })?;
        Ok(to.file_name().map(|n| n.to_string_lossy().into_owned()))
    };
    tauri::async_runtime::spawn_blocking(save)
        .await
        .unwrap_or_else(|e| Err(no("The picture couldn't be saved.", Some(e.to_string()))))
}

/// Save as for a text that the page made, such as a whole chat. Where it goes is only what the user picks in the dialog of the
/// system, which also asks before it replaces a file. `name`: what the dialog starts with. Gives the name it got; null when
/// they cancel.
#[tauri::command]
async fn save_text(
    name: String,
    text: String,
    window: WebviewWindow,
) -> Result<Option<String>, protocol::Problem> {
    use tauri_plugin_dialog::DialogExt;
    let no = |text: &str, detail: Option<String>| protocol::Problem {
        kind: protocol::ProblemKind::Other,
        text: text.into(),
        detail,
    };
    let save = move || {
        // Only a name: a path here would open the dialog in a folder that the page chose.
        let name = files::only_name(&name);
        if let Some(seen) = seam(&format!("save {name}")) {
            return seen.map(|()| Some(name));
        }
        let dialog = window.app_handle().dialog().file().set_parent(&window);
        let to = dialog
            .add_filter("Markdown", &["md"])
            .set_file_name(&name)
            .blocking_save_file()
            .and_then(|p| p.into_path().ok());
        let Some(to) = to else { return Ok(None) };
        files::put(text.as_bytes(), &to).map_err(|e| {
            let text = "Savrion can't save it there. Is the file open in another program?";
            no(text, Some(e.to_string()))
        })?;
        Ok(to.file_name().map(|n| n.to_string_lossy().into_owned()))
    };
    tauri::async_runtime::spawn_blocking(save)
        .await
        .unwrap_or_else(|e| Err(no("The file couldn't be saved.", Some(e.to_string()))))
}

#[tauri::command]
fn show_in_folder(
    project: Option<String>,
    task: Option<String>,
    path: Option<String>,
    link: tauri::State<'_, link::Link>,
    app: tauri::AppHandle,
) -> Result<(), protocol::Problem> {
    let no = |text: &str| protocol::Problem {
        kind: protocol::ProblemKind::Other,
        text: text.into(),
        detail: None,
    };
    let top = match (project, task) {
        (Some(p), None) => link.project_folder(&p).map(PathBuf::from),
        (None, Some(t)) => link.task_folder(&place::data(), &t),
        _ => None,
    };
    let top = top.ok_or_else(|| no("This project or task isn't there."))?;
    // Explorer only points at a file. Opened is only a folder, never something that could run.
    let found = match path.as_deref().filter(|p| !p.trim().is_empty()) {
        Some(p) => files::find(&top, p),
        None => top.canonicalize().ok().filter(|t| t.is_dir()),
    };
    let found = found.ok_or_else(|| no("This file isn't there anymore."))?;
    if let Some(seen) = seam(&format!("show {}", found.display())) {
        return seen;
    }
    let shown = if path.is_some() {
        app.opener().reveal_item_in_dir(&found)
    } else {
        app.opener()
            .open_path(found.to_string_lossy(), None::<&str>)
    };
    shown.map_err(|e| protocol::Problem {
        kind: protocol::ProblemKind::Other,
        text: format!("{FILES} can't open this."),
        detail: Some(e.to_string()),
    })
}

/// What shows files on this system.
const FILES: &str = if cfg!(windows) {
    "Explorer"
} else if cfg!(target_os = "macos") {
    "Finder"
} else {
    "The file manager"
};

/// Tests see what would open in a file, and nothing opens on the screen. None: this is no test.
pub fn seam(line: &str) -> Option<Result<(), protocol::Problem>> {
    use std::io::Write;
    std::env::var_os("SAVRION_POS")?;
    let broke = |e: std::io::Error| protocol::Problem {
        kind: protocol::ProblemKind::Other,
        text: "Savrion can't write in its own folder.".into(),
        detail: Some(e.to_string()),
    };
    let written = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(place::data().join("outside.txt"))
        .and_then(|mut f| f.write_all(format!("{line}\n").as_bytes()));
    Some(written.map_err(broke))
}

/// A file of a task's copy in the user's own editor, or else the program that Windows opens it with. Nothing outside the
/// copy, and no link that leads out. `own`: rather in the file's own program. `with`: the id of the editor that the user
/// chose, or `windows` for none. `line` and `column`, counted from 1: where to open it, when the editor can go there. Older
/// pages leave them out.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
fn open_in_editor(
    task: String,
    path: String,
    own: Option<bool>,
    with: Option<String>,
    line: Option<u32>,
    column: Option<u32>,
    link: tauri::State<'_, link::Link>,
    app: tauri::AppHandle,
) -> Result<(), protocol::Problem> {
    let no = |text: &str, detail: Option<String>| protocol::Problem {
        kind: protocol::ProblemKind::Other,
        text: text.into(),
        detail,
    };
    let gone = || no("This file isn't there anymore.", None);
    let top = link.task_folder(&place::data(), &task).ok_or_else(gone)?;
    // A page that was made is there to be looked at: in the browser, and a letter in Word. Not in an editor for code.
    if own == Some(true)
        && let Some(found) = files::own_program(&top, &path)
    {
        if let Some(seen) = seam(&format!("own {}", found.display())) {
            return seen;
        }
        return app
            .opener()
            .open_path(found.to_string_lossy(), None::<&str>)
            .map_err(|e| no("No program opens this file.", Some(e.to_string())));
    }
    let how = files::opening(&top, &path).ok_or_else(gone)?;
    let found = how.path();
    let kind = match how {
        files::Opening::Plain(_) => "plain",
        files::Opening::Notepad(_) => "notepad",
        files::Opening::Folder(_) => "folder",
    };
    let at = editors::At::new(line, column);
    let place = match at {
        Some(editors::At {
            line,
            column: Some(c),
        }) => format!(" at {line}:{c}"),
        Some(at) => format!(" at {}", at.line),
        None => String::new(),
    };
    if let Some(seen) = seam(&format!("edit {kind} {}{place}", found.display())) {
        return seen;
    }
    // An editor only shows a file, whatever its kind, unless the file tells the editor what to run.
    if with.as_deref() != Some("windows")
        && !files::editor_special(&top, found)
        && !files::not_text(found)
        && let Some(editor) =
            editors::chosen(editors::all(&editors::Places::here()), with.as_deref())
        && let Some(mut open) = editor.command(found, at)
        && open.spawn().is_ok()
    {
        return Ok(());
    }
    let failed = |e: String| no("No program opens this file.", Some(e));
    let notepad = std::env::var_os("SystemRoot")
        .map(|r| PathBuf::from(r).join(r"System32\notepad.exe"))
        .filter(|n| n.is_absolute() && n.is_file());
    match (&how, notepad) {
        (files::Opening::Plain(_), _) => app
            .opener()
            .open_path(found.to_string_lossy(), None::<&str>)
            .map_err(|e| failed(e.to_string())),
        (files::Opening::Notepad(_), Some(notepad)) => hidden::command(notepad)
            .arg(found)
            .spawn()
            .map(drop)
            .map_err(|e| failed(e.to_string())),
        #[cfg(unix)]
        (files::Opening::Notepad(_), None) if editors::as_text(found).is_ok() => Ok(()),
        // Nothing that could run it: Explorer only points at it.
        _ => app
            .opener()
            .reveal_item_in_dir(found)
            .map_err(|e| failed(e.to_string())),
    }
}

#[tauri::command]
fn snap_area(window: WebviewWindow, x: f64, y: f64, width: f64, height: f64) {
    // Only the main window has that button.
    if window.label() != "main" {
        return;
    }
    system::place_snap_area(
        x.round() as i32,
        y.round() as i32,
        width.round() as i32,
        height.round() as i32,
    );
}

fn to_screen(m: &tauri::Monitor) -> Screen {
    let (at, size) = (m.work_area().position, m.work_area().size);
    let free = Area {
        x: at.x,
        y: at.y,
        width: size.width as i32,
        height: size.height as i32,
    };
    Screen {
        free,
        scale: m.scale_factor(),
    }
}

fn open_link(app: &tauri::AppHandle, url: &tauri::Url) {
    if ["http", "https", "mailto"].contains(&url.scheme()) {
        let _ = app.opener().open_url(url.as_str(), None::<&str>);
    }
}

fn on_event(window: &WebviewWindow, event: &WindowEvent) {
    let remembered = window.state::<Remembered>();
    match event {
        WindowEvent::Resized(_) | WindowEvent::Moved(_) => {
            let minimised = window.is_minimized().unwrap_or(false);
            if let WindowEvent::Resized(_) = event {
                system::page_visible(window, !minimised);
            }
            if !minimised {
                let mut kept = remembered
                    .kept
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner);
                remember(window, &mut kept);
            }
        }
        // From the tray, or from a second start of Savrion.
        WindowEvent::Focused(true) => {
            system::page_visible(window, true);
            let later = window.state::<shell::Later>();
            if later.0.swap(false, std::sync::atomic::Ordering::SeqCst) {
                let _ = window.maximize();
            }
        }
        // Also when it loses the focus, because Windows may end it without asking.
        WindowEvent::Focused(false) | WindowEvent::CloseRequested { .. } => {
            let kept = remembered
                .kept
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            if let Some(json) = kept.and_then(|k| serde_json::to_vec(&k).ok()) {
                let _ = fs::write(&remembered.file, json);
            }
        }
        // AppKit draws its title bar again.
        #[cfg(target_os = "macos")]
        WindowEvent::ThemeChanged(_) => mac_window::again(window),
        _ => {}
    }
}

/// Where the window is now, in `kept`.
fn remember(window: &WebviewWindow, kept: &mut Option<Kept>) -> Option<()> {
    if window.is_fullscreen().ok()? {
        return None;
    }
    if window.is_maximized().ok()? {
        // It keeps the size and place it goes back to, unless it's on another screen now.
        let (kept, screen) = (kept.as_mut()?, to_screen(&window.current_monitor().ok()??));
        let a = screen::open(Some(kept), screen, &[screen]);
        (kept.x, kept.y, kept.maximised) = (a.x, a.y, true);
        return None;
    }
    let (at, size, scale) = (
        window.outer_position().ok()?,
        window.inner_size().ok()?,
        window.scale_factor().ok()?,
    );
    let size = size.to_logical(scale);
    // Wayland says 0,0 for every window. What is known from before stays, for a session with X11.
    let at = match kept.filter(|_| *WAYLAND) {
        Some(k) => PhysicalPosition::new(k.x, k.y),
        None => at,
    };
    *kept = Some(Kept {
        x: at.x,
        y: at.y,
        width: size.width,
        height: size.height,
        maximised: false,
    });
    Some(())
}
