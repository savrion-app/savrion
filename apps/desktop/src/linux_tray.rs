//! The app window can work without a Linux indicator library.
use std::ffi::{CStr, c_void};
use std::ptr::NonNull;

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

#[cfg(test)]
mod tests {
    use super::*;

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
