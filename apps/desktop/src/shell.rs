//! The real [`Outside`]: notifications, the number on the taskbar and the tray. In tests (`SAVRION_POS`) none of it
//! appears; every call is written to `outside.txt` in the data folder instead.

use crate::chats::Looks;
use crate::link::Link;
use crate::news::{self, Notice, Outside};
use crate::quitting::QUITTING;
use crate::sounds::Key;
use protocol::{Call, Given, Id};
use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager};

#[cfg(target_os = "linux")]
#[path = "linux_tray.rs"]
mod linux_tray;

/// Writes down what would have been shown.
pub struct Seam(pub PathBuf);

impl Seam {
    fn write(&self, line: String) {
        if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&self.0) {
            let _ = writeln!(f, "{line}");
        }
    }
}

impl Outside for Seam {
    fn tell(&self, notice: &Notice, first: bool) {
        let xml = news::toast(notice).map(|(_, xml)| xml).unwrap_or_default();
        let Some(data) = self.0.parent() else { return };
        let Some(key) = Key::for_notice(notice) else {
            return;
        };
        let xml = crate::sounds::apply(data, key, xml, first);
        self.write(format!("tell {xml}"));
    }
    fn take_back(&self, task: &Id) {
        self.write(format!("take back {task}"));
    }
    fn waiting(&self, tasks: &[(Id, String)]) {
        self.write(format!("waiting {}", tasks.len()));
    }
    fn still_here(&self) {
        self.write("still here".into());
        #[cfg(windows)]
        if let Some(data) = self.0.parent() {
            let (_, xml) = news::still_here();
            let xml = crate::sounds::apply(data, Key::Tray, xml, true);
            self.write(format!("tray {xml}"));
        }
    }
}

pub struct Real {
    app: AppHandle,
    tray: Mutex<Option<TrayIcon>>,
    /// What the menu says now.
    waits: Mutex<Vec<(Id, String)>>,
}

impl Real {
    /// None: there is no tray here, so closing the window ends Savrion.
    pub fn new(app: &AppHandle) -> Option<Real> {
        // The Linux tray backend can panic before returning a Result.
        #[cfg(target_os = "linux")]
        let _provider = linux_tray::load()?;
        #[cfg(windows)]
        crate::toast::register(&crate::place::data());
        // Only its shape counts in the menu bar of a Mac, which gives it the colour of the others. Elsewhere it's the plain icon.
        let tray = TrayIconBuilder::with_id("savrion")
            .icon_templated(app.default_window_icon()?.clone())
            .tooltip("Savrion")
            .menu(&menu(app, &[]).ok()?)
            .show_menu_on_left_click(false)
            .on_menu_event(|app, e| act(app, e.id().as_ref()))
            .on_tray_icon_event(|tray, e| {
                if let TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } = e
                {
                    act(tray.app_handle(), "open|");
                }
            })
            .build(app)
            .ok()?;
        Some(Real {
            app: app.clone(),
            tray: Mutex::new(Some(tray)),
            waits: Mutex::default(),
        })
    }
}

impl Outside for Real {
    #[cfg(not(windows))]
    fn tell(&self, notice: &Notice, first: bool) {
        notify(&self.app, notice, first);
    }

    #[cfg(windows)]
    fn tell(&self, notice: &Notice, first: bool) {
        let (Notice::Asked { task, .. }
        | Notice::Done { task, .. }
        | Notice::Failed { task, .. }
        | Notice::Over { task }) = notice;
        if in_window(&self.app, task, notice, first) {
            return;
        }
        if let Some((tag, xml)) = news::toast(notice) {
            let app = self.app.clone();
            let Some(key) = Key::for_notice(notice) else {
                return;
            };
            let xml = crate::sounds::apply(&crate::place::data(), key, xml, first);
            let _ = crate::toast::show(&tag, &xml, Arc::new(move |args| act(&app, &args)));
        }
    }

    fn take_back(&self, task: &Id) {
        #[cfg(windows)]
        crate::toast::remove(&news::tag(task));
        #[cfg(not(windows))]
        unnotify(&self.app, task);
    }

    fn waiting(&self, tasks: &[(Id, String)]) {
        for w in self.app.webview_windows().values() {
            crate::icon::count(w, tasks.len());
        }
        *self.waits.lock().unwrap_or_else(PoisonError::into_inner) = tasks.to_vec();
        let tray = self.tray.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(tray) = tray.as_ref() {
            let tip = match tasks.len() {
                0 => "Savrion".to_owned(),
                1 => "Savrion: 1 task needs you".to_owned(),
                n => format!("Savrion: {n} tasks need you"),
            };
            let _ = tray.set_tooltip(Some(tip));
            if let Ok(m) = menu(&self.app, tasks) {
                let _ = tray.set_menu(Some(m));
            }
        }
        drop(tray);
        crate::icon::waiting(&self.app, tasks.len());
    }

    fn windows(&self) {
        let waits = self.waits.lock().unwrap_or_else(PoisonError::into_inner);
        let waits = waits.clone();
        let tray = self.tray.lock().unwrap_or_else(PoisonError::into_inner);
        if let (Some(tray), Ok(m)) = (tray.as_ref(), menu(&self.app, &waits)) {
            let _ = tray.set_menu(Some(m));
        }
    }

    fn still_here(&self) {
        #[cfg(not(windows))]
        send(&self.app, news::still_here_card(), Key::Tray, true);
        #[cfg(windows)]
        {
            let (tag, xml) = news::still_here();
            let app = self.app.clone();
            let xml = crate::sounds::apply(&crate::place::data(), Key::Tray, xml, true);
            let _ = crate::toast::show(&tag, &xml, Arc::new(move |args| act(&app, &args)));
        }
    }
}

/// While the user looks at Savrion there is no notification of the system. The page of the main window hears it instead
/// and says it there when the task isn't on the screen (ui/src/news.ts), so it's never said twice.
fn in_window(app: &AppHandle, task: &str, notice: &Notice, first: bool) -> bool {
    let looks = crate::chats::looks(app, task);
    if looks == Looks::AtMain
        && let Some(news) = inside(notice, first)
    {
        let _ = app.emit_to("main", "savrion-news", news);
    }
    looks != Looks::Away
}

/// `kind`: also which sound belongs to it. `first`: false for what was told before, which makes no sound.
fn inside(notice: &Notice, first: bool) -> Option<serde_json::Value> {
    let kind = Key::for_notice(notice)?;
    let (Notice::Asked { task, title, .. }
    | Notice::Done { task, title, .. }
    | Notice::Failed { task, title, .. }) = notice
    else {
        return None;
    };
    Some(serde_json::json!({ "task": task, "title": title, "kind": kind, "first": first }))
}

/// Only notifications, where there is no tray.
#[cfg(not(windows))]
pub struct Notify(pub AppHandle);

#[cfg(not(windows))]
impl Outside for Notify {
    fn tell(&self, notice: &Notice, first: bool) {
        notify(&self.0, notice, first);
    }
    fn take_back(&self, task: &Id) {
        unnotify(&self.0, task);
    }
    fn waiting(&self, tasks: &[(Id, String)]) {
        crate::icon::waiting(&self.0, tasks.len());
    }
    fn still_here(&self) {
        send(&self.0, news::still_here_card(), Key::Tray, true);
    }
}

/// osascript takes every word up to the first that isn't an option as one: a title such as `-eproperty p : (do shell
/// script "…")` would be one more line of the script, and run. A word joiner, which nobody sees, keeps a text a text.
/// notify-send gets `--` as well.
#[cfg(any(not(windows), test))]
fn not_an_option(text: &str) -> String {
    match text.starts_with('-') {
        true => format!("\u{2060}{text}"),
        false => text.to_owned(),
    }
}

/// See linux_notify.rs. Set early, in `begin_notifications`.
#[cfg(target_os = "linux")]
static SHOWN: std::sync::OnceLock<crate::linux_notify::Notifications> = std::sync::OnceLock::new();

#[cfg(target_os = "linux")]
fn shown(app: &AppHandle) -> &'static crate::linux_notify::Notifications {
    SHOWN.get_or_init(|| {
        let app = app.clone();
        crate::linux_notify::Notifications::start(
            Arc::new(move |args: String| act(&app, &args)),
            plainly,
        )
    })
}

/// Early, so that macOS asks the user before the first notification. Not in tests.
#[cfg(target_os = "macos")]
pub fn begin_notifications(app: &AppHandle) {
    let app = app.clone();
    crate::mac_notify::begin(Arc::new(move |args: String| act(&app, &args)));
}

/// A notification through the system, with the buttons of Windows, and a click opens the task: the freedesktop service on
/// Linux, the notification centre on macOS. Where that isn't there, a plain one (see `plainly`).
#[cfg(not(windows))]
fn notify(app: &AppHandle, notice: &Notice, first: bool) {
    let (Notice::Asked { task, .. }
    | Notice::Done { task, .. }
    | Notice::Failed { task, .. }
    | Notice::Over { task }) = notice;
    if in_window(app, task, notice, first) {
        return;
    }
    if let (Some(card), Some(key)) = (news::card(notice), Key::for_notice(notice)) {
        send(app, card, key, first);
    }
}

/// `first`: false for what was told before, which makes no sound.
#[cfg(not(windows))]
fn send(app: &AppHandle, card: news::Card, key: Key, first: bool) {
    let loud = first && crate::sounds::wanted(&crate::place::data(), key);
    #[cfg(target_os = "linux")]
    shown(app).show(card, loud);
    #[cfg(target_os = "macos")]
    {
        let _ = app;
        if !crate::mac_notify::show(&card, loud) {
            plainly(card, loud);
        }
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        let _ = app;
        plainly(card, loud);
    }
}

/// A plain notification: `notify-send` (libnotify) on Linux, `osascript` on macOS. It has no buttons and a click doesn't
/// open the task. Nothing appears when the program isn't there.
#[cfg(not(windows))]
fn plainly(card: news::Card, loud: bool) {
    let card = card.without_buttons();
    // The title can be that of an issue or pull request on GitHub, written by anybody.
    let (title, text) = (not_an_option(&card.title), not_an_option(&card.body));
    #[cfg(target_os = "macos")]
    let mut c = {
        let mut c = crate::hidden::command("/usr/bin/osascript");
        let say = "display notification (item 2 of argv) with title (item 1 of argv)";
        c.args(["-e", "on run argv", "-e", say, "-e", "end run"]);
        c
    };
    #[cfg(not(target_os = "macos"))]
    let mut c = {
        let mut c = crate::hidden::command("notify-send");
        c.args(["--app-name=Savrion", "--"]);
        c
    };
    c.args([title.as_str(), text.as_str()])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    if let Ok(mut child) = c.spawn() {
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        if loud {
            crate::sounds::play();
        }
        #[cfg(not(any(target_os = "linux", target_os = "macos")))]
        let _ = loud;
        // Collected when it ends, so that it doesn't stay behind as a zombie.
        std::thread::spawn(move || child.wait());
    }
}

/// Takes back a notification with buttons. A plain one can't be taken back.
#[cfg(not(windows))]
fn unnotify(app: &AppHandle, task: &Id) {
    let tag = news::tag(task);
    #[cfg(target_os = "linux")]
    shown(app).close(tag);
    #[cfg(target_os = "macos")]
    {
        let _ = app;
        crate::mac_notify::close(&tag);
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    let _ = (app, tag);
}

fn menu(app: &AppHandle, waiting: &[(Id, String)]) -> tauri::Result<Menu<tauri::Wry>> {
    let m = Menu::new(app)?;
    m.append(&MenuItem::with_id(
        app,
        "open|",
        "Open Savrion",
        true,
        None::<&str>,
    )?)?;
    m.append(&MenuItem::with_id(
        app,
        "new|",
        "New task",
        true,
        None::<&str>,
    )?)?;
    if app
        .try_state::<crate::chats::Chats>()
        .is_some_and(|c| c.any())
    {
        for (id, text) in [
            ("front|", "All windows to the front"),
            ("back|", "Put all chats back"),
        ] {
            m.append(&MenuItem::with_id(app, id, text, true, None::<&str>)?)?;
        }
    }
    if !waiting.is_empty() {
        m.append(&PredefinedMenuItem::separator(app)?)?;
        m.append(&MenuItem::new(app, "Needs you", false, None::<&str>)?)?;
        for (id, title) in waiting {
            // A menu reads `&` as the key of the item.
            let title = title.replace('&', "&&");
            m.append(&MenuItem::with_id(
                app,
                format!("open|{id}"),
                title,
                true,
                None::<&str>,
            )?)?;
        }
    }
    m.append(&PredefinedMenuItem::separator(app)?)?;
    m.append(&MenuItem::with_id(
        app,
        "quit|",
        "Quit Savrion",
        true,
        None::<&str>,
    )?)?;
    Ok(m)
}

/// A click in the tray or on a notification.
pub fn act(app: &AppHandle, what: &str) {
    let mut parts = what.split('|');
    let (verb, task, question) = (
        parts.next().unwrap_or(""),
        parts.next().unwrap_or(""),
        parts.next().unwrap_or(""),
    );
    match verb {
        "front" => {
            show(app);
            crate::chats::all_front(app);
        }
        "back" => crate::chats::all_back(app),
        "open" | "new" => {
            // To the window that this chat is in.
            let at = crate::chats::label(app, task);
            crate::chats::front(app, &at);
            // The page goes there. Nothing for "open|", which only brings the window back.
            let go = match verb {
                "new" => Some(serde_json::json!({ "new": true })),
                _ if task.starts_with("auto:") => Some(serde_json::json!({ "auto": &task[5..] })),
                _ => (!task.is_empty()).then(|| serde_json::json!({ "task": task })),
            };
            if let Some(go) = go {
                let _ = app.emit_to(at.as_str(), "savrion-go", go);
            }
        }
        "allow" | "deny" => {
            let call = Call::TaskAnswer {
                task: task.into(),
                question: question.into(),
                given: vec![Given {
                    answers: vec![verb.into()],
                    text: None,
                }],
            };
            let link = app.state::<Link>();
            // The first answer counts. If the question was answered in the window already, this one does nothing.
            tauri::async_runtime::spawn(link.ask(call));
        }
        "quit" => quit(app),
        _ => {}
    }
}

/// It started in the tray, and was large the last time. So it gets large when it shows for the first time.
#[derive(Default)]
pub struct Later(pub std::sync::atomic::AtomicBool);

/// Without a place for an icon a hidden window can't be found again, so there the last window quits, after the same questions as
/// Quit. Asked at the moment it closes.
#[cfg(target_os = "linux")]
pub fn hide_or_quit(app: &AppHandle, hide: impl FnOnce() + Send + 'static) {
    let app = app.clone();
    std::thread::spawn(move || {
        if linux_tray::shown() {
            let _ = app.run_on_main_thread(hide);
        } else {
            quit(&app);
        }
    });
}

/// Savrion started without a window, at sign-in. The panel may still be on its way. When none comes, the window shows after all.
#[cfg(target_os = "linux")]
pub fn show_without_a_tray(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        for _ in 0..15 {
            if linux_tray::shown() {
                return;
            }
            std::thread::sleep(Duration::from_secs(2));
        }
        let target = app.clone();
        let _ = app.run_on_main_thread(move || show(&target));
    });
}

pub fn show(app: &AppHandle) {
    // What is typed in a window that comes back now would be lost.
    #[cfg(target_os = "macos")]
    if crate::mac_quit::ending() {
        return;
    }
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        if crate::test_place().is_none() {
            let _ = w.set_focus();
        }
        crate::system::page_visible(&w, true);
        // It began in the tray: the windows with a chat come now too.
        crate::chats::begin(app);
    }
}

fn install_after_quit(reply: Option<&protocol::Outcome>) -> bool {
    matches!(reply, Some(protocol::Outcome::Ok(protocol::Reply::Done)))
}

#[test]
fn quitting_without_a_stop_confirmation_skips_update() {
    assert!(!install_after_quit(None));
    assert!(install_after_quit(Some(&protocol::Outcome::Ok(
        protocol::Reply::Done
    ))));
}

pub async fn wait_for_quit_decision() {
    QUITTING.wait().await;
}

/// Ask every window to flush its drafts. A second check after the engine or a
/// user prompt catches edits and attachments made while Savrion was waiting.
async fn drafts_saved(app: &AppHandle) -> bool {
    use crate::update::QuitDrafts;
    use tauri_plugin_dialog::{DialogExt, MessageDialogButtons};
    let check = app.clone();
    let drafts =
        tauri::async_runtime::spawn_blocking(move || crate::update::windows_drafts(&check))
            .await
            .unwrap_or(QuitDrafts::Unknown);
    if matches!(drafts, QuitDrafts::Saved | QuitDrafts::NoWindows) {
        return true;
    }
    if crate::seam("quit blocked by draft").is_some() {
        QUITTING.cancel();
        return false;
    }
    if drafts == QuitDrafts::Saving {
        show(app);
        crate::chats::all_front(app);
        app.dialog()
            .message("A message or attachment hasn’t been saved. Check your drafts and try quitting again.")
            .title("Savrion is still open")
            .show(|_| QUITTING.cancel());
    } else {
        // A stopped or hung page cannot answer. Keep an explicit way out,
        // without installing an update or stopping any running agents.
        let done = app.clone();
        app.dialog()
            .message("A window didn’t answer. Quitting may lose unsaved messages or attachments. Running agents can continue. The update will wait.")
            .title("Quit without checking drafts?")
            .buttons(MessageDialogButtons::OkCancelCustom(
                "Quit anyway".into(),
                "Keep open".into(),
            ))
            .show(move |discard| {
                if discard {
                    end(&done);
                } else {
                    QUITTING.cancel();
                }
            });
    }
    false
}

/// Ends the engine too, unless an agent works. Then the user decides if only the window ends.
fn quit(app: &AppHandle) {
    if !QUITTING.begin() {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if !drafts_saved(&app).await {
            return;
        }
        let link = app.state::<Link>();
        // Without an engine, or when it doesn't answer, the window still ends.
        let stop = link.ask(Call::EngineStop {});
        match tokio::time::timeout(Duration::from_secs(5), stop)
            .await
            .ok()
            .flatten()
        {
            Some(protocol::Outcome::Err(p)) => {
                use tauri_plugin_dialog::{DialogExt, MessageDialogButtons};
                if crate::seam("quit blocked by active work").is_some() {
                    QUITTING.cancel();
                    return;
                }
                show(&app);
                let text = format!(
                    "{}\n\nQuit anyway? Agents go on without the window, and you can open it again.",
                    p.text
                );
                let buttons =
                    MessageDialogButtons::OkCancelCustom("Quit the window".into(), "Cancel".into());
                let done = app.clone();
                app.dialog()
                    .message(text)
                    .title("Savrion")
                    .buttons(buttons)
                    .show(move |yes| {
                        if yes {
                            tauri::async_runtime::spawn(async move {
                                if drafts_saved(&done).await {
                                    end(&done);
                                }
                            });
                        } else {
                            QUITTING.cancel();
                        }
                    });
            }
            reply => {
                if !drafts_saved(&app).await {
                    return;
                }
                if install_after_quit(reply.as_ref()) {
                    crate::update::at_quit(&app);
                }
                end(&app)
            }
        }
    });
}

pub fn end(app: &AppHandle) {
    #[cfg(target_os = "macos")]
    crate::mac_quit::ends();
    tidy(app);
    #[cfg(target_os = "macos")]
    crate::mac_quit::leave(app);
    #[cfg(not(target_os = "macos"))]
    app.exit(0);
}

/// Another Savrion takes our place and has the lock already, so this one doesn't wait for anything.
pub fn end_at_once(app: &AppHandle) {
    #[cfg(target_os = "macos")]
    crate::mac_quit::ends();
    tidy(app);
    app.exit(0);
}

fn tidy(app: &AppHandle) {
    crate::chats::keep(app);
    #[cfg(windows)]
    if crate::test_place().is_none() {
        crate::toast::remove_all();
    }
    #[cfg(target_os = "linux")]
    if crate::test_place().is_none()
        && let Some(shown) = SHOWN.get()
    {
        shown.close_all();
    }
    #[cfg(target_os = "macos")]
    if crate::test_place().is_none() {
        crate::mac_notify::close_all();
    }
}

#[cfg(test)]
mod notify_tests {
    use super::{inside, not_an_option};
    use crate::news::Notice;

    #[test]
    fn a_title_never_becomes_an_option_of_osascript() {
        for text in ["-eproperty p : (do shell script \"x\")", "-e", "--", "-"] {
            let safe = not_an_option(text);
            assert!(!safe.starts_with('-'), "{text}");
            assert_eq!(safe.trim_start_matches('\u{2060}'), text);
        }
        assert_eq!(not_an_option("Fix the - sign"), "Fix the - sign");
        assert_eq!(not_an_option(""), "");
    }

    /// While Savrion is in front the page gets everything it needs to say it there.
    #[test]
    fn the_page_hears_what_no_notification_says() {
        let failed = |task: &str| Notice::Failed {
            task: task.into(),
            title: "Fix the cart".into(),
            text: "No connection.".into(),
        };
        let says = |n: &Notice, first| inside(n, first).unwrap().to_string();
        assert_eq!(
            says(&failed("a"), true),
            r#"{"first":true,"kind":"failed","task":"a","title":"Fix the cart"}"#
        );
        assert_eq!(
            says(&failed("auto:b"), false),
            r#"{"first":false,"kind":"automation","task":"auto:b","title":"Fix the cart"}"#
        );
        assert_eq!(inside(&Notice::Over { task: "a".into() }, true), None);
    }
}
