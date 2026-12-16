//! Notifications of Windows. The text of each is made in news.rs, where tests can read it.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};
use windows::Data::Xml::Dom::XmlDocument;
use windows::Foundation::TypedEventHandler;
use windows::UI::Notifications::{
    ToastActivatedEventArgs, ToastNotification, ToastNotificationManager,
};
use windows::core::{HSTRING, IInspectable, Interface};

/// The same as `identifier` in tauri.conf.json. The uninstaller removes its key.
const APP: &str = "dev.savrion.desktop";
const GROUP: &str = "savrion";

pub type OnClick = Arc<dyn Fn(String) + Send + Sync>;

/// Windows forgets a notification whose object is gone, and then a click on it does nothing.
static SHOWN: Mutex<Option<HashMap<String, ToastNotification>>> = Mutex::new(None);

/// Windows shows the name and icon of a program that isn't installed from the Store only with this key.
pub fn register(data: &Path) {
    let icon = data.join("icon.ico");
    let _ = std::fs::write(&icon, include_bytes!("../icons/icon.ico"));
    let key = format!(r"Software\Classes\AppUserModelId\{APP}");
    let _ = set(&key, "DisplayName", "Savrion");
    let _ = set(&key, "IconUri", &icon.to_string_lossy());
}

fn set(key: &str, name: &str, value: &str) -> Result<(), u32> {
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, REG_SZ, RegSetKeyValueW};
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (key, name, value) = (wide(key), wide(name), wide(value));
    // SAFETY: all three end with a 0, and the length is that of `value` in bytes.
    let r = unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            name.as_ptr(),
            REG_SZ,
            value.as_ptr().cast(),
            (value.len() * 2) as u32,
        )
    };
    if r == 0 { Ok(()) } else { Err(r) }
}

/// A new one with the same tag replaces the old one.
pub fn show(tag: &str, xml: &str, on_click: OnClick) -> windows::core::Result<()> {
    let doc = XmlDocument::new()?;
    doc.LoadXml(&HSTRING::from(xml))?;
    let toast = ToastNotification::CreateToastNotification(&doc)?;
    toast.SetTag(&HSTRING::from(tag))?;
    toast.SetGroup(&HSTRING::from(GROUP))?;
    toast.Activated(&TypedEventHandler::<ToastNotification, IInspectable>::new(
        move |_, args| {
            if let Some(args) = args
                .as_ref()
                .and_then(|a| a.cast::<ToastActivatedEventArgs>().ok())
            {
                on_click(args.Arguments()?.to_string());
            }
            Ok(())
        },
    ))?;
    ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(APP))?.Show(&toast)?;
    let mut shown = SHOWN.lock().unwrap_or_else(PoisonError::into_inner);
    shown.get_or_insert_default().insert(tag.into(), toast);
    Ok(())
}

pub fn remove(tag: &str) {
    SHOWN
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get_or_insert_default()
        .remove(tag);
    if let Ok(history) = ToastNotificationManager::History() {
        let _ = history.RemoveGroupedTagWithId(
            &HSTRING::from(tag),
            &HSTRING::from(GROUP),
            &HSTRING::from(APP),
        );
    }
}

/// When Savrion ends, nothing of it may stay that can't be answered anymore.
pub fn remove_all() {
    SHOWN.lock().unwrap_or_else(PoisonError::into_inner).take();
    if let Ok(history) = ToastNotificationManager::History() {
        let _ = history.ClearWithId(&HSTRING::from(APP));
    }
}
