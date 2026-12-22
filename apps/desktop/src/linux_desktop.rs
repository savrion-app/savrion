//! What Savrion asks of a Linux desktop itself: whether it is Wayland, the number on its icon, and a message before there is a
//! window.

use gtk::prelude::*;
use std::collections::HashMap;
use std::sync::OnceLock;
use std::sync::mpsc::{Sender, channel};
use std::time::Duration;
use zbus::blocking::{Connection, connection};
use zbus::zvariant::Value;

/// Under Wayland a program can't know or choose where its window or the mouse is, nor stay above others. Only on the main thread.
pub fn wayland() -> bool {
    gtk::gdk::Display::default().is_some_and(|d| d.type_().name() == "GdkWaylandDisplay")
}

/// Says why Savrion can't start, where nothing of it runs yet. False: there is no screen.
pub fn message(text: &str) -> bool {
    if gtk::init().is_err() {
        return false;
    }
    let dialog = gtk::MessageDialog::new(
        None::<&gtk::Window>,
        gtk::DialogFlags::empty(),
        gtk::MessageType::Error,
        gtk::ButtonsType::Close,
        "Savrion can’t start",
    );
    dialog.set_secondary_text(Some(text));
    dialog.set_title("Savrion");
    dialog.run();
    true
}

/// The entry in the menu that the desktop knows Savrion by (packaging/linux/bundle.sh).
const ENTRY: &str = "application://dev.savrion.desktop";
/// What docks listen to for a number on an icon. Unity made it up; Ubuntu's dock, Dash to Dock and KDE read it.
const LAUNCHER: &str = "com.canonical.Unity.LauncherEntry";

/// How many tasks wait, on the icon in the dock. On a thread of its own, because a session bus can be slow.
pub fn count(n: usize) {
    static TO: OnceLock<Option<Sender<usize>>> = OnceLock::new();
    // Nothing to take away before there was a number.
    if n == 0 && TO.get().is_none() {
        return;
    }
    let to = TO.get_or_init(|| {
        let (to, counts) = channel::<usize>();
        std::thread::Builder::new()
            .name("dock number".into())
            .spawn(move || {
                let mut bus = None;
                for n in counts {
                    if bus.is_none() {
                        bus = connection::Builder::session()
                            .ok()
                            .and_then(|b| b.method_timeout(Duration::from_secs(2)).build().ok());
                    }
                    if bus.as_ref().is_some_and(|b| !say(b, n)) {
                        bus = None;
                    }
                }
            })
            .ok()
            .map(|_| to)
    });
    if let Some(to) = to {
        let _ = to.send(n);
    }
}

fn say(bus: &Connection, n: usize) -> bool {
    let says: HashMap<&str, Value> = HashMap::from([
        ("count", Value::from(n as i64)),
        ("count-visible", Value::from(n > 0)),
    ]);
    bus.emit_signal(
        None::<&str>,
        "/dev/savrion/desktop",
        LAUNCHER,
        "Update",
        &(ENTRY, says),
    )
    .is_ok()
}

/// A session bus of its own for a test, that ends with it. Never the one of the user.
#[cfg(test)]
pub mod bus {
    use std::io::{BufRead, BufReader};
    use std::process::{Child, Stdio};
    use zbus::blocking::{Connection, connection};

    pub struct Bus(Child, String);

    impl Bus {
        /// None: this computer has no `dbus-daemon`. The machines of GitHub have it, so there it's a fault.
        pub fn new() -> Option<Bus> {
            let started = crate::hidden::command("dbus-daemon")
                .args(["--session", "--nofork", "--print-address"])
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn();
            let Ok(mut child) = started else {
                assert!(
                    std::env::var_os("GITHUB_ACTIONS").is_none(),
                    "dbus-daemon is missing"
                );
                return None;
            };
            let mut at = String::new();
            let out = child.stdout.take().unwrap();
            BufReader::new(out).read_line(&mut at).unwrap();
            Some(Bus(child, at.trim().to_owned()))
        }
        pub fn builder(&self) -> connection::Builder<'_> {
            connection::Builder::address(self.1.as_str()).unwrap()
        }
        pub fn connect(&self) -> Connection {
            self.builder().build().unwrap()
        }
    }

    impl Drop for Bus {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zbus::blocking::MessageIterator;
    use zbus::zvariant::OwnedValue;

    #[test]
    fn the_dock_hears_how_many_wait() {
        let Some(bus) = bus::Bus::new() else { return };
        let dock = bus.connect();
        let rule = zbus::MatchRule::builder()
            .msg_type(zbus::message::Type::Signal)
            .interface(LAUNCHER)
            .unwrap()
            .build();
        let mut heard = MessageIterator::for_match_rule(rule, &dock, None).unwrap();
        let savrion = bus.connect();
        for (n, seen) in [(3, true), (0, false)] {
            assert!(say(&savrion, n));
            let m = heard.next().unwrap().unwrap();
            let (who, what): (String, HashMap<String, OwnedValue>) =
                m.body().deserialize().unwrap();
            assert_eq!(who, ENTRY);
            assert_eq!(i64::try_from(&what["count"]).unwrap(), n as i64);
            assert_eq!(bool::try_from(&what["count-visible"]).unwrap(), seen);
        }
    }
}
