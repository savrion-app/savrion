//! The real [`Outside`]: notifications, the number on the taskbar and the tray. In tests (`SAVRION_POS`) none of it
//! appears; every call is written to `outside.txt` in the data folder instead.

use crate::link::Link;
use crate::news::{self, Notice, Outside};
use protocol::{Call, Given, Id};
use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
#[cfg(windows)]
use std::sync::Arc;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager};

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
    fn tell(&self, notice: &Notice) {
        let xml = news::toast(notice).map(|(_, xml)| xml).unwrap_or_default();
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
        #[cfg(windows)]
        crate::toast::register(&crate::place::data());
        let tray = TrayIconBuilder::with_id("savrion")
            .icon(app.default_window_icon()?.clone())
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
    fn tell(&self, _: &Notice) {}

    #[cfg(windows)]
    fn tell(&self, notice: &Notice) {
        let (Notice::Asked { task, .. }
        | Notice::Done { task, .. }
        | Notice::Failed { task, .. }
        | Notice::Over { task }) = notice;
        if crate::chats::seen(&self.app, task) {
            return;
        }
        if let Some((tag, xml)) = news::toast(notice) {
            let app = self.app.clone();
            let _ = crate::toast::show(&tag, &xml, Arc::new(move |args| act(&app, &args)));
        }
    }

    fn take_back(&self, task: &Id) {
        #[cfg(windows)]
        crate::toast::remove(&news::tag(task));
        let _ = task;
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
        #[cfg(windows)]
        {
            let (tag, xml) = news::still_here();
            let app = self.app.clone();
            let _ = crate::toast::show(&tag, &xml, Arc::new(move |args| act(&app, &args)));
        }
    }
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

pub fn show(app: &AppHandle) {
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

/// Ends the engine too, unless an agent works. Then the user decides if only the window ends.
fn quit(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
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
                            end(&done);
                        }
                    });
            }
            _ => {
                crate::update::at_quit(&app);
                end(&app)
            }
        }
    });
}

pub fn end(app: &AppHandle) {
    crate::chats::keep(app);
    #[cfg(windows)]
    if crate::test_place().is_none() {
        crate::toast::remove_all();
    }
    app.exit(0);
}
