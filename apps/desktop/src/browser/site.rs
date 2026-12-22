//! Which addresses belong in the browser tab, and the files of a project as a website. Plain code without WebView2.

use crate::files;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::net::IpAddr;
use std::path::Path;
use tauri::Url;

/// Pages of a project's own files stand at `http://<task>.files.localhost/`. Each task is a site of its own there. Nothing
/// listens at that address: the browser tab answers it itself, so no other program can ask for these files.
const FILES: &str = ".files.localhost";
/// What a video gets at once. It asks for the rest itself.
pub const PIECE: u64 = 4 << 20;
/// More than this is only given in parts: as a whole it would all be in memory, and a page can ask for it again and again.
pub const WHOLE: u64 = 64 << 20;

/// On this computer: the only pages that may fill the tab. The name counts, never what it looks up to, because any site
/// can let its name lead here.
pub fn is_local(url: &Url) -> bool {
    let Some(host) = url.host_str() else {
        return false;
    };
    let number = host.trim_start_matches('[').trim_end_matches(']');
    ["http", "https"].contains(&url.scheme())
        && url.username().is_empty()
        && url.password().is_none()
        && (host == "localhost"
            || host.ends_with(".localhost")
            || number.parse::<IpAddr>().is_ok_and(|a| a.is_loopback()))
}

/// The address of a file of a task, from the top of its folder with `/`.
#[cfg(any(windows, target_os = "macos", test))]
pub fn address(task: &str, path: &str) -> Option<Url> {
    let mut url = Url::parse(&format!("http://{}{FILES}/", task.to_lowercase())).ok()?;
    url.path_segments_mut()
        .ok()?
        .clear()
        .extend(path.split(['/', '\\']).filter(|p| !p.is_empty()));
    Some(url)
}

/// Whether an address is about the files of this task.
#[cfg(any(windows, target_os = "macos", test))]
pub fn is_file(task: &str, url: &Url) -> bool {
    url.host_str() == Some(&format!("{}{FILES}", task.to_lowercase()))
}

/// The files of any task.
pub fn is_any_file(url: &Url) -> bool {
    url.host_str().is_some_and(|h| h.ends_with(FILES))
}

#[derive(Debug, PartialEq)]
pub struct Answer {
    pub status: i32,
    pub headers: String,
    pub bytes: Vec<u8>,
}

/// What the tab answers for a file. `base` is the folder of the page that the user opened, from the top. A page can read
/// everything on its own site and send it anywhere, so only that folder and what is below it counts, only the kinds that a web
/// page needs, and never what begins with a dot (`.env`, `.git`), whatever other name it's asked by. A folder has no list.
pub fn answer(top: &Path, base: &str, path: &str, range: Option<&str>) -> Answer {
    read(top, base, path, range).unwrap_or_else(nothing)
}

pub fn nothing() -> Answer {
    Answer {
        status: 404,
        headers: "Content-Type: text/plain; charset=utf-8".into(),
        bytes: b"This file isn't part of this page.".to_vec(),
    }
}

fn read(top: &Path, base: &str, path: &str, range: Option<&str>) -> Option<Answer> {
    let parts: Vec<String> = path.split('/').map(files::decode).collect::<Option<_>>()?;
    // A `/` that was written as %2F would count as another folder.
    if parts.iter().any(|p| p.contains(['/', '\\'])) {
        return None;
    }
    let mut found = files::find(top, &parts.join("/"))?;
    if found.is_dir() {
        found = files::find(top, &format!("{}/index.html", parts.join("/")))?;
    }
    let base = files::find(top, base)?;
    if secret(&found, top)? || !found.starts_with(base) {
        return None;
    }
    let kind = kind_of(&found)?;
    let mut file = File::open(&found).ok()?;
    let all = file.metadata().ok().filter(|m| m.is_file())?.len();
    let same = format!(
        "Content-Type: {kind}\r\nX-Content-Type-Options: nosniff\r\nCache-Control: no-store\r\nAccept-Ranges: bytes"
    );
    let mut bytes = vec![];
    if let Some((from, to)) = range.and_then(|r| wanted(r, all)) {
        file.seek(SeekFrom::Start(from)).ok()?;
        file.take(to - from).read_to_end(&mut bytes).ok()?;
        let last = (from + bytes.len() as u64).checked_sub(1)?;
        return Some(Answer {
            status: 206,
            headers: format!("{same}\r\nContent-Range: bytes {from}-{last}/{all}"),
            bytes,
        });
    }
    if all > WHOLE {
        return Some(Answer {
            status: 413,
            headers: "Content-Type: text/plain; charset=utf-8\r\nAccept-Ranges: bytes".into(),
            bytes: b"This file is too large to give as a whole.".to_vec(),
        });
    }
    // It can grow while it's read.
    file.take(WHOLE).read_to_end(&mut bytes).ok()?;
    Some(Answer {
        status: 200,
        headers: same,
        bytes,
    })
}

/// `bytes=5-` or `bytes=5-9`, as from and one past the last.
pub fn wanted(range: &str, all: u64) -> Option<(u64, u64)> {
    let (from, to) = range.strip_prefix("bytes=")?.split_once('-')?;
    let from: u64 = from.trim().parse().ok()?;
    let to = match to.trim() {
        "" => all,
        n => n.parse::<u64>().ok()?.saturating_add(1),
    };
    (from < all).then(|| (from, to.min(all).min(from + PIECE)))
}

/// Judged by its real name.
fn secret(found: &Path, top: &Path) -> Option<bool> {
    let top = top.canonicalize().ok()?;
    let hidden = found.strip_prefix(&top).ok()?.components().any(|c| {
        let name = c.as_os_str().to_string_lossy();
        name.starts_with('.')
            || name.eq_ignore_ascii_case("auth.json")
            || name.eq_ignore_ascii_case("credentials.json")
    });
    Some(hidden)
}

fn ending(file: &Path) -> String {
    let e = file.extension().and_then(|e| e.to_str());
    e.unwrap_or_default().to_ascii_lowercase()
}

/// Nothing else is served: no source code, no notes, no keys.
fn kind_of(file: &Path) -> Option<&'static str> {
    Some(match ending(file).as_str() {
        "html" | "htm" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" | "map" => "application/json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "ico" => "image/x-icon",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        "ttf" => "font/ttf",
        "wasm" => "application/wasm",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "ogg" => "audio/ogg",
        "bmp" => "image/bmp",
        "otf" => "font/otf",
        "m4a" => "audio/mp4",
        "flac" => "audio/flac",
        "glb" => "model/gltf-binary",
        "gltf" => "model/gltf+json",
        _ => return None,
    })
}

/// What a page says about where an element was written, checked: the file really is in the project. `named` is a whole path or one
/// from the top. The page can say anything, so nothing outside the folder is even looked for. Only the WebView2 page asks.
#[cfg(any(windows, test))]
pub fn known(top: &Path, named: &str) -> Option<String> {
    known_path(top, named.split(['?', '#']).next()?)
}

/// URL syntax has already been removed. Keep literal punctuation in decoded names.
pub fn known_path(top: &Path, named: &str) -> Option<String> {
    let top = files::plain(&top.canonicalize().ok()?);
    let clean = named.replace('\\', "/");
    let front = format!("{}/", top.to_string_lossy().replace('\\', "/"));
    let rest = match clean.get(..front.len()) {
        Some(f) if f.eq_ignore_ascii_case(&front) => &clean[front.len()..],
        _ => clean.trim_start_matches('/'),
    };
    let found = files::find(&top, rest)?;
    if !found.is_file() || secret(&found, &top)? {
        return None;
    }
    let real = files::plain(&found);
    let path = real.strip_prefix(&top).ok()?.to_string_lossy();
    Some(path.replace('\\', "/"))
}

/// The line in a file where an element begins, by the beginning of its tag and else by its words. None when that could be more
/// than one place.
#[cfg(any(windows, test))]
pub fn line_of(top: &Path, path: &str, tag: &str, words: &str) -> Option<u32> {
    let file = files::find(top, path)?;
    if file.metadata().ok()?.len() > 4 << 20 {
        return None;
    }
    let text = std::fs::read_to_string(file).ok()?;
    let only = |what: &str| {
        let mut at = text.match_indices(what);
        let first = at.next()?.0;
        at.next().is_none().then_some(first)
    };
    let (tag, words) = (tag.trim(), words.trim());
    let at = (tag.len() > 4).then(|| only(tag)).flatten();
    let at = at.or_else(|| (words.len() > 3).then(|| only(words)).flatten())?;
    Some(text[..at].matches('\n').count() as u32 + 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn local(url: &str) -> bool {
        Url::parse(url).is_ok_and(|u| is_local(&u))
    }

    #[test]
    fn only_this_computer_is_local() {
        for yes in [
            "http://localhost:5173/a",
            "https://localhost",
            "http://127.0.0.1:8000",
            "http://127.1/",
            "http://2130706433/",
            "http://127.0.0.9/",
            "http://[::1]:3000/",
            "http://shop.localhost:5173/",
            "http://LOCALHOST/",
        ] {
            assert!(local(yes), "{yes}");
        }
        for no in [
            "http://example.com/",
            "http://localhost.example.com/",
            "http://notlocalhost/",
            "http://localhost@example.com/",
            "http://example.com#localhost",
            "http://me:pw@localhost/",
            "http://127.0.0.1.nip.io/",
            "http://192.168.1.5/",
            "http://0.0.0.0/",
            "http://[::ffff:8.8.8.8]/",
            "file:///C:/Windows/win.ini",
            "file://localhost/C:/a",
            "file://server/share",
            "javascript:alert(1)",
            "data:text/html,hi",
            "edge://settings",
            "tauri://localhost",
            "ftp://localhost/",
            "about:blank",
        ] {
            assert!(!local(no), "{no}");
        }
    }

    fn site() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let top = dir.path();
        fs::create_dir_all(top.join("a b/.git")).unwrap();
        fs::create_dir_all(top.join(".git")).unwrap();
        for (name, text) in [
            (
                "index.html",
                "<h1 id=\"top\">Hi</h1>\n<p>One\n<p class=\"x\">Two words",
            ),
            ("a b/index.html", "deep"),
            ("a b/app.js", "1"),
            (".env", "KEY=1"),
            (".git/config", "x"),
            ("server.pem", "x"),
            ("notes.md", "x"),
            ("main.py", "x"),
            ("film.mp4", "0123456789"),
        ] {
            fs::write(top.join(name), text).unwrap();
        }
        dir
    }

    #[test]
    fn a_very_large_file_only_comes_in_parts() {
        let dir = site();
        // Nothing is written: the disk only notes how long it is.
        let set = |name: &str, long| {
            let file = File::create(dir.path().join(name)).unwrap();
            file.set_len(long).unwrap();
        };
        set("large.wasm", WHOLE + 1);
        set("fits.wasm", WHOLE);
        let get = |path: &str, range| answer(dir.path(), "", path, range);
        let a = get("/large.wasm", None);
        assert_eq!((a.status, a.bytes.len() < 100), (413, true));
        // A range that can't be read, or that begins behind the end, asks for the whole file.
        for range in ["bytes=-5", "bytes=99999999999-", "lines=1-2"] {
            assert_eq!(get("/large.wasm", Some(range)).status, 413, "{range}");
        }
        let a = get("/large.wasm", Some("bytes=0-"));
        assert_eq!((a.status, a.bytes.len() as u64), (206, PIECE));
        let a = get("/fits.wasm", None);
        assert_eq!((a.status, a.bytes.len() as u64), (200, WHOLE));
    }

    #[test]
    fn serves_the_project_and_not_its_secrets() {
        let dir = site();
        let get = |p: &str| answer(dir.path(), "", p, None);
        assert_eq!(get("/").status, 200);
        assert!(get("/").headers.contains("text/html"));
        assert_eq!(get("/a%20b/").bytes, b"deep");
        fs::write(dir.path().join("a b/page#2.html"), "right page").unwrap();
        let link = address("task", "a b/page#2.html").unwrap();
        assert_eq!(link.path(), "/a%20b/page%232.html");
        assert_eq!(get(link.path()).bytes, b"right page");
        assert!(get("/a%20b/app.js").headers.contains("javascript"));
        for p in [
            "/.env",
            "/%2eenv",
            "/.ENV",
            "/a%20b/..%2f.env",
            "/../x",
            "/a%20b/%2e%2e/index.html",
            "/.git/config",
            "/GIT~1/config",
            "/server.pem",
            "/notes.md",
            "/main.py",
            "/a%20b/.git/",
            "/SERVER.PEM",
            "/.env::$DATA",
            "/index.html:x",
            "/C:/Windows/win.ini",
            "//server/share",
            "/nothing",
            "/%ff",
        ] {
            assert_eq!(get(p).status, 404, "{p}");
        }
    }

    #[test]
    fn preview_keeps_sign_in_json_private() {
        let dir = site();
        let top = dir.path();
        for name in [
            "credentials.json",
            "auth.json",
            "a b/CrEdEnTiAlS.JsOn",
            "a b/AUTH.JSON",
            "data.json",
        ] {
            fs::write(top.join(name), b"{}").unwrap();
        }
        for path in [
            "/credentials.json",
            "/auth.json",
            "/a%20b/CrEdEnTiAlS.JsOn",
            "/a%20b/%41UTH.JSON",
        ] {
            for range in [None, Some("bytes=0-0")] {
                assert_eq!(answer(top, "", path, range).status, 404, "{path}");
            }
        }
        assert_eq!(known(top, "/auth.json"), None);
        assert_eq!(answer(top, "", "/data.json", None).bytes, b"{}");
    }

    #[test]
    fn a_page_in_a_folder_only_gets_that_folder() {
        let dir = site();
        let get = |p: &str| answer(dir.path(), "a b", p, None).status;
        assert_eq!((get("/a%20b/app.js"), get("/a%20b/")), (200, 200));
        assert_eq!(
            (get("/index.html"), get("/film.mp4"), get("/")),
            (404, 404, 404)
        );
        assert_eq!(answer(dir.path(), "gone", "/index.html", None).status, 404);
    }

    #[test]
    fn a_film_comes_in_pieces() {
        let dir = site();
        let a = answer(dir.path(), "", "/film.mp4", Some("bytes=2-4"));
        assert_eq!((a.status, a.bytes.as_slice()), (206, &b"234"[..]));
        assert!(a.headers.contains("Content-Range: bytes 2-4/10"));
        assert_eq!(wanted("bytes=0-", 100 << 20), Some((0, PIECE)));
        assert_eq!(wanted("bytes=200-", 100), None);
    }

    #[test]
    fn the_address_of_a_file() {
        let url = address("01ABC", "a b/ü.html").unwrap();
        assert_eq!(
            url.as_str(),
            "http://01abc.files.localhost/a%20b/%C3%BC.html"
        );
        assert!(is_local(&url) && is_file("01ABC", &url) && !is_file("01ABD", &url));
        let up = address("T", "../../x").unwrap();
        assert!(!up.path().contains(".."));
    }

    #[test]
    fn what_a_page_says_about_its_files_is_checked() {
        let dir = site();
        let top = dir.path();
        let whole = files::plain(&top.canonicalize().unwrap())
            .join("a b")
            .join("app.js");
        assert_eq!(
            known(top, &whole.to_string_lossy()).as_deref(),
            Some("a b/app.js")
        );
        assert_eq!(
            known(top, "/a b/app.js?t=12").as_deref(),
            Some("a b/app.js")
        );
        for no in [
            "/.env",
            "../x",
            "C:/Windows/win.ini",
            "//server/share/a.js",
            "a b",
            "",
        ] {
            assert_eq!(known(top, no), None, "{no}");
        }
        assert_eq!(line_of(top, "index.html", "<p class=\"x\">", ""), Some(3));
        assert_eq!(line_of(top, "index.html", "<p", "Two words"), Some(3));
        assert_eq!(line_of(top, "index.html", "<p", "o"), None);
    }
}
