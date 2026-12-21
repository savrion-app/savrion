//! Notifications on macOS through the notification centre (UNUserNotificationCenter), with the same buttons as on
//! Windows. A click on the notification opens its task, Allow and Decline answer the question. Text and buttons come from
//! news.rs ([`Card`]); the click goes to `act` in shell.rs, as on Windows.
//!
//! macOS only allows this for an app bundle, and asks the user once. Before the answer, when the user said no, or for a
//! copy outside a bundle (a build of its own), [`show`] gives false and shell.rs falls back to `osascript`, which has no
//! buttons and whose click doesn't open the task. Savrion's bundle is signed ad hoc, not by a registered developer: macOS
//! may then refuse notifications altogether, which also leads to the fallback.

use crate::news::{CLICK, Card};
use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{Bool, NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{AnyThread, define_class, msg_send};
use objc2_foundation::{NSArray, NSBundle, NSError, NSSet, NSString};
use objc2_user_notifications::{
    UNAuthorizationOptions, UNMutableNotificationContent, UNNotification, UNNotificationAction,
    UNNotificationActionOptions, UNNotificationCategory, UNNotificationCategoryOptions,
    UNNotificationDefaultActionIdentifier, UNNotificationPresentationOptions,
    UNNotificationRequest, UNNotificationResponse, UNUserNotificationCenter,
    UNUserNotificationCenterDelegate,
};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

pub type OnClick = Arc<dyn Fn(String) + Send + Sync>;

/// The category of a question with buttons.
const ASK: &str = "savrion.ask";

struct State {
    on_click: OnClick,
    /// What each shown tag offers. A response for a tag or action that isn't here does nothing.
    cards: Mutex<HashMap<String, Card>>,
}

static STATE: OnceLock<Option<State>> = OnceLock::new();
/// 0: not answered yet, 1: allowed, 2: not allowed or not possible.
static ALLOWED: AtomicU8 = AtomicU8::new(0);

pub struct Ivars;

define_class!(
    // SAFETY: NSObject has no rules for subclasses, and this class doesn't implement Drop.
    #[unsafe(super(NSObject))]
    #[name = "SavrionNotificationDelegate"]
    #[ivars = Ivars]
    struct Delegate;

    unsafe impl NSObjectProtocol for Delegate {}

    unsafe impl UNUserNotificationCenterDelegate for Delegate {
        /// Also while Savrion is in front: shell.rs only tells when the task isn't on screen.
        #[unsafe(method(userNotificationCenter:willPresentNotification:withCompletionHandler:))]
        fn will_present(
            &self,
            _center: &UNUserNotificationCenter,
            _notification: &UNNotification,
            done: &block2::DynBlock<dyn Fn(UNNotificationPresentationOptions)>,
        ) {
            done.call((
                UNNotificationPresentationOptions::Banner | UNNotificationPresentationOptions::List,
            ));
        }

        #[unsafe(method(userNotificationCenter:didReceiveNotificationResponse:withCompletionHandler:))]
        fn did_receive(
            &self,
            _center: &UNUserNotificationCenter,
            response: &UNNotificationResponse,
            done: &block2::DynBlock<dyn Fn()>,
        ) {
            let tag = response.notification().request().identifier().to_string();
            let action = response.actionIdentifier();
            // SAFETY: a constant of the framework, which is loaded.
            let click = action.isEqualToString(unsafe { UNNotificationDefaultActionIdentifier });
            let action = if click {
                CLICK.to_owned()
            } else {
                action.to_string()
            };
            chosen(&tag, &action);
            done.call(());
        }
    }
);

impl Delegate {
    fn new() -> Retained<Self> {
        let this = Self::alloc().set_ivars(Ivars);
        // SAFETY: NSObject's init, on a fresh object.
        unsafe { msg_send![super(this), init] }
    }
}

fn chosen(tag: &str, action: &str) {
    let Some(Some(state)) = STATE.get() else {
        return;
    };
    let args = state
        .cards
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get(tag)
        .and_then(|c| c.chosen(action));
    if let Some(args) = args {
        (state.on_click)(args);
    }
}

/// Only a copy inside an app bundle with an identifier can use the notification centre. Elsewhere macOS throws.
fn bundled() -> bool {
    let bundle = NSBundle::mainBundle();
    bundle.bundleIdentifier().is_some() && bundle.bundlePath().to_string().ends_with(".app")
}

/// Sets up the notification centre once, and asks the user whether Savrion may notify. Early, so that the first
/// notification doesn't wait for the answer.
pub fn begin(on_click: OnClick) {
    STATE.get_or_init(|| {
        if !bundled() {
            ALLOWED.store(2, Ordering::SeqCst);
            return None;
        }
        let center = UNUserNotificationCenter::currentNotificationCenter();
        // The centre holds its delegate weakly: this one lives as long as Savrion.
        let delegate = Delegate::new();
        center.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
        std::mem::forget(delegate);
        let none = UNNotificationActionOptions::empty();
        let allow = UNNotificationAction::actionWithIdentifier_title_options(
            &NSString::from_str("allow"),
            &NSString::from_str("Allow"),
            none,
        );
        let deny = UNNotificationAction::actionWithIdentifier_title_options(
            &NSString::from_str("deny"),
            &NSString::from_str("Decline"),
            none,
        );
        let ask = UNNotificationCategory::categoryWithIdentifier_actions_intentIdentifiers_options(
            &NSString::from_str(ASK),
            &NSArray::from_retained_slice(&[allow, deny]),
            &NSArray::new(),
            UNNotificationCategoryOptions::empty(),
        );
        center.setNotificationCategories(&NSSet::from_retained_slice(&[ask]));
        let answered = RcBlock::new(|granted: Bool, _error: *mut NSError| {
            ALLOWED.store(if granted.as_bool() { 1 } else { 2 }, Ordering::SeqCst);
        });
        center.requestAuthorizationWithOptions_completionHandler(
            UNAuthorizationOptions::Alert,
            &answered,
        );
        Some(State {
            on_click,
            cards: Mutex::default(),
        })
    });
}

/// Shows the card. False: the notification centre can't be used now, so the caller falls back.
pub fn show(card: &Card) -> bool {
    let Some(Some(state)) = STATE.get() else {
        return false;
    };
    if ALLOWED.load(Ordering::SeqCst) != 1 {
        return false;
    }
    let content = UNMutableNotificationContent::new();
    content.setTitle(&NSString::from_str(&card.title));
    content.setBody(&NSString::from_str(&card.body));
    if !card.buttons.is_empty() {
        content.setCategoryIdentifier(&NSString::from_str(ASK));
    }
    // A request with the identifier of one still shown replaces it, as a tag does on Windows.
    let request = UNNotificationRequest::requestWithIdentifier_content_trigger(
        &NSString::from_str(&card.tag),
        &content,
        None,
    );
    state
        .cards
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(card.tag.clone(), card.clone());
    UNUserNotificationCenter::currentNotificationCenter()
        .addNotificationRequest_withCompletionHandler(&request, None);
    true
}

/// Takes back what was said about this tag, when it was answered in the window or is out of date.
pub fn close(tag: &str) {
    let Some(Some(state)) = STATE.get() else {
        return;
    };
    let had = state
        .cards
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .remove(tag)
        .is_some();
    if had {
        let ids = NSArray::from_retained_slice(&[NSString::from_str(tag)]);
        let center = UNUserNotificationCenter::currentNotificationCenter();
        center.removeDeliveredNotificationsWithIdentifiers(&ids);
        center.removePendingNotificationRequestsWithIdentifiers(&ids);
    }
}

/// Everything, when Savrion ends: nothing may stay that can't be answered anymore.
pub fn close_all() {
    let Some(Some(state)) = STATE.get() else {
        return;
    };
    state
        .cards
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clear();
    UNUserNotificationCenter::currentNotificationCenter().removeAllDeliveredNotifications();
}
