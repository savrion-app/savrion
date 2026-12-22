//! The view of the browser tab on Linux: a WebKitGTK view of our own that stands in our window, above the interface. What happens
//! with it is in `webkit.rs`; this only talks to WebKit and GTK, all on the main thread.
//!
//! It isn't made through Tauri. Its context, its folder and its settings are its own, with nothing of ours in them: no `invoke`, no
//! key for commands, none of our addresses. The way back to us is one message handler in a world of its own (`page.js`), which the
//! page and its frames can't see.

use super::rules::{self, Go, Wish};
use super::webkit::{self, Held};
use super::{Area, site};
use crate::place;
use gtk::glib::object::ObjectType;
use gtk::glib::translate::ToGlibPtr;
use gtk::prelude::*;
use gtk::{cairo, gdk, gio, glib};
use javascriptcore::ValueExt;
use serde_json::json;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use tauri::{AppHandle, Manager, Url, WebviewWindow};
use webkit2gtk::{
    Download, DownloadExt, FileChooserRequestExt, LoadEvent, NavigationPolicyDecision,
    NavigationPolicyDecisionExt, NetworkError, PermissionRequest, PermissionRequestExt,
    PolicyDecision, PolicyDecisionExt, PolicyDecisionType, PolicyError, ResponsePolicyDecision,
    ResponsePolicyDecisionExt, ScriptDialog, ScriptDialogType, SecurityManagerExt, SnapshotOptions,
    SnapshotRegion, URIRequestExt, URIResponseExt, URISchemeRequest, URISchemeRequestExt,
    URISchemeResponse, URISchemeResponseExt, UserContentInjectedFrames, UserContentManager,
    UserContentManagerExt, UserMediaPermissionRequest, UserMediaPermissionRequestExt, UserScript,
    UserScriptInjectionTime, WebContext, WebContextExt, WebView, WebViewExt, WebViewExtManual,
    WebsiteDataManager, WebsiteDataManagerExt, WebsiteDataManagerExtManual, WebsiteDataTypes,
};

/// Beside the window, where nobody sees it. The page goes on drawing there, so a picture can still be made.
const ASIDE: i32 = -20_000;
/// How large a page is that nobody looked at yet.
const FIRST: (i32, i32) = (1280, 800);
/// The name of our world in the page, and of the one door in it.
const NAME: &str = "savrion";
/// The layer in the window on which the pages stand.
const LAYER: &str = "savrion-pages";

thread_local! {
    /// One for each project. No project sees the cookies of another one.
    static PROJECTS: RefCell<HashMap<String, WebContext>> = RefCell::default();
    /// Whose view it is. A context serves the views of all tasks of its project.
    static TASKS: RefCell<HashMap<usize, (AppHandle, String)>> = RefCell::default();
}

fn key_of(view: &WebView) -> usize {
    view.as_ptr() as usize
}

fn whose(view: Option<WebView>) -> Option<(AppHandle, String)> {
    let key = key_of(&view?);
    TASKS.with_borrow(|t| t.get(&key).cloned())
}

fn text(s: Option<glib::GString>) -> String {
    s.map_or(String::new(), |s| s.to_string())
}

/// The page, as `webkit.rs` holds it.
#[derive(Clone)]
pub struct Page {
    view: WebView,
    size: Rc<Cell<(i32, i32)>>,
}

impl Page {
    pub fn new(app: &AppHandle, task: &str, profile: &str) -> Result<Self, String> {
        let context = context(profile)?;
        let content = UserContentManager::new();
        listen(&content, task)?;
        let scripts = [
            UserScript::for_world(
                &webkit::own_script(),
                UserContentInjectedFrames::TopFrame,
                UserScriptInjectionTime::Start,
                NAME,
                &[],
                &[],
            ),
            UserScript::new(
                &webkit::page_script(),
                UserContentInjectedFrames::TopFrame,
                UserScriptInjectionTime::Start,
                &[],
                &[],
            ),
        ];
        for script in &scripts {
            content.add_script(script);
        }
        let view = WebView::new_with_context_and_user_content_manager(&context, &content);
        TASKS.with_borrow_mut(|t| t.insert(key_of(&view), (app.clone(), task.to_owned())));
        view.set_size_request(FIRST.0, FIRST.1);
        watch(&view, app, task);
        let page = Self {
            view,
            size: Rc::new(Cell::new(FIRST)),
        };
        page.move_in(app, task);
        if page.view.parent().is_none() {
            page.close();
            return Err("no place for the page".into());
        }
        page.view.show();
        Ok(page)
    }

    /// Into the window of its chat, above what is there.
    pub fn move_in(&self, app: &AppHandle, task: &str) {
        let at = app.get_webview_window(&crate::chats::label(app, task));
        let Some(layer) = at.and_then(|w| layer(&w)) else {
            return;
        };
        let now = self.view.parent();
        if now.as_ref() == Some(layer.upcast_ref()) {
            return;
        }
        if let Some(old) = now.and_downcast::<gtk::Container>() {
            old.remove(&self.view);
        }
        layer.put(&self.view, ASIDE, 0);
    }

    fn at(&self, x: i32, y: i32) {
        if let Some(layer) = self.view.parent().and_downcast::<gtk::Fixed>() {
            layer.move_(&self.view, x, y);
        }
    }

    pub fn place(&self, at: Area) {
        let Some(layer) = self.view.parent() else {
            return;
        };
        let (x, y, width, height) = super::in_points(at, f64::from(layer.allocated_width()));
        let round = |n: f64| n.round() as i32;
        self.size.set((round(width), round(height)));
        self.view.set_size_request(round(width), round(height));
        self.at(round(x), round(y));
    }

    pub fn aside(&self) {
        self.at(ASIDE, 0);
    }

    /// A hidden view stands still: no timers in a hurry, nothing drawn.
    pub fn draws(&self, on: bool) {
        self.view.set_visible(on);
    }

    /// WebKitGTK goes on behind other windows by itself.
    pub fn awake(&self, _on: bool) {}

    pub fn go(&self, to: &Url) {
        self.view.load_uri(to.as_str());
    }

    pub fn back(&self) {
        self.view.go_back();
    }

    pub fn forward(&self) {
        self.view.go_forward();
    }

    /// `fresh`: nothing from the cache.
    pub fn reload(&self, fresh: bool) {
        match fresh {
            true => self.view.reload_bypass_cache(),
            false => self.view.reload(),
        }
    }

    pub fn stop(&self) {
        self.view.stop_loading();
    }

    pub fn zoom(&self, to: f64) {
        self.view.set_zoom_level(to);
    }

    /// WebKitGTK takes light or dark from the whole program and has nothing for one view (`LACKS` in browser.rs).
    pub fn scheme(&self, _scheme: &str) {}

    pub fn url(&self) -> String {
        text(self.view.uri())
    }

    pub fn title(&self) -> String {
        text(self.view.title())
    }

    /// Whether it can go back, and forward.
    pub fn history(&self) -> (bool, bool) {
        (self.view.can_go_back(), self.view.can_go_forward())
    }

    /// What it looks like now, as a JPEG in base64. `largest`: no side has more pixels.
    pub fn shoot(
        &self,
        quality: f64,
        largest: Option<f64>,
        then: impl FnOnce(Option<String>) + 'static,
    ) {
        self.view.snapshot(
            SnapshotRegion::Visible,
            SnapshotOptions::NONE,
            gio::Cancellable::NONE,
            move |drawn| then(drawn.ok().and_then(|d| jpeg(d, quality, largest))),
        );
    }

    /// Cookies and all else that pages of this project saved.
    pub fn clear(&self, then: impl FnOnce() + 'static) {
        let Some(data) = self.view.website_data_manager() else {
            return then();
        };
        // It comes back on this same thread, which its type doesn't say.
        let then = glib::thread_guard::ThreadGuard::new(then);
        data.clear(
            WebsiteDataTypes::ALL,
            glib::TimeSpan::from_seconds(0),
            gio::Cancellable::NONE,
            move |_| then.into_inner()(),
        );
    }

    /// Gives whether it had the keyboard.
    pub fn close(&self) -> bool {
        let had = self.view.has_focus();
        self.view.stop_loading();
        TASKS.with_borrow_mut(|t| t.remove(&key_of(&self.view)));
        SAVES.with_borrow_mut(|all| {
            all.retain(|(view, download)| {
                let ours = *view == key_of(&self.view);
                if ours {
                    download.cancel();
                }
                !ours
            });
        });
        if let Some(content) = self.view.user_content_manager() {
            content.remove_all_scripts();
            content.unregister_script_message_handler_in_world(NAME, Some(NAME));
        }
        // SAFETY: nobody uses it after this. Its process ends with it.
        unsafe { self.view.destroy() };
        had
    }
}

/// The layer of the pages in this window. The interface stands under it and still gets every click that isn't on a page. Nothing
/// of the window changes before the first page of it.
fn layer(window: &WebviewWindow) -> Option<gtk::Fixed> {
    let all = window.default_vbox().ok()?;
    let ours = |w: &gtk::Widget| w.widget_name() == LAYER;
    let overlay = all
        .children()
        .into_iter()
        .find_map(|c| c.downcast::<gtk::Overlay>().ok());
    if let Some(overlay) = overlay {
        return overlay.children().into_iter().find(ours)?.downcast().ok();
    }
    let interface = all.children().into_iter().find(|c| c.is::<WebView>())?;
    let had = interface.has_focus();
    let (overlay, layer) = (gtk::Overlay::new(), gtk::Fixed::new());
    layer.set_widget_name(LAYER);
    all.remove(&interface);
    overlay.add(&interface);
    overlay.add_overlay(&layer);
    overlay.set_overlay_pass_through(&layer, true);
    all.pack_start(&overlay, true, true, 0);
    layer.show();
    overlay.show();
    if had {
        interface.grab_focus();
    }
    Some(layer)
}

fn jpeg(drawn: cairo::Surface, quality: f64, largest: Option<f64>) -> Option<String> {
    let drawn = cairo::ImageSurface::try_from(drawn).ok()?;
    let (width, height) = (drawn.width(), drawn.height());
    // In its own pixels, also on a screen that has two for each.
    drawn.set_device_scale(1.0, 1.0);
    let mut picture = gdk::pixbuf_get_from_surface(&drawn, 0, 0, width, height)?;
    let real = f64::from(width.max(height));
    if let Some(most) = largest.filter(|most| real > *most) {
        let small = |n: i32| ((f64::from(n) * most / real) as i32).max(1);
        let how = gtk::gdk_pixbuf::InterpType::Bilinear;
        picture = picture.scale_simple(small(width), small(height), how)?;
    }
    let quality = format!("{:.0}", quality * 100.0);
    let bytes = picture.save_to_bufferv("jpeg", &[("quality", &quality)]);
    Some(glib::base64_encode(&bytes.ok()?).to_string())
}

/// Everything that views of this project share: what their pages keep, and who answers for the files of the project.
fn context(profile: &str) -> Result<WebContext, String> {
    if let Some(known) = PROJECTS.with_borrow(|p| p.get(profile).cloned()) {
        return Ok(known);
    }
    // A name that says nothing of the project and that no path can hide in.
    let name: String = rules::store(b"linux", profile)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let folder = place::data().join("browser").join("webkit").join(name);
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let path = folder.to_string_lossy().into_owned();
    let data = WebsiteDataManager::builder()
        .base_data_directory(path.as_str())
        .base_cache_directory(format!("{path}/cache"))
        .build();
    // Passwords of websites don't go into the keyring of the user.
    data.set_persistent_credential_storage_enabled(false);
    let new = WebContext::with_website_data_manager(&data);
    if let Some(cookies) = data.cookie_manager() {
        use webkit2gtk::{CookieManagerExt, CookiePersistentStorage};
        cookies.set_persistent_storage(
            &format!("{path}/cookies.sqlite"),
            CookiePersistentStorage::Sqlite,
        );
    }
    new.register_uri_scheme(rules::FILES, serves);
    if let Some(security) = new.security_manager() {
        // A page of files can then do what a page of this computer can. It never gets a file of the disk by this.
        security.register_uri_scheme_as_secure(rules::FILES);
    }
    new.connect_download_started(|_, download| saves(download));
    PROJECTS.with_borrow_mut(|p| p.insert(profile.to_owned(), new.clone()));
    Ok(new)
}

/// The files of the project, as a website. No other context knows this scheme.
fn serves(asked: &URISchemeRequest) {
    let view = asked.web_view();
    let whole = view.as_ref().map_or(String::new(), |v| text(v.uri()));
    let url = text(asked.uri());
    let answer = match whose(view) {
        Some((_, task)) => {
            let bare = |u: &str| u.split('#').next().unwrap_or_default().to_owned();
            let main = bare(&url) == bare(&whole);
            let range = asked.http_headers().and_then(|h| h.one("Range"));
            webkit::file(
                &task,
                &url,
                main,
                &text(asked.http_method()),
                range.as_deref(),
            )
        }
        None => site::nothing(),
    };
    let heads = soup::MessageHeaders::new(soup::MessageHeadersType::Response);
    let mut kind = None;
    for (name, value) in answer
        .headers
        .split("\r\n")
        .filter_map(|l| l.split_once(": "))
    {
        match name.eq_ignore_ascii_case("content-type") {
            true => kind = Some(value.to_owned()),
            false => heads.append(name, value),
        }
    }
    let size = i64::try_from(answer.bytes.len()).unwrap_or(-1);
    let bytes = gio::MemoryInputStream::from_bytes(&glib::Bytes::from_owned(answer.bytes));
    let said = URISchemeResponse::new(&bytes, size);
    said.set_status(answer.status.unsigned_abs(), None);
    if let Some(kind) = kind {
        said.set_content_type(&kind);
    }
    said.set_http_headers(heads);
    asked.finish_with_response(&said);
}

// ---------- what WebKit asks and tells

fn watch(view: &WebView, app: &AppHandle, task: &str) {
    let (a, id) = (app.clone(), task.to_owned());
    // The address that a click of the user, and not a script, wanted last.
    let clicked = Rc::new(RefCell::new(None::<String>));

    let (b, t, wanted) = (a.clone(), id.clone(), clicked.clone());
    view.connect_decide_policy(move |view, decision, kind| {
        match kind {
            PolicyDecisionType::Response => shows(&t, decision),
            PolicyDecisionType::NavigationAction | PolicyDecisionType::NewWindowAction => {
                let window = kind == PolicyDecisionType::NewWindowAction;
                goes(&b, &t, view, decision, window, &wanted);
            }
            // Without an answer WebKit would let it go.
            _ => decision.ignore(),
        }
        true
    });

    // There is never another window. What wants one opens in this one, after a click.
    let (b, t) = (a.clone(), id.clone());
    view.connect_create(move |view, action| {
        let url = action.request().map_or(String::new(), |r| text(r.uri()));
        let w = Wish {
            url: &url,
            window: true,
            clicked: action.is_user_gesture(),
            ..Wish::default()
        };
        if webkit::goes(&b, &t, w) == Go::Here {
            view.load_uri(&url);
        }
        None
    });

    let (b, t) = (a.clone(), id.clone());
    view.connect_load_changed(move |view, now| {
        let url = text(view.uri());
        match now {
            LoadEvent::Started | LoadEvent::Redirected => {
                // Only now it's sure that this is the page itself and not a frame (see `goes`).
                let click = clicked.borrow_mut().take().is_some_and(|u| u == url);
                let w = Wish {
                    url: &url,
                    clicked: click,
                    ..Wish::default()
                };
                if !rules::may_go(&t, &url) {
                    webkit::goes(&b, &t, w);
                    view.stop_loading();
                } else if now == LoadEvent::Started {
                    webkit::starts(&b, &t, url);
                } else {
                    webkit::sent_on(&t, url);
                }
            }
            // Nothing that isn't allowed gets as far as this. If it ever does, it goes at once.
            LoadEvent::Committed if !rules::may_go(&t, &url) => view.load_uri("about:blank"),
            LoadEvent::Committed => webkit::came(&b, &t, url),
            LoadEvent::Finished => webkit::loaded(&b, &t),
            _ => {}
        }
    });

    let (b, t) = (a.clone(), id.clone());
    view.connect_load_failed(move |_, _, _, error| {
        webkit::failed(&b, &t, reason(error));
        // Without this WebKit shows a page of its own.
        true
    });

    // A certificate that a project made itself is fine for an address on this computer, and only there.
    let (b, t) = (a.clone(), id.clone());
    view.connect_load_failed_with_tls_errors(move |view, url, certificate, _| {
        let to = Url::parse(url).ok().filter(site::is_local);
        let host = to.as_ref().and_then(|u| u.host_str());
        match (host, view.web_context()) {
            (Some(host), Some(context)) => {
                context.allow_tls_certificate_for_host(certificate, host);
                view.load_uri(url);
            }
            _ => webkit::failed(&b, &t, Some("other")),
        }
        true
    });

    let (b, t) = (a.clone(), id.clone());
    view.connect_web_process_terminated(move |_, _| webkit::crashed(&b, &t));
    let (b, t) = (a.clone(), id.clone());
    view.connect_is_web_process_responsive_notify(move |view| {
        if !view.is_web_process_responsive() {
            webkit::stuck(&b, &t);
        }
    });

    let (b, t) = (a.clone(), id.clone());
    view.connect_permission_request(move |view, asked| {
        match kind_of(asked) {
            Some(what) => {
                let from = text(view.uri());
                webkit::wants(
                    &b,
                    &t,
                    what,
                    &from,
                    json!({}),
                    Asked::Use(what, asked.clone()),
                );
            }
            None => asked.deny(),
        }
        true
    });
    view.connect_run_file_chooser(|_, asked| {
        asked.cancel();
        true
    });
    let (b, t) = (a.clone(), id.clone());
    view.connect_script_dialog(move |view, dialog| {
        if dialog.dialog_type() == ScriptDialogType::BeforeUnloadConfirm {
            dialog.confirm_set_confirmed(true);
            return true;
        }
        let from = Url::parse(&text(view.uri())).ok();
        let host = from.as_ref().and_then(|u| u.host_str()).unwrap_or_default();
        let port = from.as_ref().and_then(Url::port);
        let dialog = Dialog {
            // A page can write a whole book, and the window of it would be larger than the screen.
            text: text(dialog.message()).chars().take(2000).collect(),
            from: port.map_or(host.to_owned(), |p| format!("{host}:{p}")),
            dialog: dialog.clone(),
        };
        webkit::says(&b, &t, dialog);
        true
    });

    let (b, t) = (a.clone(), id.clone());
    view.connect_uri_notify(move |_| webkit::changed(&b, &t));
    let (b, t) = (a.clone(), id.clone());
    view.connect_title_notify(move |_| webkit::changed(&b, &t));
    if let Some(past) = view.back_forward_list() {
        let (b, t) = (a.clone(), id.clone());
        past.connect_local("changed", false, move |_| {
            webkit::changed(&b, &t);
            None
        });
    }

    // The keys of Savrion also work while the page has the keyboard.
    view.connect_key_press_event(move |_, event| {
        let flags = event.state();
        let ctrl = flags.contains(gdk::ModifierType::CONTROL_MASK);
        let held = Held {
            main: ctrl,
            ctrl,
            alt: flags.contains(gdk::ModifierType::MOD1_MASK),
            shift: flags.contains(gdk::ModifierType::SHIFT_MASK),
        };
        let name = text(event.keyval().name());
        let name = match name.as_str() {
            // What Shift makes of it.
            "ISO_Left_Tab" => "Tab",
            name => name,
        };
        webkit::key(&a, &id, name, held).into()
    });
}

/// WebKitGTK doesn't say whether a frame or the page itself wants to go somewhere. What the page may do goes on here. What only a
/// frame may do goes on too, and stops in `connect_load_changed` when it turns out to be the page.
fn goes(
    app: &AppHandle,
    task: &str,
    view: &WebView,
    decision: &PolicyDecision,
    window: bool,
    wanted: &RefCell<Option<String>>,
) {
    let action = decision
        .downcast_ref::<NavigationPolicyDecision>()
        .and_then(NavigationPolicyDecisionExt::navigation_action);
    let Some(action) = action else {
        return decision.ignore();
    };
    let url = action.request().map_or(String::new(), |r| text(r.uri()));
    let clicked = action.is_user_gesture();
    let w = Wish {
        url: &url,
        clicked,
        window,
        ..Wish::default()
    };
    if window {
        decision.ignore();
        if webkit::goes(app, task, w) == Go::Here {
            view.load_uri(&url);
        }
        return;
    }
    let frame = Wish { frame: true, ..w };
    match (webkit::would(task, w), webkit::would(task, frame)) {
        (Go::Here, _) => decision.use_(),
        (_, Go::Here) => {
            *wanted.borrow_mut() = clicked.then(|| url.clone());
            decision.use_();
        }
        _ => decision.ignore(),
    }
}

fn shows(task: &str, decision: &PolicyDecision) {
    let Some(d) = decision.downcast_ref::<ResponsePolicyDecision>() else {
        return decision.ignore();
    };
    let what = d.response();
    let url = what.as_ref().map_or(String::new(), |r| text(r.uri()));
    if d.is_main_frame_main_resource() && !rules::may_go(task, &url) {
        return d.ignore();
    }
    let how = what.and_then(|r| r.http_headers());
    let how = text(how.and_then(|h| h.one("Content-Disposition")));
    let file = how
        .trim_start()
        .to_ascii_lowercase()
        .starts_with("attachment");
    match d.is_mime_type_supported() && !file {
        true => d.use_(),
        false => d.download(),
    }
}

/// None: it was stopped, and the page from before stays.
fn reason(error: &glib::Error) -> Option<&'static str> {
    let stopped = error.matches(NetworkError::Cancelled)
        || error.matches(PolicyError::FrameLoadInterruptedByPolicyChange);
    if stopped {
        return None;
    }
    if error.kind::<gio::ResolverError>().is_some() {
        return Some("name");
    }
    Some(match error.kind::<gio::IOErrorEnum>() {
        Some(
            gio::IOErrorEnum::ConnectionRefused
            | gio::IOErrorEnum::HostUnreachable
            | gio::IOErrorEnum::NetworkUnreachable,
        ) => "nobody",
        Some(gio::IOErrorEnum::HostNotFound) => "name",
        Some(gio::IOErrorEnum::TimedOut) => "slow",
        Some(gio::IOErrorEnum::BrokenPipe | gio::IOErrorEnum::PartialInput) => "cut",
        _ => "other",
    })
}

/// None: something that no page gets.
fn kind_of(asked: &PermissionRequest) -> Option<&'static str> {
    let media = asked.downcast_ref::<UserMediaPermissionRequest>()?;
    // SAFETY: it only looks at the request, which lives as long as `media`.
    let screen = unsafe {
        webkit2gtk::ffi::webkit_user_media_permission_is_for_display_device(media.to_glib_none().0)
    };
    match (media.is_for_video_device(), media.is_for_audio_device()) {
        _ if screen != 0 => None,
        (true, true) => Some("both"),
        (true, false) => Some("camera"),
        (false, true) => Some("microphone"),
        (false, false) => None,
    }
}

/// Something the page asked that waits for the user.
pub enum Asked {
    Use(&'static str, PermissionRequest),
    Save(Place),
}

/// A download that waits for its place.
pub struct Place {
    download: Download,
    /// Where the user wants it, and where it grows. A file that was there before is only replaced by a whole one.
    to: Rc<RefCell<Option<(PathBuf, PathBuf)>>>,
}

impl Asked {
    pub fn what(&self) -> &'static str {
        match self {
            Asked::Use(what, _) => what,
            Asked::Save(_) => "save",
        }
    }

    /// `path`: where a download goes. Without one it doesn't begin.
    pub fn answer(self, yes: bool, path: Option<&str>) {
        match self {
            Asked::Use(_, asked) if yes => asked.allow(),
            Asked::Use(_, asked) => asked.deny(),
            Asked::Save(Place { download, to }) => {
                let Some(at) = path.filter(|p| yes && !p.is_empty()).map(PathBuf::from) else {
                    return download.cancel();
                };
                let mut part = at.clone().into_os_string();
                part.push(".savrion-part");
                let part = PathBuf::from(part);
                let _ = std::fs::remove_file(&part);
                let Ok(url) = glib::filename_to_uri(&part, None) else {
                    return download.cancel();
                };
                *to.borrow_mut() = Some((at, part));
                download.set_destination(&url);
            }
        }
    }
}

thread_local! {
    /// The downloads that go on, each with its view. They end with it.
    static SAVES: RefCell<Vec<(usize, Download)>> = RefCell::default();
}

/// Every download comes along here, also one from the menu of WebKit itself.
fn saves(download: &Download) {
    let view = download.web_view();
    let key = view.as_ref().map(key_of);
    let from = download.request().map_or(String::new(), |r| text(r.uri()));
    let ours = whose(view)
        .zip(key)
        .filter(|((_, t), _)| rules::may_save(t, &from));
    let Some(((app, task), key)) = ours else {
        return download.cancel();
    };
    SAVES.with_borrow_mut(|all| all.push((key, download.clone())));
    let to = Rc::new(RefCell::new(None::<(PathBuf, PathBuf)>));

    let (a, t, place) = (app.clone(), task.clone(), to.clone());
    download.connect_decide_destination(move |download, name| {
        let what = download.response();
        // It can have been sent on since.
        let last = what.as_ref().map_or(String::new(), |r| text(r.uri()));
        if !last.is_empty() && !rules::may_save(&t, &last) {
            download.cancel();
            return true;
        }
        let size = what.map_or(0, |r| r.content_length());
        let more = json!({ "name": name, "size": (size > 0).then_some(size) });
        let asked = Asked::Save(Place {
            download: download.clone(),
            to: place.clone(),
        });
        webkit::wants(&a, &t, "save", &last, more, asked);
        true
    });

    let ends = move |download: &Download, ok: bool| {
        SAVES.with_borrow_mut(|all| all.retain(|(_, d)| d != download));
        // After a failure WebKit also says that it finished. The place is gone by then.
        let Some((at, part)) = to.take() else { return };
        let ok = ok && std::fs::rename(&part, &at).is_ok();
        if !ok {
            let _ = std::fs::remove_file(&part);
        }
        let name = at.file_name().unwrap_or_default().to_string_lossy();
        webkit::saved(&app, &task, ok, &name, &at.to_string_lossy());
    };
    let done = ends.clone();
    download.connect_failed(move |d, _| ends(d, false));
    download.connect_finished(move |d| done(d, true));
}

// ---------- `page.js`

/// How `page.js` hears the next question.
pub struct Waiting {
    reply: *mut webkit2gtk::ffi::WebKitScriptMessageReply,
    context: javascriptcore::Context,
    answered: Cell<bool>,
}

impl Waiting {
    pub fn answer(&self, words: &str) {
        if self.answered.replace(true) {
            return;
        }
        let words = javascriptcore::Value::new_string(&self.context, Some(words));
        // SAFETY: we hold the reply until this is dropped, and it's answered once.
        unsafe {
            webkit2gtk::ffi::webkit_script_message_reply_return_value(
                self.reply,
                words.to_glib_none().0,
            );
        }
    }
}

impl Drop for Waiting {
    fn drop(&mut self) {
        // SAFETY: as above, and this is the one that we took in `listen`.
        unsafe {
            if !self.answered.get() {
                webkit2gtk::ffi::webkit_script_message_reply_return_error_message(
                    self.reply,
                    c"left".as_ptr(),
                );
            }
            webkit2gtk::ffi::webkit_script_message_reply_unref(self.reply);
        }
    }
}

fn listen(content: &UserContentManager, task: &str) -> Result<(), String> {
    let id = task.to_owned();
    let signal = format!("script-message-with-reply-received::{NAME}");
    content.connect_local(&signal, false, move |values| {
        let words = values.get(1)?.get::<javascriptcore::Value>().ok()?;
        // SAFETY: the signal gives a reply here. We take one more hold of it, which `Waiting` gives back.
        let reply = unsafe {
            let reply = glib::gobject_ffi::g_value_get_boxed(values.get(2)?.to_glib_none().0);
            webkit2gtk::ffi::webkit_script_message_reply_ref(reply.cast())
        };
        let waiting = Waiting {
            reply,
            context: words.context()?,
            answered: Cell::new(false),
        };
        webkit::heard(&id, &words.to_str(), waiting);
        Some(true.to_value())
    });
    match content.register_script_message_handler_with_reply(NAME, Some(NAME)) {
        true => Ok(()),
        false => Err("the page can't be heard".into()),
    }
}

// ---------- what a page says

pub struct Dialog {
    text: String,
    from: String,
    dialog: ScriptDialog,
}

/// One that is on the screen.
pub struct Shown(gtk::MessageDialog);

impl Shown {
    /// As if the user said no.
    pub fn end(self) {
        self.0.response(gtk::ResponseType::Cancel);
    }
}

impl Dialog {
    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn answer(self, yes: bool, typed: Option<String>) {
        match self.dialog.dialog_type() {
            ScriptDialogType::Confirm => self.dialog.confirm_set_confirmed(yes),
            ScriptDialogType::Prompt => {
                if let Some(typed) = typed.filter(|_| yes) {
                    self.dialog.prompt_set_text(&typed);
                }
            }
            _ => {}
        }
        self.dialog.close();
    }

    /// Shows it on the window of the chat. `then` comes when it's answered.
    pub fn show(self, window: &WebviewWindow, then: impl Fn() + 'static) -> Option<Shown> {
        let Ok(window) = window.gtk_window() else {
            self.answer(false, None);
            return None;
        };
        let kind = self.dialog.dialog_type();
        let buttons = match kind {
            ScriptDialogType::Alert => gtk::ButtonsType::Ok,
            _ => gtk::ButtonsType::OkCancel,
        };
        let shown = gtk::MessageDialog::new(
            Some(&window),
            gtk::DialogFlags::MODAL | gtk::DialogFlags::DESTROY_WITH_PARENT,
            gtk::MessageType::Other,
            buttons,
            &format!("{} says", self.from),
        );
        shown.set_secondary_text(Some(&self.text));
        let field = (kind == ScriptDialogType::Prompt).then(|| {
            let field = gtk::Entry::new();
            field.set_text(&text(self.dialog.prompt_get_default_text()));
            field.set_activates_default(true);
            shown.content_area().add(&field);
            shown.set_default_response(gtk::ResponseType::Ok);
            field.show();
            field
        });
        let this = Cell::new(Some(self));
        shown.connect_response(move |shown, said| {
            if let Some(this) = this.take() {
                let typed = field.as_ref().map(|f| f.text().to_string());
                this.answer(said == gtk::ResponseType::Ok, typed);
                shown.close();
                then();
            }
        });
        shown.show();
        Some(Shown(shown))
    }
}
