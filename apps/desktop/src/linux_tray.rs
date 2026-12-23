//! The app window can work without a Linux indicator library, and without a panel that shows icons.
use std::ffi::{CStr, c_char, c_int, c_ulong, c_void};
use std::ptr::NonNull;
use std::time::Duration;
use zbus::blocking::{Connection, connection};

// Keep in sync with libappindicator-sys 0.10.0, including backcompat.
const NAMES: [&CStr; 4] = [
    c"libayatana-appindicator3.so.1",
    c"libappindicator3.so.1",
    c"libayatana-appindicator3.so",
    c"libappindicator3.so",
];
const REQUIRED: [&CStr; 6] = [
    c"app_indicator_new_with_path",
    c"app_indicator_set_status",
    c"app_indicator_set_menu",
    c"app_indicator_set_label",
    c"app_indicator_set_icon_theme_path",
    c"app_indicator_set_icon_full",
];

fn select<T>(open: impl FnMut(&CStr) -> Option<T>, has: impl Fn(&T, &CStr) -> bool) -> Option<T> {
    // The dependency uses the first loadable provider, even if a symbol is missing.
    let provider = NAMES.into_iter().find_map(open)?;
    REQUIRED
        .into_iter()
        .all(|symbol| has(&provider, symbol))
        .then_some(provider)
}

pub(super) struct Provider(NonNull<c_void>);

pub(super) fn load() -> Option<Provider> {
    select(
        |name| {
            // SAFETY: Fixed C strings matching the system libraries used by the GTK backend.
            let handle = unsafe { libc::dlopen(name.as_ptr(), libc::RTLD_LAZY | libc::RTLD_LOCAL) };
            NonNull::new(handle).map(Provider)
        },
        |provider, symbol| {
            // SAFETY: The provider is held live, and we only check for a symbol, never call it.
            let address = unsafe { libc::dlsym(provider.0.as_ptr(), symbol.as_ptr()) };
            !address.is_null()
        },
    )
}

impl Drop for Provider {
    fn drop(&mut self) {
        // SAFETY: Release only this probe's reference. The tray acquires its own during setup.
        unsafe { libc::dlclose(self.0.as_ptr()) };
    }
}

/// Whether something shows our icon now, so that a window that hides can be found again. GNOME has no place for icons of its
/// own. Asked each time, because a panel can come later than Savrion, or go away. It can take a moment, so not on the main thread.
pub(super) fn shown() -> bool {
    let bus = connection::Builder::session()
        .ok()
        .and_then(|b| b.method_timeout(Duration::from_secs(2)).build().ok());
    bus.is_some_and(|b| panel(&b)) || old_tray()
}

/// A panel that shows the icons of today (StatusNotifierItem): KDE, Xfce, Ubuntu's own extension of GNOME.
fn panel(bus: &Connection) -> bool {
    const WATCHER: &str = "org.kde.StatusNotifierWatcher";
    let asked = bus.call_method(
        Some(WATCHER),
        "/StatusNotifierWatcher",
        Some("org.freedesktop.DBus.Properties"),
        "Get",
        &(WATCHER, "IsStatusNotifierHostRegistered"),
    );
    let there = asked.ok().and_then(|m| {
        let value = m.body().deserialize::<zbus::zvariant::OwnedValue>().ok()?;
        bool::try_from(value).ok()
    });
    there == Some(true)
}

/// Where no panel knows those, the library puts our icon in an X11 tray, such as the one of i3 or tint2: whoever has the
/// selection `_NET_SYSTEM_TRAY_S0` shows it.
fn old_tray() -> bool {
    // SAFETY: the functions of libX11 with the types of its headers. The display is ours alone and closed again. An X11 that is
    // gone gives no display.
    unsafe {
        let x = libc::dlopen(c"libX11.so.6".as_ptr(), libc::RTLD_LAZY | libc::RTLD_LOCAL);
        if x.is_null() {
            return false;
        }
        let find = |name: &CStr| NonNull::new(libc::dlsym(x, name.as_ptr()));
        let there = (|| {
            type Open = unsafe extern "C" fn(*const c_char) -> *mut c_void;
            type Atom = unsafe extern "C" fn(*mut c_void, *const c_char, c_int) -> c_ulong;
            type Owner = unsafe extern "C" fn(*mut c_void, c_ulong) -> c_ulong;
            type Close = unsafe extern "C" fn(*mut c_void) -> c_int;
            let open: Open = std::mem::transmute(find(c"XOpenDisplay")?);
            let atom: Atom = std::mem::transmute(find(c"XInternAtom")?);
            let owner: Owner = std::mem::transmute(find(c"XGetSelectionOwner")?);
            let close: Close = std::mem::transmute(find(c"XCloseDisplay")?);
            let display = open(std::ptr::null());
            if display.is_null() {
                return None;
            }
            let tray = atom(display, c"_NET_SYSTEM_TRAY_S0".as_ptr(), 1);
            let has = tray != 0 && owner(display, tray) != 0;
            close(display);
            Some(has)
        })();
        libc::dlclose(x);
        there == Some(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::linux_desktop::bus::Bus;

    struct Watcher(bool);

    #[zbus::interface(name = "org.kde.StatusNotifierWatcher")]
    impl Watcher {
        #[zbus(property)]
        fn is_status_notifier_host_registered(&self) -> bool {
            self.0
        }
    }

    #[test]
    fn a_window_only_hides_where_a_panel_shows_the_icon() {
        let Some(bus) = Bus::new() else { return };
        let ours = bus.connect();
        assert!(!panel(&ours), "nobody watches, as on plain GNOME");
        for there in [false, true] {
            let desktop = bus
                .builder()
                .name("org.kde.StatusNotifierWatcher")
                .unwrap()
                .serve_at("/StatusNotifierWatcher", Watcher(there))
                .unwrap()
                .build()
                .unwrap();
            assert_eq!(panel(&ours), there);
            desktop.close().unwrap();
        }
    }

    #[test]
    fn missing_providers_skip_the_tray_without_querying_symbols() {
        let mut tried = Vec::new();
        let selected = select(
            |name| {
                tried.push(name.to_owned());
                None::<()>
            },
            |_, _| panic!("no library was opened"),
        );
        assert!(selected.is_none());
        assert_eq!(tried, NAMES.map(CStr::to_owned));
    }

    #[test]
    fn incomplete_first_provider_cannot_be_rescued_by_a_later_one() {
        for missing in REQUIRED {
            let mut attempts = 0;
            let selected = select(
                |_| {
                    attempts += 1;
                    Some(attempts)
                },
                |index, name| *index != 1 || name != missing,
            );
            assert!(selected.is_none());
            assert_eq!(attempts, 1);
        }
    }

    #[test]
    fn each_supported_provider_can_be_used_alone() {
        for available in NAMES {
            assert_eq!(
                select(|name| (name == available).then_some(()), |_, _| true),
                Some(())
            );
        }
    }
}
