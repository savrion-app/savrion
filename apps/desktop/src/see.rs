//! Files beside the chat that aren't text or a picture: PDF, web pages, sound and film. They can come from an agent or from the
//! internet, so nothing in them may reach the page of the app. A PDF and a web page stand in a frame at an address of their own
//! (`doc`), with rules that go with every answer: no place of its own (`sandbox`), nothing from the internet, and no scripts unless
//! the user said so for this file.
//!
//! A frame can't use our commands, and three things see to that, because none of them may be the only one. It has no key for them: on
//! Windows the start scripts of a window go to its frames too, so build.rs keeps the key out of there. It has no origin, and Tauri
//! refuses a command without one; with one it would count as our own page, because these addresses are ours. And its rules let it ask
//! nothing of the address for commands.

use crate::browser::site::{self, PIECE};
use crate::{files, link, place};
use protocol::{Problem, ProblemKind};
use std::collections::VecDeque;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use tauri::http::{Method, Request, Response};
use tauri::{Manager, Runtime};

/// Where frames and films come from, as the page names it.
const ROOT: &str = if cfg!(windows) {
    "http://doc.localhost"
} else {
    "doc://localhost"
};
/// Where a web page stands whose scripts run. A script that never ends stops everything from the same address, so this one isn't
/// shared with a PDF or with a page without scripts. Only on Windows: elsewhere no script of a page runs in the app.
const RUN: &str = "http://run.localhost";
/// A PDF goes to its frame as a whole.
const LARGEST: u64 = 150 << 20;
const LARGEST_PAGE: u64 = 20 << 20;
/// What a player that doesn't ask for parts gets at once.
const WHOLE: u64 = 64 << 20;

/// A web page that may be shown, with what the user allowed it. The address holds a word that nobody can guess, so a page that
/// goes to another address in its frame can't give itself more.
struct Page {
    word: String,
    top: PathBuf,
    /// The folder of the page, from the top. It can't reach anything above it.
    base: String,
    scripts: bool,
    net: bool,
}

#[derive(Default)]
pub struct Pages(Mutex<VecDeque<Page>>);

fn no(text: impl Into<String>) -> Problem {
    Problem {
        kind: ProblemKind::Other,
        text: text.into(),
        detail: None,
    }
}
const GONE: &str = "This file isn't there anymore.";

fn ending(name: &str) -> String {
    let e = Path::new(name).extension().and_then(|e| e.to_str());
    e.unwrap_or_default().to_ascii_lowercase()
}

/// Sound and film that a web view may be able to play. What it really plays differs by system, and it says so itself.
fn plays(name: &str) -> Option<&'static str> {
    Some(match ending(name).as_str() {
        "mp4" | "m4v" => "video/mp4",
        "mov" => "video/quicktime",
        "webm" => "video/webm",
        "mkv" => "video/x-matroska",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "m4a" => "audio/mp4",
        "aac" => "audio/aac",
        "ogg" | "oga" | "opus" => "audio/ogg",
        "flac" => "audio/flac",
        _ => return None,
    })
}

fn parts(path: &str) -> Vec<String> {
    path.split('/').map(str::to_owned).collect()
}

/// The bytes of a PDF, or of sound and film where the web view can't ask for them itself (WebKit on Linux).
fn whole(top: &Path, path: &str) -> Result<Vec<u8>, Problem> {
    let pdf = ending(path) == "pdf";
    if !pdf && plays(path).is_none() {
        return Err(no("Savrion can't show this kind of file."));
    }
    let (file, size) = files::opened(top, &parts(path)).ok_or_else(|| no(GONE))?;
    if size == 0 {
        return Err(no("This file is empty."));
    }
    if size > LARGEST {
        return Err(no("This file is too large to show here."));
    }
    let mut bytes = Vec::with_capacity(size as usize);
    file.take(LARGEST)
        .read_to_end(&mut bytes)
        .map_err(|_| no("Savrion can't read this file."))?;
    let start = &bytes[..bytes.len().min(1024)];
    if pdf && !start.windows(5).any(|w| w == b"%PDF-") {
        return Err(no("This isn't a PDF, whatever its name says."));
    }
    Ok(bytes)
}

#[tauri::command]
pub async fn see_file(
    task: String,
    path: String,
    link: tauri::State<'_, link::Link>,
) -> Result<tauri::ipc::Response, Problem> {
    let top = link.task_folder(&place::data(), &task);
    let top = top.ok_or_else(|| no(GONE))?;
    tauri::async_runtime::spawn_blocking(move || whole(&top, &path))
        .await
        .unwrap_or_else(|_| Err(no("Savrion can't read this file.")))
        .map(tauri::ipc::Response::new)
}

/// The address of a web page for its frame. A new one each time: what the user allows counts for this look at it.
#[tauri::command]
pub fn see_page(
    task: String,
    path: String,
    scripts: bool,
    net: bool,
    link: tauri::State<'_, link::Link>,
    pages: tauri::State<'_, Pages>,
) -> Result<String, Problem> {
    let top = link.task_folder(&place::data(), &task);
    pages.begin(top.ok_or_else(|| no(GONE))?, &path, scripts, net)
}

/// Forty letters that nobody can guess.
fn word() -> Option<String> {
    let mut bytes = [0u8; 20];
    getrandom::fill(&mut bytes).ok()?;
    Some(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

impl Pages {
    fn begin(&self, top: PathBuf, path: &str, scripts: bool, net: bool) -> Result<String, Problem> {
        if !["html", "htm"].contains(&ending(path).as_str()) {
            return Err(no("This isn't a web page."));
        }
        let names = parts(path);
        let (_, size) = files::opened(&top, &names).ok_or_else(|| no(GONE))?;
        if size == 0 {
            return Err(no("This file is empty."));
        }
        if size > LARGEST_PAGE {
            return Err(no("This page is too large to show here."));
        }
        let word = word().ok_or_else(|| no("Savrion can't show this page now."))?;
        let mut url = tauri::Url::parse("http://x/").map_err(|_| no(GONE))?;
        if let Ok(mut s) = url.path_segments_mut() {
            s.clear().push("page").push(&word).extend(&names);
        }
        // WebKit runs a frame together with the app, so a script that never ends would take the window along.
        let scripts = scripts && cfg!(windows);
        let address = format!("{}{}", if scripts { RUN } else { ROOT }, url.path());
        let mut all = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        all.push_back(Page {
            word,
            top,
            base: names[..names.len() - 1].join("/"),
            scripts,
            net,
        });
        // The ones that are still looked at are the last ones.
        while all.len() > 50 {
            all.pop_front();
        }
        Ok(address)
    }

    /// `rest`: what comes after `/page/`. `run`: asked at the address for pages with scripts.
    fn answer(&self, rest: &str, range: Option<&str>, run: bool) -> Option<Said> {
        let (word, path) = rest.split_once('/')?;
        let all = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let page = all.iter().find(|p| p.word == word && p.scripts == run)?;
        let nonce = self::word()?;
        let here = format!("{}/page/{word}/", if run { RUN } else { ROOT });
        let mut said = if path == OURS {
            Said::new(200, "text/javascript", PAGE.into())
        } else {
            let (top, base) = (page.top.clone(), page.base.clone());
            let (scripts, net) = (page.scripts, page.net);
            drop(all);
            let text = path.strip_prefix(TEXT);
            let (path, text) = (text.unwrap_or(path), text.is_some());
            let mut said = Said::from(site::answer(&top, &base, path, range));
            if said.kind().starts_with("text/html") && said.status == 200 {
                let (bytes, kind) = letters(&said.bytes);
                (said.bytes, said.headers[0].1) = match (scripts, text) {
                    (true, _) => (with_ours(&bytes, &here, &nonce), format!("text/html{kind}")),
                    // Our script takes the page as text, and shows what can't reach out.
                    (_, false) => (still(&bytes, &here, &nonce), format!("text/html{kind}")),
                    (_, true) => (bytes, format!("text/plain{kind}")),
                };
            } else if text {
                said = Said::nothing();
            }
            said.add(
                "Content-Security-Policy",
                rules(&here, &nonce, scripts, net),
            );
            said
        };
        // Only a page may fill the frame. A drawing would come there without our script in front, and with what it brings along (a hint
        // to connect somewhere is enough). As a part of a page this word means nothing.
        if said.status < 300 && !said.kind().starts_with("text/html") {
            said.add("Content-Disposition", "attachment");
        }
        // A page has no origin of its own, so for the browser its own parts come from elsewhere. Nobody else knows the address.
        said.add("Access-Control-Allow-Origin", "*");
        said.add("X-DNS-Prefetch-Control", "off");
        said.add("Referrer-Policy", "no-referrer");
        Some(said)
    }
}

const PAGE: &str = include_str!("see/page.js");
/// The name of our own script in a page. No file has it: names with a dot in front are never given out.
const OURS: &str = ".savrion.js";
/// What stands before the path of a page to get it as text.
const TEXT: &str = ".savrion/";
/// The rules are a file, so that the test with a real browser checks these very words.
const POLICY: &str = include_str!("see/policy.txt");
fn rules(here: &str, nonce: &str, scripts: bool, net: bool) -> String {
    // Only `https:`. Our own addresses and the programs on this computer are `http:`.
    let far = if net { " https:" } else { "" };
    let run = match scripts {
        true => format!("{here} 'unsafe-inline' 'unsafe-eval' data: blob:{far}"),
        false => format!("'nonce-{nonce}'"),
    };
    let ask = match (scripts, net) {
        // Only our own script runs then, and it reads the page.
        (false, _) => here,
        // A script can always make a browser look up or connect to a site, so it gets nothing to tell there.
        (true, false) => "'none'",
        // What it reads here could go there.
        (true, true) => "https: wss:",
    };
    POLICY
        .trim()
        .replace("{here}", here)
        .replace("{net}", far)
        .replace("{run}", &run)
        .replace("{work}", if scripts { "blob: data:" } else { "'none'" })
        .replace("{ask}", ask)
}

/// The page in letters that every browser reads, and what to say about them: what we put in it could push the page's own word on
/// that too far down.
fn letters(bytes: &[u8]) -> (Vec<u8>, &'static str) {
    let wide = |b: &[u8], join: fn([u8; 2]) -> u16| {
        let units = b.chunks_exact(2).map(|c| join([c[0], c[1]]));
        char::decode_utf16(units)
            .map(|c| c.unwrap_or('\u{fffd}'))
            .collect::<String>()
            .into_bytes()
    };
    let bytes = match bytes {
        [0xff, 0xfe, rest @ ..] => wide(rest, u16::from_le_bytes),
        [0xfe, 0xff, rest @ ..] => wide(rest, u16::from_be_bytes),
        [0xef, 0xbb, 0xbf, rest @ ..] => rest.to_vec(),
        _ => bytes.to_vec(),
    };
    let kind = match std::str::from_utf8(&bytes) {
        Ok(_) => "; charset=utf-8",
        Err(_) => "",
    };
    (bytes, kind)
}

/// Puts our script before everything of the page, but after its first line: without that a browser draws a page as in 1998.
fn with_ours(bytes: &[u8], here: &str, nonce: &str) -> Vec<u8> {
    let script = format!(r#"<script nonce="{nonce}" src="{here}{OURS}"></script>"#);
    let at = first_line(bytes);
    let mut out = Vec::with_capacity(bytes.len() + script.len());
    out.extend_from_slice(&bytes[..at]);
    out.extend_from_slice(script.as_bytes());
    out.extend_from_slice(&bytes[at..]);
    out
}

/// Only the first line of the page, and our script that fetches the rest.
fn still(bytes: &[u8], here: &str, nonce: &str) -> Vec<u8> {
    let mut out = bytes[..first_line(bytes)].to_vec();
    let script = format!(r#"<script nonce="{nonce}" src="{here}{OURS}" data-still></script>"#);
    out.extend_from_slice(script.as_bytes());
    out
}

/// Where `<!doctype html>` ends. 0: there is none, and then nothing changes by coming before it.
fn first_line(bytes: &[u8]) -> usize {
    let mut at = 0;
    let find = |from: usize, what: &[u8]| {
        let found = bytes[from..].windows(what.len()).position(|w| w == what);
        found.map(|i| from + i + what.len())
    };
    loop {
        while bytes.get(at).is_some_and(u8::is_ascii_whitespace) {
            at += 1;
        }
        let rest = &bytes[at..];
        if rest.starts_with(b"<!--") {
            match find(at + 4, b"-->") {
                Some(end) => at = end,
                None => return 0,
            }
        } else if rest.len() > 9 && rest[..9].eq_ignore_ascii_case(b"<!doctype") {
            return find(at, b">").unwrap_or(0);
        } else {
            return 0;
        }
    }
}

struct Said {
    status: u16,
    headers: Vec<(String, String)>,
    bytes: Vec<u8>,
}

impl Said {
    fn new(status: u16, kind: &str, bytes: Vec<u8>) -> Said {
        let headers = vec![
            ("Content-Type".into(), kind.into()),
            ("X-Content-Type-Options".into(), "nosniff".into()),
            ("Cache-Control".into(), "no-store".into()),
        ];
        Said {
            status,
            headers,
            bytes,
        }
    }
    fn nothing() -> Said {
        Said::new(404, "text/plain; charset=utf-8", vec![])
    }
    fn add(&mut self, name: &str, value: impl Into<String>) {
        self.headers.push((name.into(), value.into()));
    }
    fn kind(&self) -> &str {
        self.headers.first().map_or("", |h| &h.1)
    }
}

/// The kind always stands first there.
impl From<site::Answer> for Said {
    fn from(a: site::Answer) -> Said {
        let headers = a.headers.split("\r\n").filter_map(|h| h.split_once(": "));
        Said {
            status: a.status as u16,
            headers: headers.map(|(k, v)| (k.into(), v.into())).collect(),
            bytes: a.bytes,
        }
    }
}

/// Sound and film in parts, as the player asks for them, so that a long one doesn't fill the memory.
fn play(top: &Path, names: &[String], range: Option<&str>) -> Option<Said> {
    let kind = plays(names.last()?)?;
    let (mut file, all) = files::opened(top, names)?;
    let mut start = [0; 4];
    // Named as sound, but a program inside.
    if all == 0 || file.read(&mut start).ok()? < 4 || files::starts_program(&start) {
        return None;
    }
    let whole = range.is_none() && all <= WHOLE;
    let (from, to) = match range {
        Some(r) => site::wanted(r, all)?,
        None if whole => (0, all),
        None => (0, PIECE),
    };
    let mut bytes = vec![];
    file.seek(SeekFrom::Start(from)).ok()?;
    file.take(to - from).read_to_end(&mut bytes).ok()?;
    let last = (from + bytes.len() as u64).checked_sub(1)?;
    let mut said = Said::new(if whole { 200 } else { 206 }, kind, bytes);
    said.add("Accept-Ranges", "bytes");
    if !whole {
        said.add("Content-Range", format!("bytes {from}-{last}/{all}"));
    }
    Some(said)
}

/// The rules of the frame that draws a PDF. It's our own page with PDF.js, which gets the bytes from the app and has no way to
/// anywhere: a file that tricks it is alone in there. Its drawers of old kinds of pictures are WebAssembly.
fn pdf_rules() -> String {
    let own = format!("{ROOT}/pdf/");
    format!(
        "default-src 'none'; script-src {own} 'wasm-unsafe-eval'; worker-src blob:; connect-src {own}; style-src {own} \
         'unsafe-inline'; img-src blob: data:; font-src {own} blob: data:; base-uri 'none'; form-action 'none'; webrtc 'block'; \
         sandbox allow-scripts"
    )
}

/// Everything at the address `doc`.
pub fn answer<R: Runtime>(
    app: &tauri::AppHandle<R>,
    request: &Request<Vec<u8>>,
    run: bool,
) -> Response<Vec<u8>> {
    let range = request.headers().get("range").and_then(|r| r.to_str().ok());
    let found = || {
        if request.method() != Method::GET {
            return None;
        }
        let (what, rest) = request
            .uri()
            .path()
            .trim_start_matches('/')
            .split_once('/')?;
        match what {
            "page" => app.state::<Pages>().answer(rest, range, run),
            _ if run => None,
            "play" => {
                let names: Vec<String> =
                    rest.split('/').map(files::decode).collect::<Option<_>>()?;
                let (task, names) = names.split_first()?;
                let top = app
                    .state::<link::Link>()
                    .task_folder(&place::data(), task)?;
                play(&top, names, range)
            }
            "pdf" => {
                let own = |c: char| c.is_ascii_alphanumeric() || "-_./".contains(c);
                if !rest.chars().all(own) || rest.contains("..") {
                    return None;
                }
                let asset = app.asset_resolver().get(format!("pdf/{rest}"))?;
                let mut said = Said::new(200, &asset.mime_type, asset.bytes);
                said.add("Content-Security-Policy", pdf_rules());
                said.add("Access-Control-Allow-Origin", "*");
                Some(said)
            }
            _ => None,
        }
    };
    let said = found().unwrap_or_else(Said::nothing);
    let mut r = Response::builder().status(said.status);
    for (name, value) in said.headers {
        r = r.header(name, value);
    }
    r.body(said.bytes).unwrap_or_default()
}

/// A frame of ours, for WebKit: it asks about frames as well as about the page. Our page only has frames of this address.
pub fn is_frame(url: &tauri::Url) -> bool {
    url.scheme() == "doc"
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::{self, File};

    fn header<'a>(said: &'a Said, name: &str) -> &'a str {
        let found = said.headers.iter().find(|h| h.0 == name);
        found.map_or("", |h| &h.1)
    }

    #[test]
    fn a_web_page_gets_its_own_folder_and_nothing_else() {
        let d = tempfile::tempdir().unwrap();
        let top = d.path();
        fs::create_dir_all(top.join("site/img")).unwrap();
        fs::write(top.join("site/a b.html"), "<!doctype html><p>Hi").unwrap();
        fs::write(top.join("site/more.html"), "<p>More").unwrap();
        fs::write(top.join("site/draw.svg"), "<svg/>").unwrap();
        fs::write(top.join("site/.env"), "KEY=1").unwrap();
        fs::write(top.join("site/notes.txt"), "mine").unwrap();
        fs::write(top.join("top.css"), "p{}").unwrap();
        let pages = Pages::default();
        let at = |scripts, net| {
            let url = pages.begin(top.into(), "site/a b.html", scripts, net);
            url.unwrap().replace(&format!("{ROOT}/page/"), "")
        };
        let first = at(false, false);
        assert!(first.ends_with("/site/a%20b.html"), "{first}");
        let word = first.split_once('/').unwrap().0.to_owned();
        assert_eq!(word.len(), 40);
        let ask = |path: &str| {
            pages
                .answer(&format!("{word}/{path}"), None, false)
                .unwrap()
        };
        let said = ask("site/a%20b.html");
        assert_eq!(said.status, 200);
        assert_eq!(said.kind(), "text/html; charset=utf-8");
        let rules = header(&said, "Content-Security-Policy");
        for r in [
            "default-src 'none'",
            "script-src 'nonce-",
            "worker-src 'none'",
            "form-action 'none'",
            "sandbox allow-scripts",
        ] {
            assert!(rules.contains(r), "{r} in {rules}");
        }
        assert!(
            !rules.contains("https:") && !rules.contains("same-origin") && !rules.contains('{')
        );
        let nonce = rules.split("'nonce-").nth(1).unwrap().split('\'').next();
        let text = String::from_utf8(said.bytes.clone()).unwrap();
        let ours = format!("<!doctype html><script nonce=\"{}\"", nonce.unwrap());
        assert!(
            text.starts_with(&ours) && text.ends_with("data-still></script>"),
            "{text}"
        );
        // Nothing of the page itself stands in there. It comes as text, which no browser runs.
        let text = ask(".savrion/site/a%20b.html");
        assert_eq!(text.kind(), "text/plain; charset=utf-8");
        assert_eq!(text.bytes, b"<!doctype html><p>Hi");
        for never in [
            "site/draw.svg",
            "site/.env",
            "site/notes.txt",
            "top.css",
            "site/../top.css",
            ".savrion.js",
            "",
        ] {
            assert_eq!(ask(&format!(".savrion/{never}")).status, 404, "{never}");
        }
        assert_ne!(
            header(&ask("site/a%20b.html"), "Content-Security-Policy"),
            rules,
            "another word every time"
        );
        // Another page and a drawing in the same folder have the same rules, also when the frame goes there itself.
        for other in ["site/more.html", "site/draw.svg", "site/.env"] {
            let said = ask(other);
            assert!(header(&said, "Content-Security-Policy").contains("sandbox"));
        }
        // A drawing is only ever a part of a page, never the page in the frame.
        let alone = |path: &str| header(&ask(path), "Content-Disposition").to_owned();
        assert_eq!(alone("site/draw.svg"), "attachment");
        assert_eq!(alone("site/more.html"), "");
        for never in [
            "site/.env",
            "site/notes.txt",
            "top.css",
            "site/../top.css",
            "site/%2e%2e/top.css",
            "site/..%2ftop.css",
            "",
        ] {
            assert_eq!(ask(never).status, 404, "{never}");
        }
        assert!(pages.answer("0000/site/a%20b.html", None, false).is_none());
        // A page with scripts has an address of its own, and neither answers for the other.
        assert!(pages.answer(&first, None, true).is_none());
        #[cfg(windows)]
        {
            let url = pages
                .begin(top.into(), "site/a b.html", true, false)
                .unwrap();
            let runs = url.strip_prefix("http://run.localhost/page/").unwrap();
            assert!(pages.answer(runs, None, false).is_none());
            let said = pages.answer(runs, None, true).unwrap();
            assert!(said.bytes.ends_with(b"<p>Hi"));
        }
        assert!(!at(false, true).starts_with(&word), "an own address");
        for wrong in ["site/notes.txt", "../x.html", "site/gone.html", "site", ""] {
            assert!(
                pages.begin(top.into(), wrong, false, false).is_err(),
                "{wrong}"
            );
        }
        fs::write(top.join("none.html"), "").unwrap();
        let why = pages.begin(top.into(), "none.html", false, false);
        assert_eq!(why.unwrap_err().text, "This file is empty.");
    }

    #[test]
    fn what_the_user_allows_is_what_it_gets() {
        let r = |scripts, net| rules("http://doc.localhost/page/w/", "n", scripts, net);
        let part = |r: &str, name: &str| {
            let found = r.split("; ").find(|p| p.starts_with(name));
            found.unwrap_or_default().to_owned()
        };
        assert!(part(&r(false, true), "img-src").ends_with(" https:"));
        assert_eq!(part(&r(false, true), "script-src"), "script-src 'nonce-n'");
        assert_eq!(
            part(&r(false, true), "connect-src"),
            "connect-src http://doc.localhost/page/w/"
        );
        assert_eq!(part(&r(true, false), "connect-src"), "connect-src 'none'");
        assert!(!r(true, false).contains("https:"));
        assert!(part(&r(true, false), "script-src").contains("'unsafe-inline'"));
        // Never what it can read here together with a way out, and never the other addresses of the app.
        assert_eq!(
            part(&r(true, true), "connect-src"),
            "connect-src https: wss:"
        );
        for (s, n) in [(false, false), (false, true), (true, false), (true, true)] {
            let all = r(s, n);
            assert!(!all.contains(" http: ") && !all.contains("tauri") && !all.contains("ipc"));
            assert!(all.ends_with("sandbox allow-scripts"));
        }
    }

    #[test]
    fn our_script_comes_first_in_any_page() {
        let put = |b: &[u8]| {
            let (bytes, kind) = letters(b);
            let bytes = with_ours(&bytes, "h/", "n");
            let text = String::from_utf8_lossy(&bytes).into_owned();
            let ours = "<script nonce=\"n\" src=\"h/.savrion.js\"></script>";
            assert_eq!(text.matches(ours).count(), 1);
            (text.replace(ours, "|"), kind.contains("utf-8"))
        };
        assert_eq!(put(b"<!DOCTYPE html>\n<p>a").0, "<!DOCTYPE html>|\n<p>a");
        assert_eq!(
            put(b" <!-- <!doctype x> --> <!doctype html><p>").0,
            " <!-- <!doctype x> --> <!doctype html>|<p>"
        );
        assert_eq!(put(b"<p>a").0, "|<p>a");
        assert_eq!(put(b"<!-- never ends").0, "|<!-- never ends");
        assert_eq!(put(b"<!doctype html").0, "|<!doctype html");
        assert_eq!(put(b"\xff\xfe<\0p\0>\0").0, "|<p>");
        assert_eq!(
            put(b"\xef\xbb\xbf<!doctype html>\xc3\xa9").0,
            "<!doctype html>|\u{e9}"
        );
        assert!(put(b"\xc3\xa9").1 && !put(b"caf\xe9").1);
    }

    #[test]
    fn sound_and_film_come_in_parts() {
        let d = tempfile::tempdir().unwrap();
        let top = d.path();
        fs::write(top.join("a.mp3"), b"0123456789").unwrap();
        fs::write(top.join("evil.mp3"), b"MZ\x90\0rest").unwrap();
        fs::write(top.join("none.mp4"), b"").unwrap();
        fs::write(top.join("a.exe"), b"0123456789").unwrap();
        let ask = |name: &str, range| play(top, &parts(name), range);
        let all = ask("a.mp3", None).unwrap();
        assert_eq!(
            (all.status, all.kind(), all.bytes.len()),
            (200, "audio/mpeg", 10)
        );
        let some = ask("a.mp3", Some("bytes=2-4")).unwrap();
        assert_eq!((some.status, &some.bytes[..]), (206, &b"234"[..]));
        assert_eq!(header(&some, "Content-Range"), "bytes 2-4/10");
        for never in ["evil.mp3", "none.mp4", "a.exe", "../a.mp3", "gone.mp3", ""] {
            assert!(ask(never, None).is_none(), "{never}");
        }
        assert!(ask("a.mp3", Some("bytes=20-")).is_none());
        // A film of several gigabytes never comes as a whole.
        let long = File::create(top.join("long.mp4")).unwrap();
        use std::io::Write;
        (&long).write_all(b"\0\0\0\x18ftyp").unwrap();
        long.set_len(WHOLE + 1).unwrap();
        let piece = ask("long.mp4", None).unwrap();
        assert_eq!((piece.status, piece.bytes.len() as u64), (206, PIECE));
    }

    #[test]
    fn a_pdf_comes_whole_or_says_why() {
        let d = tempfile::tempdir().unwrap();
        let top = d.path();
        fs::write(top.join("a.PDF"), b"%PDF-1.7 rest").unwrap();
        fs::write(top.join("b.pdf"), b"<html>").unwrap();
        fs::write(top.join("c.pdf"), b"").unwrap();
        fs::write(top.join("d.txt"), b"mine").unwrap();
        File::create(top.join("e.pdf"))
            .unwrap()
            .set_len(LARGEST + 1)
            .unwrap();
        assert_eq!(whole(top, "a.PDF").unwrap().len(), 13);
        let says = |path: &str| whole(top, path).unwrap_err().text;
        assert!(says("b.pdf").contains("isn't a PDF"));
        assert!(says("c.pdf").contains("empty"));
        assert!(says("d.txt").contains("kind"));
        assert!(says("e.pdf").contains("too large"));
        assert_eq!(says("../a.PDF"), GONE);
        assert_eq!(says("gone.pdf"), GONE);
    }
}
