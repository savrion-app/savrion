//! The system Quit item calls terminate: directly, skipping Savrion's busy-agent check.
//!
//! New Task and Settings have the keys of a Mac. The page gets a key first, and only what it leaves comes to the menu, so
//! nothing happens twice.

use tauri::menu::{AboutMetadata, Menu, MenuItem, PredefinedMenuItem as Native, Submenu};
use tauri::{AppHandle, Builder, Emitter, Manager, Wry};

// Tray listeners also see app menu events. Keep this ID separate from "quit|".
const QUIT: &str = "mac-quit";
const NEW: &str = "mac-new";
const SETTINGS: &str = "mac-settings";

// A detached chat can be visible even when the main window has been closed.
pub fn restore(app: &AppHandle, has_visible_windows: bool) -> bool {
    !has_visible_windows
        || app.get_webview_window("main").is_some_and(|window| {
            !window.is_visible().unwrap_or(false) || window.is_minimized().unwrap_or(false)
        })
}

pub fn install(builder: Builder<Wry>) -> Builder<Wry> {
    builder.menu(menu).on_menu_event(|app, event| {
        if event.id().as_ref() == QUIT {
            crate::shell::act(app, "quit|");
        }
        if let Some(go) = place(event.id().as_ref()) {
            // In the window you work in. When none is open, the main one comes back.
            let front = app
                .webview_windows()
                .into_iter()
                .find(|(_, w)| w.is_focused().unwrap_or(false))
                .map(|(label, _)| label);
            let at = front.unwrap_or_else(|| {
                crate::shell::show(app);
                "main".into()
            });
            let _ = app.emit_to(at.as_str(), "savrion-go", go);
        }
    })
}

/// Where the page goes for this item.
fn place(item: &str) -> Option<serde_json::Value> {
    match item {
        NEW => Some(serde_json::json!({ "new": true })),
        SETTINGS => Some(serde_json::json!({ "view": { "at": "settings", "page": "look" } })),
        _ => None,
    }
}

fn menu(app: &AppHandle) -> tauri::Result<Menu<Wry>> {
    // Replace only the first (application) submenu. Leave File, Edit, View, Window
    // and Help to Tauri so native editing and window shortcuts keep working.
    let menu = Menu::default(app)?;
    let about = AboutMetadata {
        name: Some(app.package_info().name.clone()),
        version: Some(app.package_info().version.to_string()),
        ..Default::default()
    };
    let application = Submenu::with_items(
        app,
        "Savrion",
        true,
        &[
            &Native::about(app, None, Some(about))?,
            &Native::separator(app)?,
            &MenuItem::with_id(app, SETTINGS, "Settings…", true, Some("Cmd+,"))?,
            &Native::separator(app)?,
            &Native::services(app, None)?,
            &Native::separator(app)?,
            &Native::hide(app, None)?,
            &Native::hide_others(app, None)?,
            &Native::show_all(app, None)?,
            &Native::separator(app)?,
            &MenuItem::with_id(app, QUIT, "Quit Savrion", true, Some("Cmd+Q"))?,
        ],
    )?;
    menu.remove_at(0)?;
    menu.insert(&application, 0)?;
    let all = menu.items()?;
    let file = all.iter().filter_map(|m| m.as_submenu());
    for m in file {
        if m.text()? == "File" {
            m.insert(
                &MenuItem::with_id(app, NEW, "New Task", true, Some("Cmd+N"))?,
                0,
            )?;
            m.insert(&Native::separator(app)?, 1)?;
        }
    }
    Ok(menu)
}

#[test]
fn only_our_own_items_lead_somewhere() {
    assert_eq!(place(NEW).unwrap().to_string(), r#"{"new":true}"#);
    assert_eq!(
        place(SETTINGS).unwrap().to_string(),
        r#"{"view":{"at":"settings","page":"look"}}"#
    );
    // The tray hears these events too, and has items of its own.
    for other in [QUIT, "new|", "open|", "quit|"] {
        assert_eq!(place(other), None);
    }
}
