//! The system Quit item calls terminate: directly, skipping Savrion's busy-agent check.

mod quit;

pub use quit::QUITTING;
use tauri::menu::{AboutMetadata, Menu, MenuItem, PredefinedMenuItem as Native, Submenu};
use tauri::{AppHandle, Builder, Manager, Wry};

// Tray listeners also see app menu events. Keep this ID separate from "quit|".
const QUIT: &str = "mac-quit";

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
    })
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
    Ok(menu)
}
