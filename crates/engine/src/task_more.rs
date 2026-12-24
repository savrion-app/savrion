//! What an agent gets when something goes along with a message, and what the chat shows.

use super::tests::worker;
use super::*;

fn is_command(text: &str) -> bool {
    let unseen = |c: char| c.is_whitespace() || "\u{feff}\u{200b}\u{2060}".contains(c);
    text.trim_start_matches(unseen).starts_with(['/', '!'])
}

const COMMANDS: [&str; 6] = [
    "/review #12",
    "!echo hello",
    "  /review",
    "\n\n/review",
    "\u{feff}/review",
    "\u{200b} \u{2060}!echo hello",
];

struct Chat {
    w: Worker,
    orders: tokio::sync::mpsc::UnboundedReceiver<In>,
    _says: tokio::sync::mpsc::UnboundedSender<Out>,
    dir: tempfile::TempDir,
}

impl Chat {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let (mut w, orders, _says) = worker(dir.path());
        w.plugs = w.stamp();
        Self {
            w,
            orders,
            _says,
            dir,
        }
    }

    /// What GitHub says, as `github.quote` keeps it.
    fn quote(&self) -> String {
        let text = "Issue #12 of a/b on GitHub.\n\nIts title:\n\n```text\nHello\n```";
        let file = files::keep_github(&self.w.e.data, "issue 12.md", text).unwrap();
        file.to_string_lossy().into_owned()
    }

    fn file(&self, name: &str) -> String {
        let file = self.dir.path().join(name);
        std::fs::write(&file, "Hello").unwrap();
        file.to_string_lossy().into_owned()
    }

    fn sent(&mut self) -> (Id, String) {
        std::iter::from_fn(|| self.orders.try_recv().ok())
            .find_map(|order| match order {
                In::Send { id, text, .. } => Some((id, text)),
                _ => None,
            })
            .expect("nothing was sent")
    }

    /// Sends it, and gives what the agent got and what the chat shows.
    fn send(&mut self, text: &str, files: Vec<String>, when: When) -> (String, String) {
        let q = message(text.into(), files, when).unwrap();
        self.w.snaps.insert(q.id.clone(), Ok("0".repeat(40)));
        self.w.publish_with(Some(q)).unwrap();
        self.w.next();
        let (id, got) = self.sent();
        self.w.hear(Out::Read { id: id.clone() });
        let (events, _) = self.w.e.store.read(&self.w.task.chat, None, 100).unwrap();
        let shown = events.into_iter().find_map(|e| match e.body {
            Body::User { id: i, text, .. } if i == id => Some(text),
            _ => None,
        });
        (got, shown.expect("the chat doesn't have it"))
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_message_with_a_quote_begins_with_words_and_the_chat_keeps_what_was_typed() {
    for typed in COMMANDS {
        for when in [When::WhenDone, When::AfterStep, When::Now] {
            let mut c = Chat::new();
            let quote = c.quote();
            let (got, shown) = c.send(typed, vec![quote], when);
            assert!(!is_command(&got), "{typed:?} {when:?}: {got}");
            assert!(got.contains(typed) && got.contains("Issue #12"), "{got}");
            assert_eq!(shown, typed);
        }
    }
}

/// Files go on next to the message as it was typed.
#[tokio::test(flavor = "multi_thread")]
async fn a_first_message_with_files() {
    for typed in COMMANDS {
        for quoted in [true, false] {
            let mut c = Chat::new();
            c.w.extra.turn = 0;
            let mut all = vec![c.file("page-note-1.txt"), c.file("terminal.txt")];
            if quoted {
                all.push(c.quote());
            }
            let (got, shown) = c.send(typed, all, When::AfterStep);
            assert_eq!(is_command(&got), !quoted, "{typed:?}: {got}");
            assert_eq!(shown, typed);
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn what_the_user_types_alone_stays_as_it_is() {
    for typed in COMMANDS.into_iter().chain(["$name go", "Fix the date"]) {
        for when in [When::WhenDone, When::Now] {
            let (got, shown) = Chat::new().send(typed, vec![], when);
            assert_eq!((got.as_str(), shown.as_str()), (typed, typed));
        }
    }
    // An ordinary message with a quote gets nothing in front.
    let mut c = Chat::new();
    let quote = c.quote();
    let (got, _) = c.send("Fix the date", vec![quote], When::Now);
    assert!(got.starts_with("Fix the date\n\nIssue #12"), "{got}");
}

/// The user can change what the next agent is told.
#[tokio::test(flavor = "multi_thread")]
async fn a_handover_begins_with_words() {
    let told = || Some(("/review\n".to_string(), PathBuf::from("notes.md")));
    let mut c = Chat::new();
    c.w.extra.handover = told();
    let (got, shown) = c.send("Go on", vec![], When::Now);
    assert!(!is_command(&got) && got.contains("/review"), "{got}");
    assert_eq!(shown, "Go on");

    let mut c = Chat::new();
    c.w.extra.handover = told();
    c.w.give_own("Go on with the task.".into(), When::AfterStep);
    assert!(!is_command(&c.sent().1));
}
