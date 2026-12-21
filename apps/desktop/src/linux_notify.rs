//! Notifications on Linux through the freedesktop notification service (`org.freedesktop.Notifications` on the session
//! bus), with the same buttons as on Windows. A click on the notification opens its task, Allow and Decline answer the
//! question. Text and buttons come from news.rs ([`Card`]); the click goes to `act` in shell.rs, as on Windows.
//!
//! Everything here happens on a thread of its own ([`Notifications`]): a notification service that hangs must not hold up
//! what the engine says to the window. When there is no session bus or no notification service, the caller's plain way
//! (`notify-send`) shows the words. Where the service can't show buttons, the card says to open Savrion.
//!
//! **What a click may do.** A button carries the whole answer as its name, `allow|task|question`, and only counts when
//! the card that is shown under that number now has exactly that button ([`Cards`]). So a click on a question that was
//! just replaced by the next one does nothing. The engine then checks the question again and takes one answer.

use crate::news::{CLICK, Card, Cards};
use std::collections::HashMap;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;
use zbus::blocking::{Connection, MessageIterator, connection, fdo::DBusProxy};
use zbus::message::Type;
use zbus::names::{BusName, UniqueName};
use zbus::zvariant::Value;

const NAME: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";
/// The name of the .desktop file, without `.desktop`: the service shows its icon and name, and can bring Savrion forward.
const DESKTOP: &str = "dev.savrion.desktop";
/// A service that doesn't answer in this time counts as not there.
const PATIENCE: Duration = Duration::from_secs(5);

pub type OnClick = Arc<dyn Fn(String) + Send + Sync>;

enum Work {
    Show(Box<Card>),
    Close(String),
    CloseAll(Sender<()>),
}

/// Shows and takes back, one after the other, without holding anybody up.
pub struct Notifications(Sender<Work>);

impl Notifications {
    /// `plain`: shows a card where there is no service.
    pub fn start(on_click: OnClick, plain: fn(Card)) -> Notifications {
        let (to, work) = channel();
        // Without the thread nothing takes the work, and nothing is shown.
        let _ = std::thread::Builder::new()
            .name("notifications".into())
            .spawn(move || run(work, on_click, plain));
        Notifications(to)
    }

    pub fn show(&self, card: Card) {
        let _ = self.0.send(Work::Show(Box::new(card)));
    }

    /// Takes back what was said about this tag, when it was answered in the window or is out of date.
    pub fn close(&self, tag: String) {
        let _ = self.0.send(Work::Close(tag));
    }

    /// Everything, when Savrion ends: nothing may stay that can't be answered anymore. Waits for it a moment.
    pub fn close_all(&self) {
        let (done, wait) = channel();
        if self.0.send(Work::CloseAll(done)).is_ok() {
            let _ = wait.recv_timeout(Duration::from_secs(1));
        }
    }
}

fn run(work: Receiver<Work>, on_click: OnClick, plain: fn(Card)) {
    let mut bus: Option<Arc<Bus>> = None;
    for work in work {
        match work {
            Work::Show(card) => {
                // Also when it wasn't there the last time: the desktop may have been starting still.
                if bus.is_none() {
                    bus = Bus::start(on_click.clone());
                }
                if !bus.as_ref().is_some_and(|b| b.show(&card)) {
                    plain(*card);
                }
            }
            Work::Close(tag) => {
                if let Some(b) = &bus {
                    b.close(&tag);
                }
            }
            Work::CloseAll(done) => {
                if let Some(b) = &bus {
                    // First out of the lock: closing takes it too.
                    let tags = b.shown().cards.tags();
                    for tag in tags {
                        b.close(&tag);
                    }
                }
                let _ = done.send(());
            }
        }
    }
}

struct Bus {
    conn: Connection,
    /// The service shows buttons.
    actions: bool,
    /// The service reads the body as a little markup, so `<` and `&` must be escaped.
    markup: bool,
    shown: Mutex<Shown>,
}

#[derive(Default)]
struct Shown {
    /// By the number that the service gave.
    cards: Cards<u32>,
    /// The unique bus name of the service that gave them: only it may say that something was clicked.
    owner: Option<String>,
}

impl Bus {
    /// None: no session bus or no notification service now.
    fn start(on_click: OnClick) -> Option<Arc<Bus>> {
        let conn = connection::Builder::session()
            .ok()?
            .method_timeout(PATIENCE)
            .build()
            .ok()?;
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
            .name("notification clicks".into())
            .spawn(move || listen.listen(signals, on_click))
            .ok()?;
        Some(bus)
    }

    fn shown(&self) -> std::sync::MutexGuard<'_, Shown> {
        self.shown.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The service that runs now. One that started again counts from 1 again, so what the one before it showed is
    /// forgotten: those numbers can be somebody else's notifications by now.
    fn service(&self) -> Option<String> {
        let proxy = DBusProxy::new(&self.conn).ok()?;
        let owner = || {
            let name = BusName::try_from(NAME).ok()?;
            proxy.get_name_owner(name).ok().map(|o| o.to_string())
        };
        let now = owner().or_else(|| {
            // Asking it something starts it, where the desktop starts it on demand.
            self.conn
                .call_method(Some(NAME), PATH, Some(NAME), "GetCapabilities", &())
                .ok()?;
            owner()
        });
        let mut shown = self.shown();
        if shown.owner != now {
            shown.cards = Cards::default();
            shown.owner.clone_from(&now);
        }
        now
    }

    /// Shows the card. False: the service didn't take it, so the caller can fall back.
    fn show(&self, card: &Card) -> bool {
        // To this very service, and not to one that takes its place in between.
        let Some(service) = self.service() else {
            return false;
        };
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
            actions.extend([b.args.as_str(), b.label.as_str()]);
        }
        let hints: HashMap<&str, Value> = HashMap::from([("desktop-entry", Value::from(DESKTOP))]);
        let replaces = self.shown().cards.of(&card.tag).unwrap_or(0);
        let reply = self.conn.call_method(
            Some(service.as_str()),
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
        self.shown().cards.put(id, card);
        true
    }

    fn close(&self, tag: &str) {
        let Some(service) = self.service() else {
            return;
        };
        let Some(id) = self.shown().cards.take_back(tag) else {
            return;
        };
        let _ = self.conn.call_method(
            Some(service.as_str()),
            PATH,
            Some(NAME),
            "CloseNotification",
            &(id,),
        );
    }

    fn listen(&self, signals: MessageIterator, on_click: OnClick) {
        for message in signals {
            let Ok(message) = message else { continue };
            let header = message.header();
            // Any program on the session bus can send a signal with this name. Only the service that showed the cards
            // counts.
            let from = header.sender().map(UniqueName::to_string);
            if from.is_none() || from != self.shown().owner {
                continue;
            }
            let Some(member) = header.member().map(|m| m.to_string()) else {
                continue;
            };
            match member.as_str() {
                "ActionInvoked" => {
                    let Ok((id, action)) = message.body().deserialize::<(u32, String)>() else {
                        continue;
                    };
                    let args = self.shown().cards.chosen(&id, &action);
                    if let Some(args) = args {
                        on_click(args);
                    }
                }
                "NotificationClosed" => {
                    if let Ok((id, _why)) = message.body().deserialize::<(u32, u32)>() {
                        self.shown().cards.gone(&id);
                    }
                }
                _ => {}
            }
        }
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
