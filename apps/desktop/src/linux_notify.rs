//! Notifications on Linux through the freedesktop notification service (`org.freedesktop.Notifications` on the session
//! bus), with the same buttons as on Windows. A click on the notification opens its task, Allow and Decline answer the
//! question. Text and buttons come from news.rs ([`Card`]); the click goes to `act` in shell.rs, as on Windows.
//!
//! When there is no session bus or no notification service, [`Bus::start`] gives None and shell.rs falls back to
//! `notify-send`. Where the service can't show buttons, the card says to open Savrion, as the fallback does.

use crate::news::{CLICK, Card};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use zbus::blocking::{Connection, MessageIterator, fdo::DBusProxy};
use zbus::message::Type;
use zbus::names::{BusName, UniqueName};
use zbus::zvariant::Value;

const NAME: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";
/// The name of the .desktop file, without `.desktop`: the service shows its icon and name, and can bring Savrion forward.
const DESKTOP: &str = "dev.savrion.desktop";

pub type OnClick = Arc<dyn Fn(String) + Send + Sync>;

pub struct Bus {
    conn: Connection,
    /// The service shows buttons.
    actions: bool,
    /// The service reads the body as a little markup, so `<` and `&` must be escaped.
    markup: bool,
    shown: Mutex<Shown>,
}

#[derive(Default)]
struct Shown {
    /// The id the service gave each tag, so that a new card replaces the old one.
    ids: HashMap<String, u32>,
    /// What each id offers. A signal for an id or action that isn't here does nothing.
    cards: HashMap<u32, Card>,
    /// The unique bus name of the service: only it may say that something was clicked.
    owner: Option<String>,
}

impl Bus {
    /// None: no session bus or no notification service now.
    pub fn start(on_click: OnClick) -> Option<Arc<Bus>> {
        let conn = Connection::session().ok()?;
        let caps: Vec<String> = conn
            .call_method(Some(NAME), PATH, Some(NAME), "GetCapabilities", &())
            .ok()?
            .body()
            .deserialize()
            .ok()?;
        let has = |c: &str| caps.iter().any(|x| x == c);
        let bus = Arc::new(Bus {
            actions: has("actions"),
            markup: has("body-markup"),
            conn,
            shown: Mutex::default(),
        });
        bus.shown().owner = bus.owner();
        let rule = zbus::MatchRule::builder()
            .msg_type(Type::Signal)
            .interface(NAME)
            .ok()?
            .path(PATH)
            .ok()?
            .build();
        let signals = MessageIterator::for_match_rule(rule, &bus.conn, None).ok()?;
        let listen = bus.clone();
        std::thread::Builder::new()
            .name("notifications".into())
            .spawn(move || listen.listen(signals, on_click))
            .ok()?;
        Some(bus)
    }

    fn shown(&self) -> std::sync::MutexGuard<'_, Shown> {
        self.shown.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn owner(&self) -> Option<String> {
        let proxy = DBusProxy::new(&self.conn).ok()?;
        let name = BusName::try_from(NAME).ok()?;
        proxy.get_name_owner(name).ok().map(|o| o.to_string())
    }

    /// Shows the card. False: the service didn't take it, so the caller can fall back.
    pub fn show(&self, card: &Card) -> bool {
        let card = if self.actions {
            card.clone()
        } else {
            card.clone().without_buttons()
        };
        let body = if self.markup {
            escape(&card.body)
        } else {
            card.body.clone()
        };
        let mut actions = vec![CLICK, "Open"];
        for b in &card.buttons {
            actions.extend([b.key.as_str(), b.label.as_str()]);
        }
        let hints: HashMap<&str, Value> = HashMap::from([("desktop-entry", Value::from(DESKTOP))]);
        let replaces = self.shown().ids.get(&card.tag).copied().unwrap_or(0);
        let reply = self.conn.call_method(
            Some(NAME),
            PATH,
            Some(NAME),
            "Notify",
            &(
                "Savrion",
                replaces,
                DESKTOP,
                card.title.as_str(),
                body.as_str(),
                actions,
                hints,
                -1i32,
            ),
        );
        let Some(id) = reply.ok().and_then(|r| r.body().deserialize::<u32>().ok()) else {
            return false;
        };
        let mut shown = self.shown();
        if let Some(old) = shown.ids.insert(card.tag.clone(), id) {
            shown.cards.remove(&old);
        }
        shown.cards.insert(id, card);
        true
    }

    /// Takes back what was said about this tag, when it was answered in the window or is out of date.
    pub fn close(&self, tag: &str) {
        let id = {
            let mut shown = self.shown();
            let Some(id) = shown.ids.remove(tag) else {
                return;
            };
            shown.cards.remove(&id);
            id
        };
        let _ = self
            .conn
            .call_method(Some(NAME), PATH, Some(NAME), "CloseNotification", &(id,));
    }

    /// Everything, when Savrion ends: nothing may stay that can't be answered anymore.
    pub fn close_all(&self) {
        let tags: Vec<String> = self.shown().ids.keys().cloned().collect();
        for tag in tags {
            self.close(&tag);
        }
    }

    fn listen(&self, signals: MessageIterator, on_click: OnClick) {
        for message in signals {
            let Ok(message) = message else { continue };
            let header = message.header();
            let from = header.sender().map(UniqueName::to_string);
            let Some(member) = header.member().map(|m| m.to_string()) else {
                continue;
            };
            match member.as_str() {
                "ActionInvoked" => {
                    let Ok((id, action)) = message.body().deserialize::<(u32, String)>() else {
                        continue;
                    };
                    if !self.sent_by_service(from.as_deref()) {
                        continue;
                    }
                    let args = self.shown().cards.get(&id).and_then(|c| c.chosen(&action));
                    if let Some(args) = args {
                        on_click(args);
                    }
                }
                "NotificationClosed" => {
                    let Ok((id, _why)) = message.body().deserialize::<(u32, u32)>() else {
                        continue;
                    };
                    if !self.sent_by_service(from.as_deref()) {
                        continue;
                    }
                    let mut shown = self.shown();
                    if shown.cards.remove(&id).is_some() {
                        shown.ids.retain(|_, v| *v != id);
                    }
                }
                _ => {}
            }
        }
    }

    /// Any program on the session bus can send a signal with this name. Only the notification service counts. When the
    /// service started again, its new name is looked up once.
    fn sent_by_service(&self, sender: Option<&str>) -> bool {
        let Some(sender) = sender else { return false };
        if self.shown().owner.as_deref() == Some(sender) {
            return true;
        }
        let now = self.owner();
        let mut shown = self.shown();
        shown.owner = now;
        shown.owner.as_deref() == Some(sender)
    }
}

/// The few characters that the notification markup reads.
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn markup_characters_are_text() {
        assert_eq!(
            super::escape("a <b>&</b> c"),
            "a &lt;b&gt;&amp;&lt;/b&gt; c"
        );
        assert_eq!(super::escape("echo 'x'"), "echo 'x'");
    }
}
