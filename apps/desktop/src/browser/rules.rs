//! What a page in WebKit may do, for Mac and Linux. Plain code without WebKit, so that it's tested on every system. On Windows
//! `view.rs` has the same rules in the words of WebView2.

use super::site;
use tauri::Url;

/// WebKit doesn't let an app answer for an `http` address, so the files of a project have a scheme of their own there. Only the
/// page of that one task knows it. Everything outside the page goes on calling them `http://<task>.files.localhost/`.
pub const FILES: &str = "savrion-file";

/// The address as the page has it.
pub fn inside(url: &Url) -> Url {
    let rest = url.as_str().strip_prefix("http:");
    rest.filter(|_| site::is_any_file(url))
        .and_then(|rest| Url::parse(&format!("{FILES}:{rest}")).ok())
        .unwrap_or_else(|| url.clone())
}

/// And as the user and the agent see it. Also for a text with such an address in it.
pub fn outside(text: &str) -> String {
    text.replace(&format!("{FILES}://"), "http://")
}

/// The files of this task.
fn is_own(task: &str, url: &Url) -> bool {
    url.scheme() == FILES && site::is_file(task, url)
}

/// What fills the tab. A real server can be called `x.files.localhost` too, and there is nothing of ours at it.
pub fn may_go(task: &str, url: &str) -> bool {
    url == "about:blank"
        || Url::parse(url)
            .is_ok_and(|u| is_own(task, &u) || site::is_local(&u) && !site::is_any_file(&u))
}

/// Something of the page wants to go somewhere.
#[derive(Debug, Clone, Copy, Default)]
pub struct Wish<'a> {
    pub url: &'a str,
    /// Not the page itself, but a frame in it.
    pub frame: bool,
    /// It wants another window.
    pub window: bool,
    /// The user clicked, and not the agent.
    pub clicked: bool,
    /// The page asks to save what is there.
    pub saves: bool,
    /// The page in the tab is a file of this task now.
    pub from_file: bool,
}

#[derive(Debug, PartialEq, Clone, Copy)]
pub enum Go {
    Here,
    /// It becomes a download, and that asks the user.
    Save,
    /// Another site. It never opens here.
    Leaves,
    No,
}

pub fn goes(task: &str, w: Wish) -> Go {
    let Ok(url) = Url::parse(w.url) else {
        return Go::No;
    };
    let scheme = url.scheme();
    // What the page made itself.
    let made = matches!(scheme, "blob" | "data");
    let web = matches!(scheme, "http" | "https");
    if w.frame {
        let shows = made || scheme == "about" || (web && !site::is_any_file(&url));
        return match shows || (w.from_file && is_own(task, &url)) {
            true if w.saves => Go::Save,
            true => Go::Here,
            false => Go::No,
        };
    }
    if !may_go(task, w.url) {
        return match w.saves && made {
            true => Go::Save,
            false if web && !site::is_local(&url) => Go::Leaves,
            false => Go::No,
        };
    }
    match (w.saves, w.window) {
        (true, _) => Go::Save,
        // What would be another window opens in this one, after a click.
        (_, true) if !w.clicked => Go::No,
        _ => Go::Here,
    }
}

/// Where a download may come from after it was sent on. It asks the user anyway, with the name of where it began.
pub fn may_save(task: &str, url: &str) -> bool {
    url != "about:blank" && may_go(task, url)
}

/// Whether the page gets this file: `asked` is a file of this task, and it's the page itself (`main`) or a part of one that is
/// (`page`). So another website on this computer doesn't get it, not even as a picture.
pub fn gives(task: &str, asked: &str, page: &str, main: bool, method: &str) -> Option<Url> {
    let own = |u: &str| Url::parse(u).ok().filter(|u| is_own(task, u));
    let url = own(asked)?;
    (method == "GET" && (main || own(page).is_some())).then_some(url)
}

/// Why a page didn't load, in the words that the interface knows. None: it was stopped, by the user, by us, by a newer one or
/// because it became a download. Then the old page stays.
#[cfg(any(target_os = "macos", test))]
pub fn mac_reason(domain: &str, code: isize) -> Option<&'static str> {
    Some(match (domain, code) {
        ("NSURLErrorDomain", -999) | ("WebKitErrorDomain", 102 | 204) => return None,
        ("NSURLErrorDomain", -1004 | -1009) => "nobody",
        ("NSURLErrorDomain", -1001) => "slow",
        ("NSURLErrorDomain", -1003 | -1006) => "name",
        ("NSURLErrorDomain", -1005) => "cut",
        ("NSURLErrorDomain", -1011 | -1017) => "answer",
        _ => "other",
    })
}

/// The store of WebKit for the pages of one project in this data folder. Never the one of the interface: that has another
/// name (`mac_profile.rs`), or is WebKit's own.
#[cfg(any(not(windows), test))]
pub fn store(data: &[u8], profile: &str) -> [u8; 16] {
    use sha2::{Digest, Sha256};
    let mut all = Sha256::new();
    all.update(b"Savrion browser tab\0");
    all.update((data.len() as u64).to_be_bytes());
    all.update(data);
    all.update(profile.as_bytes());
    let mut id = [0; 16];
    id.copy_from_slice(&all.finalize()[..16]);
    id
}

/// A key that does something in Savrion and nothing that a website needs, as the interface names it. On a Mac `main` is Cmd.
pub fn ours(key: &str, main: bool, ctrl: bool, alt: bool, shift: bool) -> Option<String> {
    match key {
        "F6" | "F11" if !main && !ctrl && !alt => Some(key.into()),
        "Tab" if ctrl => Some(key.into()),
        _ => {
            let letter = key.to_ascii_lowercase();
            let one = matches!(letter.as_str(), "b" | "j" | "k" | "l" | "n" | "w");
            let holds = main && !shift && (!alt && one || alt && letter == "b");
            holds.then_some(letter)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OWN: &str = "savrion-file://t1.files.localhost/site/index.html";

    fn main(url: &str) -> Wish<'_> {
        Wish {
            url,
            clicked: true,
            ..Wish::default()
        }
    }

    #[test]
    fn files_have_their_own_address_inside_and_the_usual_one_outside() {
        let http = site::address("T1", "a b/x#1.html").unwrap();
        let own = inside(&http);
        assert_eq!(
            own.as_str(),
            "savrion-file://t1.files.localhost/a%20b/x%231.html"
        );
        assert_eq!(own.path(), http.path());
        assert_eq!(outside(own.as_str()), http.as_str());
        assert!(site::is_file("T1", &own) && site::is_any_file(&own));
        let other = Url::parse("http://localhost:5173/?u=http://x.files.localhost/").unwrap();
        assert_eq!(inside(&other), other);
    }

    #[test]
    fn only_this_computer_and_the_files_of_this_task_fill_the_tab() {
        for yes in [
            "about:blank",
            "http://localhost:5173/a",
            "https://127.0.0.1:8443/",
            "http://[::1]:3000/",
            "http://shop.localhost/",
            OWN,
        ] {
            assert!(may_go("T1", yes), "{yes}");
            assert_eq!(goes("T1", main(yes)), Go::Here, "{yes}");
        }
        for no in [
            "http://example.com/",
            "http://localhost.example.com/",
            "http://me:pw@localhost/",
            "http://192.168.1.5/",
            "savrion-file://t2.files.localhost/index.html",
            "savrion-file://localhost/index.html",
            "savrion-file://t1.files.localhost.example.com/",
            // Something real can listen there. The tab never asks it.
            "http://t1.files.localhost:8000/index.html",
            "http://t2.files.localhost/",
            "file:///etc/hosts",
            "file://localhost/etc/hosts",
            "tauri://localhost/",
            "ipc://localhost/browser",
            "pic://localhost/files/a.png",
            "doc://localhost/page/a",
            "javascript:alert(1)",
            "data:text/html,hi",
            "about:srcdoc",
            "mailto:a@example.com",
            "x-apple.systempreferences:",
            "",
        ] {
            assert!(!may_go("T1", no), "{no}");
            assert_ne!(goes("T1", main(no)), Go::Here, "{no}");
            assert_ne!(goes("T1", main(no)), Go::Save, "{no}");
        }
    }

    #[test]
    fn another_site_leaves_and_another_program_doesnt_start() {
        assert_eq!(goes("T1", main("https://example.com/a")), Go::Leaves);
        let window = Wish {
            window: true,
            clicked: false,
            ..main("https://example.com/a")
        };
        assert_eq!(goes("T1", window), Go::Leaves);
        for no in ["mailto:a@example.com", "file:///etc/hosts", "tel:1"] {
            assert_eq!(goes("T1", main(no)), Go::No, "{no}");
        }
    }

    #[test]
    fn a_window_only_opens_after_a_click_and_then_in_the_tab() {
        let window = |clicked| Wish {
            window: true,
            clicked,
            ..main("http://localhost:3000/two")
        };
        assert_eq!(goes("T1", window(true)), Go::Here);
        assert_eq!(goes("T1", window(false)), Go::No);
    }

    #[test]
    fn a_frame_shows_the_web_and_no_file_or_address_of_ours() {
        let frame = |url, from_file| {
            let w = Wish {
                frame: true,
                from_file,
                ..main(url)
            };
            goes("T1", w)
        };
        for yes in [
            "https://example.com/map",
            "about:srcdoc",
            "about:blank",
            "blob:http://localhost/1",
            "data:text/html,hi",
        ] {
            assert_eq!(frame(yes, false), Go::Here, "{yes}");
        }
        assert_eq!(frame(OWN, true), Go::Here);
        assert_eq!(frame(OWN, false), Go::No);
        for no in [
            "file:///etc/hosts",
            "tauri://localhost/",
            "ipc://localhost/browser",
            "pic://localhost/a.png",
            "doc://localhost/page/a",
            "savrion-file://t2.files.localhost/index.html",
            "http://t1.files.localhost/index.html",
        ] {
            assert_eq!(frame(no, true), Go::No, "{no}");
        }
    }

    #[test]
    fn a_download_comes_from_the_page_or_this_computer() {
        let save = |url| {
            let w = Wish {
                saves: true,
                clicked: false,
                ..main(url)
            };
            goes("T1", w)
        };
        assert_eq!(save("http://localhost:3000/bill.pdf"), Go::Save);
        assert_eq!(save("blob:http://localhost:3000/1"), Go::Save);
        assert_eq!(save("data:text/csv,1"), Go::Save);
        assert_eq!(save(OWN), Go::Save);
        assert_eq!(save("https://example.com/x.zip"), Go::Leaves);
        assert_eq!(save("file:///etc/hosts"), Go::No);
        assert!(may_save("T1", "http://localhost:3000/b"));
        for no in ["https://example.com/x", "file:///etc/hosts", "about:blank"] {
            assert!(!may_save("T1", no), "{no}");
        }
    }

    #[test]
    fn only_a_page_of_these_files_gets_them() {
        let gives = |asked, page, main| gives("T1", asked, page, main, "GET").is_some();
        assert!(gives(OWN, "", true));
        assert!(gives(OWN, "http://localhost:3000/", true));
        assert!(gives(OWN, OWN, false));
        assert!(!gives(OWN, "http://localhost:3000/", false));
        assert!(!gives(OWN, "about:blank", false));
        assert!(!gives(OWN, "savrion-file://t2.files.localhost/", false));
        let other = "savrion-file://t2.files.localhost/index.html";
        assert!(!gives(other, OWN, false) && !gives(other, OWN, true));
        assert!(super::gives("T1", OWN, OWN, true, "POST").is_none());
    }

    #[test]
    fn a_stopped_page_has_no_fault() {
        let why = |code| mac_reason("NSURLErrorDomain", code);
        assert_eq!(why(-1004), Some("nobody"));
        assert_eq!(why(-1001), Some("slow"));
        assert_eq!(why(-1003), Some("name"));
        assert_eq!((why(-999), why(-1200)), (None, Some("other")));
        assert_eq!(mac_reason("WebKitErrorDomain", 102), None);
        assert_eq!(mac_reason("WebKitErrorDomain", 101), Some("other"));
    }

    #[test]
    fn every_project_and_data_folder_has_a_store_of_its_own() {
        let one = store(b"/data", "p1");
        assert_eq!(one, store(b"/data", "p1"));
        assert_ne!(one, store(b"/data", "p2"));
        assert_ne!(one, store(b"/datap", "1"));
        assert_ne!(one, store(b"/other", "p1"));
        // WebKit refuses a name that is all zeros.
        assert_ne!(one, [0; 16]);
    }

    #[test]
    fn the_page_keeps_every_key_that_isnt_ours() {
        let key = |k, main, ctrl, alt, shift| ours(k, main, ctrl, alt, shift);
        assert_eq!(key("K", true, false, false, false).as_deref(), Some("k"));
        assert_eq!(key("b", true, false, true, false).as_deref(), Some("b"));
        assert_eq!(key("Tab", false, true, false, true).as_deref(), Some("Tab"));
        assert_eq!(key("F6", false, false, false, true).as_deref(), Some("F6"));
        for (k, main, alt, shift) in [
            ("k", false, false, false),
            ("c", true, false, false),
            ("v", true, false, false),
            ("k", true, false, true),
            ("k", true, true, false),
            ("Tab", true, false, false),
            ("F6", true, false, false),
        ] {
            assert_eq!(key(k, main, false, alt, shift), None, "{k}");
        }
    }

    /// Without this in Info.plist macOS itself refuses `http` addresses in the packed app, and the flows can't see that: they
    /// start the program without its bundle.
    #[test]
    fn the_mac_app_may_show_pages_of_this_computer() {
        let bundle = include_str!("../../../../packaging/mac/bundle.mjs");
        for key in [
            "NSAllowsArbitraryLoadsInWebContent",
            "NSCameraUsageDescription",
        ] {
            assert!(bundle.contains(key), "{key}");
        }
    }
}
