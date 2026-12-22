//! Notifications on macOS through the notification centre (UNUserNotificationCenter), with the same buttons as on
//! Windows. A click on the notification opens its task, Allow and Decline answer the question. Text and buttons come from
//! news.rs ([`Card`]); the click goes to `act` in shell.rs, as on Windows.
//!
//! macOS only allows this for an app bundle, and asks the user once. Where the notification centre can't be used, [`show`]
//! gives false and shell.rs falls back to `osascript`, which has no buttons and whose click doesn't open the task: for a
//! copy outside a bundle (a build of its own), and when macOS gives an error instead of an answer, which it may do because
//! Savrion's bundle is signed ad hoc, not by a registered developer. When the user said no, or didn't answer yet, nothing
//! shows at all: another way around that would go against the answer. See `Asked` in news.rs.
//!
//! **What a click may do.** Each question has a notification of its own ([`Card::shown`]), and a button only counts while
//! that very one is shown ([`Cards`]). So a click on a question that was just followed by the next one does nothing.
//! Allow needs an unlocked Mac. The engine then checks the question again and takes one answer.

use crate::news::{Asked, CLICK, Card, Cards};
use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{Bool, NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{AnyThread, define_class, msg_send};
use objc2_foundation::{NSArray, NSBundle, NSError, NSSet, NSString};
use objc2_user_notifications::{
    UNAuthorizationOptions, UNAuthorizationStatus, UNMutableNotificationContent, UNNotification,
    UNNotificationAction, UNNotificationActionOptions, UNNotificationCategory,
    UNNotificationCategoryOptions, UNNotificationDefaultActionIdentifier,
    UNNotificationPresentationOptions, UNNotificationRequest, UNNotificationResponse,
    UNNotificationSettings, UNNotificationSound, UNUserNotificationCenter, UNUserNotificationCenterDelegate,
};
use std::ptr::NonNull;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

pub type OnClick = Arc<dyn Fn(String) + Send + Sync>;

/// The category of a question with buttons.
const ASK: &str = "savrion.ask";

struct State {
    on_click: OnClick,
    /// What is shown now, by the name of its request.
    cards: Mutex<Cards<String>>,
}

impl State {
    fn cards(&self) -> std::sync::MutexGuard<'_, Cards<String>> {
        self.cards.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

static STATE: OnceLock<Option<State>> = OnceLock::new();
static ALLOWED: Mutex<Asked> = Mutex::new(Asked::Waits);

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
                UNNotificationPresentationOptions::Banner
                    | UNNotificationPresentationOptions::List
                    // Only what has a sound makes one.
                    | UNNotificationPresentationOptions::Sound,
            ));
        }

        #[unsafe(method(userNotificationCenter:didReceiveNotificationResponse:withCompletionHandler:))]
        fn did_receive(
            &self,
            _center: &UNUserNotificationCenter,
            response: &UNNotificationResponse,
            done: &block2::DynBlock<dyn Fn()>,
        ) {
            let shown = response.notification().request().identifier().to_string();
            let action = response.actionIdentifier();
            // SAFETY: a constant of the framework, which is loaded.
            let click = action.isEqualToString(unsafe { UNNotificationDefaultActionIdentifier });
            // The system only knows one name for each button. With the question of this notification it's the whole
            // answer, as on Linux and Windows.
            let action = if click {
                CLICK.to_owned()
            } else {
                format!("{action}|{shown}")
            };
            chosen(&shown, &action);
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

fn chosen(shown: &str, action: &str) {
    let Some(Some(state)) = STATE.get() else {
        return;
    };
    let args = state.cards().chosen(&shown.to_owned(), action);
    if let Some(args) = args {
        (state.on_click)(args);
    }
}

/// Only a copy inside an app bundle with an identifier can use the notification centre. Elsewhere macOS throws.
fn bundled() -> bool {
    let bundle = NSBundle::mainBundle();
    bundle.bundleIdentifier().is_some() && bundle.bundlePath().to_string().ends_with(".app")
}

fn keep(asked: Asked) {
    *ALLOWED.lock().unwrap_or_else(PoisonError::into_inner) = asked;
}

/// Sets up the notification centre once, and asks the user whether Savrion may notify. Early, so that the first
/// notification doesn't wait for the answer.
pub fn begin(on_click: OnClick) {
    STATE.get_or_init(|| {
        if !bundled() {
            keep(Asked::Impossible);
            return None;
        }
        let center = UNUserNotificationCenter::currentNotificationCenter();
        // The centre holds its delegate weakly: this one lives as long as Savrion.
        let delegate = Delegate::new();
        center.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
        std::mem::forget(delegate);
        // What a Savrion that crashed left there can't be answered anymore.
        center.removeAllDeliveredNotifications();
        let allow = UNNotificationAction::actionWithIdentifier_title_options(
            &NSString::from_str("allow"),
            &NSString::from_str("Allow"),
            // Not from the lock screen.
            UNNotificationActionOptions::AuthenticationRequired,
        );
        let deny = UNNotificationAction::actionWithIdentifier_title_options(
            &NSString::from_str("deny"),
            &NSString::from_str("Decline"),
            UNNotificationActionOptions::empty(),
        );
        let ask = UNNotificationCategory::categoryWithIdentifier_actions_intentIdentifiers_options(
            &NSString::from_str(ASK),
            &NSArray::from_retained_slice(&[allow, deny]),
            &NSArray::new(),
            UNNotificationCategoryOptions::empty(),
        );
        center.setNotificationCategories(&NSSet::from_retained_slice(&[ask]));
        let answered = RcBlock::new(|granted: Bool, error: *mut NSError| {
            let (granted, failed) = (granted.as_bool(), !error.is_null());
            if granted || !failed {
                return keep(Asked::of(granted, failed, false));
            }
            // A no from the user can come as an error too. Then the settings of macOS say so.
            let settings = RcBlock::new(|now: NonNull<UNNotificationSettings>| {
                // SAFETY: macOS gives settings that live until this returns.
                let status = unsafe { now.as_ref() }.authorizationStatus();
                keep(Asked::of(
                    false,
                    true,
                    status == UNAuthorizationStatus::Denied,
                ));
            });
            UNUserNotificationCenter::currentNotificationCenter()
                .getNotificationSettingsWithCompletionHandler(&settings);
        });
        center.requestAuthorizationWithOptions_completionHandler(
            UNAuthorizationOptions::Alert | UNAuthorizationOptions::Sound,
            &answered,
        );
        Some(State {
            on_click,
            cards: Mutex::default(),
        })
    });
}

/// Shows the card. After a no, or before the answer, nothing shows and that is fine. False: the notification centre can't
/// be used, so the caller falls back. `loud`: with the sound that macOS has for notifications.
pub fn show(card: &Card, loud: bool) -> bool {
    let Some(Some(state)) = STATE.get() else {
        return false;
    };
    let asked = *ALLOWED.lock().unwrap_or_else(PoisonError::into_inner);
    if asked != Asked::Yes {
        return !asked.another_way();
    }
    let content = content(card, loud);
    // What was said about this task before goes first, unless this one has its name and so takes its place.
    let before = state.cards().take_back(&card.tag);
    if let Some(before) = before.filter(|b| *b != card.shown) {
        remove(&before);
    }
    let request = UNNotificationRequest::requestWithIdentifier_content_trigger(
        &NSString::from_str(&card.shown),
        &content,
        None,
    );
    state.cards().put(card.shown.clone(), card.clone());
    UNUserNotificationCenter::currentNotificationCenter()
        .addNotificationRequest_withCompletionHandler(&request, None);
    true
}

fn content(card: &Card, loud: bool) -> Retained<UNMutableNotificationContent> {
    let content = UNMutableNotificationContent::new();
    content.setTitle(&NSString::from_str(&card.title));
    content.setBody(&NSString::from_str(&card.body));
    if !card.buttons.is_empty() {
        content.setCategoryIdentifier(&NSString::from_str(ASK));
    }
    if loud {
        content.setSound(Some(&UNNotificationSound::defaultSound()));
    }
    content
}

/// Takes back what was said about this tag, when it was answered in the window or is out of date.
pub fn close(tag: &str) {
    let Some(Some(state)) = STATE.get() else {
        return;
    };
    let shown = state.cards().take_back(tag);
    if let Some(shown) = shown {
        remove(&shown);
    }
}

fn remove(shown: &str) {
    let ids = NSArray::from_retained_slice(&[NSString::from_str(shown)]);
    let center = UNUserNotificationCenter::currentNotificationCenter();
    center.removeDeliveredNotificationsWithIdentifiers(&ids);
    center.removePendingNotificationRequestsWithIdentifiers(&ids);
}

/// Everything, when Savrion ends: nothing may stay that can't be answered anymore.
pub fn close_all() {
    let Some(Some(state)) = STATE.get() else {
        return;
    };
    *state.cards() = Cards::default();
    UNUserNotificationCenter::currentNotificationCenter().removeAllDeliveredNotifications();
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The message at the first close, with and without a sound. Nothing is shown.
    #[test]
    fn a_notification_has_a_sound_only_when_it_was_chosen() {
        let card = crate::news::still_here_card();
        for loud in [true, false] {
            let made = content(&card, loud);
            assert_eq!(made.title().to_string(), "Savrion");
            assert!(made.body().to_string().contains("menu bar"));
            assert_eq!(made.sound().is_some(), loud);
        }
    }
}
