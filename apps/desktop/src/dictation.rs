//! Speaking a message instead of typing it. The page records, a program of its own writes it down (`crates/dictation`), and this
//! stands between them: it starts and ends that program, fetches a model when the user asks for one, and gives our own page the
//! microphone. The sound goes through memory only. It's never written to a file and never leaves this computer.
//!
//! The program lives as long as one message, so its memory comes back each time and nothing of it runs at the start.

#[path = "../../../crates/dictation/src/wire.rs"]
mod wire;

use crate::hidden;
use crate::update::here::{self, Miss};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use tauri::ipc::Channel;
use tauri::webview::{PermissionKind, PermissionResponse};
use tauri::{AppHandle, Emitter, Manager, Webview, WebviewWindow};
use tauri_plugin_opener::OpenerExt;
use wire::{Heard, Why};
#[cfg(windows)]
use {
    webview2_com::{Microsoft::Web::WebView2::Win32::*, PermissionRequestedEventHandler},
    windows_core::Interface,
};

/// What it can listen with. Fixed versions, so the sum is known before anything is fetched. docs/PARTS.md says why these two.
struct Model {
    id: &'static str,
    at: &'static str,
    file: &'static str,
    size: u64,
    sha256: &'static str,
    /// It has to be told which language it hears.
    asks: bool,
}

const MODELS: [Model; 2] = [
    // Parakeet Ultra by Moondream, made from NVIDIA's Parakeet TDT 0.6B v3. CC BY 4.0. 25 European languages.
    Model {
        id: "parakeet",
        at: "https://huggingface.co/handy-computer/parakeet-ultra-gguf/resolve/a1539be1b849ea7463b88343e5277b373d0c4ea9/",
        file: "parakeet-ultra-Q4_K_M.gguf",
        size: 486_280_096,
        sha256: "c69b7a5f9071a7afd8a1818ef7ae542c386c4b01ed0cac380c19a99947646bf9",
        asks: false,
    },
    // Whisper small by OpenAI. Apache 2.0. For all other languages, and for who wants a smaller download.
    Model {
        id: "whisper",
        at: "https://huggingface.co/handy-computer/whisper-small-gguf/resolve/4afdc7942ecf1997f359deae48a63506b062eac4/",
        file: "whisper-small-Q5_K_M.gguf",
        size: 193_749_056,
        sha256: "326cd00c3e7217c751667c7c1600eaf7e0de174e186ca2c16b4bf590251c3c3b",
        asks: true,
    },
];
/// So long after a press the page may open the microphone. A slow computer needs a moment for it.
const PRESSED: Duration = Duration::from_secs(20);
/// Left over on the disk after a download, for everything else on this computer.
const SPARE: u64 = 500_000_000;

/// Why a model didn't come.
#[derive(Serialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum Trouble {
    /// No connection.
    Away,
    /// It broke off halfway.
    Broken,
    /// What came isn't the file it should be.
    Wrong,
    /// The disk is too full.
    Room,
    /// It can't be written or deleted.
    Save,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
struct Getting {
    id: &'static str,
    /// Of 100.
    part: u32,
}

#[derive(Serialize, Clone)]
struct Offer {
    id: &'static str,
    size: u64,
    here: bool,
}

/// What the page shows.
#[derive(Serialize, Clone)]
pub struct Says {
    /// The program is there, and this processor can run it.
    can: bool,
    /// Whether there is a microphone. None: only the page can tell. Looking doesn't open it.
    mic: Option<bool>,
    /// The page of the system about microphones can be opened.
    settings: bool,
    models: Vec<Offer>,
    getting: Option<Getting>,
    trouble: Option<Trouble>,
}

#[derive(Deserialize, Debug, PartialEq)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum Do {
    State,
    /// The user clicked, with the size next to it.
    Get {
        id: String,
    },
    /// Not anymore.
    Stop,
    Remove {
        id: String,
    },
    /// This window is about to ask for the microphone.
    Mic,
    Settings,
    /// That was all: the last words are still to come.
    End,
    Cancel,
}

/// One message that is being spoken.
struct Run {
    n: u64,
    window: String,
    child: Child,
    to: Sender<(u8, Vec<u8>)>,
    /// To the page that speaks.
    ch: Channel<Heard>,
}

impl Run {
    /// `why`: the page didn't ask for this end. It hears that first, because it still has the microphone open.
    fn end(mut self, why: Option<Why>) {
        if let Some(why) = why {
            let _ = self.ch.send(Heard::Failed { why });
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[derive(Default)]
struct Inner {
    getting: Option<Getting>,
    trouble: Option<Trouble>,
    run: Option<Run>,
    runs: u64,
    /// The windows where the microphone was just pressed, and when.
    asked: BTreeMap<String, Instant>,
    /// How often the page of a window went: it was closed, read again or crashed.
    gone: BTreeMap<String, u64>,
    /// Savrion ends, so nothing begins anymore.
    over: bool,
}

pub struct Dictation {
    folder: PathBuf,
    inner: Mutex<Inner>,
    /// The download is no longer wanted.
    stop: AtomicBool,
}

fn fake() -> bool {
    std::env::args().any(|a| a == "--fake")
}

fn program() -> Option<PathBuf> {
    // Made for a newer macOS than the window: see OLDEST_MAC in packaging/speech.mjs.
    #[cfg(target_os = "macos")]
    if crate::older_mac::too_old() {
        return None;
    }
    let name = if cfg!(windows) {
        "savrion-dictation.exe"
    } else {
        "savrion-dictation"
    };
    let program = std::env::current_exe().ok()?.with_file_name(name);
    program.is_file().then_some(program)
}

/// The program is made for processors of the last ten years or so. An older one would end it at once.
#[cfg(target_arch = "x86_64")]
fn fast_enough() -> bool {
    std::is_x86_feature_detected!("avx2")
        && std::is_x86_feature_detected!("fma")
        && std::is_x86_feature_detected!("f16c")
        && std::is_x86_feature_detected!("bmi2")
}
#[cfg(not(target_arch = "x86_64"))]
fn fast_enough() -> bool {
    true
}

#[cfg(windows)]
fn microphone() -> Option<bool> {
    // SAFETY: only counts the devices that can record.
    Some(unsafe { windows_sys::Win32::Media::Audio::waveInGetNumDevs() } > 0)
}
#[cfg(not(windows))]
fn microphone() -> Option<bool> {
    None
}

fn model(id: &str) -> Option<&'static Model> {
    MODELS.iter().find(|m| m.id == id)
}

/// Letters such as `nl`. It goes to the program as it is.
fn language(text: &str) -> bool {
    (2..=3).contains(&text.len()) && text.bytes().all(|b| b.is_ascii_lowercase())
}

/// Fetches a model next to its place and moves it there once all of it is right. An error without a trouble: it was stopped.
fn fetch(
    folder: &Path,
    m: &Model,
    at: &str,
    stop: &AtomicBool,
    tell: impl FnMut(u32),
) -> Result<(), Option<Trouble>> {
    fs::create_dir_all(folder).map_err(unsaved)?;
    let part = folder.join(format!("{}.part", m.file));
    // Of a download that never ended, because Savrion was closed.
    let _ = fs::remove_file(&part);
    if here::free(folder).is_some_and(|free| free < m.size + SPARE) {
        return Err(Some(Trouble::Room));
    }
    fetch_to(&part, m, at, stop, tell)
        .and_then(|()| fs::rename(&part, folder.join(m.file)).map_err(unsaved))
        .inspect_err(|_| {
            let _ = fs::remove_file(&part);
        })
}

fn unsaved(_: io::Error) -> Option<Trouble> {
    Some(Trouble::Save)
}

fn fetch_to(
    part: &Path,
    m: &Model,
    at: &str,
    stop: &AtomicBool,
    mut tell: impl FnMut(u32),
) -> Result<(), Option<Trouble>> {
    let mut to = File::create(part).map_err(unsaved)?;
    let mut sum = here::Sum::new().ok_or(Some(Trouble::Broken))?;
    let (mut came, mut told) = (0u64, 0);
    let end = here::get(&format!("{at}{}", m.file), |bytes| {
        came += bytes.len() as u64;
        if came > m.size || stop.load(Ordering::SeqCst) {
            return Err(io::ErrorKind::Interrupted.into());
        }
        sum.add(bytes);
        to.write_all(bytes)?;
        let percent = (came * 100 / m.size) as u32;
        if percent > told {
            told = percent;
            tell(percent);
        }
        Ok(())
    });
    if stop.load(Ordering::SeqCst) {
        return Err(None);
    }
    end.map_err(|miss| {
        Some(match miss {
            Miss::Away if came == 0 => Trouble::Away,
            Miss::Kept(_) if came > m.size => Trouble::Wrong,
            Miss::Kept(_) => Trouble::Save,
            _ => Trouble::Broken,
        })
    })?;
    to.sync_all().map_err(unsaved)?;
    // Too short: it broke off. Whole but different: it isn't the model we chose.
    if came != m.size {
        return Err(Some(Trouble::Broken));
    }
    if sum.done().map(|s| here::hex(&s)).as_deref() != Some(m.sha256) {
        return Err(Some(Trouble::Wrong));
    }
    Ok(())
}

impl Dictation {
    pub fn new(data: &Path) -> Self {
        Self {
            folder: data.join("dictation"),
            inner: Mutex::default(),
            stop: AtomicBool::new(false),
        }
    }

    fn now(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn here(&self, m: &Model) -> bool {
        fake() || fs::metadata(self.folder.join(m.file)).is_ok_and(|f| f.len() == m.size)
    }

    fn says(&self) -> Says {
        let offer = |m: &Model| Offer {
            id: m.id,
            size: m.size,
            here: self.here(m),
        };
        let i = self.now();
        Says {
            can: program().is_some() && fast_enough(),
            mic: microphone(),
            settings: cfg!(any(windows, target_os = "macos")),
            models: MODELS.iter().map(offer).collect(),
            getting: i.getting.clone(),
            trouble: i.trouble,
        }
    }

    /// Every window hears it: a model is for all of them.
    fn change(&self, app: &AppHandle, f: impl FnOnce(&mut Inner)) {
        f(&mut self.now());
        let _ = app.emit("dictation", self.says());
    }

    fn get(&self, app: &AppHandle, m: &'static Model) {
        {
            let mut i = self.now();
            if i.getting.is_some() || self.here(m) {
                return;
            }
            self.stop.store(false, Ordering::SeqCst);
            i.getting = Some(Getting { id: m.id, part: 0 });
            i.trouble = None;
        }
        let app = app.clone();
        std::thread::spawn(move || {
            let d = app.state::<Dictation>();
            let got = fetch(&d.folder, m, m.at, &d.stop, |part| {
                d.change(&app, |i| i.getting = Some(Getting { id: m.id, part }));
            });
            d.change(&app, |i| {
                (i.getting, i.trouble) = (None, got.err().flatten());
            });
        });
    }

    /// Takes the run away. `n`: only this one, because a new one can have come. `window`: only the one of this window.
    fn take(&self, n: Option<u64>, window: Option<&str>) -> Option<Run> {
        self.now().run.take_if(|r| {
            n.is_none_or(|n| n == r.n) && window.is_none_or(|window| window == r.window)
        })
    }

    /// How often the page of this window went until now.
    fn gone(&self, window: &str) -> u64 {
        self.now().gone.get(window).copied().unwrap_or(0)
    }

    /// The page of this window isn't there anymore, and the program that listens to it goes along. Nobody is left to tell.
    fn leave(&self, window: &str) {
        {
            let mut i = self.now();
            i.asked.remove(window);
            *i.gone.entry(window.to_owned()).or_default() += 1;
        }
        if let Some(run) = self.take(None, Some(window)) {
            run.end(None);
        }
    }

    /// Savrion quits. The program also sees by itself that its input closed, and that is what ends it when Savrion crashes.
    pub fn quit(&self) {
        self.now().over = true;
        self.stop.store(true, Ordering::SeqCst);
        if let Some(run) = self.take(None, None) {
            run.end(None);
        }
    }

    /// Puts a new run in place. Gives its number. `gone`: what [`Self::gone`] said when the page asked for it. None: that page
    /// went while the program started, so it ended again.
    fn put(&self, mut run: Run, gone: u64) -> Option<u64> {
        let mut i = self.now();
        if i.over || i.gone.get(&run.window).copied().unwrap_or(0) != gone {
            drop(i);
            run.end(None);
            return None;
        }
        i.runs += 1;
        run.n = i.runs;
        let (n, old) = (run.n, i.run.replace(run));
        drop(i);
        if let Some(old) = old {
            old.end(Some(Why::Elsewhere));
        }
        Some(n)
    }

    /// Passes something on to the program that listens to this window. False: there is none, so nobody hears it.
    fn pass(&self, window: &str, kind: u8, body: Vec<u8>) -> bool {
        let i = self.now();
        let run = i.run.as_ref().filter(|r| r.window == window);
        run.is_some_and(|r| r.to.send((kind, body)).is_ok())
    }

    /// Whether the microphone was pressed in this window just before `now`.
    fn pressed(&self, window: &str, now: Instant) -> bool {
        let at = self.now().asked.get(window).copied();
        at.is_some_and(|at| now.duration_since(at) < PRESSED)
    }
}

/// Only our own page asks this, and only the microphone, right after the user pressed it. The rest is as before.
pub fn allow<R: tauri::Runtime>(page: &Webview<R>, kind: PermissionKind) -> PermissionResponse {
    if !matches!(kind, PermissionKind::Microphone) {
        return PermissionResponse::Default;
    }
    // A test never opens the real microphone.
    let test = std::env::var_os("SAVRION_POS").is_some();
    let d = page.app_handle().state::<Dictation>();
    match d.pressed(page.label(), Instant::now()) && !test {
        true => PermissionResponse::Allow,
        false => PermissionResponse::Deny,
    }
}

/// WebView2 keeps an answer in its folder and never asks again, so one press would be a yes for ever. With this it asks each time.
#[cfg(windows)]
fn only_now(args: &ICoreWebView2PermissionRequestedEventArgs) -> windows_core::Result<()> {
    let mut kind = COREWEBVIEW2_PERMISSION_KIND::default();
    // SAFETY: the caller has these from WebView2, on its thread.
    unsafe {
        args.PermissionKind(&mut kind)?;
        if kind == COREWEBVIEW2_PERMISSION_KIND_MICROPHONE {
            args.cast::<ICoreWebView2PermissionRequestedEventArgs3>()?
                .SetSavesInProfile(false)?;
        }
    }
    Ok(())
}

/// The page of a window went or begins again. Then nobody stops the program that listens to it, and nobody waits for its words.
pub fn leave<R: tauri::Runtime>(app: &AppHandle<R>, window: &str) {
    if let Some(d) = app.try_state::<Dictation>() {
        d.leave(window);
    }
}

/// WebKitGTK has no microphone for a page until it's switched on. That alone opens nothing.
pub fn ready(window: &WebviewWindow) {
    let (app, name) = (window.app_handle().clone(), window.label().to_owned());
    window.on_window_event(move |e| {
        if let tauri::WindowEvent::Destroyed = e {
            leave(&app, &name);
        }
    });
    let (app, name) = (window.app_handle().clone(), window.label().to_owned());
    crate::system::on_gone(window, move |_| leave(&app, &name));
    // Next to the one of Tauri, which gives the answer itself (`allow`). Both hear of the same question.
    #[cfg(windows)]
    let _ = window.with_webview(|v| {
        let asked = PermissionRequestedEventHandler::create(Box::new(|_, args| {
            args.map_or(Ok(()), |args| only_now(&args))
        }));
        let mut token = 0;
        // SAFETY: on the thread of the window, with objects that Tauri keeps alive.
        let _ = unsafe {
            v.controller()
                .CoreWebView2()
                .and_then(|c| c.add_PermissionRequested(&asked, &mut token))
        };
    });
    #[cfg(target_os = "linux")]
    let _ = window.with_webview(|v| {
        use webkit2gtk::{SettingsExt, WebViewExt};
        if let Some(settings) = WebViewExt::settings(&v.inner()) {
            settings.set_enable_media_stream(true);
        }
    });
}

#[tauri::command]
pub fn dictation(what: Do, window: WebviewWindow, app: AppHandle) -> Says {
    let d = app.state::<Dictation>();
    match what {
        Do::State => {}
        Do::Get { id } => {
            if let Some(m) = model(&id) {
                d.get(&app, m);
            }
        }
        Do::Stop => d.stop.store(true, Ordering::SeqCst),
        Do::Remove { id } => {
            if let Some(m) = model(&id) {
                if let Some(run) = d.take(None, None) {
                    run.end(Some(Why::Removed));
                }
                let gone = match fs::remove_file(d.folder.join(m.file)) {
                    Err(e) if e.kind() != io::ErrorKind::NotFound => Some(Trouble::Save),
                    _ => None,
                };
                d.change(&app, |i| i.trouble = gone);
            }
        }
        Do::Mic => {
            d.now()
                .asked
                .insert(window.label().to_owned(), Instant::now());
        }
        Do::Settings => {
            let page = if cfg!(windows) {
                "ms-settings:privacy-microphone"
            } else {
                "x-apple.systempreferences:com.apple.preference.security?Privacy_Microphone"
            };
            if crate::seam(&format!("open {page}")).is_none() {
                let _ = app.opener().open_url(page, None::<&str>);
            }
        }
        Do::End => {
            d.pass(window.label(), wire::END, vec![]);
        }
        Do::Cancel => {
            d.now().asked.remove(window.label());
            if let Some(run) = d.take(None, Some(window.label())) {
                run.end(None);
            }
        }
    }
    d.says()
}

/// Starts to listen for one message. What was still being spoken somewhere else ends.
#[tauri::command(async)]
pub fn dictation_listen(
    ch: Channel<Heard>,
    id: String,
    speaks: Option<String>,
    window: WebviewWindow,
    app: AppHandle,
) -> Result<(), Why> {
    let d = app.state::<Dictation>();
    let gone = d.gone(window.label());
    // It's open by now. The next time needs another press.
    d.now().asked.remove(window.label());
    let m = model(&id).filter(|m| d.here(m)).ok_or(Why::Model)?;
    if let Some(old) = d.take(None, None) {
        old.end(Some(Why::Elsewhere));
    }
    let mut c = hidden::command(program().ok_or(Why::Broken)?);
    if fake() {
        c.arg("--fake");
    }
    c.arg("--model").arg(d.folder.join(m.file));
    if let Some(l) = speaks.filter(|l| m.asks && language(l)) {
        c.args(["--language", &l]);
    }
    // The window and the agents go first when the processor is busy.
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(
        &mut c,
        hidden::NO_TERMINAL | windows_sys::Win32::System::Threading::BELOW_NORMAL_PRIORITY_CLASS,
    );
    c.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let mut child = c.spawn().map_err(|_| Why::Broken)?;
    let (Some(mut pipe), Some(out)) = (child.stdin.take(), child.stdout.take()) else {
        let _ = child.kill();
        return Err(Why::Broken);
    };
    let (to, from) = channel::<(u8, Vec<u8>)>();
    // Writing can wait for the program, and the page doesn't wait with it. The pipe closes with the run.
    std::thread::spawn(move || {
        while let Ok((kind, body)) = from.recv() {
            if wire::write(&mut pipe, kind, &body).is_err() {
                break;
            }
        }
    });
    let run = Run {
        n: 0,
        window: window.label().to_owned(),
        child,
        to,
        ch: ch.clone(),
    };
    let n = d.put(run, gone).ok_or(Why::Broken)?;
    // Closed just before we asked how often it went.
    if app.get_webview_window(window.label()).is_none() {
        d.leave(window.label());
    }
    let app = app.clone();
    std::thread::spawn(move || {
        let mut over = false;
        for line in BufReader::new(out).lines().map_while(Result::ok) {
            let Ok(heard) = serde_json::from_str::<Heard>(&line) else {
                continue;
            };
            over = matches!(heard, Heard::Done | Heard::Failed { .. });
            // The page is gone: nobody waits for the words.
            if ch.send(heard).is_err() || over {
                break;
            }
        }
        // None: it was cancelled, or another one came.
        if let Some(run) = app.state::<Dictation>().take(Some(n), None) {
            run.end((!over).then_some(Why::Broken));
        }
    });
    Ok(())
}

/// The next part of the sound, as the bytes that the program wants. It isn't kept here. Refused when nobody listens anymore, so
/// that the page closes the microphone, also when it didn't hear why.
#[tauri::command]
pub fn dictation_sound(
    request: tauri::ipc::Request<'_>,
    window: WebviewWindow,
    app: AppHandle,
) -> Result<(), String> {
    let tauri::ipc::InvokeBody::Raw(sound) = request.body() else {
        return Err("Sound has to come as bytes".into());
    };
    let d = app.state::<Dictation>();
    match d.pass(window.label(), wire::SOUND, sound.clone()) {
        true => Ok(()),
        false => Err("Nobody listens anymore".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;
    use std::net::TcpListener;
    use std::sync::Arc;

    /// Gives this body once, and says it is `long`.
    fn server(body: &'static [u8], long: usize) -> String {
        let door = TcpListener::bind("127.0.0.1:0").unwrap();
        let at = format!("http://{}/", door.local_addr().unwrap());
        std::thread::spawn(move || {
            let (mut c, _) = door.accept().unwrap();
            let _ = c.read(&mut [0; 2048]);
            let head =
                format!("HTTP/1.1 200 OK\r\nContent-Length: {long}\r\nConnection: close\r\n\r\n");
            let _ = c
                .write_all(head.as_bytes())
                .and_then(|()| c.write_all(body));
        });
        at
    }
    fn small(sha256: &'static str) -> Model {
        Model {
            id: "small",
            at: "",
            file: "small.gguf",
            size: 5,
            sha256,
            asks: false,
        }
    }

    #[test]
    fn a_whole_model_is_kept_and_nothing_else() {
        let d = tempfile::tempdir().unwrap();
        let (folder, no) = (d.path().join("dictation"), AtomicBool::new(false));
        let mut told = vec![];
        let sum: &'static str = {
            let mut s = here::Sum::new().unwrap();
            s.add(b"words");
            here::hex(&s.done().unwrap()).leak()
        };
        let good = small(sum);
        let got = fetch(&folder, &good, &server(b"words", 5), &no, |p| told.push(p));
        assert_eq!(got, Ok(()));
        assert_eq!(fs::read(folder.join("small.gguf")).unwrap(), b"words");
        assert_eq!(told.last(), Some(&100));
        fs::remove_file(folder.join("small.gguf")).unwrap();

        // Other bytes, too few, and too many.
        for (body, long, trouble) in [
            (b"wards".as_slice(), 5, Trouble::Wrong),
            (b"wor", 5, Trouble::Broken),
            (b"words and more", 14, Trouble::Wrong),
        ] {
            let got = fetch(&folder, &good, &server(body, long), &no, |_| {});
            assert_eq!(got, Err(Some(trouble)), "{body:?}");
        }
        let stopped = AtomicBool::new(true);
        let got = fetch(&folder, &good, &server(b"words", 5), &stopped, |_| {});
        assert_eq!(got, Err(None));
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 0, "nothing is left");
    }

    #[test]
    fn both_models_are_named_fully() {
        for m in &MODELS {
            assert!(m.at.starts_with("https://huggingface.co/") && m.at.ends_with('/'));
            assert!(!m.at.contains("/main/"), "a version that can't change");
            assert_eq!(m.sha256.len(), 64);
            assert!(m.size > 100_000_000);
        }
    }

    /// A program that waits, and what its page hears.
    fn waiting(window: &str) -> (Run, Arc<Mutex<Vec<String>>>) {
        let mut c = hidden::command(if cfg!(windows) { "more.com" } else { "cat" });
        c.stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let heard = Arc::new(Mutex::new(vec![]));
        let (to, from) = channel();
        // It's never read, but it's there for as long as the test is.
        std::mem::forget(from);
        let run = Run {
            n: 0,
            window: window.into(),
            child: c.spawn().unwrap(),
            to,
            ch: Channel::new({
                let heard = heard.clone();
                move |body| {
                    if let tauri::ipc::InvokeResponseBody::Json(json) = body {
                        heard.lock().unwrap().push(json);
                    }
                    Ok(())
                }
            }),
        };
        (run, heard)
    }

    #[test]
    fn a_page_hears_that_its_run_was_taken_away() {
        let d = Dictation::new(Path::new("."));
        let ((one, first), (two, second)) = (waiting("main"), waiting("chat-1"));
        let n = d.put(one, 0).unwrap();
        assert!(d.pass("main", wire::SOUND, vec![0, 0]));
        // The microphone is pressed in another window.
        assert_eq!(d.put(two, 0), Some(n + 1));
        assert_eq!(
            *first.lock().unwrap(),
            [r#"{"is":"failed","why":"elsewhere"}"#]
        );
        assert!(
            !d.pass("main", wire::SOUND, vec![0, 0]),
            "its sound is refused"
        );
        assert!(d.pass("chat-1", wire::SOUND, vec![0, 0]));
        assert!(second.lock().unwrap().is_empty());
        // The model is removed.
        d.take(None, None).unwrap().end(Some(Why::Removed));
        assert_eq!(
            *second.lock().unwrap(),
            [r#"{"is":"failed","why":"removed"}"#]
        );
        // Who cancels knows it already.
        let (three, third) = waiting("main");
        d.put(three, 0);
        d.take(None, Some("main")).unwrap().end(None);
        assert!(third.lock().unwrap().is_empty());
    }

    /// Whether the program with this number still runs.
    fn runs(pid: u32) -> bool {
        #[cfg(windows)]
        // SAFETY: only asks whether it ended. The handle is closed once.
        return unsafe {
            use windows_sys::Win32::Foundation::{CloseHandle, WAIT_TIMEOUT};
            use windows_sys::Win32::System::Threading::*;
            let it = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
            let on = !it.is_null() && WaitForSingleObject(it, 0) == WAIT_TIMEOUT;
            if !it.is_null() {
                CloseHandle(it);
            }
            on
        };
        #[cfg(not(windows))]
        // SAFETY: no signal is sent.
        return unsafe { libc::kill(pid as i32, 0) == 0 };
    }

    #[test]
    fn the_program_goes_with_the_page_that_speaks() {
        let d = Dictation::new(Path::new("."));
        let begin = |window: &str| {
            let (run, _) = waiting(window);
            let pid = run.child.id();
            assert!(runs(pid));
            (run, pid)
        };
        let (one, pid) = begin("chat-1");
        d.put(one, d.gone("chat-1")).unwrap();
        d.now().asked.insert("chat-1".into(), Instant::now());
        // Another window closes.
        d.leave("main");
        assert!(runs(pid));
        d.leave("chat-1");
        assert!(!runs(pid), "it ended with its page");
        assert!(
            !d.pressed("chat-1", Instant::now()),
            "a press was for that page"
        );
        // The page goes while the program is still starting.
        let was = d.gone("chat-1");
        let (two, pid) = begin("chat-1");
        d.leave("chat-1");
        assert_eq!(d.put(two, was), None);
        assert!(!runs(pid));
        // The new page can speak again.
        let (three, pid) = begin("chat-1");
        d.put(three, d.gone("chat-1")).unwrap();
        // Savrion quits, and nothing begins after that.
        d.quit();
        assert!(!runs(pid));
        let (four, pid) = begin("main");
        assert_eq!(d.put(four, d.gone("main")), None);
        assert!(!runs(pid));
    }

    #[test]
    fn the_microphone_opens_only_right_after_a_press() {
        let d = Dictation::new(Path::new("."));
        let now = Instant::now();
        assert!(!d.pressed("main", now));
        d.now().asked.insert("main".into(), now);
        assert!(d.pressed("main", now) && !d.pressed("chat-1", now));
        assert!(!d.pressed("main", now + PRESSED));
    }

    /// A question of WebView2, made up. It writes down whether the answer is to be kept.
    #[cfg(windows)]
    #[windows_core::implement(ICoreWebView2PermissionRequestedEventArgs3)]
    struct Question(COREWEBVIEW2_PERMISSION_KIND, Arc<Mutex<Option<bool>>>);
    #[cfg(windows)]
    mod question {
        use super::*;
        use windows_core::{BOOL, PWSTR, Result};
        impl ICoreWebView2PermissionRequestedEventArgs_Impl for Question_Impl {
            fn Uri(&self, _: *mut PWSTR) -> Result<()> {
                Ok(())
            }
            fn PermissionKind(&self, kind: *mut COREWEBVIEW2_PERMISSION_KIND) -> Result<()> {
                // SAFETY: `only_now` gives a place of its own.
                unsafe { *kind = self.0 };
                Ok(())
            }
            fn IsUserInitiated(&self, _: *mut BOOL) -> Result<()> {
                Ok(())
            }
            fn State(&self, _: *mut COREWEBVIEW2_PERMISSION_STATE) -> Result<()> {
                Ok(())
            }
            fn SetState(&self, _: COREWEBVIEW2_PERMISSION_STATE) -> Result<()> {
                Ok(())
            }
            fn GetDeferral(&self) -> Result<ICoreWebView2Deferral> {
                Err(windows_core::Error::empty())
            }
        }
        impl ICoreWebView2PermissionRequestedEventArgs2_Impl for Question_Impl {
            fn Handled(&self, _: *mut BOOL) -> Result<()> {
                Ok(())
            }
            fn SetHandled(&self, _: BOOL) -> Result<()> {
                Ok(())
            }
        }
        impl ICoreWebView2PermissionRequestedEventArgs3_Impl for Question_Impl {
            fn SavesInProfile(&self, _: *mut BOOL) -> Result<()> {
                Ok(())
            }
            fn SetSavesInProfile(&self, value: BOOL) -> Result<()> {
                *self.1.lock().unwrap() = Some(value.as_bool());
                Ok(())
            }
        }
    }
    #[cfg(windows)]
    #[test]
    fn a_yes_for_the_microphone_is_not_kept() {
        for (kind, kept) in [
            (COREWEBVIEW2_PERMISSION_KIND_MICROPHONE, Some(false)),
            (COREWEBVIEW2_PERMISSION_KIND_CAMERA, None),
        ] {
            let said = Arc::new(Mutex::new(None));
            let args: ICoreWebView2PermissionRequestedEventArgs3 =
                Question(kind, said.clone()).into();
            only_now(&args).unwrap();
            assert_eq!(*said.lock().unwrap(), kept);
        }
    }

    #[test]
    fn a_language_is_a_few_letters() {
        assert!(language("nl") && language("yue"));
        assert!(!language("") && !language("--fake") && !language("nl-NL"));
    }

    #[test]
    fn the_page_says_what_it_wants() {
        let what = |json: &str| serde_json::from_str::<Do>(json).unwrap();
        assert_eq!(what(r#"{"do":"state"}"#), Do::State);
        let id = || "parakeet".to_owned();
        assert_eq!(
            what(r#"{"do":"get","id":"parakeet"}"#),
            Do::Get { id: id() }
        );
        assert_eq!(what(r#"{"do":"end"}"#), Do::End);
    }
}
