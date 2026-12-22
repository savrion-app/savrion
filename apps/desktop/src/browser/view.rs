//! The page itself, with WebView2. Everything here runs on the thread of the window.
//!
//! Never hold `STATE` while calling WebView2: many of its calls call us back at once.

use super::ask::{Asked, reason, wish};
use super::{Area, Do, Who, folder, keep_last, rest, said, site, sweep};
use crate::files;
use serde_json::{Value, json};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, Url};
use tauri_plugin_opener::OpenerExt;
use tokio::sync::oneshot;
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::*;
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::UI::Shell::SHCreateMemStream;
use windows_core::{BOOL, HSTRING, Interface, PCWSTR, PWSTR, Result};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL, VK_MENU, VK_SHIFT};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

type Said<T> = std::result::Result<T, String>;
type Reply = oneshot::Sender<Said<Value>>;
/// Beside the window, where nobody sees it. The page goes on drawing there, so a picture can still be made.
const ASIDE: i32 = -20_000;
/// How large a page is that nobody looked at yet.
const FIRST: (i32, i32) = (1280, 800);
/// So long a page that only the agent uses goes on drawing after each use.
const GOES_ON: Duration = Duration::from_secs(20);

struct View {
    /// A window of our own around the page, so that it can be moved and put on top.
    host: isize,
    controller: ICoreWebView2Controller,
    core: ICoreWebView2,
    top: PathBuf,
    /// The folder of the html file that was opened, from the top.
    base: String,
    /// None: out of sight.
    at: Option<Area>,
    /// Counts every time it's shown or hidden, so that an old timer does nothing.
    turn: u64,
    /// The agent uses it at this moment. Then nothing counts as a click of the user, also when there was one just before.
    uses: super::PageUses,
    /// Meanwhile the page wanted to go to another site.
    left: bool,
    loading: bool,
    error: Option<&'static str>,
    /// Something new came in the place of the page. Not when an address turns out to be a download: then the old page stays.
    came: bool,
    /// Where to scroll to after the next load.
    scroll: Option<(f64, f64)>,
    asked: HashMap<u32, Asked>,
}

enum Slot {
    /// It's being made. What was asked meanwhile comes after it.
    Making(Vec<(Who, Do, Reply)>),
    There(Box<View>),
}

type Then = Box<dyn FnOnce(Said<ICoreWebView2Environment>)>;
enum Env {
    None,
    Making(Vec<Then>),
    There(ICoreWebView2Environment),
}

struct State {
    env: Env,
    slots: HashMap<String, Slot>,
    next: u32,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State { env: Env::None, slots: HashMap::new(), next: 0 });
}

fn state<T>(f: impl FnOnce(&mut State) -> T) -> T {
    STATE.with_borrow_mut(f)
}

fn view<T>(task: &str, f: impl FnOnce(&mut View) -> T) -> Option<T> {
    state(|s| match s.slots.get_mut(task) {
        Some(Slot::There(v)) => Some(f(v)),
        _ => None,
    })
}

fn tell(app: &AppHandle, task: &str, what: Value) {
    // The window in which its chat is.
    let at = crate::chats::label(app, task);
    let _ = app.emit_to(at.as_str(), "browser", said(task, what));
}

/// A text that WebView2 gives. `take_pwstr` frees it.
fn text(get: impl FnOnce(*mut PWSTR) -> Result<()>) -> String {
    let mut p = PWSTR::null();
    get(&mut p).map_or(String::new(), |()| take_pwstr(p))
}

fn yes(get: impl FnOnce(*mut BOOL) -> Result<()>) -> bool {
    let mut b = BOOL(0);
    get(&mut b).is_ok() && b.as_bool()
}

pub fn run(app: &AppHandle, who: Who, what: Do, reply: Reply) {
    let making = state(|s| s.slots.get(&who.task).map(|s| matches!(s, Slot::Making(_))));
    match (making, &what) {
        (Some(true), _) => state(|s| {
            if let Some(Slot::Making(wait)) = s.slots.get_mut(&who.task) {
                wait.push((who, what, reply));
            }
        }),
        (Some(false), _) => act(app, who, what, reply),
        (None, Do::Open { .. }) => make(app, who, what, reply),
        _ => drop(reply.send(Ok(Value::Null))),
    }
}

// ---------- making it

fn env(then: Then) {
    enum Now {
        Use(ICoreWebView2Environment, Then),
        Begin,
        Wait,
    }
    let now = state(|s| match &mut s.env {
        Env::There(e) => Now::Use(e.clone(), then),
        Env::Making(all) => {
            all.push(then);
            Now::Wait
        }
        Env::None => {
            s.env = Env::Making(vec![then]);
            Now::Begin
        }
    });
    match now {
        Now::Use(e, then) => return then(Ok(e)),
        Now::Wait => return,
        Now::Begin => sweep(),
    }
    let done = |got: Said<ICoreWebView2Environment>| {
        let all = state(|s| {
            let next = got.clone().map_or(Env::None, Env::There);
            match std::mem::replace(&mut s.env, next) {
                Env::Making(all) => all,
                _ => vec![],
            }
        });
        for then in all {
            then(got.clone());
        }
    };
    let options = CoreWebView2EnvironmentOptions::default();
    let pages = folder().join("pages");
    let _ = std::fs::create_dir_all(&pages);
    // SAFETY: on the thread of the window, where WebView2 wants to be. The texts live until the call is back.
    let begun = unsafe {
        // No address is sent to Microsoft to be checked: the pages are all on this computer.
        options.set_additional_browser_arguments(
            "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection".into(),
        );
        options.set_enable_tracking_prevention(false);
        CreateCoreWebView2EnvironmentWithOptions(
            PCWSTR::null(),
            &HSTRING::from(pages.as_os_str()),
            &ICoreWebView2EnvironmentOptions::from(options),
            &CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(move |code, env| {
                let env = env.ok_or_else(|| "WebView2 gave nothing".into());
                done(code.map_err(|e| e.to_string()).and(env));
                Ok(())
            })),
        )
    };
    if let Err(e) = begun {
        done(Err(e.to_string()));
    }
}

/// A plain window inside ours. It begins aside, so that nothing empty is seen.
fn host(app: &AppHandle, task: &str) -> Option<isize> {
    let at = app.get_webview_window(&crate::chats::label(app, task));
    let parent = at?.hwnd().ok()?;
    let name: Vec<u16> = "STATIC\0".encode_utf16().collect();
    // SAFETY: a class of Windows itself, and a parent of this thread.
    let host = unsafe {
        CreateWindowExW(
            WS_EX_NOPARENTNOTIFY,
            name.as_ptr(),
            std::ptr::null(),
            WS_CHILD | WS_VISIBLE | WS_CLIPCHILDREN | WS_CLIPSIBLINGS,
            ASIDE,
            0,
            FIRST.0,
            FIRST.1,
            parent.0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null(),
        )
    };
    (!host.is_null()).then_some(host as isize)
}

fn make(app: &AppHandle, who: Who, what: Do, reply: Reply) {
    let (task, profile, top) = (who.task.clone(), who.profile.clone(), who.top.clone());
    state(|s| {
        let first = vec![(who, what, reply)];
        s.slots.insert(task.clone(), Slot::Making(first))
    });
    let app = app.clone();
    env(Box::new(move |env| {
        let env = match env {
            Ok(env) => env,
            Err(e) => return over(&app, &task, Err(e)),
        };
        let Some(host) = host(&app, &task) else {
            return over(&app, &task, Err("no place for the page".into()));
        };
        let (a, id, e) = (app.clone(), task.clone(), env.clone());
        let ready = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(
            move |code, controller| {
                let made = code
                    .and_then(|()| controller.ok_or_else(windows_core::Error::empty))
                    .and_then(|c| set_up(&a, &id, &e, host, c, top));
                if made.is_err() {
                    end(host);
                }
                over(&a, &id, made.map_err(|e| e.to_string()));
                Ok(())
            },
        ));
        // SAFETY: windows and WebView2 objects of this thread.
        let begun = unsafe {
            env.cast::<ICoreWebView2Environment10>().and_then(|env| {
                let o = env.CreateCoreWebView2ControllerOptions()?;
                o.SetProfileName(&HSTRING::from(&profile))?;
                env.CreateCoreWebView2ControllerWithOptions(HWND(host as _), &o, &ready)
            })
        };
        if let Err(e) = begun {
            end(host);
            over(&app, &task, Err(e.to_string()));
        }
    }));
}

fn end(host: isize) {
    // SAFETY: a window that this thread made. Windows checks its number.
    unsafe { DestroyWindow(host as _) };
}

/// It's there, or it isn't. What was asked meanwhile goes on now.
fn over(app: &AppHandle, task: &str, made: Said<View>) {
    let why = made.as_ref().err().cloned();
    let was = state(|s| match made {
        Ok(v) => s.slots.insert(task.into(), Slot::There(Box::new(v))),
        Err(_) => s.slots.remove(task),
    });
    if let Some(Slot::Making(all)) = was {
        for (who, what, reply) in all {
            match &why {
                None => run(app, who, what, reply),
                Some(e) => drop(reply.send(Err(format!("The browser can't start: {e}")))),
            }
        }
    }
    rest_env();
}

/// The processes of WebView2 end with the last page. What starts them again is made anew.
fn rest_env() {
    state(|s| {
        if s.slots.is_empty() && matches!(s.env, Env::There(_)) {
            s.env = Env::None;
        }
    });
}

fn set_up(
    app: &AppHandle,
    task: &str,
    env: &ICoreWebView2Environment,
    host: isize,
    controller: ICoreWebView2Controller,
    top: PathBuf,
) -> Result<View> {
    // SAFETY: on the thread of the window, with objects that we hold.
    let core = unsafe {
        // Until it has its place. An agent can use it before anybody looks.
        controller.SetBounds(RECT {
            left: 0,
            top: 0,
            right: FIRST.0,
            bottom: FIRST.1,
        })?;
        let core = controller.CoreWebView2()?;
        let s = core.Settings()?;
        // No way from the page to us. Without these there is no page.
        s.SetIsWebMessageEnabled(false)?;
        s.SetAreHostObjectsAllowed(false)?;
        s.SetIsStatusBarEnabled(false)?;
        s.SetIsBuiltInErrorPageEnabled(false)?;
        let s4 = s.cast::<ICoreWebView2Settings4>()?;
        s4.SetIsPasswordAutosaveEnabled(false)?;
        s4.SetIsGeneralAutofillEnabled(false)?;
        s.cast::<ICoreWebView2Settings8>()?
            .SetIsReputationCheckingRequired(false)?;
        core
    };
    go(app, task, &core)?;
    wishes(app, task, &core)?;
    shows(app, task, &controller, &core)?;
    keys(app, task, &controller)?;
    serve(task, env, &core)?;
    Ok(View {
        host,
        controller,
        core,
        top,
        base: String::new(),
        at: None,
        turn: 0,
        uses: super::PageUses::default(),
        left: false,
        loading: false,
        error: None,
        came: false,
        scroll: None,
        asked: HashMap::new(),
    })
}

// ---------- where it may go

fn go(app: &AppHandle, task: &str, core: &ICoreWebView2) -> Result<()> {
    let mut t = 0;
    let (a, id) = (app.clone(), task.to_owned());
    let goes = NavigationStartingEventHandler::create(Box::new(move |_, args| {
        let Some(args) = args else { return Ok(()) };
        // SAFETY: here and in all that listens below: on the thread of the window, with what WebView2 just gave.
        let url = text(|p| unsafe { args.Uri(p) });
        if may_go(&id, &url) {
            view(&id, |v| (v.loading, v.error, v.came) = (true, None, false));
            // A question of the page before is nothing for this one.
            refuse(&a, &id);
            show_state(&a, &id);
            return Ok(());
        }
        unsafe { args.SetCancel(true)? };
        leave(&a, &id, &url, yes(|b| unsafe { args.IsUserInitiated(b) }));
        Ok(())
    }));
    let (a, id) = (app.clone(), task.to_owned());
    let opens = NewWindowRequestedEventHandler::create(Box::new(move |core, args| {
        let (Some(args), Some(core)) = (args, core) else {
            return Ok(());
        };
        unsafe { args.SetHandled(true)? };
        let url = text(|p| unsafe { args.Uri(p) });
        let clicked = yes(|b| unsafe { args.IsUserInitiated(b) });
        match may_go(&id, &url) {
            // What would be another window opens in this one, after a click.
            true if clicked => unsafe { core.Navigate(&HSTRING::from(&url)) },
            true => Ok(()),
            false => {
                leave(&a, &id, &url, clicked);
                Ok(())
            }
        }
    }));
    // A page can't start another program.
    let program = LaunchingExternalUriSchemeEventHandler::create(Box::new(|_, args| {
        args.map_or(Ok(()), |a| unsafe { a.SetCancel(true) })
    }));
    // A certificate that a project made itself is fine for an address on this computer, and only there.
    let certificate = ServerCertificateErrorDetectedEventHandler::create(Box::new(|_, args| {
        let Some(args) = args else { return Ok(()) };
        let url = Url::parse(&text(|p| unsafe { args.RequestUri(p) }));
        if url.is_ok_and(|u| site::is_local(&u)) {
            let fine = COREWEBVIEW2_SERVER_CERTIFICATE_ERROR_ACTION_ALWAYS_ALLOW;
            unsafe { args.SetAction(fine)? };
        }
        Ok(())
    }));
    unsafe {
        core.add_NavigationStarting(&goes, &mut t)?;
        core.add_NewWindowRequested(&opens, &mut t)?;
        core.cast::<ICoreWebView2_18>()?
            .add_LaunchingExternalUriScheme(&program, &mut t)?;
        core.cast::<ICoreWebView2_14>()?
            .add_ServerCertificateErrorDetected(&certificate, &mut t)
    }
}

fn may_go(task: &str, url: &str) -> bool {
    url == "about:blank"
        || Url::parse(url).is_ok_and(|u| {
            // The files of another task are nothing for this page.
            site::is_local(&u) && (site::is_file(task, &u) || !site::is_any_file(&u))
        })
}

/// The page wants to go to another site, which never opens here. After a click it opens in the user's own browser. From a file
/// of the project, or without a click, the user sees the whole address first: it could carry something along.
fn leave(app: &AppHandle, task: &str, url: &str, clicked: bool) {
    let Ok(to) = Url::parse(url) else { return };
    if !["http", "https"].contains(&to.scheme()) || site::is_local(&to) {
        return;
    }
    let Some((core, agent)) =
        view(task, |v| (v.core.clone(), v.uses.active(), v.left = true)).map(|v| (v.0, v.1))
    else {
        return;
    };
    let (source, clicked) = (Some(source(&core)), clicked && !agent);
    let file = source
        .and_then(|s| Url::parse(&s).ok())
        .is_none_or(|u| site::is_any_file(&u));
    if !clicked || file {
        return tell(app, task, json!({ "is": "leaves", "url": to.as_str() }));
    }
    if crate::seam(&format!("open {to}")).is_none() {
        let _ = app.opener().open_url(to.as_str(), None::<&str>);
    }
}

/// Looks beside the window whether something answers at this address of this computer, and then says what is wrong. False: there
/// is nothing to look at.
fn ask_there(app: &AppHandle, task: &str, url: &str) -> bool {
    let Some(port) = Url::parse(url)
        .ok()
        .filter(|u| !site::is_any_file(u))
        .and_then(|u| u.port_or_known_default())
    else {
        return false;
    };
    let (app, task, url) = (app.clone(), task.to_owned(), url.to_owned());
    std::thread::spawn(move || {
        let is = |ip: std::net::IpAddr| {
            std::net::TcpStream::connect_timeout(&(ip, port).into(), Duration::from_millis(250))
                .is_ok()
        };
        let there =
            is(std::net::Ipv4Addr::LOCALHOST.into()) || is(std::net::Ipv6Addr::LOCALHOST.into());
        let (a, id) = (app.clone(), task);
        let _ = app.run_on_main_thread(move || {
            let now = view(&id, |v| v.loading.then(|| v.core.clone())).flatten();
            let same = now.is_some_and(|c| source(&c) == url);
            if same {
                view(&id, |v| {
                    (v.loading, v.error) = (false, Some(if there { "other" } else { "nobody" }))
                });
                show_state(&a, &id);
            }
        });
    });
    true
}

fn source(core: &ICoreWebView2) -> String {
    // SAFETY: on the thread of the window.
    text(|p| unsafe { core.Source(p) })
}

// ---------- what it asks

fn wishes(app: &AppHandle, task: &str, core: &ICoreWebView2) -> Result<()> {
    let mut t = 0;
    let (a, id) = (app.clone(), task.to_owned());
    let wants = PermissionRequestedEventHandler::create(Box::new(move |_, args| {
        let Some(args) = args else { return Ok(()) };
        let mut kind = COREWEBVIEW2_PERMISSION_KIND_UNKNOWN_PERMISSION;
        unsafe {
            // Whatever goes wrong below leaves it at no.
            args.SetState(COREWEBVIEW2_PERMISSION_STATE_DENY)?;
            args.PermissionKind(&mut kind)?;
            args.cast::<ICoreWebView2PermissionRequestedEventArgs3>()?
                .SetSavesInProfile(false)?;
        }
        // Every download asks by itself, so that isn't asked twice.
        if kind == COREWEBVIEW2_PERMISSION_KIND_MULTIPLE_AUTOMATIC_DOWNLOADS {
            return unsafe { args.SetState(COREWEBVIEW2_PERMISSION_STATE_ALLOW) };
        }
        let same = |x: &Asked| matches!(x, Asked::Use(k, ..) if *k == kind);
        let (Some(what), Some(false)) = (wish(kind), view(&id, |v| v.asked.values().any(same)))
        else {
            return Ok(());
        };
        let from = text(|p| unsafe { args.Uri(p) });
        let wait = unsafe { args.GetDeferral()? };
        let n = ask(&id, Asked::Use(kind, args, wait));
        tell(
            &a,
            &id,
            json!({ "is": "asks", "id": n, "what": what, "from": from }),
        );
        Ok(())
    }));
    let (a, id) = (app.clone(), task.to_owned());
    let saves = DownloadStartingEventHandler::create(Box::new(move |_, args| {
        let Some(args) = args else { return Ok(()) };
        let one = |x: &Asked| matches!(x, Asked::Save(..));
        // Our own line takes the place of the list of the browser. One at a time, so that a page can't flood it.
        unsafe { args.SetHandled(true)? };
        if view(&id, |v| v.asked.values().any(one)) != Some(false) {
            return unsafe { args.SetCancel(true) };
        }
        let file = unsafe { args.DownloadOperation()? };
        let mut size = -1;
        let _ = unsafe { file.TotalBytesToReceive(&mut size) };
        let path = PathBuf::from(text(|p| unsafe { args.ResultFilePath(p) }));
        let name = path.file_name().unwrap_or_default();
        let name = name.to_string_lossy().into_owned();
        let from = text(|p| unsafe { file.Uri(p) });
        let (a2, id2, name2) = (a.clone(), id.clone(), name.clone());
        let ends = StateChangedEventHandler::create(Box::new(move |file, _| {
            let Some(file) = file else { return Ok(()) };
            let mut now = COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS;
            unsafe { file.State(&mut now)? };
            let mut why = COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NONE;
            unsafe { file.InterruptReason(&mut why)? };
            // After your own No there is nothing to tell.
            let no = why == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_CANCELED;
            if now != COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS && !no {
                let ok = now == COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED;
                let path = text(|p| unsafe { file.ResultFilePath(p) });
                let what = json!({ "is": "saved", "ok": ok, "name": name2, "path": path });
                tell(&a2, &id2, what);
            }
            Ok(())
        }));
        let wait = unsafe {
            file.add_StateChanged(&ends, &mut 0)?;
            args.GetDeferral()?
        };
        let n = ask(&id, Asked::Save(args, wait));
        let size = (size >= 0).then_some(size);
        let what = json!({ "is": "asks", "id": n, "what": "save", "from": from, "name": name, "size": size });
        tell(&a, &id, what);
        Ok(())
    }));
    unsafe {
        core.add_PermissionRequested(&wants, &mut t)?;
        core.cast::<ICoreWebView2_4>()?
            .add_DownloadStarting(&saves, &mut t)
    }
}

fn ask(task: &str, what: Asked) -> u32 {
    let n = state(|s| {
        s.next += 1;
        s.next
    });
    view(task, |v| v.asked.insert(n, what));
    n
}

/// Every question of the page that is gone, except a download: that goes on while another page loads.
fn refuse(app: &AppHandle, task: &str) {
    let gone = view(task, |v| {
        let all = std::mem::take(&mut v.asked);
        let (keep, gone): (HashMap<_, _>, HashMap<_, _>) = all
            .into_iter()
            .partition(|(_, a)| matches!(a, Asked::Save(..)));
        v.asked = keep;
        gone
    });
    for (n, a) in gone.into_iter().flatten() {
        a.answer(false, None);
        tell(app, task, json!({ "is": "over", "id": n }));
    }
}

// ---------- what it shows

fn shows(
    app: &AppHandle,
    task: &str,
    controller: &ICoreWebView2Controller,
    core: &ICoreWebView2,
) -> Result<()> {
    let mut t = 0;
    let (a, id) = (app.clone(), task.to_owned());
    let place = SourceChangedEventHandler::create(Box::new(move |_, _| {
        show_state(&a, &id);
        Ok(())
    }));
    let (a, id) = (app.clone(), task.to_owned());
    let history = HistoryChangedEventHandler::create(Box::new(move |_, _| {
        show_state(&a, &id);
        Ok(())
    }));
    let (a, id) = (app.clone(), task.to_owned());
    let title = DocumentTitleChangedEventHandler::create(Box::new(move |_, _| {
        show_state(&a, &id);
        Ok(())
    }));
    let (a, id) = (app.clone(), task.to_owned());
    let id2 = task.to_owned();
    let comes = ContentLoadingEventHandler::create(Box::new(move |_, _| {
        view(&id2, |v| v.came = true);
        Ok(())
    }));
    let loaded = NavigationCompletedEventHandler::create(Box::new(move |core, args| {
        let Some(args) = args else { return Ok(()) };
        let mut why = COREWEBVIEW2_WEB_ERROR_STATUS_UNKNOWN;
        let ok = yes(|b| unsafe { args.IsSuccess(b) });
        unsafe { args.WebErrorStatus(&mut why)? };
        // Stopped by the user, by us, or by a newer one that has its own end.
        let stopped = why == COREWEBVIEW2_WEB_ERROR_STATUS_OPERATION_CANCELED;
        let url = core.as_ref().map(source).unwrap_or_default();
        let to = view(&id, |v| {
            let broken = !ok
                && !stopped
                && (v.came || why != COREWEBVIEW2_WEB_ERROR_STATUS_CONNECTION_ABORTED);
            // It often doesn't say why, also when simply nothing runs there. So we look, and until then it loads.
            if broken && reason(why) == "other" && ask_there(&a, &id, &url) {
                return None;
            }
            v.loading = false;
            if broken {
                v.error = Some(reason(why));
            }
            if ok { v.scroll.take() } else { None }
        });
        if let (Some(Some((x, y))), Some(core)) = (to, core) {
            eval(&core, &format!("scrollTo({x},{y})"), |_| {});
        }
        show_state(&a, &id);
        Ok(())
    }));
    let (a, id) = (app.clone(), task.to_owned());
    let zoom = ZoomFactorChangedEventHandler::create(Box::new(move |c, _| {
        let mut by = 1.0;
        if c.is_some_and(|c| unsafe { c.ZoomFactor(&mut by) }.is_ok()) {
            tell(&a, &id, json!({ "is": "zoom", "to": by }));
        }
        Ok(())
    }));
    let (a, id) = (app.clone(), task.to_owned());
    let failed = ProcessFailedEventHandler::create(Box::new(move |_, args| {
        let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND_UNKNOWN_PROCESS_EXITED;
        if let Some(args) = args {
            unsafe { args.ProcessFailedKind(&mut kind)? };
        }
        match kind {
            COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED
            | COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED => {
                // Not while WebView2 is telling us about it.
                let (b, id) = (a.clone(), id.clone());
                later(&a, Duration::ZERO, move || close(&b, &id, "crashed"));
            }
            COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE => {
                tell(&a, &id, json!({ "is": "stuck" }));
            }
            _ => {}
        }
        Ok(())
    }));
    unsafe {
        core.add_SourceChanged(&place, &mut t)?;
        core.add_HistoryChanged(&history, &mut t)?;
        core.add_DocumentTitleChanged(&title, &mut t)?;
        core.add_ContentLoading(&comes, &mut t)?;
        core.add_NavigationCompleted(&loaded, &mut t)?;
        core.add_ProcessFailed(&failed, &mut t)?;
        controller.add_ZoomFactorChanged(&zoom, &mut t)
    }
}

fn now(task: &str) -> Option<Value> {
    let (core, loading, error, asks, left) = view(task, |v| {
        (
            v.core.clone(),
            v.loading,
            v.error,
            !v.asked.is_empty(),
            v.left,
        )
    })?;
    let url = source(&core);
    let title = text(|p| unsafe { core.DocumentTitle(p) });
    let back = yes(|b| unsafe { core.CanGoBack(b) });
    let forward = yes(|b| unsafe { core.CanGoForward(b) });
    let file = Url::parse(&url).ok().filter(|u| site::is_file(task, u));
    let file = file.and_then(|u| files::decode(u.path().trim_start_matches('/')));
    Some(
        json!({ "is": "page", "url": url, "file": file, "title": title, "loading": loading, "error": error, "back": back, "forward": forward, "asks": asks, "left": left }),
    )
}

fn show_state(app: &AppHandle, task: &str) {
    if let Some(n) = now(task) {
        tell(app, task, n);
    }
}

/// The keys of Savrion also work while the page has the keyboard.
fn keys(app: &AppHandle, task: &str, controller: &ICoreWebView2Controller) -> Result<()> {
    let (a, id) = (app.clone(), task.to_owned());
    let pressed = AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args| {
        let Some(args) = args else { return Ok(()) };
        let (mut kind, mut key) = (COREWEBVIEW2_KEY_EVENT_KIND_KEY_UP, 0);
        unsafe {
            args.KeyEventKind(&mut kind)?;
            args.VirtualKey(&mut key)?;
        }
        let down = kind == COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN
            || kind == COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN;
        let held = |k| unsafe { GetKeyState(i32::from(k)) } < 0;
        let (ctrl, alt, shift) = (held(VK_CONTROL), held(VK_MENU), held(VK_SHIFT));
        let Some(name) = ours(key, ctrl, alt, shift).filter(|_| down) else {
            return Ok(());
        };
        unsafe { args.SetHandled(true)? };
        if let Some(w) = a.get_webview_window(&crate::chats::label(&a, &id)) {
            let _ = w.as_ref().set_focus();
        }
        let what = json!({ "is": "key", "key": name, "ctrl": ctrl, "alt": alt, "shift": shift });
        tell(&a, &id, what);
        Ok(())
    }));
    unsafe { controller.add_AcceleratorKeyPressed(&pressed, &mut 0) }
}

/// Keys that do something in Savrion and nothing that a website needs.
fn ours(key: u32, ctrl: bool, alt: bool, shift: bool) -> Option<String> {
    let letter = char::from_u32(key).unwrap_or(' ');
    match key {
        0x75 if !ctrl && !alt => Some("F6".into()),
        0x7a if !ctrl && !alt => Some("F11".into()),
        0x09 if ctrl => Some("Tab".into()),
        _ if ctrl && !alt && !shift && "BJKLNW".contains(letter) => {
            Some(letter.to_lowercase().to_string())
        }
        _ if ctrl && alt && letter == 'B' => Some("b".into()),
        _ => None,
    }
}

/// The files of the project, as a website.
fn serve(task: &str, env: &ICoreWebView2Environment, core: &ICoreWebView2) -> Result<()> {
    let (id, env) = (task.to_owned(), env.clone());
    let filter = site::address(task, "").map_or(String::new(), |u| format!("{u}*"));
    let asked = WebResourceRequestedEventHandler::create(Box::new(move |core, args| {
        let (Some(args), Some(core)) = (args, core) else {
            return Ok(());
        };
        let mut kind = COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL;
        let request = unsafe {
            args.ResourceContext(&mut kind)?;
            args.Request()?
        };
        let url = Url::parse(&text(|p| unsafe { request.Uri(p) }));
        // Another website on this computer doesn't get these files, not even as a picture.
        let own = kind == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT
            || Url::parse(&source(&core)).is_ok_and(|u| site::is_file(&id, &u));
        let range = text(|p| unsafe { request.Headers()?.GetHeader(windows_core::w!("Range"), p) });
        let get = text(|p| unsafe { request.Method(p) }) == "GET";
        let answer = match (url, view(&id, |v| (v.top.clone(), v.base.clone()))) {
            (Ok(u), Some((top, base))) if own && get && site::is_file(&id, &u) => {
                site::answer(&top, &base, u.path(), Some(&range))
            }
            _ => site::nothing(),
        };
        let words = if answer.status < 400 {
            "OK"
        } else {
            "Not found"
        };
        unsafe {
            let stream = SHCreateMemStream(Some(&answer.bytes));
            let response = env.CreateWebResourceResponse(
                stream.as_ref(),
                answer.status,
                &HSTRING::from(words),
                &HSTRING::from(answer.headers),
            )?;
            args.SetResponse(&response)
        }
    }));
    unsafe {
        core.cast::<ICoreWebView2_22>()?
            .AddWebResourceRequestedFilterWithRequestSourceKinds(
                &HSTRING::from(filter),
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
                COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS_ALL,
            )?;
        core.add_WebResourceRequested(&asked, &mut 0)
    }
}

// ---------- what the interface asks

fn act(app: &AppHandle, who: Who, what: Do, reply: Reply) {
    let task = who.task.as_str();
    let Some((core, controller)) = view(task, |v| (v.core.clone(), v.controller.clone())) else {
        return drop(reply.send(Ok(Value::Null)));
    };
    let nothing = |_| Value::Null;
    // SAFETY: on the thread of the window, with objects that we hold here.
    let done = unsafe {
        match what {
            Do::Open {
                url,
                path,
                at,
                scroll,
            } => {
                let to = match (&url, &path) {
                    (Some(u), _) => Url::parse(u).ok().filter(|u| may_go(task, u.as_str())),
                    (_, Some(p)) => site::address(task, p),
                    _ => None,
                };
                let Some(to) = to else {
                    let why = "This address isn't on this computer.";
                    return drop(reply.send(Err(why.into())));
                };
                if site::is_file(task, &to) {
                    let path = files::decode(to.path()).unwrap_or_default();
                    let base = path.trim_matches('/').rsplit_once('/');
                    let base = base.map_or("", |(b, _)| b).to_owned();
                    view(task, |v| v.base = base);
                }
                // A chat can have got another folder since.
                view(task, |v| (v.scroll, v.top) = (scroll, who.top.clone()));
                if at.is_some() {
                    show(app, task, at);
                }
                core.Navigate(&HSTRING::from(to.as_str()))
            }
            Do::Place { at } => {
                show(app, task, at);
                Ok(())
            }
            Do::Aside {} => {
                if let Some(host) = view(task, |v| v.host) {
                    move_to(host, ASIDE, 0, None);
                }
                Ok(())
            }
            Do::Back {} => core.GoBack(),
            Do::Forward {} => core.GoForward(),
            Do::Reload { fresh: false } => core.Reload(),
            Do::Reload { fresh: true } => {
                let p = json!({ "ignoreCache": true });
                return cdp(&core, "Page.reload", &p, reply, nothing);
            }
            Do::Stop {} => core.Stop(),
            Do::Zoom { to } => controller.SetZoomFactor(to.clamp(0.25, 5.0)),
            Do::Scheme { scheme } => {
                let known = ["light", "dark"].contains(&scheme.as_str());
                let value = if known { scheme.as_str() } else { "" };
                let p = json!({ "features": [{ "name": "prefers-color-scheme", "value": value }] });
                return cdp(&core, "Emulation.setEmulatedMedia", &p, reply, nothing);
            }
            // A window of its own. Tests never show one.
            Do::Tools {} => match crate::seam("tools") {
                Some(_) => Ok(()),
                None => core.OpenDevToolsWindow(),
            },
            Do::Find {} => find(&core),
            Do::Picture {} => {
                // A page that is out of sight draws nothing, so it draws beside the window for a moment.
                let hidden = view(task, |v| v.at.is_none()) == Some(true);
                if hidden {
                    let _ = controller.SetIsVisible(true);
                }
                let id = who.task.clone();
                return shoot(&core, move |p| {
                    if hidden && view(&id, |v| v.at.is_none() && !v.uses.active()) == Some(true) {
                        let _ = controller.SetIsVisible(false);
                    }
                    let _ = reply.send(Ok(json!(p)));
                });
            }
            Do::Clear {} => {
                let wait = ClearBrowsingDataCompletedHandler::create(Box::new(move |code| {
                    let _ = reply.send(code.map(|()| Value::Null).map_err(|e| e.message()));
                    Ok(())
                }));
                let _ = core
                    .cast::<ICoreWebView2_13>()
                    .and_then(|c| c.Profile())
                    .and_then(|p| p.cast::<ICoreWebView2Profile2>())
                    .and_then(|p| p.ClearBrowsingDataAll(&wait));
                return;
            }
            Do::Marks {} => {
                let js = concat!("(", include_str!("marks.js"), ")()");
                return eval(&core, js, move |v| drop(reply.send(Ok(v))));
            }
            Do::Where { sel, tag, words } => {
                let js = format!("({})({})", include_str!("where.js"), json!(sel));
                let page = source(&core);
                return eval(&core, &js, move |said| {
                    let _ = reply.send(Ok(place_of(&who.top, said, &page, &tag, &words)));
                });
            }
            Do::Scroll { x, y } => {
                let js = format!("scrollBy({{left:{x},top:{y},behavior:'instant'}})");
                return eval(&core, &js, move |v| drop(reply.send(Ok(v))));
            }
            Do::Answer { id, yes, path } => {
                if let Some(Some(a)) = view(task, |v| v.asked.remove(&id)) {
                    a.answer(yes, path.as_deref());
                }
                Ok(())
            }
            Do::Close {} => {
                close(app, task, "rests");
                Ok(())
            }
            Do::Last {} | Do::There {} => Ok(()),
            Do::Now {} => return drop(reply.send(Ok(now(task).unwrap_or(Value::Null)))),
            Do::Use { id } => {
                // A page that nobody sees has to draw, or half of it stands still.
                if let Some(true) = view(task, |v| {
                    if !v.uses.begin(id) {
                        return false;
                    }
                    v.turn += 1;
                    v.left = false;
                    v.at.is_none()
                }) {
                    let _ = controller.SetIsVisible(true);
                    memory(&core, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL);
                }
                Ok(())
            }
            Do::Rest { id } => {
                let turn = view(task, |v| {
                    if !v.uses.finish(&id) {
                        return None;
                    }
                    v.turn += 1;
                    v.at.is_none().then_some(v.turn)
                });
                if let Some(Some(turn)) = turn {
                    let (a, id) = (app.clone(), who.task.clone());
                    later(app, GOES_ON, move || {
                        if view(&id, |v| v.turn == turn) == Some(true) {
                            put_away(&a, &id, turn);
                        }
                    });
                }
                Ok(())
            }
            Do::Tame { what, at, text } => {
                let js = super::agent::call(&what, &at, &text);
                return tame(&core, js, move |v| drop(reply.send(Ok(v))));
            }
            Do::Errors {} => return errors(app, &core, reply),
            Do::Shot {} => return small(&core, move |p| drop(reply.send(Ok(json!(p))))),
        }
    };
    let _ = reply.send(done.map(|()| Value::Null).map_err(|e| e.message()));
}

/// The bar of the browser itself, as with Ctrl F in the page.
fn find(core: &ICoreWebView2) -> Result<()> {
    // SAFETY: on the thread of the window.
    unsafe {
        let env = core.cast::<ICoreWebView2_2>()?.Environment()?;
        let options = env
            .cast::<ICoreWebView2Environment15>()?
            .CreateFindOptions()?;
        core.cast::<ICoreWebView2_28>()?
            .Find()?
            .Start(&options, None)
    }
}

fn move_to(host: isize, x: i32, y: i32, size: Option<(i32, i32)>) {
    let (w, h) = size.unwrap_or_default();
    let keep = if size.is_none() { SWP_NOSIZE } else { 0 };
    let how = SWP_NOACTIVATE | SWP_SHOWWINDOW | keep;
    // SAFETY: a window of ours. Windows checks its number.
    unsafe { SetWindowPos(host as _, HWND_TOP, x, y, w, h, how) };
}

fn show(app: &AppHandle, task: &str, at: Option<Area>) {
    let at = at.filter(|a| a.width > 0 && a.height > 0);
    let Some((was, host, controller, core, turn)) = view(task, |v| {
        let was = std::mem::replace(&mut v.at, at);
        // Put away twice is the same as once: the time goes on from the first.
        if at.is_some() || was.is_some() {
            v.turn += 1;
        }
        let (c, k) = (v.controller.clone(), v.core.clone());
        (was, v.host, c, k, v.turn)
    }) else {
        return;
    };
    if let Some(a) = at {
        move_in(app, task);
        let size = RECT {
            left: 0,
            top: 0,
            right: a.width,
            bottom: a.height,
        };
        move_to(host, a.x, a.y, Some((a.width, a.height)));
        // SAFETY: on the thread of the window, with objects that we hold here.
        unsafe {
            let _ = controller.SetBounds(size);
            if was.is_none() {
                let _ = controller.SetIsVisible(true);
                memory(&core, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL);
            }
            let _ = controller.NotifyParentWindowPositionChanged();
        }
        return;
    }
    if was.is_none() {
        return;
    }
    // Away at once, but it goes on drawing until its last picture is made.
    move_to(host, ASIDE, 0, None);
    // The agent still needs a rendering page. Rest starts cleanup after its last action.
    if view(task, |v| !v.uses.active()) == Some(true) {
        put_away(app, task, turn);
    }
}

/// Nobody looks at it anymore. After a while it's given back, if nothing happened since `turn`.
fn put_away(app: &AppHandle, task: &str, turn: u64) {
    let Some((controller, core)) = view(task, |v| (v.controller.clone(), v.core.clone())) else {
        return;
    };
    let (a, id) = (app.clone(), task.to_owned());
    save(&core, task, move || {
        if view(&id, |v| v.turn == turn) != Some(true) {
            return;
        }
        // SAFETY: as above.
        unsafe {
            let _ = controller.SetIsVisible(false);
        }
        let (b, id) = (a.clone(), id.clone());
        later(&a, rest(), move || {
            if view(&id, |v| v.turn == turn) == Some(true) {
                close(&b, &id, "rests");
            }
        });
    });
    // A page that hangs never gives its last picture. It goes as well.
    let (a, id) = (app.clone(), task.to_owned());
    later(app, rest() + Duration::from_secs(10), move || {
        if view(&id, |v| v.turn == turn) == Some(true) {
            close(&a, &id, "rests");
        }
    });
    let id = task.to_owned();
    later(app, Duration::from_secs(60), move || {
        if let Some((true, core)) = view(&id, |v| (v.turn == turn, v.core.clone())) {
            memory(&core, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW);
        }
    });
}

fn memory(core: &ICoreWebView2, level: COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL) {
    if let Ok(c) = core.cast::<ICoreWebView2_19>() {
        // SAFETY: on the thread of the window.
        let _ = unsafe { c.SetMemoryUsageTargetLevel(level) };
    }
}

/// The last picture, its address and how far it was scrolled, for when the page is given back.
fn save(core: &ICoreWebView2, task: &str, then: impl FnOnce() + 'static) {
    let page = now(task).filter(|p| p["error"].is_null() && p["url"] != "about:blank");
    let Some(page) = page else {
        return then();
    };
    let (id, c) = (task.to_owned(), core.clone());
    eval(core, "[scrollX, scrollY]", move |scroll| {
        shoot(&c, move |picture| {
            let when = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
            let when = when.map_or(0, |d| d.as_millis() as u64);
            if picture.is_some() {
                let what = json!({ "url": page["url"], "file": page["file"], "title": page["title"], "scroll": scroll, "at": when, "picture": picture });
                keep_last(&id, &what);
            }
            then();
        });
    });
}

/// `why`: `rests` (given back, and it can come again as it was) or `crashed`.
fn close(app: &AppHandle, task: &str, why: &str) {
    let v = state(|s| {
        let there = matches!(s.slots.get(task), Some(Slot::There(_)));
        there.then(|| s.slots.remove(task)).flatten()
    });
    let Some(Slot::There(v)) = v else { return };
    for (_, a) in v.asked {
        a.answer(false, None);
    }
    // SAFETY: on the thread of the window, which made it.
    let _ = unsafe { v.controller.Close() };
    end(v.host);
    rest_env();
    tell(app, task, json!({ "is": why }));
}

/// Its place is in the window of its chat, which can be another one than before.
pub fn home(app: &AppHandle, task: &str) {
    move_in(app, task);
    show(app, task, None);
}

fn move_in(app: &AppHandle, task: &str) {
    let at = app.get_webview_window(&crate::chats::label(app, task));
    let (Some(host), Some(Ok(to))) = (view(task, |v| v.host), at.map(|w| w.hwnd())) else {
        return;
    };
    // SAFETY: windows of this thread. Windows checks their numbers.
    unsafe {
        if GetParent(host as _) != to.0 {
            move_to(host, ASIDE, 0, None);
            SetParent(host as _, to.0);
        }
    }
}

/// Those that stand in this window.
pub fn out(app: &AppHandle, window: &str) {
    let mut all: Vec<String> = state(|s| s.slots.keys().cloned().collect());
    all.retain(|t| crate::chats::label(app, t) == window);
    for task in all {
        show(app, &task, None);
    }
}

type Waiting = HashMap<u64, Box<dyn FnOnce()>>;
thread_local! {
    static WAITING: RefCell<(u64, Waiting)> = RefCell::default();
}

/// What runs later is made and used on this thread only. The other one just carries its number.
fn later(app: &AppHandle, wait: Duration, then: impl FnOnce() + 'static) {
    let n = WAITING.with_borrow_mut(|w| {
        w.0 += 1;
        w.1.insert(w.0, Box::new(then));
        w.0
    });
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(wait).await;
        let _ = app.run_on_main_thread(move || {
            if let Some(f) = WAITING.with_borrow_mut(|w| w.1.remove(&n)) {
                f();
            }
        });
    });
}

// ---------- asking the page

fn call(core: &ICoreWebView2, name: &str, p: &Value, then: impl FnOnce(Option<Value>) + 'static) {
    let heard = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |code, json| {
        then(code.ok().and_then(|()| serde_json::from_str(&json).ok()));
        Ok(())
    }));
    let (name, p) = (HSTRING::from(name), HSTRING::from(p.to_string()));
    // SAFETY: on the thread of the window. When the call can't begin, dropping `heard` drops the reply in it.
    let _ = unsafe { core.CallDevToolsProtocolMethod(&name, &p, &heard) };
}

fn cdp(core: &ICoreWebView2, name: &str, p: &Value, reply: Reply, make: fn(Value) -> Value) {
    call(core, name, p, move |v| {
        let v = v.map(make).ok_or("The page doesn't answer.".to_owned());
        let _ = reply.send(v);
    });
}

/// Runs in the page. What comes back is the page's word, and it can be anything.
fn eval(core: &ICoreWebView2, js: &str, then: impl FnOnce(Value) + 'static) {
    let p =
        json!({ "expression": js, "returnByValue": true, "awaitPromise": true, "timeout": 3000 });
    call(core, "Runtime.evaluate", &p, move |v| {
        then(v.map_or(Value::Null, |mut v| v["result"]["value"].take()));
    });
}

fn shoot(core: &ICoreWebView2, then: impl FnOnce(Option<String>) + 'static) {
    let p = json!({ "format": "jpeg", "quality": 88 });
    call(core, "Page.captureScreenshot", &p, move |v| {
        let data = v.as_ref().and_then(|v| v["data"].as_str());
        then(data.map(|d| format!("data:image/jpeg;base64,{d}")));
    });
}

/// As `eval`, where the page can't see it or change what it finds.
fn tame(core: &ICoreWebView2, js: String, then: impl FnOnce(Value) + 'static) {
    let c = core.clone();
    call(core, "Page.getFrameTree", &json!({}), move |v| {
        let frame = v.map_or(Value::Null, |v| v["frameTree"]["frame"]["id"].clone());
        // The same name gives the same world again, until the next page.
        let p = json!({ "frameId": frame, "worldName": "savrion" });
        let on = c.clone();
        call(&c, "Page.createIsolatedWorld", &p, move |v| {
            let world = v.map_or(Value::Null, |v| v["executionContextId"].clone());
            if world.is_null() {
                return then(Value::Null);
            }
            let p = json!({ "expression": js, "contextId": world, "returnByValue": true, "awaitPromise": true, "timeout": 5000 });
            call(&on, "Runtime.evaluate", &p, move |v| {
                then(v.map_or(Value::Null, |mut v| v["result"]["value"].take()));
            });
        });
    });
}

/// What the browser kept of the console since the page loaded. It's told again to whoever begins to listen, so nothing has to
/// listen before that.
fn errors(app: &AppHandle, core: &ICoreWebView2, reply: Reply) {
    let heard: Rc<RefCell<Vec<(String, Value)>>> = Rc::default();
    let mut on = vec![];
    for name in [
        "Runtime.consoleAPICalled",
        "Runtime.exceptionThrown",
        "Log.entryAdded",
    ] {
        let (all, mut t) = (heard.clone(), 0);
        let hears = DevToolsProtocolEventReceivedEventHandler::create(Box::new(move |_, args| {
            if let Some(args) = args {
                // SAFETY: on the thread of the window, with what WebView2 just gave.
                let json = text(|p| unsafe { args.ParameterObjectAsJson(p) });
                let mut all = all.borrow_mut();
                if let Ok(v) = serde_json::from_str(&json)
                    && all.len() < 5000
                {
                    all.push((name.into(), v));
                }
            }
            Ok(())
        }));
        // SAFETY: on the thread of the window.
        let made = unsafe {
            core.GetDevToolsProtocolEventReceiver(&HSTRING::from(name))
                .and_then(|r| {
                    r.add_DevToolsProtocolEventReceived(&hears, &mut t)
                        .map(|()| r)
                })
        };
        on.extend(made.map(|r| (r, t)));
    }
    let (a, c) = (app.clone(), core.clone());
    call(core, "Runtime.enable", &json!({}), move |_| {
        let d = c.clone();
        call(&c, "Log.enable", &json!({}), move |_| {
            later(&a, Duration::from_millis(100), move || {
                for (r, t) in on {
                    // SAFETY: as above.
                    let _ = unsafe { r.remove_DevToolsProtocolEventReceived(t) };
                }
                call(&d, "Log.disable", &json!({}), |_| {});
                call(&d, "Runtime.disable", &json!({}), |_| {});
                let all = std::mem::take(&mut *heard.borrow_mut());
                let _ = reply.send(Ok(json!(super::agent::console(&all))));
            });
        });
    });
}

/// Agents shrink a picture that is larger than this, or refuse it.
const LARGEST: f64 = 1568.0;

fn small(core: &ICoreWebView2, then: impl FnOnce(Option<String>) + 'static) {
    let c = core.clone();
    call(core, "Page.getLayoutMetrics", &json!({}), move |v| {
        let v = v.unwrap_or_default();
        let (real, css) = (&v["visualViewport"], &v["cssVisualViewport"]);
        let of = |v: &Value, name: &str| v[name].as_f64().unwrap_or(0.0);
        let largest = of(real, "clientWidth").max(of(real, "clientHeight"));
        let mut p = json!({ "format": "jpeg", "quality": 80 });
        if largest > LARGEST {
            p["clip"] = json!({ "x": of(css, "pageX"), "y": of(css, "pageY"), "width": of(css, "clientWidth"), "height": of(css, "clientHeight"), "scale": LARGEST / largest });
        }
        call(&c, "Page.captureScreenshot", &p, move |v| {
            then(v.and_then(|v| v["data"].as_str().map(Into::into)))
        });
    });
}

/// Where an element was written: what the page's own tools know (checked, because a page can say anything), and else a look in the
/// html file that has the same name as the address.
fn place_of(top: &std::path::Path, said: Value, page: &str, tag: &str, words: &str) -> Value {
    let named = said["file"].as_str().and_then(|f| site::known(top, f));
    if let Some(file) = named {
        let line = said["line"].as_u64().filter(|l| *l > 0 && *l < 10_000_000);
        return json!({ "file": file, "line": line });
    }
    let path = Url::parse(page).ok().and_then(|u| files::decode(u.path()));
    let path = path.unwrap_or_default();
    for t in [
        path.clone(),
        format!("{path}/index.html"),
        format!("public{path}"),
    ] {
        let file =
            site::known_path(top, &t).filter(|f| f.ends_with(".html") || f.ends_with(".htm"));
        if let Some(file) = file
            && let Some(line) = site::line_of(top, &file, tag, words)
        {
            return json!({ "file": file, "line": line });
        }
    }
    Value::Null
}
