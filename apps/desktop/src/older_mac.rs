//! A macOS that is older than Savrion is made for. The programs themselves start from macOS 11 on, so that such a Mac gets a
//! message, and the user chooses: open Savrion anyway, or leave everything as it is. It comes before anything reads or writes data.

/// The first macOS whose WebKit shows the whole page: `build.target` in ui/vite.config.ts. Also in packaging/mac/install.sh.
const NEEDS: &str = "13.3";
/// In the data folder: the version of Savrion that was opened anyway.
const FILE: &str = "older-mac.txt";
const MINE: &str = env!("CARGO_PKG_VERSION");

/// Not known counts as new enough. So does a version below 11: the programs don't start there, so that is a newer macOS that calls
/// itself 10.16 for an old program (`SYSTEM_VERSION_COMPAT`).
fn older(has: &str) -> bool {
    let numbers = |v: &str| {
        let mut n = v.split('.').map(|p| p.parse::<u32>().ok());
        Some((n.next()??, n.next().unwrap_or(Some(0))?))
    };
    numbers(has)
        .zip(numbers(NEEDS))
        .is_some_and(|(has, needs)| has.0 >= 11 && has < needs)
}

/// `opened`: what stands in [`FILE`].
fn asks(has: &str, opened: Option<&str>) -> bool {
    older(has) && opened.map(str::trim) != Some(MINE)
}

fn words(has: &str) -> (String, String) {
    (
        format!("Savrion needs macOS {NEEDS} or newer."),
        format!("This Mac has {has}. It may not work well here."),
    )
}

/// `SAVRION_MACOS` is another version of macOS. Only in a test, so with its own data and its window out of sight.
fn pretended(set: impl Fn(&str) -> Option<String>) -> Option<String> {
    (set("SAVRION_DATA").is_some() && set("SAVRION_POS").is_some()).then_some(())?;
    set("SAVRION_MACOS")
}

#[cfg(target_os = "macos")]
pub use here::{goes_on, too_old};

#[cfg(target_os = "macos")]
mod here {
    use super::{FILE, MINE, asks, older, pretended, words};
    use objc2_foundation::NSString;
    use std::ffi::c_void;
    use std::path::PathBuf;

    fn set(name: &str) -> Option<String> {
        std::env::var(name).ok().filter(|v| !v.is_empty())
    }

    fn version() -> Option<String> {
        pretended(set).or_else(crate::mac_profile::product_version)
    }

    /// For what needs the newer macOS itself, such as the program for speech.
    pub fn too_old() -> bool {
        version().is_some_and(|v| older(&v))
    }

    /// Only the name. `place::checked_data` makes the folder, and that has to wait for the answer.
    fn file() -> Option<PathBuf> {
        let data = set("SAVRION_DATA")
            .map(PathBuf::from)
            .or_else(|| Some(PathBuf::from(set("HOME")?).join(".savrion")))?;
        Some(data.join(FILE))
    }

    /// False: the user chose Quit, and nothing was touched.
    pub fn goes_on() -> bool {
        let Some(has) = version() else { return true };
        let opened = file().and_then(|f| std::fs::read_to_string(f).ok());
        if !asks(&has, opened.as_deref()) {
            return true;
        }
        if !open_anyway(&has) {
            return false;
        }
        // What is wrong with the folder is said right after this.
        if let Ok(data) = crate::place::checked_data() {
            let _ = std::fs::write(data.join(FILE), MINE);
        }
        true
    }

    /// By the system itself, because there is no app yet that could show a window.
    fn open_anyway(has: &str) -> bool {
        #[link(name = "CoreFoundation", kind = "framework")]
        unsafe extern "C" {
            fn CFUserNotificationDisplayAlert(
                timeout: f64,
                flags: usize,
                icon: *const c_void,
                sound: *const c_void,
                localization: *const c_void,
                header: *const c_void,
                message: *const c_void,
                default_button: *const c_void,
                alternate_button: *const c_void,
                other_button: *const c_void,
                response: *mut usize,
            ) -> i32;
        }
        const CAUTION: usize = 2;
        const ALTERNATE: usize = 1;
        let (header, message) = words(has);
        let words = format!("{header} {message}");
        let texts = [&header, &message, "Quit", "Open anyway"].map(NSString::from_str);
        let [header, message, quit, open] =
            [0, 1, 2, 3].map(|i| std::ptr::from_ref::<NSString>(&texts[i]).cast::<c_void>());
        let (none, mut answer) = (std::ptr::null(), 0);
        // SAFETY: exists since macOS 10.0. An NSString is a CFString, all four live until it returns, and no time means that it
        // waits for the user.
        let failed = unsafe {
            CFUserNotificationDisplayAlert(
                0.0,
                CAUTION,
                none,
                none,
                none,
                header,
                message,
                quit,
                open,
                none,
                &mut answer,
            )
        };
        if failed != 0 {
            crate::no_start(&words);
            return false;
        }
        answer & 3 == ALTERNATE
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_older_macos_asks_once_for_each_version_of_savrion() {
        for has in ["11.0", "12.7", "12.7.6", "13", "13.2.1"] {
            assert!(asks(has, None), "{has}");
            assert!(asks(has, Some("0.0.1")), "{has}");
            assert!(!asks(has, Some(&format!("{MINE}\n"))), "{has}");
        }
        for has in [
            "13.3", "13.3.1", "13.10", "14", "26.1", "10.16", "10.15.7", "", "unknown",
        ] {
            assert!(!asks(has, None), "{has}");
        }
        let (header, message) = words("12.7");
        assert_eq!(header, "Savrion needs macOS 13.3 or newer.");
        assert_eq!(message, "This Mac has 12.7. It may not work well here.");
        assert!(FILE.ends_with(".txt"));
    }

    #[test]
    fn another_version_counts_only_in_a_test() {
        let with = |names: &'static [&str]| {
            pretended(move |name| names.contains(&name).then(|| "12.7".to_owned()))
        };
        assert_eq!(with(&["SAVRION_MACOS"]), None);
        assert_eq!(with(&["SAVRION_MACOS", "SAVRION_DATA"]), None);
        assert_eq!(with(&["SAVRION_MACOS", "SAVRION_POS"]), None);
        let all = ["SAVRION_MACOS", "SAVRION_DATA", "SAVRION_POS"];
        assert_eq!(
            pretended(|name| all.contains(&name).then(|| "12.7".to_owned())).as_deref(),
            Some("12.7")
        );
    }
}
