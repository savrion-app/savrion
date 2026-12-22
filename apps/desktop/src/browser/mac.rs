//! The view of the browser tab on a Mac: a `WKWebView` of our own that stands in our window, above the interface. What happens
//! with it is in `webkit.rs`; this only talks to WebKit and AppKit, all on the main thread.
//!
//! It isn't made through Tauri, and it gets a configuration that nothing of ours was ever put in: no `invoke`, no key for commands,
//! none of our addresses, and never the store in which the interface keeps its drafts. The way back to us is one message handler in
//! a world of its own (`page.js`), which the page and its frames can't see.

use super::rules::{self, Go, Wish};
use super::webkit::{self, Held};
use super::{Area, site};
use crate::place;
use block2::{DynBlock, RcBlock};
use objc2::encode::{Encoding, RefEncode};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Bool, NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{
    AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send, sel,
};
use objc2_app_kit::{
    NSAlert, NSAlertFirstButtonReturn, NSAppearance, NSAppearanceCustomization,
    NSAppearanceNameAqua, NSAppearanceNameDarkAqua, NSAutoresizingMaskOptions,
    NSBitmapImageFileType, NSBitmapImageRep, NSEvent, NSEventModifierFlags, NSImage,
    NSImageCompressionFactor, NSModalResponse, NSTextField, NSView, NSWindow,
};
use objc2_foundation::{
    NSData, NSDataBase64EncodingOptions, NSDate, NSDictionary, NSError, NSHTTPURLResponse,
    NSKeyValueChangeKey, NSKeyValueObservingOptions, NSMutableDictionary, NSNumber,
    NSObjectNSKeyValueObserverRegistration, NSOperatingSystemVersion, NSPoint, NSProcessInfo,
    NSRect, NSSize, NSString, NSURL, NSURLAuthenticationChallenge,
    NSURLAuthenticationMethodServerTrust, NSURLCredential, NSURLRequest, NSURLResponse,
    NSURLSessionAuthChallengeDisposition, NSUUID, ns_string,
};
use objc2_web_kit::{
    WKContentWorld, WKDownload, WKDownloadDelegate, WKDownloadRedirectPolicy, WKFrameInfo,
    WKMediaCaptureType, WKNavigation, WKNavigationAction, WKNavigationActionPolicy,
    WKNavigationDelegate, WKNavigationResponse, WKNavigationResponsePolicy, WKPermissionDecision,
    WKScriptMessage, WKScriptMessageHandlerWithReply, WKSecurityOrigin, WKSnapshotConfiguration,
    WKUIDelegate, WKURLSchemeHandler, WKURLSchemeTask, WKUserContentController, WKUserScript,
    WKUserScriptInjectionTime, WKWebView, WKWebViewConfiguration, WKWebsiteDataStore,
    WKWindowFeatures,
};
use serde_json::json;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::ptr::null_mut;
use tauri::{AppHandle, Manager, Url, WebviewWindow};

/// Beside the window, where nobody sees it. The page goes on drawing there, so a picture can still be made.
const ASIDE: f64 = -20_000.0;
/// How large a page is that nobody looked at yet.
const FIRST: NSSize = NSSize::new(1280.0, 800.0);
/// What the view tells us of by itself when it changes.
const WATCHED: [&str; 4] = ["URL", "title", "canGoBack", "canGoForward"];
/// The name of our world in the page, and of the one door in it.
const NAME: &str = "savrion";

fn text(s: Option<Retained<NSString>>) -> String {
    s.map_or(String::new(), |s| s.to_string())
}

fn address(url: Option<Retained<NSURL>>) -> String {
    text(url.and_then(|u| u.absoluteString()))
}

// ---------- the view

struct Whose {
    app: AppHandle,
    task: String,
}

define_class!(
    // SAFETY: WKWebView may have subclasses, and this one doesn't implement Drop.
    #[unsafe(super(WKWebView))]
    #[thread_kind = MainThreadOnly]
    #[name = "SavrionPage"]
    #[ivars = Whose]
    struct PageView;

    impl PageView {
        /// Cmd and Ctrl with another key come here before the page and before the menu.
        #[unsafe(method(performKeyEquivalent:))]
        fn perform_key_equivalent(&self, event: &NSEvent) -> Bool {
            if self.has_keyboard() && self.ours(event) {
                return Bool::YES;
            }
            // SAFETY: the same method of WKWebView, with what we got.
            unsafe { msg_send![super(self), performKeyEquivalent: event] }
        }

        /// F6 and F11 only come here.
        #[unsafe(method(keyDown:))]
        fn key_down(&self, event: &NSEvent) {
            if !self.ours(event) {
                // SAFETY: as above.
                unsafe { msg_send![super(self), keyDown: event] }
            }
        }
    }

    unsafe impl NSObjectProtocol for PageView {}
);

impl PageView {
    fn has_keyboard(&self) -> bool {
        let first = self.window().and_then(|w| w.firstResponder());
        first.is_some_and(|f| {
            f.downcast_ref::<NSView>()
                .is_some_and(|v| v.isDescendantOf(self))
        })
    }

    /// The keys of Savrion also work while the page has the keyboard.
    fn ours(&self, event: &NSEvent) -> bool {
        let flags = event.modifierFlags();
        let key = match event.keyCode() {
            48 => "Tab".into(),
            97 => "F6".into(),
            103 => "F11".into(),
            _ => text(event.charactersIgnoringModifiers()),
        };
        let held = Held {
            main: flags.contains(NSEventModifierFlags::Command),
            ctrl: flags.contains(NSEventModifierFlags::Control),
            alt: flags.contains(NSEventModifierFlags::Option),
            shift: flags.contains(NSEventModifierFlags::Shift),
        };
        webkit::key(&self.ivars().app, &self.ivars().task, &key, held)
    }
}

/// The page, as `webkit.rs` holds it.
#[derive(Clone)]
pub struct Page {
    view: Retained<PageView>,
    keeper: Retained<Keeper>,
}

impl Page {
    /// `profile`: the project. No project sees the cookies of another one.
    pub fn new(app: &AppHandle, task: &str, profile: &str) -> Result<Self, String> {
        let mtm = MainThreadMarker::new().ok_or("not on the main thread")?;
        let store = store(profile, mtm)?;
        let whose = || Whose {
            app: app.clone(),
            task: task.to_owned(),
        };
        let keeper = Keeper::new(whose(), mtm);
        // SAFETY: on the main thread, with objects that were just made.
        let view = unsafe {
            let config = WKWebViewConfiguration::new(mtm);
            config.setWebsiteDataStore(&store);
            // So that we hear of each window that a page wants, and say no to it ourselves.
            config
                .preferences()
                .setJavaScriptCanOpenWindowsAutomatically(true);
            config.setURLSchemeHandler_forURLScheme(
                Some(ProtocolObject::from_ref(&*keeper)),
                &NSString::from_str(rules::FILES),
            );
            let content = config.userContentController();
            let own = WKContentWorld::worldWithName(&NSString::from_str(NAME), mtm);
            content.addScriptMessageHandlerWithReply_contentWorld_name(
                ProtocolObject::from_ref(&*keeper),
                &own,
                &NSString::from_str(NAME),
            );
            let page = WKContentWorld::pageWorld(mtm);
            for (js, world) in [(webkit::own_script(), own), (webkit::page_script(), page)] {
                let script =
                    WKUserScript::initWithSource_injectionTime_forMainFrameOnly_inContentWorld(
                        WKUserScript::alloc(mtm),
                        &NSString::from_str(&js),
                        WKUserScriptInjectionTime::AtDocumentStart,
                        true,
                        &world,
                    );
                content.addUserScript(&script);
            }
            let view = PageView::alloc(mtm).set_ivars(whose());
            let frame = NSRect::new(NSPoint::new(ASIDE, 0.0), FIRST);
            let view: Retained<PageView> =
                msg_send![super(view), initWithFrame: frame, configuration: &*config];
            view.setNavigationDelegate(Some(ProtocolObject::from_ref(&*keeper)));
            view.setUIDelegate(Some(ProtocolObject::from_ref(&*keeper)));
            for name in WATCHED {
                view.addObserver_forKeyPath_options_context(
                    &keeper,
                    &NSString::from_str(name),
                    NSKeyValueObservingOptions::New,
                    null_mut(),
                );
            }
            view
        };
        // The top of the window is where it stays when the window grows.
        view.setAutoresizingMask(NSAutoresizingMaskOptions::ViewMinYMargin);
        let page = Self { view, keeper };
        page.move_in(app, task);
        if page.view.window().is_none() {
            page.close();
            return Err("no place for the page".into());
        }
        Ok(page)
    }

    /// Into the window of its chat, above what is there.
    pub fn move_in(&self, app: &AppHandle, task: &str) {
        let at = app.get_webview_window(&crate::chats::label(app, task));
        let Some(content) = at.and_then(|w| window_of(&w)).and_then(|w| w.contentView()) else {
            return;
        };
        // SAFETY: only asks who holds it.
        let now = unsafe { self.view.superview() };
        if now.is_none_or(|v| !v.isEqual(Some(&*content))) {
            self.view.removeFromSuperview();
            self.aside();
            content.addSubview(&self.view);
        }
    }

    pub fn place(&self, at: Area) {
        // SAFETY: only asks who holds it.
        let Some(parent) = (unsafe { self.view.superview() }) else {
            return;
        };
        let all = parent.bounds().size;
        let (x, y, width, height) = super::in_points(at, all.width);
        // A view of AppKit counts from below, unless it says otherwise.
        let y = match parent.isFlipped() {
            true => y,
            false => all.height - y - height,
        };
        let place = NSRect::new(NSPoint::new(x, y), NSSize::new(width, height));
        self.view.setFrame(place);
    }

    pub fn aside(&self) {
        self.view.setFrameOrigin(NSPoint::new(ASIDE, 0.0));
    }

    /// A hidden view stands still: no timers in a hurry, nothing drawn.
    pub fn draws(&self, on: bool) {
        self.view.setHidden(!on);
    }

    /// While the agent uses it, the page goes on behind other windows too. macOS stops it there otherwise, and then half of a page
    /// can stand still while you look at something else. WebKit has this only for its own apps, so without it nothing is lost
    /// but that.
    pub fn awake(&self, on: bool) {
        if self
            .view
            .respondsToSelector(sel!(_setWindowOcclusionDetectionEnabled:))
        {
            // SAFETY: it's there, and it takes one BOOL.
            unsafe {
                let _: () = msg_send![&*self.view, _setWindowOcclusionDetectionEnabled: !on];
            }
        }
    }

    pub fn go(&self, to: &Url) {
        if let Some(url) = NSURL::URLWithString(&NSString::from_str(to.as_str())) {
            // SAFETY: here and below: on the main thread, with a view that we hold.
            unsafe { self.view.loadRequest(&NSURLRequest::requestWithURL(&url)) };
        }
    }

    pub fn back(&self) {
        unsafe { self.view.goBack() };
    }

    pub fn forward(&self) {
        unsafe { self.view.goForward() };
    }

    /// `fresh`: nothing from the cache.
    pub fn reload(&self, fresh: bool) {
        unsafe {
            match fresh {
                true => self.view.reloadFromOrigin(),
                false => self.view.reload(),
            }
        };
    }

    pub fn stop(&self) {
        unsafe { self.view.stopLoading() };
    }

    pub fn zoom(&self, to: f64) {
        unsafe { self.view.setPageZoom(to) };
    }

    /// `light`, `dark`, or else what the window has.
    pub fn scheme(&self, scheme: &str) {
        // SAFETY: names that AppKit has.
        let name = unsafe {
            match scheme {
                "light" => Some(NSAppearanceNameAqua),
                "dark" => Some(NSAppearanceNameDarkAqua),
                _ => None,
            }
        };
        let look = name.and_then(NSAppearance::appearanceNamed);
        self.view.setAppearance(look.as_deref());
    }

    pub fn url(&self) -> String {
        address(unsafe { self.view.URL() })
    }

    pub fn title(&self) -> String {
        text(unsafe { self.view.title() })
    }

    /// Whether it can go back, and forward.
    pub fn history(&self) -> (bool, bool) {
        unsafe { (self.view.canGoBack(), self.view.canGoForward()) }
    }

    /// What it looks like now, as a JPEG in base64. `largest`: no side has more pixels.
    pub fn shoot(
        &self,
        quality: f64,
        largest: Option<f64>,
        then: impl FnOnce(Option<String>) + 'static,
    ) {
        let how = self.view.mtm();
        let size = self.view.bounds().size;
        let dense = self.view.window().map_or(1.0, |w| w.backingScaleFactor());
        let real = size.width.max(size.height) * dense;
        let then = Cell::new(Some(then));
        let done = RcBlock::new(move |image: *mut NSImage, _: *mut NSError| {
            // SAFETY: WebKit gives an image that lives until this returns, or none.
            let image = unsafe { image.as_ref() };
            if let Some(then) = then.take() {
                then(image.and_then(|i| jpeg(i, quality)));
            }
        });
        unsafe {
            let how = WKSnapshotConfiguration::new(how);
            if let Some(most) = largest.filter(|most| real > *most) {
                let width = (size.width * most / real).floor().max(1.0);
                how.setSnapshotWidth(Some(&NSNumber::new_f64(width)));
            }
            self.view
                .takeSnapshotWithConfiguration_completionHandler(Some(&how), &done);
        }
    }

    /// Cookies and all else that pages of this project saved.
    pub fn clear(&self, then: impl FnOnce() + 'static) {
        let then = Cell::new(Some(then));
        let done = RcBlock::new(move || {
            if let Some(then) = then.take() {
                then();
            }
        });
        unsafe {
            let store = self.view.configuration().websiteDataStore();
            store.removeDataOfTypes_modifiedSince_completionHandler(
                &WKWebsiteDataStore::allWebsiteDataTypes(self.view.mtm()),
                &NSDate::dateWithTimeIntervalSince1970(0.0),
                &done,
            );
        }
    }

    /// Gives whether it had the keyboard.
    pub fn close(&self) -> bool {
        let had = self.view.has_keyboard();
        self.keeper.drop_saves();
        // SAFETY: on the main thread. The names are those that it was watched with, once.
        unsafe {
            for name in WATCHED {
                self.view
                    .removeObserver_forKeyPath(&self.keeper, &NSString::from_str(name));
            }
            self.view.stopLoading();
            self.view.setNavigationDelegate(None);
            self.view.setUIDelegate(None);
            let content = self.view.configuration().userContentController();
            content.removeAllUserScripts();
            content.removeAllScriptMessageHandlers();
        }
        self.view.removeFromSuperview();
        // Ends the page now and not when the last one lets go of it. WebKit has this only for its own apps.
        if self.view.respondsToSelector(sel!(_close)) {
            // SAFETY: it's there, and it takes nothing.
            unsafe {
                let _: () = msg_send![&*self.view, _close];
            }
        }
        had
    }
}

fn window_of(window: &WebviewWindow) -> Option<Retained<NSWindow>> {
    let window = window.ns_window().ok()?;
    // SAFETY: Tauri gives the window that it holds, and this is the main thread.
    unsafe { Retained::retain(window.cast::<NSWindow>()) }
}

fn jpeg(image: &NSImage, quality: f64) -> Option<String> {
    let drawn = NSBitmapImageRep::imageRepWithData(&*image.TIFFRepresentation()?)?;
    let quality = NSNumber::new_f64(quality);
    // SAFETY: the name takes a number.
    let data = unsafe {
        let how = NSDictionary::from_slices::<NSString>(
            &[NSImageCompressionFactor],
            &[&*quality as &AnyObject],
        );
        drawn.representationUsingType_properties(NSBitmapImageFileType::JPEG, &how)
    }?;
    let words = data.base64EncodedStringWithOptions(NSDataBase64EncodingOptions::empty());
    Some(words.to_string())
}

/// What pages of this project keep. A Mac before version 14 only knows one store that stays, and that is the one of the interface.
/// There the pages forget it all when Savrion ends.
fn store(profile: &str, mtm: MainThreadMarker) -> Result<Retained<WKWebsiteDataStore>, String> {
    thread_local! {
        static FORGETS: RefCell<HashMap<String, Retained<WKWebsiteDataStore>>> = RefCell::default();
    }
    let new = NSOperatingSystemVersion {
        majorVersion: 14,
        minorVersion: 0,
        patchVersion: 0,
    };
    if !NSProcessInfo::processInfo().isOperatingSystemAtLeastVersion(new) {
        return Ok(FORGETS.with_borrow_mut(|all| {
            all.entry(profile.to_owned())
                // SAFETY: on the main thread.
                .or_insert_with(|| unsafe { WKWebsiteDataStore::nonPersistentDataStore(mtm) })
                .clone()
        }));
    }
    let id = rules::store(
        &folder_id(&place::data()).map_err(|e| e.to_string())?,
        profile,
    );
    // SAFETY: on the main thread, and this version has it.
    Ok(unsafe { WKWebsiteDataStore::dataStoreForIdentifier(&NSUUID::from_bytes(id), mtm) })
}

/// WebKit keeps it outside our data folder. A new folder at the same place begins with nothing, as in `mac_profile.rs`.
fn folder_id(data: &Path) -> std::io::Result<Vec<u8>> {
    use std::os::unix::ffi::OsStrExt;
    let path = data.canonicalize()?;
    let born = path.metadata()?.created()?;
    let born = born.duration_since(std::time::UNIX_EPOCH);
    let mut id = path.as_os_str().as_bytes().to_vec();
    id.extend(born.map_or(0, |d| d.as_nanos()).to_be_bytes());
    Ok(id)
}

// ---------- what WebKit asks and tells

struct Save {
    download: Retained<WKDownload>,
    name: String,
    /// Where the user wants it.
    to: PathBuf,
    /// Where it grows. A file that was there before is only replaced by a whole one.
    part: PathBuf,
}

struct Kept {
    whose: Whose,
    saves: RefCell<Vec<Save>>,
}

define_class!(
    // SAFETY: NSObject has no rules for subclasses, and this class doesn't implement Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "SavrionPageKeeper"]
    #[ivars = Kept]
    struct Keeper;

    unsafe impl NSObjectProtocol for Keeper {}

    impl Keeper {
        #[unsafe(method(observeValueForKeyPath:ofObject:change:context:))]
        fn observes(
            &self,
            _name: Option<&NSString>,
            _of: Option<&AnyObject>,
            _change: Option<&NSDictionary<NSKeyValueChangeKey, AnyObject>>,
            _context: *mut c_void,
        ) {
            webkit::changed(self.app(), self.task());
        }

        /// The page doesn't react. WebKit tells this only to those who know this name.
        #[unsafe(method(_webViewWebProcessDidBecomeUnresponsive:))]
        fn stuck(&self, _view: &WKWebView) {
            webkit::stuck(self.app(), self.task());
        }
    }

    unsafe impl WKNavigationDelegate for Keeper {
        #[unsafe(method(webView:decidePolicyForNavigationAction:decisionHandler:))]
        fn goes(
            &self,
            view: &WKWebView,
            action: &WKNavigationAction,
            decide: &DynBlock<dyn Fn(WKNavigationActionPolicy)>,
        ) {
            // SAFETY: on the main thread, with what WebKit just gave.
            let (request, target) = unsafe { (action.request(), action.targetFrame()) };
            let url = address(request.URL());
            let window = target.is_none();
            let w = Wish {
                url: &url,
                window,
                frame: target.is_some_and(|f| !unsafe { f.isMainFrame() }),
                clicked: clicked(action),
                // A Mac before 11.3 doesn't know it.
                saves: action.respondsToSelector(sel!(shouldPerformDownload))
                    && unsafe { action.shouldPerformDownload() },
                from_file: false,
            };
            let go = webkit::goes(self.app(), self.task(), w);
            decide.call((match go {
                Go::Save => WKNavigationActionPolicy::Download,
                Go::Here if !window => WKNavigationActionPolicy::Allow,
                _ => WKNavigationActionPolicy::Cancel,
            },));
            if go == Go::Here && window {
                here(view, &url);
            }
        }

        #[unsafe(method(webView:decidePolicyForNavigationResponse:decisionHandler:))]
        fn shows(
            &self,
            _view: &WKWebView,
            response: &WKNavigationResponse,
            decide: &DynBlock<dyn Fn(WKNavigationResponsePolicy)>,
        ) {
            // SAFETY: as above.
            let (can, what) = unsafe { (response.canShowMIMEType(), response.response()) };
            let how = what.downcast_ref::<NSHTTPURLResponse>();
            let how = how.and_then(|h| h.valueForHTTPHeaderField(ns_string!("Content-Disposition")));
            let file = text(how).trim_start().to_ascii_lowercase().starts_with("attachment");
            decide.call((match can && !file {
                true => WKNavigationResponsePolicy::Allow,
                false => WKNavigationResponsePolicy::Download,
            },));
        }

        #[unsafe(method(webView:didStartProvisionalNavigation:))]
        fn starts(&self, view: &WKWebView, _: Option<&WKNavigation>) {
            webkit::starts(self.app(), self.task(), address(unsafe { view.URL() }));
        }

        #[unsafe(method(webView:didReceiveServerRedirectForProvisionalNavigation:))]
        fn sent_on(&self, view: &WKWebView, _: Option<&WKNavigation>) {
            webkit::sent_on(self.task(), address(unsafe { view.URL() }));
        }

        #[unsafe(method(webView:didCommitNavigation:))]
        fn came(&self, view: &WKWebView, _: Option<&WKNavigation>) {
            webkit::came(self.app(), self.task(), address(unsafe { view.URL() }));
        }

        #[unsafe(method(webView:didFinishNavigation:))]
        fn loaded(&self, _: &WKWebView, _: Option<&WKNavigation>) {
            webkit::loaded(self.app(), self.task());
        }

        #[unsafe(method(webView:didFailProvisionalNavigation:withError:))]
        fn didnt_come(&self, _: &WKWebView, _: Option<&WKNavigation>, error: &NSError) {
            self.failed(error);
        }

        #[unsafe(method(webView:didFailNavigation:withError:))]
        fn broke_off(&self, _: &WKWebView, _: Option<&WKNavigation>, error: &NSError) {
            self.failed(error);
        }

        #[unsafe(method(webViewWebContentProcessDidTerminate:))]
        fn crashed(&self, _: &WKWebView) {
            webkit::crashed(self.app(), self.task());
        }

        /// A certificate that a project made itself is fine for an address on this computer, and only there.
        #[unsafe(method(webView:didReceiveAuthenticationChallenge:completionHandler:))]
        fn certificate(
            &self,
            _: &WKWebView,
            asks: &NSURLAuthenticationChallenge,
            answer: &DynBlock<dyn Fn(NSURLSessionAuthChallengeDisposition, *mut NSURLCredential)>,
        ) {
            let fine = trusts(asks);
            let how = match fine {
                Some(_) => NSURLSessionAuthChallengeDisposition::UseCredential,
                None => NSURLSessionAuthChallengeDisposition::PerformDefaultHandling,
            };
            answer.call((how, fine.as_ref().map_or(null_mut(), |f| Retained::as_ptr(f).cast_mut())));
        }

        #[unsafe(method(webView:navigationAction:didBecomeDownload:))]
        fn action_saves(&self, _: &WKWebView, _: &WKNavigationAction, download: &WKDownload) {
            // SAFETY: it lives as long as the page, which holds it.
            unsafe { download.setDelegate(Some(ProtocolObject::from_ref(self))) };
        }

        #[unsafe(method(webView:navigationResponse:didBecomeDownload:))]
        fn response_saves(&self, _: &WKWebView, _: &WKNavigationResponse, download: &WKDownload) {
            // SAFETY: as above.
            unsafe { download.setDelegate(Some(ProtocolObject::from_ref(self))) };
        }
    }

    // What isn't here WebKit takes for a no: choosing a file, the place where you are, notifications.
    unsafe impl WKUIDelegate for Keeper {
        /// There is never another window. What wants one opens in this one, after a click.
        #[unsafe(method_id(webView:createWebViewWithConfiguration:forNavigationAction:windowFeatures:))]
        fn opens(
            &self,
            view: &WKWebView,
            _config: &WKWebViewConfiguration,
            action: &WKNavigationAction,
            _how: &WKWindowFeatures,
        ) -> Option<Retained<WKWebView>> {
            let url = address(unsafe { action.request() }.URL());
            let w = Wish {
                url: &url,
                window: true,
                clicked: clicked(action),
                ..Wish::default()
            };
            if webkit::goes(self.app(), self.task(), w) == Go::Here {
                here(view, &url);
            }
            None
        }

        #[unsafe(method(webView:requestMediaCapturePermissionForOrigin:initiatedByFrame:type:decisionHandler:))]
        fn wants(
            &self,
            _: &WKWebView,
            origin: &WKSecurityOrigin,
            _: &WKFrameInfo,
            kind: WKMediaCaptureType,
            decide: &DynBlock<dyn Fn(WKPermissionDecision)>,
        ) {
            let what = match kind {
                WKMediaCaptureType::Camera => "camera",
                WKMediaCaptureType::Microphone => "microphone",
                WKMediaCaptureType::CameraAndMicrophone => "both",
                _ => return decide.call((WKPermissionDecision::Deny,)),
            };
            let asked = Asked::Use(what, decide.copy());
            webkit::wants(self.app(), self.task(), what, &site_of(origin), json!({}), asked);
        }

        #[unsafe(method(webView:runJavaScriptAlertPanelWithMessage:initiatedByFrame:completionHandler:))]
        fn alerts(
            &self,
            _: &WKWebView,
            words: &NSString,
            frame: &WKFrameInfo,
            answer: &DynBlock<dyn Fn()>,
        ) {
            let answer = answer.copy();
            self.says(words, frame, Kind::Alert, move |_, _| answer.call(()));
        }

        #[unsafe(method(webView:runJavaScriptConfirmPanelWithMessage:initiatedByFrame:completionHandler:))]
        fn confirms(
            &self,
            _: &WKWebView,
            words: &NSString,
            frame: &WKFrameInfo,
            answer: &DynBlock<dyn Fn(Bool)>,
        ) {
            let answer = answer.copy();
            self.says(words, frame, Kind::Confirm, move |yes, _| {
                answer.call((Bool::new(yes),));
            });
        }

        #[unsafe(method(webView:runJavaScriptTextInputPanelWithPrompt:defaultText:initiatedByFrame:completionHandler:))]
        fn prompts(
            &self,
            _: &WKWebView,
            words: &NSString,
            first: Option<&NSString>,
            frame: &WKFrameInfo,
            answer: &DynBlock<dyn Fn(*mut NSString)>,
        ) {
            let answer = answer.copy();
            let first = first.map_or(String::new(), |f| f.to_string());
            self.says(words, frame, Kind::Prompt(first), move |yes, typed| {
                let typed = typed.filter(|_| yes).map(|t| NSString::from_str(&t));
                answer.call((typed.map_or(null_mut(), Retained::autorelease_ptr),));
            });
        }
    }

    unsafe impl WKDownloadDelegate for Keeper {
        #[unsafe(method(download:decideDestinationUsingResponse:suggestedFilename:completionHandler:))]
        fn where_to(
            &self,
            download: &WKDownload,
            response: &NSURLResponse,
            name: &NSString,
            answer: &DynBlock<dyn Fn(*mut NSURL)>,
        ) {
            let name = name.to_string();
            let from = unsafe { download.originalRequest() };
            let from = address(from.and_then(|r| r.URL()));
            let size = response.expectedContentLength();
            let more = json!({ "name": &name, "size": (size >= 0).then_some(size) });
            let asked = Asked::Save(Place {
                keeper: self.retain(),
                download: download.retain(),
                name,
                answer: answer.copy(),
            });
            webkit::wants(self.app(), self.task(), "save", &from, more, asked);
        }

        #[unsafe(method(download:willPerformHTTPRedirection:newRequest:decisionHandler:))]
        fn save_sent_on(
            &self,
            _: &WKDownload,
            _: &NSHTTPURLResponse,
            to: &NSURLRequest,
            decide: &DynBlock<dyn Fn(WKDownloadRedirectPolicy)>,
        ) {
            decide.call((match rules::may_save(self.task(), &address(to.URL())) {
                true => WKDownloadRedirectPolicy::Allow,
                false => WKDownloadRedirectPolicy::Cancel,
            },));
        }

        #[unsafe(method(downloadDidFinish:))]
        fn saved(&self, download: &WKDownload) {
            self.save_ends(download, true);
        }

        #[unsafe(method(download:didFailWithError:resumeData:))]
        fn not_saved(&self, download: &WKDownload, _: &NSError, _: Option<&NSData>) {
            self.save_ends(download, false);
        }
    }

    // The files of the project, as a website. No other view knows this scheme.
    unsafe impl WKURLSchemeHandler for Keeper {
        #[unsafe(method(webView:startURLSchemeTask:))]
        fn serves(&self, _: &WKWebView, asked: &ProtocolObject<dyn WKURLSchemeTask>) {
            // SAFETY: on the main thread, with what WebKit just gave. All of it happens before this returns, so WebKit
            // can't have stopped it meanwhile.
            unsafe {
                let request = asked.request();
                let Some(at) = request.URL() else { return };
                let (url, whole) = (text(at.absoluteString()), address(request.mainDocumentURL()));
                let bare = |u: &str| u.split('#').next().unwrap_or_default().to_owned();
                let main = bare(&url) == bare(&whole);
                let range = request.valueForHTTPHeaderField(ns_string!("Range"));
                let range = range.map(|r| r.to_string());
                let method = text(request.HTTPMethod());
                let answer = webkit::file(self.task(), &url, main, &method, range.as_deref());
                let heads = NSMutableDictionary::<NSString, NSString>::new();
                for (name, value) in heads_of(&answer) {
                    heads.insert(&*NSString::from_str(&name), &*NSString::from_str(&value));
                }
                let head = NSHTTPURLResponse::initWithURL_statusCode_HTTPVersion_headerFields(
                    NSHTTPURLResponse::alloc(),
                    &at,
                    answer.status as isize,
                    Some(ns_string!("HTTP/1.1")),
                    Some(&heads),
                );
                if let Some(head) = head {
                    asked.didReceiveResponse(&head);
                }
                asked.didReceiveData(&NSData::from_vec(answer.bytes));
                asked.didFinish();
            }
        }

        #[unsafe(method(webView:stopURLSchemeTask:))]
        fn serves_no_more(&self, _: &WKWebView, _: &ProtocolObject<dyn WKURLSchemeTask>) {}
    }

    unsafe impl WKScriptMessageHandlerWithReply for Keeper {
        #[unsafe(method(userContentController:didReceiveScriptMessage:replyHandler:))]
        fn hears(
            &self,
            _: &WKUserContentController,
            message: &WKScriptMessage,
            reply: &DynBlock<dyn Fn(*mut AnyObject, *mut NSString)>,
        ) {
            // SAFETY: as above.
            let (body, frame) = unsafe { (message.body(), message.frameInfo()) };
            // Our script is only in the page itself. An answer that isn't given tells the script that it was no use.
            if unsafe { frame.isMainFrame() }
                && let Some(words) = body.downcast_ref::<NSString>()
            {
                webkit::heard(self.task(), &words.to_string(), Waiting(reply.copy()));
            }
        }
    }
);

impl Keeper {
    fn new(whose: Whose, mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(Kept {
            whose,
            saves: RefCell::default(),
        });
        // SAFETY: NSObject's init, on a fresh object.
        unsafe { msg_send![super(this), init] }
    }

    fn app(&self) -> &AppHandle {
        &self.ivars().whose.app
    }

    fn task(&self) -> &str {
        &self.ivars().whose.task
    }

    fn failed(&self, error: &NSError) {
        let why = rules::mac_reason(&error.domain().to_string(), error.code());
        webkit::failed(self.app(), self.task(), why);
    }

    fn says(
        &self,
        words: &NSString,
        frame: &WKFrameInfo,
        kind: Kind,
        answer: impl FnOnce(bool, Option<String>) + 'static,
    ) {
        // SAFETY: on the main thread, with what WebKit just gave.
        let origin = unsafe { frame.securityOrigin() };
        let dialog = Dialog {
            // A page can write a whole book, and the window of it would be larger than the screen.
            text: words.to_string().chars().take(2000).collect(),
            from: host_of(&origin),
            kind,
            answer: Box::new(answer),
        };
        webkit::says(self.app(), self.task(), dialog);
    }

    fn save_ends(&self, download: &WKDownload, ok: bool) {
        let mut saves = self.ivars().saves.borrow_mut();
        let Some(i) = saves
            .iter()
            .position(|s| s.download.isEqual(Some(download)))
        else {
            return;
        };
        let save = saves.swap_remove(i);
        drop(saves);
        let ok = ok && std::fs::rename(&save.part, &save.to).is_ok();
        if !ok {
            let _ = std::fs::remove_file(&save.part);
        }
        let path = save.to.to_string_lossy();
        webkit::saved(self.app(), self.task(), ok, &save.name, &path);
    }

    /// The page ends, and what it still saved ends with it.
    fn drop_saves(&self) {
        for save in self.ivars().saves.take() {
            // SAFETY: on the main thread.
            unsafe {
                save.download.setDelegate(None);
                save.download.cancel(None);
            }
            let _ = std::fs::remove_file(&save.part);
        }
    }
}

/// Whether the user did this, and not a script by itself. WebKit tells it only to those who know this name. Without it nothing
/// counts as a click, and then the user is asked first.
fn clicked(action: &WKNavigationAction) -> bool {
    action.respondsToSelector(sel!(_isUserInitiated))
        // SAFETY: it's there, and it gives a BOOL.
        && unsafe { msg_send![action, _isUserInitiated] }
}

fn here(view: &WKWebView, url: &str) {
    if let Some(url) = NSURL::URLWithString(&NSString::from_str(url)) {
        // SAFETY: on the main thread.
        unsafe { view.loadRequest(&NSURLRequest::requestWithURL(&url)) };
    }
}

fn host_of(origin: &WKSecurityOrigin) -> String {
    // SAFETY: on the main thread.
    let (host, port) = unsafe { (origin.host().to_string(), origin.port()) };
    match port {
        0 => host,
        port => format!("{host}:{port}"),
    }
}

fn site_of(origin: &WKSecurityOrigin) -> String {
    // SAFETY: on the main thread.
    let scheme = unsafe { origin.protocol() };
    format!("{scheme}://{}/", host_of(origin))
}

/// A certificate as the system has it. We only carry it from one call to the next.
#[repr(C)]
struct SecTrust {
    _nothing: [u8; 0],
}
// SAFETY: this is how the headers of the system name it.
unsafe impl RefEncode for SecTrust {
    const ENCODING_REF: Encoding = Encoding::Pointer(&Encoding::Struct("__SecTrust", &[]));
}

fn trusts(asks: &NSURLAuthenticationChallenge) -> Option<Retained<NSURLCredential>> {
    let space = asks.protectionSpace();
    // SAFETY: a name of the system.
    let is = unsafe { NSURLAuthenticationMethodServerTrust };
    if !space.authenticationMethod().isEqualToString(is) {
        return None;
    }
    let host = space.host().to_string();
    let host = match host.contains(':') && !host.starts_with('[') {
        true => format!("[{host}]"),
        false => host,
    };
    let url = Url::parse(&format!("https://{host}/")).ok()?;
    if !site::is_local(&url) {
        return None;
    }
    // SAFETY: these two are the pair of the system for this, and the certificate lives as long as `space`.
    unsafe {
        let trust: *mut SecTrust = msg_send![&*space, serverTrust];
        if trust.is_null() {
            return None;
        }
        msg_send![objc2::class!(NSURLCredential), credentialForTrust: trust]
    }
}

fn heads_of(answer: &site::Answer) -> Vec<(String, String)> {
    let lines = answer.headers.split("\r\n");
    let all = lines.filter_map(|l| l.split_once(": "));
    let mut all: Vec<_> = all.map(|(n, v)| (n.to_owned(), v.to_owned())).collect();
    all.push(("Content-Length".into(), answer.bytes.len().to_string()));
    all
}

/// How `page.js` hears the next question. WebKit tells the script when nobody ever answers.
pub struct Waiting(RcBlock<dyn Fn(*mut AnyObject, *mut NSString)>);

impl Waiting {
    pub fn answer(&self, words: &str) {
        let words = NSString::from_str(words);
        let words: *const NSString = &*words;
        self.0.call((words.cast_mut().cast(), null_mut()));
    }
}

/// Something the page asked that waits for the user.
pub enum Asked {
    Use(&'static str, RcBlock<dyn Fn(WKPermissionDecision)>),
    Save(Place),
}

/// A download that waits for its place.
pub struct Place {
    keeper: Retained<Keeper>,
    download: Retained<WKDownload>,
    name: String,
    answer: RcBlock<dyn Fn(*mut NSURL)>,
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
            Asked::Use(_, decide) => decide.call((match yes {
                true => WKPermissionDecision::Grant,
                false => WKPermissionDecision::Deny,
            },)),
            Asked::Save(Place {
                keeper,
                download,
                name,
                answer,
            }) => {
                let Some(to) = path.filter(|p| yes && !p.is_empty()).map(PathBuf::from) else {
                    return answer.call((null_mut(),));
                };
                let mut part = to.clone().into_os_string();
                part.push(".savrion-part");
                let part = PathBuf::from(part);
                // WebKit refuses a place where something is.
                let _ = std::fs::remove_file(&part);
                let url = NSURL::fileURLWithPath(&NSString::from_str(&part.to_string_lossy()));
                keeper.ivars().saves.borrow_mut().push(Save {
                    download,
                    name,
                    to,
                    part,
                });
                answer.call((Retained::as_ptr(&url).cast_mut(),));
            }
        }
    }
}

// ---------- what a page says

pub enum Kind {
    Alert,
    Confirm,
    /// With what stands in it at first.
    Prompt(String),
}

pub struct Dialog {
    text: String,
    from: String,
    kind: Kind,
    answer: Box<dyn FnOnce(bool, Option<String>)>,
}

/// One that is on the screen.
pub struct Shown {
    alert: Retained<NSAlert>,
    window: Retained<NSWindow>,
}

impl Shown {
    /// As if the user said no.
    pub fn end(self) {
        self.window.endSheet(&self.alert.window());
    }
}

impl Dialog {
    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn answer(self, yes: bool, typed: Option<String>) {
        (self.answer)(yes, typed);
    }

    /// Hangs it on the window of the chat. `then` comes when it's answered.
    pub fn show(self, window: &WebviewWindow, then: impl Fn() + 'static) -> Option<Shown> {
        let (Some(mtm), Some(window)) = (MainThreadMarker::new(), window_of(window)) else {
            self.answer(false, None);
            return None;
        };
        let alert = NSAlert::new(mtm);
        alert.setMessageText(&NSString::from_str(&format!("{} says", self.from)));
        alert.setInformativeText(&NSString::from_str(&self.text));
        alert.addButtonWithTitle(ns_string!("OK"));
        if !matches!(self.kind, Kind::Alert) {
            alert.addButtonWithTitle(ns_string!("Cancel"));
        }
        let field = match &self.kind {
            Kind::Prompt(first) => {
                let field = NSTextField::textFieldWithString(&NSString::from_str(first), mtm);
                field.setFrame(NSRect::new(
                    NSPoint::new(0.0, 0.0),
                    NSSize::new(260.0, 24.0),
                ));
                alert.setAccessoryView(Some(&field));
                Some(field)
            }
            _ => None,
        };
        let answer = Cell::new(Some(self.answer));
        let done = RcBlock::new(move |said: NSModalResponse| {
            if let Some(answer) = answer.take() {
                let typed = field.as_ref().map(|f| f.stringValue().to_string());
                answer(said == NSAlertFirstButtonReturn, typed);
                then();
            }
        });
        alert.beginSheetModalForWindow_completionHandler(&window, Some(&done));
        Some(Shown { alert, window })
    }
}
