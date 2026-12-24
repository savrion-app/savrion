//! Drives agents: starts them, translates what they say, and holds every step until it's answered.
//! It decides nothing. No answer means no. See docs/PARTS.md.

mod accounts;
mod acp;
mod alive;
pub mod before;
mod chat;
mod claude;
mod codex;
mod codex_exec;
pub use codex_exec::has_cloud;
mod fake;
mod form;
mod in_terminal;
mod installed;
mod job;
mod kept;
mod key;
pub mod leftovers;
mod makes;
mod page;
mod picture;
mod plugs;
mod plugsign;
pub mod pty;
#[cfg(all(test, windows))]
mod real_tests;
pub mod run;
mod signin;
mod step;
mod subagent_model;
pub mod there;
mod through;
mod too_long;
pub mod update;

use protocol::*;
use std::collections::HashSet;
use std::collections::hash_map::RandomState;
use std::hash::BuildHasher;
use std::path::PathBuf;
use std::sync::{Arc, LazyLock, Mutex, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};

/// What the agent hears when it wants more than an answer.
pub(crate) const ASIDE: &str =
    "This is only a question on the side, so nothing is started for it. Answer it yourself.";

#[derive(Debug, Clone, PartialEq)]
pub struct Start {
    pub cwd: PathBuf,
    /// The user's own folder where local Git programs are allowed.
    pub real: bool,
    pub setting: Setting,
    pub model: Option<String>,
    pub effort: Option<Effort>,
    /// The agent's own number of a chat that goes on.
    pub resume: Option<String>,
    /// With `resume`: goes on in a new chat that begins with all of that one, and leaves that one as it is. For a chat that
    /// another program made: two programs that write in one chat lose messages.
    pub fork: bool,
    /// With `fork`: the new chat only has what was there until and with this place, a number from `Out::Point`. The agent
    /// doesn't know what came after it. When it can't find that place, it ends with `ProblemKind::ChatLost`.
    pub at: Option<String>,
    /// A temporary copy for a question on the side: the agent's program doesn't keep this chat, and it isn't in its lists.
    /// Only Claude and Codex have that.
    pub aside: bool,
    /// With `resume`: what the agent said in the last turn, as the engine saved it. An agent saves what it says a
    /// moment after it said it, so a forced end can come in between. What its own chat lacks is told to it again.
    pub said: Vec<String>,
    pub env: Vec<(String, String)>,
    /// What it starts without, and what it gets besides its own.
    pub plugs: Plugs,
    /// Also tell what it costs, while it works. Only for an account that pays per use, and only Claude can.
    pub money: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum In {
    Send {
        id: Id,
        text: String,
        files: Vec<PathBuf>,
        when: When,
    },
    /// Taken back before the agent read it. Answered with `Out::Dropped` if that worked.
    Drop {
        id: Id,
    },
    Allow {
        ask: Id,
    },
    Deny {
        ask: Id,
        why: String,
    },
    /// For choices and plans.
    Answer {
        ask: Id,
        given: Vec<Given>,
    },
    Set {
        setting: Option<Setting>,
        model: Option<String>,
        effort: Option<Effort>,
    },
    /// Ends the turn and every program it started. What went on from an earlier turn still goes on. Messages that weren't read yet come back as `Out::Dropped`.
    Stop,
    /// Ends one subagent and those it started. The agent itself goes on.
    StopHelper {
        helper: Id,
    },
    /// The user stops this one of `Out::Kept`. The caller ends it, a moment later: an agent that still knows it has to hear
    /// first that this was meant.
    Ends {
        program: Arc<Kept>,
    },
    /// The answer to `Out::Page`.
    Page {
        id: Id,
        said: Box<PageSaid>,
    },
    /// The answer to `Out::Make`.
    Made {
        id: Id,
        said: Box<MadeSaid>,
    },
    Close,
}

/// Where the file of a step really is, judged for exactly the path the agent will use and after following links.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Place {
    /// In the task's own copy.
    Inside,
    /// In a `.git` in the copy. A program can be hidden there that runs the next time anyone uses Git.
    Git,
    Outside,
    /// We can't tell, or it isn't about a file.
    Unknown,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Out {
    /// Save this number. It's needed to go on after a crash.
    Session {
        id: String,
    },
    Body {
        helper: Option<Id>,
        body: Body,
    },
    /// Pictures of a step, just before its `Body::StepDone`, or in the answer. They have to be looked at and saved, and then
    /// they are `Body::Pictures`.
    Pictures {
        helper: Option<Id>,
        step: Option<Id>,
        all: Vec<Picture>,
    },
    Delta {
        id: Id,
        kind: DeltaKind,
        add: String,
    },
    /// The agent waits before a step. EVERY step that isn't purely internal arrives here, also harmless ones.
    Step {
        ask: Id,
        helper: Option<Id>,
        step: Step,
        place: Place,
        /// The other files of the same edit. One answer counts for all of them, so judge and show each.
        also: Vec<(Step, Place)>,
    },
    /// A choice or a plan.
    Ask {
        ask: Id,
        helper: Option<Id>,
        question: Question,
    },
    /// A message reached the agent.
    Read {
        id: Id,
    },
    /// Where the agent is in its own chat now, by its own number: see `Start::at`. It comes just before a message is read and
    /// after its turn. `whole`: all it said is in there. Otherwise its turn goes on, and the place is before that. An agent
    /// that can't go back never sends it.
    Point {
        at: String,
        whole: bool,
    },
    Dropped {
        id: Id,
    },
    /// What this turn used until now: tokens that were read new or written, and US dollars when `Start::money`. It isn't
    /// saved: `Body::Usage` at the end of the turn has all of it, exactly.
    Used {
        tokens: u64,
        cost: Option<f64>,
    },
    /// What it knows in this folder, each with a name and a few words about it. All of them, every time.
    Skills {
        skills: Vec<Skill>,
    },
    /// Whether its tool servers work, as far as it says now.
    Servers {
        servers: Vec<(String, PlugState)>,
    },
    /// Do this with the page in the browser tab of the task, and answer with `In::Page`. Its step was allowed and runs.
    /// `file`: where the picture of the page has to be, and nowhere else.
    Page {
        id: Id,
        file: Option<String>,
        what: PageDo,
    },
    /// What the user could say next, as the agent itself guessed it after its turn. Savrion never asks for one: an agent
    /// makes it with a request of its own, and that counts for the plan.
    Suggests {
        text: String,
    },
    /// Make this with a connection of the user, and answer with `In::Made`. Its step was allowed and runs. It can take minutes.
    Make {
        id: Id,
        step: Id,
        what: Make,
    },
    /// Programs that go on after this turn. It comes just before the end of the turn. Dropping one ends it.
    Kept {
        programs: Vec<Arc<Kept>>,
    },
    /// The process is gone. Nothing comes after this.
    Gone {
        problem: Option<Problem>,
    },
}

#[derive(Debug)]
pub struct Session {
    pub tx: UnboundedSender<In>,
    pub rx: UnboundedReceiver<Out>,
}

/// Must be called inside a Tokio runtime. Dropping the `Session` ends the agent and all its programs, except those of
/// `Out::Kept`.
pub async fn start(kind: AgentKind, how: Start) -> Result<Session, Problem> {
    start_with_subagent_model(kind, how, None).await
}

pub use subagent_model::{start_with_subagent_model, subagent_models};

/// Where a path really is, written exactly as it will be used, from `top` or as a whole path. Follows links without
/// opening them and never touches anything outside `top`. Unknown for anything odd, also for an empty path.
pub fn place(top: &std::path::Path, file: &str) -> Place {
    if file.trim().is_empty() {
        return Place::Unknown;
    }
    step::find(top, top, file).kind()
}

pub use accounts::{account_env, sign_out};
pub use acp::{
    Own, asks_first, bridge, check as check_acp, did_unasked, from_line, known, name, on_unasked,
    probe as probe_acp, saw_unasked, unasked, use_own,
};
pub use in_terminal::{
    InTerminal, Ours, TELLS, Told, has_terminal, in_terminal, tell, told as told_there,
};
#[cfg(not(windows))]
pub use job::end_all;
pub use job::{command, git_guard, is_ours, running};
pub use kept::{Kept, PATIENCE, Paused, Run, Serves, addresses, cannot, listens, start_again};
pub use key::use_key;
pub use makes::{MadeSaid, Make, Makes};
pub use picture::Picture;
pub use plugs::{Plugs, Runs, Server, line, off, own_says, run_own, try_servers};
pub use plugsign::{SignEnd, plug_sign_in, plug_sign_out};
pub use signin::{Waits, sign_in};
pub use step::{POWERSHELL, is_device};
pub use through::{PREFIX, Through, can_go_through};
pub use too_long::or_too_long;

/// Until it's known where a terminal of the user finds programs, but not for long: see `computer::settle`. Before an agent is
/// looked for or started. Windows knows it at once.
pub async fn ready() {
    #[cfg(unix)]
    let _ = tokio::task::spawn_blocking(|| {
        computer::refresh();
        computer::settle();
    })
    .await;
}

/// Which agents there are. Never starts a conversation. Without the fake one: that isn't installed, only replayed.
pub async fn check() -> Vec<AgentInfo> {
    ready().await;
    let (claude, codex) = tokio::join!(claude::check(&[]), codex::check(&[]));
    vec![claude, codex]
}

/// One of the two with another account: see `account_env`.
pub async fn check_one(kind: AgentKind, env: &[(String, String)]) -> AgentInfo {
    ready().await;
    if kind == AgentKind::Codex {
        codex::check(env).await
    } else {
        claude::check(env).await
    }
}

pub use codex::check_at as check_codex_at;
/// The saved resets of a Codex plan.
pub use codex::resets;
/// Where Codex is on this computer.
pub fn codex_program() -> Option<PathBuf> {
    installed::find(AgentKind::Codex)
}

/// The oldest versions Savrion was tried with, and how the user updates: the program's own way, from its documentation.
/// Change these together with the version the tests with the real programs run against.
const OLDEST: [(AgentKind, [u32; 3], &str); 3] = [
    (AgentKind::Claude, [2, 1, 206], "claude update"),
    (AgentKind::Codex, [0, 144, 0], "codex update"),
    (AgentKind::OpenCode, [1, 19, 6], "opencode upgrade"),
];

/// How to update a version that is older than what Savrion was tried with. An odd version says nothing.
fn old(kind: AgentKind, version: &str) -> Option<String> {
    let (_, oldest, update) = OLDEST.iter().find(|(k, ..)| *k == kind)?;
    let plain = version.split(['-', '+']).next().unwrap_or_default();
    let mut parts = plain.split('.').map(|p| p.parse::<u32>().ok());
    let mut part = || parts.next().flatten();
    let found = [part()?, part()?, part().unwrap_or(0)];
    (found < *oldest).then(|| update.to_string())
}

/// Text an agent wrote, inside a message to an agent. It goes in a fence longer than any run of backticks in it, so
/// nothing in it can end the fence and look like our words or a heading of ours. Tags like `<system-reminder>` are
/// broken up, because some agents treat those as words of their own program.
pub fn fenced(text: &str) -> String {
    let longest = text.split(|c| c != '`').map(str::len).max().unwrap_or(0);
    let fence = "`".repeat(longest.max(2) + 1);
    format!("{fence}text\n{}\n{fence}", untagged(text.trim_end()))
}

/// What an agent hears at the start in Full access, where the user expects to come back to finished work. One line and
/// without quotes, because it's an argument of a program too.
pub(crate) const ALONE: &str = "The user gave you full access and can be away for hours, so nothing should wait for an \
    answer. Decide yourself where you can, take what is easiest to change later, and name such choices at the end of your \
    answer. What only the user can do, such as signing in, giving a password or paying, you never make up: work around it, \
    and name it at the end under the heading Left for you. ";
/// How the engine asks an agent to look at the changes of a task. The test agent knows it by this.
pub const REVIEW: &str = "Look at these changes as a careful reviewer.";
/// The same for the text of a commit.
pub const COMMIT: &str = "Write a commit message for these changes.";
/// What an agent hears about charts and small visuals in its answer (ui/src/drawnkind.ts). One line and without quotes too.
pub(crate) const DRAWS: &str = "Savrion, the app that shows your answers, draws a fenced block with the language chart \
    from JSON with type (line, bar, area or share), title, unit, labels and series (a list of name and values), and one \
    with the language visual from self-contained HTML or SVG without scripts or links. Use either only where it says \
    more than words.";
/// What an agent hears when the user said no and nothing more.
pub const DECLINED: &str = "The user declined this step.";
/// The answer "Don't answer" to a question of a tool's own server. Only such a question has it.
pub const TO_NOBODY: &str = "decline";

/// What the user typed, for when more comes after it in the same text: our words come first then. What goes along in a part
/// of its own doesn't need this.
pub fn with_more(typed: String) -> String {
    let unseen = |c: char| {
        c.is_whitespace()
            || c.is_control()
            || matches!(c as u32, 0xAD | 0x34F | 0x61C | 0x115F..=0x1160 | 0x17B4..=0x17B5 | 0x180B..=0x180F | 0x200B..=0x200F
                | 0x202A..=0x202E | 0x2060..=0x206F | 0x2800 | 0x3164 | 0xFE00..=0xFE0F | 0xFEFF | 0xFFA0 | 0xFFF9..=0xFFFB
                | 0xE0000..=0xE0FFF)
    };
    match typed.trim_start_matches(unseen).starts_with(['/', '!']) {
        true => format!("The user asks: {typed}"),
        false => typed,
    }
}

/// A short piece an agent wrote, such as a title or a step, on one line of its own: it can't start a line of ours.
pub fn one_line(text: &str) -> String {
    let flat: String = text
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '\u{2028}' | '\u{2029}' | '\u{85}') {
                ' '
            } else {
                c
            }
        })
        .collect();
    untagged(&flat.split_whitespace().collect::<Vec<_>>().join(" "))
}

/// `<tag` becomes `< tag`, so it reads the same but is no tag anymore.
fn untagged(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        out.push(c);
        if c == '<'
            && chars
                .peek()
                .is_some_and(|n| n.is_alphabetic() || matches!(n, '/' | '!' | '?'))
        {
            out.push(' ');
        }
    }
    out
}

/// Every message of the user that this agent has in its own file of a chat, read from the disk. `env` says whose folder it is,
/// see `account_env`. None: this agent has no such file that we know of, or it isn't there.
pub fn told(kind: AgentKind, env: &[(String, String)], session: &str) -> Option<Vec<String>> {
    match kind {
        AgentKind::Claude => claude::told(env, session),
        AgentKind::Codex => {
            let own = env
                .iter()
                .find(|(k, _)| k == "CODEX_HOME")
                .map(|(_, v)| PathBuf::from(v));
            let set = || {
                std::env::var_os("CODEX_HOME")
                    .filter(|v| !v.is_empty())
                    .map(PathBuf::from)
            };
            let folder = own
                .or_else(set)
                .unwrap_or_else(|| claude::home().join(".codex"));
            old::told_codex(&folder, session)
        }
        AgentKind::Fake => fake::told(session),
        _ => None,
    }
}

/// Told with the next message to an agent that was ended before it saved what it said. Nothing if it lacks nothing.
fn unsaved_note(said: &[String], known: impl Fn(&str) -> bool) -> Option<String> {
    let lost: Vec<&str> = said
        .iter()
        .map(|s| s.as_str())
        .filter(|s| !known(s))
        .collect();
    (!lost.is_empty()).then(|| {
        format!(
            "You were ended by force before you saved your last words in this chat, so your history lacks them. \
             The user saw them. This is what you said, each part in its own block:\n\n{}",
            lost.iter().map(|s| fenced(s)).collect::<Vec<_>>().join("\n\n")
        )
    })
}

/// Whether this wasn't said yet in this chat. An agent says its warnings again each time it starts, so after each pause.
fn first_time(chat: &str, text: &str) -> bool {
    static SAID: LazyLock<Mutex<HashSet<(String, String)>>> = LazyLock::new(Default::default);
    let mut said = SAID.lock().unwrap_or_else(PoisonError::into_inner);
    said.insert((chat.into(), text.into()))
}

fn problem(kind: ProblemKind, text: &str, detail: Option<String>) -> Problem {
    Problem {
        kind,
        text: text.into(),
        detail,
    }
}

fn random() -> u64 {
    RandomState::new().hash_one(0)
}

fn since_1970() -> Duration {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
}

/// A ULID: 48 bits of time and 80 random ones, so that ids sort by time.
fn new_id() -> Id {
    let n = since_1970().as_millis() << 80 | (random() as u128) << 16 | (random() & 0xffff) as u128;
    (0..26)
        .rev()
        .map(|i| b"0123456789ABCDEFGHJKMNPQRSTVWXYZ"[(n >> (5 * i)) as usize & 31] as char)
        .collect()
}

fn now() -> Time {
    time_text(since_1970().as_millis() as u64)
}

/// Providers report reset times in seconds. Ignore timestamps beyond year 9999
/// before converting to milliseconds, including values that would overflow.
fn limit_reset(seconds: u64) -> Option<Time> {
    (seconds <= 253_402_300_799).then(|| time_text(seconds * 1000))
}

/// RFC 3339 from milliseconds since 1970.
fn time_text(ms: u64) -> Time {
    // Days to a date: https://howardhinnant.github.io/date_algorithms.html#civil_from_days
    let (s, z) = (ms / 1000, ms / 86_400_000 + 719_468);
    let doe = z % 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (d, m) = (
        doy - (153 * mp + 2) / 5 + 1,
        if mp < 10 { mp + 3 } else { mp - 9 },
    );
    let y = yoe + z / 146_097 * 400 + (m <= 2) as u64;
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}.{:03}Z",
        s / 3600 % 24,
        s / 60 % 60,
        s % 60,
        ms % 1000
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_agents_hear_about_drawings_is_one_argument() {
        // It goes to Claude as an argument of a program, where a quote or a new line can break it in two.
        assert!(!DRAWS.contains(['"', '\'', '\n', '`', '%', '^', '&', '|', '<', '>']));
        assert_eq!(DRAWS.matches(". ").count() + 1, 2, "two sentences at most");
        assert!(
            [
                "chart",
                "visual",
                "line, bar, area or share",
                "labels",
                "series"
            ]
            .iter()
            .all(|w| DRAWS.contains(w))
        );
    }

    #[test]
    fn only_a_version_older_than_we_tried_is_old() {
        use AgentKind::{Claude, Codex};
        for (kind, version, update) in [
            (Claude, "2.1.205", Some("claude update")),
            (Claude, "1.9.999", Some("claude update")),
            (Claude, "2.1.206", None),
            (Claude, "2.1.347", None),
            (Claude, "2.2", None),
            (Claude, "odd", None),
            (Codex, "0.143.9", Some("codex update")),
            (Codex, "0.144.0-alpha.1", None),
            (Codex, "0.177.4", None),
            (AgentKind::Fake, "0.0.1", None),
        ] {
            assert_eq!(old(kind, version).as_deref(), update, "{version}");
        }
    }

    #[test]
    fn a_message_with_more_never_begins_as_a_command() {
        for typed in [
            "/a",
            "!a",
            " \t\r\n/a",
            "\u{feff}!a",
            "\u{200b}\u{a0}\u{e0020}/a",
            "\0/",
        ] {
            assert_eq!(with_more(typed.into()), format!("The user asks: {typed}"));
        }
        for typed in ["", " ", "a /b", "#1", "@a", "$a", "> /a", "\u{feff}"] {
            assert_eq!(with_more(typed.into()), typed);
        }
    }

    #[test]
    fn ids_sort_by_time_and_times_are_right() {
        let a = new_id();
        std::thread::sleep(Duration::from_millis(3));
        let b = new_id();
        assert!(a < b && a.len() == 26, "{a} {b}");
        assert_eq!(time_text(0), "1970-01-01T00:00:00.000Z");
        assert_eq!(time_text(951_782_400_000), "2000-02-29T00:00:00.000Z");
        assert_eq!(time_text(1_797_254_348_120), "2026-12-14T13:19:08.120Z");
    }
}
