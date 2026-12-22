//! Work that a restart of Savrion cut off goes on by itself, if the user switched that on. Off until then.
//!
//! Two things have to hold. Nothing the user said is given to the agent twice, or lost: only a turn whose message is in the
//! agent's own file of the chat goes on, with "continue where you stopped", and the rest waits as before. That an agent said
//! it has the message isn't enough, because it can end before it saved it. And work that breaks Savrion each time
//! doesn't start over forever: each time is written down on the disk before the agent starts, and work that is cut off
//! again soon after waits for the user.

use crate::engine::{Engine, disk};
use crate::hub::lock;
use protocol::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use store::Extra;

/// Work that went on by itself and lasted this long didn't break right away, so it may once more.
const LASTED: u64 = 10 * 60_000;
/// But not more often than this in one go, however long each lasted.
const TIMES: u32 = 3;

#[derive(Serialize, Deserialize, Clone, Default)]
struct Kept {
    on: bool,
    /// What went on by itself, by task.
    #[serde(default)]
    went: BTreeMap<Id, Went>,
    /// The turn in which the user pressed Stop, by task. It can take a moment before that turn is over.
    #[serde(default)]
    stopped: BTreeMap<Id, u32>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
struct Went {
    chat: Id,
    /// The turn that was cut off. The one that goes on from there is the next.
    turn: u32,
    /// The last message of the user in that chat. Turns also begin by themselves, so only a new one means new work.
    said: Option<Id>,
    times: u32,
}

/// A turn that was cut off.
pub struct Cut<'a> {
    pub turn: u32,
    pub ms: u64,
    pub said: Option<&'a Id>,
}

pub struct Again {
    file: PathBuf,
    kept: Mutex<Kept>,
    /// These go on as soon as the engine is there.
    now: Mutex<HashSet<Id>>,
}

/// What happens to a turn that was cut off.
#[derive(Debug, PartialEq)]
pub enum Then {
    /// As without this setting: the user presses Continue.
    Waits,
    /// It went on by itself before, and was cut off again.
    Enough,
    Goes,
}

impl Went {
    /// None: it went on often enough.
    fn after(before: Option<&Went>, chat: &Id, cut: &Cut) -> Option<Went> {
        let same = before.filter(|w| w.chat == *chat && w.said.as_ref() == cut.said);
        let times = match same {
            None => 0,
            // It may have broken before its own turn began. Then the last one in the chat is still the old one.
            Some(w) if w.times < TIMES && cut.turn > w.turn && cut.ms >= LASTED => w.times,
            Some(_) => return None,
        };
        Some(Went {
            chat: chat.clone(),
            turn: cut.turn,
            said: cut.said.cloned(),
            times: times + 1,
        })
    }
}

impl Again {
    pub fn open(data: &Path) -> Self {
        let file = data.join("again.json");
        Self {
            kept: Mutex::new(computer::load(&file).unwrap_or_default()),
            file,
            now: Mutex::default(),
        }
    }

    pub fn is_on(&self) -> bool {
        lock(&self.kept).on
    }

    pub fn set(&self, on: bool) -> Result<Reply, Problem> {
        let mut kept = lock(&self.kept);
        let new = Kept { on, ..kept.clone() };
        self.save(&new)?;
        *kept = new;
        Ok(Reply::Again { on })
    }

    fn save(&self, kept: &Kept) -> Result<(), Problem> {
        computer::save(&self.file, &serde_json::to_vec(kept).map_err(disk)?).map_err(disk)
    }

    /// The engine ended in the middle of a turn of this task, and its message was read.
    pub fn cut_off(&self, e: &Engine, task: &Task, extra: &Extra, cut: &Cut) -> Then {
        // An automation goes on with its own task: see auto/tick.rs. And what was started on another computer or in the
        // cloud can still be at it there, so the user looks first.
        let elsewhere = task.spot.is_some();
        if !self.is_on() || elsewhere || !settled(task, extra) || e.auto.works_on(&task.id) {
            return Then::Waits;
        }
        if lock(&self.kept).stopped.get(&task.id) == Some(&cut.turn) || !has_it(e, task, extra) {
            return Then::Waits;
        }
        let mut kept = lock(&self.kept);
        let Some(went) = Went::after(kept.went.get(&task.id), &task.chat, cut) else {
            return Then::Enough;
        };
        let mut new = kept.clone();
        new.went.insert(task.id.clone(), went);
        // What isn't written down could start over forever, so then it waits.
        if self.save(&new).is_err() {
            return Then::Waits;
        }
        *kept = new;
        lock(&self.now).insert(task.id.clone());
        Then::Goes
    }

    /// The user pressed Stop in this turn, or before it began. Savrion can end before the agent did.
    pub fn stopped(&self, task: &Id, turn: u32) {
        let mut kept = lock(&self.kept);
        if kept.on && kept.stopped.insert(task.clone(), turn) != Some(turn) {
            let _ = self.save(&kept);
        }
    }

    /// Something new goes to the agent, so an earlier Stop isn't about the turn that comes.
    pub fn begins(&self, task: &Id) {
        let mut kept = lock(&self.kept);
        if kept.stopped.remove(task).is_some() {
            let _ = self.save(&kept);
        }
    }

    /// The tasks that go on now. Only once.
    pub fn take(&self) -> HashSet<Id> {
        std::mem::take(&mut lock(&self.now))
    }

    /// Forgets what isn't there anymore.
    pub fn clean(&self, tasks: &[Id]) {
        let there: HashSet<&Id> = tasks.iter().collect();
        let mut kept = lock(&self.kept);
        let before = kept.went.len() + kept.stopped.len();
        kept.went.retain(|id, _| there.contains(id));
        kept.stopped.retain(|id, _| there.contains(id));
        if kept.went.len() + kept.stopped.len() != before {
            let _ = self.save(&kept);
        }
    }
}

/// The newest message of the user is in the agent's own file of this chat. An agent whose file we can't read says nothing, and
/// then the user decides.
fn has_it(e: &Engine, task: &Task, extra: &Extra) -> bool {
    let account = e.accounts.find(task.agent, &task.account);
    let (Some(session), Ok(account)) = (&extra.session, account) else {
        return false;
    };
    let env = account.map_or(vec![], |a| agents::account_env(a.agent, &a.folder));
    let its = agents::told(e.plays(task.agent), &env, session);
    let (Some(its), Ok((events, _))) = (its, e.store.read(&task.chat, None, u32::MAX)) else {
        return false;
    };
    let said = events.iter().filter_map(|e| match &e.body {
        Body::User { text, .. } => Some(text.as_str()),
        _ => None,
    });
    has_newest(&said.collect::<Vec<_>>(), &its)
}

/// `said`: what is in our chat. `its`: what the agent saved. Something of ours can stand around it there, such as the user's
/// own rules. The same words can have been said before, so the agent needs them as often as they are in our chat.
fn has_newest(said: &[&str], its: &[String]) -> bool {
    let plain = |t: &str| {
        // Codex gets one after a `$`, see `input` in codex.rs.
        let t = t.replace("\r\n", "\n").replace('\u{2060}', "");
        format!("\n{}\n", t.trim())
    };
    let Some(newest) = said.last().map(|t| plain(t)).filter(|t| t.trim() != "") else {
        return false;
    };
    let ours = said.iter().filter(|t| plain(t).contains(&newest)).count();
    its.iter().filter(|t| plain(t).contains(&newest)).count() >= ours
}

/// The agent has its own chat, and nothing about this task waits for the user.
fn settled(task: &Task, extra: &Extra) -> bool {
    extra.session.is_some()
        && !extra.is_old()
        && extra.removing.is_empty()
        && extra.interrupted_chat.is_none()
        && extra.pending_handoff.is_none()
        && extra.going.is_none()
        && task.moving.is_none()
        && task.deleted.is_none()
        && task.put.archived.is_none()
        // What still waits for the internet goes after it, by itself.
        && task.queue.iter().all(|q| q.offline == Some(true))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn work_that_breaks_each_time_doesnt_start_over_forever() {
        let (chat, first, second): (Id, Id, Id) = ("c".into(), "m1".into(), "m2".into());
        let after = |before: Option<&Went>, said, turn, ms| {
            let said = Some(said);
            Went::after(before, &chat, &Cut { turn, ms, said })
        };
        let one = after(None, &first, 4, 5_000).unwrap();
        assert_eq!((one.turn, one.times), (4, 1));
        // It broke again right away, or even before its turn began.
        assert_eq!(after(Some(&one), &first, 5, 5_000), None);
        assert_eq!(after(Some(&one), &first, 4, LASTED), None);
        // Turns that began by themselves in between, such as after a subagent, don't make it new work.
        assert_eq!(after(Some(&one), &first, 9, 5_000), None);
        // It worked for a good while: once more, and once more, and then it's enough.
        let two = after(Some(&one), &first, 5, LASTED).unwrap();
        let three = after(Some(&two), &first, 8, LASTED).unwrap();
        assert_eq!((two.times, three.times), (2, 3));
        assert_eq!(after(Some(&three), &first, 9, 10 * LASTED), None);
        // The user said something since, or it's another chat now: then it's new work.
        assert_eq!(after(Some(&three), &second, 9, 5_000).unwrap().times, 1);
        let (ms, said) = (0, Some(&first));
        let cut = Cut { turn: 9, ms, said };
        let other = Went::after(Some(&three), &"d".into(), &cut);
        assert_eq!(other.unwrap().times, 1);
    }

    #[test]
    fn a_message_counts_only_when_the_agent_saved_it() {
        let has = |said: &[&str], its: &[&str]| {
            let its: Vec<String> = its.iter().map(|t| t.to_string()).collect();
            has_newest(said, &its)
        };
        assert!(has(&["fix it"], &["fix it"]));
        assert!(!has(&["fix it"], &[]));
        assert!(!has(&["fix it", "and the test"], &["fix it"]));
        assert!(has(
            &["fix it", "and the test"],
            &["fix it", "and the test"]
        ));
        // The user's rules in front, what is quoted after it, other line ends, and the sign for Codex.
        let whole = "The user's message:\nfirst $\u{2060}HOME\nthen b\n\nquoted";
        assert!(has(&["first $HOME\r\nthen b "], &[whole]));
        // Only a part of a line isn't it.
        assert!(!has(&["yes"], &["yes, but not now"]));
        // The same words again: the agent has the first ones, and then the last ones too.
        assert!(!has(&["go on", "stop", "go on"], &["go on", "stop"]));
        assert!(has(
            &["go on", "stop", "go on"],
            &["go on", "stop", "go on"]
        ));
        // After a move the new agent has the old words in one message.
        assert!(!has(&["yes", "b", "yes"], &["This was said:\nyes\n\nb"]));
        // Only a picture, or nothing at all.
        assert!(!has(&[" "], &["fix it"]));
        assert!(!has(&[], &["fix it"]));
    }

    #[test]
    fn a_stop_is_forgotten_when_something_new_goes_out() {
        let tmp = tempfile::tempdir().unwrap();
        let again = Again::open(tmp.path());
        again.set(true).unwrap();
        again.stopped(&"t".into(), 3);
        again.stopped(&"other".into(), 1);
        again.begins(&"t".into());
        let kept = lock(&Again::open(tmp.path()).kept).stopped.clone();
        assert_eq!(kept.keys().collect::<Vec<_>>(), ["other"]);
    }

    #[test]
    fn a_stop_is_remembered_while_the_agent_still_ends() {
        let tmp = tempfile::tempdir().unwrap();
        let again = Again::open(tmp.path());
        again.set(true).unwrap();
        again.stopped(&"t".into(), 3);
        let kept = lock(&Again::open(tmp.path()).kept).stopped.clone();
        assert_eq!(kept.get("t"), Some(&3));
    }

    #[test]
    fn it_is_off_until_the_user_wants_it_and_the_choice_stays() {
        let tmp = tempfile::tempdir().unwrap();
        assert!(!Again::open(tmp.path()).is_on());
        Again::open(tmp.path()).set(true).unwrap();
        assert!(Again::open(tmp.path()).is_on());
        std::fs::write(tmp.path().join("again.json"), "broken").unwrap();
        assert!(!Again::open(tmp.path()).is_on());
    }
}
