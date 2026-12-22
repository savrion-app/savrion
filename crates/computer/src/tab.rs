//! On which system the browser tab beside a chat is there. The window, the engine and the page all ask here, so there is one
//! switch for each system.

/// Turn this on after every flow of `ui/test/e2e/browser.mjs` passed on a Mac of GitHub, and not before.
const MAC: bool = false;
/// The same for Linux.
const LINUX: bool = false;

/// Whether the tab is there, and with it the tool that lets an agent use the page. `SAVRION_BROWSER=try` turns it on where the
/// switch is still off: the flows need that, because they are what the switch waits for.
pub fn browser_tab() -> bool {
    let system = std::env::consts::OS;
    let tries = std::env::var("SAVRION_BROWSER").is_ok_and(|v| v == "try");
    browser_tab_on(system) || (tries && matches!(system, "macos" | "linux"))
}

/// What the switch of a system says (`std::env::consts::OS`).
pub fn browser_tab_on(system: &str) -> bool {
    match system {
        "windows" => true,
        "macos" => MAC,
        "linux" => LINUX,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_has_the_tab_and_the_others_wait_for_their_switch() {
        assert!(browser_tab_on("windows"));
        assert_eq!((browser_tab_on("macos"), browser_tab_on("linux")), (MAC, LINUX));
        assert!(!browser_tab_on("freebsd"));
        assert!(!cfg!(windows) || browser_tab());
    }
}
