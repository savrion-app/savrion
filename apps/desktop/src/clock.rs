//! Whether this computer writes a time as 21:52 or as 9:52 PM. The page only knows its language, and an English Windows in
//! the Netherlands is set to 21:52 all the same. Only read.

/// "12" or "24". Null: not known, then the page goes by its language. Asked at the start and when the window comes in front.
#[tauri::command]
pub async fn clock_hours() -> Option<&'static str> {
    read()
}

/// The short time of Windows, such as `HH:mm` or `h:mm tt`. What stands between quotes is text.
#[cfg(any(windows, test))]
fn of_format(format: &str) -> Option<&'static str> {
    let codes: String = format.split('\'').step_by(2).collect();
    match (codes.contains('H'), codes.contains('h')) {
        (true, _) => Some("24"),
        (_, true) => Some("12"),
        _ => None,
    }
}

#[cfg(windows)]
fn read() -> Option<&'static str> {
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_SZ, RegGetValueW};
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (key, name) = (wide(r"Control Panel\International"), wide("sShortTime"));
    let mut value = [0u16; 128];
    let mut len = size_of_val(&value) as u32;
    // SAFETY: both names end with a 0, and `len` is the size of `value` in bytes.
    let r = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            value.as_mut_ptr().cast(),
            &mut len,
        )
    };
    let end = value.iter().position(|c| *c == 0)?;
    (r == 0)
        .then(|| of_format(&String::from_utf16_lossy(&value[..end])))
        .flatten()
}

/// What a small program of the system answers.
#[cfg(unix)]
fn said(program: &str, args: &[&str]) -> Option<String> {
    let out = std::process::Command::new(program)
        .args(args)
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

/// The two switches of the Mac's own settings. Without one of them the region decides, as in the page.
#[cfg(target_os = "macos")]
fn read() -> Option<&'static str> {
    let on = |k| said("/usr/bin/defaults", &["read", "-g", k]).is_some_and(|v| v == "1");
    if on("AppleICUForce24HourTime") {
        Some("24")
    } else {
        on("AppleICUForce12HourTime").then_some("12")
    }
}

/// GNOME and what is built on it. Elsewhere the language decides.
#[cfg(all(unix, not(target_os = "macos")))]
fn read() -> Option<&'static str> {
    let v = said(
        "gsettings",
        &["get", "org.gnome.desktop.interface", "clock-format"],
    )?;
    match v.trim_matches('\'') {
        "24h" => Some("24"),
        "12h" => Some("12"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::of_format;

    #[test]
    fn the_short_time_of_windows_says_12_or_24() {
        for f in ["HH:mm", "H:mm", "H.mm", "HH' h 'mm", "tt HH:mm"] {
            assert_eq!(of_format(f), Some("24"), "{f}");
        }
        for f in ["h:mm tt", "hh:mm tt", "tt h:mm", "h:mm 'H'"] {
            assert_eq!(of_format(f), Some("12"), "{f}");
        }
        assert_eq!(of_format(""), None);
        assert_eq!(of_format("'h'"), None);
    }
}
