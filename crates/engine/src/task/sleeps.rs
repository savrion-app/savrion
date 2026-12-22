//! When an agent with nothing to do is closed. Its next message, or the first letter of it, starts it again in the same
//! chat (`ahead.rs`).
//!
//! It's sooner for a chat where that start isn't felt: older than the two that were used last, and one where the agent
//! simply starts again while the user types. An agent that something waits for stays: see `stays`.

use super::*;
use std::sync::Mutex;

/// An agent with nothing to do is closed after this.
const FULL: Duration = Duration::from_secs(300);
/// In an older chat, where it starts again while the user types.
const SOON: Duration = Duration::from_secs(60);
/// There, when little memory is free.
const TIGHT: Duration = Duration::from_secs(15);
/// So many chats, those that were used last, keep it the whole time.
const NEWEST: usize = 2;

/// How long an agent with nothing to do stays.
pub(super) struct Sleeps {
    full: Duration,
    soon: Duration,
    tight: Duration,
    /// Whether little memory is free.
    little: fn() -> bool,
}

impl Sleeps {
    /// Tests don't wait for minutes. `SAVRION_FAKE_SLEEP` is for every agent, `SAVRION_FAKE_SLEEP_SOON` for older chats.
    pub fn new(fake: bool) -> Self {
        let own = |name: &str| {
            let ms = std::env::var(name).ok().filter(|_| fake)?;
            ms.parse().ok().map(Duration::from_millis)
        };
        let full = own("SAVRION_FAKE_SLEEP").unwrap_or(FULL);
        let soon = own("SAVRION_FAKE_SLEEP_SOON").unwrap_or(SOON).min(full);
        Self {
            full,
            soon,
            tight: TIGHT.min(soon),
            little: crate::load::little_is_free,
        }
    }
}

/// The chats whose agent has nothing to do, and since when. Of all tasks together, because each has to know if it's one of
/// the newest.
pub struct Rests {
    all: Mutex<HashMap<Id, Instant>>,
    newest: watch::Sender<Vec<Id>>,
}

impl Default for Rests {
    fn default() -> Self {
        Self {
            all: Mutex::default(),
            newest: watch::Sender::new(vec![]),
        }
    }
}

impl Rests {
    /// Tells when others are the newest.
    pub(super) fn subscribe(&self) -> watch::Receiver<Vec<Id>> {
        self.newest.subscribe()
    }

    fn set(&self, id: &Id, since: Option<Instant>) {
        let mut all = lock(&self.all);
        if let Some(at) = since {
            all.insert(id.clone(), at);
        } else {
            all.remove(id);
        }
        let mut order: Vec<(Instant, &Id)> = all.iter().map(|(id, at)| (*at, id)).collect();
        order.sort_unstable();
        let last = order.iter().rev().take(NEWEST);
        let now: Vec<Id> = last.map(|(_, id)| (*id).clone()).collect();
        self.newest.send_if_modified(|was| {
            let other = *was != now;
            *was = now;
            other
        });
    }

    fn is_new(&self, id: &Id) -> bool {
        self.newest.borrow().contains(id)
    }
}

/// This task in `Rests`. It leaves that with its worker.
pub(super) struct Rest {
    e: Arc<Engine>,
    id: Id,
    since: Option<Instant>,
}

impl Rest {
    pub fn new(e: &Arc<Engine>, id: &Id) -> Self {
        Self {
            e: e.clone(),
            id: id.clone(),
            since: None,
        }
    }

    fn is(&mut self, since: Option<Instant>) {
        if self.since != since {
            self.since = since;
            self.e.rests.set(&self.id, since);
        }
    }
}

impl Drop for Rest {
    fn drop(&mut self) {
        self.is(None);
    }
}

impl Worker {
    /// Its agent is there, and neither works nor has something to read.
    fn has_nothing_to_do(&self) -> bool {
        self.agent.is_some()
            && (!self.turn || self.idle)
            && self.sent.is_empty()
            && !self.subagents_work()
    }

    /// Something waits for this very agent. So it isn't closed at all.
    fn stays(&self) -> bool {
        // A message with a moment of its own only keeps it when that is near: see `sleeps_at`.
        let waits = |q: &Queued| q.until.is_none() && q.schedule.is_none();
        !self.questions.is_empty()
            || self.reopened.is_some()
            || self.nudge.is_some()
            || self.task.queue.iter().any(waits)
            || self.making.goes_on()
    }

    /// Whether its next start isn't felt, and nothing is lost that only this agent has.
    fn may_go_sooner(&self) -> bool {
        // Words that weren't sent yet are in the box, and Send can come without another letter.
        !self.typed
            // A tool of a server can hold something open, such as a page. And an agent can plan its own next turn.
            && !self.used_tools
            // It goes on without the agent, but this one knows how it began.
            && !self.programs.any_runs()
            && !self.e.rests.is_new(&self.task.id)
            && ahead::may(&self.e, &self.task.id)
            && self.simply_goes_on()
    }

    /// Before each wait of the worker: others count from this which chats are the newest.
    pub(super) fn tell_rest(&mut self) {
        let rests = self.has_nothing_to_do() && !self.stays();
        self.resting.is(rests.then_some(self.quiet));
    }

    /// When the agent is closed, if nothing changes before. None: it stays.
    pub(super) fn sleeps_at(&self, now: Instant) -> Option<Instant> {
        if !self.has_nothing_to_do() || self.stays() {
            return None;
        }
        let look = self.quiet + self.sleeps.tight;
        let at = if !self.may_go_sooner() {
            self.quiet + self.sleeps.full
        } else if now < look || (self.sleeps.little)() {
            look
        } else {
            self.quiet + self.sleeps.soon
        };
        let at = at.max(now);
        // Something goes by itself soon after. Then it would only start again for that.
        let planned = [self.hold_ends(), self.goes_on_at()];
        let near = planned.into_iter().flatten().any(|p| p <= at + FULL);
        (!near).then_some(at)
    }

    /// The moment came. It may be a look at the memory only, or something is different since that moment was chosen.
    pub(super) fn sleep_now(&mut self) {
        let now = Instant::now();
        if self.sleeps_at(now).is_some_and(|at| at <= now) {
            self.close();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::worker;
    use super::*;
    use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};

    type Edit = fn(&mut Worker);

    /// A chat that may go sooner: its agent would start again while the user types, and two others were used later.
    fn older(data: &Path) -> (Worker, UnboundedReceiver<In>, UnboundedSender<Out>) {
        let (mut w, orders, says) = worker(data);
        w.extra.session = Some("s".into());
        lock(&w.e.extras).insert(w.task.id.clone(), w.extra.clone());
        let mut info = w.e.hub.agents();
        if !info.iter().any(|a| a.kind == AgentKind::Fake) {
            let mut one = agents::unasked(AgentKind::OpenCode, None, true);
            one.kind = AgentKind::Fake;
            info.push(one);
        }
        for a in &mut info {
            (a.signed_in, a.version) = (Some(true), Some("1".into()));
        }
        w.e.hub.change(Change::Agents { agents: info });
        w.sleeps.little = || false;
        w.quiet = Instant::now();
        for n in ["one", "two"] {
            let later = w.quiet + Duration::from_secs(1);
            w.e.rests.set(&n.into(), Some(later));
        }
        (w, orders, says)
    }

    /// How long after its last work the agent is closed, for someone who asks that after `asked`.
    fn sleeps_after(w: &Worker, asked: Duration) -> Option<Duration> {
        let at = w.sleeps_at(w.quiet + asked)?;
        Some(at - w.quiet)
    }

    const LATER: Duration = Duration::from_secs(20);

    #[tokio::test]
    async fn an_older_chat_sleeps_sooner_and_the_newest_two_do_not() {
        let tmp = tempfile::tempdir().unwrap();
        let (mut w, _orders, _says) = older(tmp.path());
        assert_eq!(sleeps_after(&w, LATER), Some(SOON));
        // Once more when little memory is free, and never before that.
        assert_eq!(sleeps_after(&w, Duration::ZERO), Some(TIGHT));
        w.sleeps.little = || true;
        assert_eq!(sleeps_after(&w, Duration::ZERO), Some(TIGHT));
        assert_eq!(sleeps_after(&w, LATER), Some(LATER), "at once");
        w.sleeps.little = || false;

        // One of the two others works again.
        let mut news = w.e.rests.subscribe();
        w.e.rests.set(&"one".into(), None);
        news.mark_unchanged();
        w.tell_rest();
        assert!(news.has_changed().unwrap());
        assert_eq!(sleeps_after(&w, LATER), Some(FULL));
        // Memory doesn't matter for those.
        w.sleeps.little = || true;
        assert_eq!(sleeps_after(&w, LATER), Some(FULL));
        w.sleeps.little = || false;

        // Two others are used after it, and it hears that.
        news.mark_unchanged();
        let later = w.quiet + Duration::from_secs(2);
        w.e.rests.set(&"three".into(), Some(later));
        assert!(news.has_changed().unwrap());
        assert_eq!(sleeps_after(&w, LATER), Some(SOON));

        // Its worker ends: it's none of the newest anymore.
        let e = w.e.clone();
        w.e.rests.set(&"two".into(), None);
        assert!(e.rests.is_new(&w.task.id));
        drop(w);
        assert!(!e.rests.is_new(&"t".into()));
    }

    #[tokio::test]
    async fn an_agent_that_something_waits_for_stays() {
        let changes: [(&str, Edit); 12] = [
            ("a question is open", |w| w.questions.push(question())),
            ("an answer was taken back", |w| {
                w.reopened = Some("q".into())
            }),
            ("a message waits", |w| w.task.queue.push(waiting(None))),
            ("a message waits for the internet", |w| {
                w.task.queue.push(waiting(None));
                w.task.queue[0].offline = Some(true);
            }),
            ("a message goes in 3 minutes", |w| {
                let q = waiting(Some(time::after(180_000)));
                w.auto.insert(q.id.clone());
                w.task.queue.push(q);
            }),
            ("it goes on after a limit in 2 minutes", |w| {
                let at = Some(time::after(120_000));
                w.task.goes_on = Some(GoesOn { at });
            }),
            ("Savrion has something to say to it", |w| {
                w.nudge = Some(("Go on.".into(), When::AfterStep))
            }),
            ("a message isn't read yet", |w| {
                w.sent.insert("m".into());
            }),
            ("it works", |w| w.turn = true),
            ("a subagent works", |w| w.task.subagents = 1),
            ("a picture is being made", |w| w.making.pretend()),
            ("there is no agent", |w| w.agent = None),
        ];
        for (why, change) in changes {
            let tmp = tempfile::tempdir().unwrap();
            let (mut w, mut orders, _says) = older(tmp.path());
            // Also when the time was over long ago.
            (w.sleeps.full, w.sleeps.soon) = (Duration::ZERO, Duration::ZERO);
            w.sleeps.tight = Duration::ZERO;
            let there = w.agent.is_some();
            assert!(there && w.sleeps_at(Instant::now()).is_some(), "{why}");
            change(&mut w);
            w.e.hub.update_task(w.task.clone());
            assert_eq!(w.sleeps_at(Instant::now()), None, "{why}");
            // It counts for none of the newest two.
            w.tell_rest();
            if !why.contains("minutes") {
                assert_eq!(w.resting.since, None, "{why}");
            }
            // The moment was chosen before that.
            w.sleep_now();
            assert!(orders.try_recv().is_err(), "{why}");
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_chat_whose_next_start_is_felt_keeps_the_five_minutes() {
        let changes: [(&str, Edit); 13] = [
            ("a program goes on", |w| w.programs.pretend()),
            ("the user typed there", |w| w.typed = true),
            ("it used a tool of a server", |w| {
                w.body(None, step(StepKind::Tool));
                // The turn is over.
                w.running.clear();
                (w.turn, w.task.state, w.task.now) = (false, TaskState::Ready, None);
            }),
            ("an agent of others", |w| w.task.agent = AgentKind::OpenCode),
            ("through OpenRouter", |w| {
                w.task.model = Some(format!("{}some/model", agents::PREFIX))
            }),
            ("on another computer", |w| {
                w.task.spot = Some(Spot {
                    on: "one".into(),
                    kind: SpotKind::Wsl,
                    name: "Ubuntu".into(),
                    folder: "/home/me".into(),
                })
            }),
            ("it failed", |w| w.task.state = TaskState::Failed),
            ("a message goes tomorrow", |w| {
                let q = waiting(Some(time::after(86_400_000)));
                w.auto.insert(q.id.clone());
                w.task.queue.push(q);
            }),
            ("it goes on after a limit tomorrow", |w| {
                let at = Some(time::after(86_400_000));
                w.task.goes_on = Some(GoesOn { at });
                w.task.state = TaskState::Failed;
            }),
            ("the last start ahead failed", |w| w.no_ahead = true),
            ("it has no chat of its own yet", |w| w.extra.session = None),
            ("its work was merged", |w| w.extra.merged = true),
            ("it goes back to an earlier place", |w| {
                w.extra.cut = Some(("s".into(), "p".into()))
            }),
        ];
        for (why, change) in changes {
            let tmp = tempfile::tempdir().unwrap();
            let (mut w, _orders, _says) = older(tmp.path());
            assert_eq!(sleeps_after(&w, LATER), Some(SOON), "{why}");
            change(&mut w);
            w.e.hub.update_task(w.task.clone());
            assert_eq!(sleeps_after(&w, LATER), Some(FULL), "{why}");
            assert_eq!(sleeps_after(&w, Duration::ZERO), Some(FULL), "{why}");
        }
    }

    #[tokio::test]
    async fn sleep_changes_nothing_of_the_chat() {
        let tmp = tempfile::tempdir().unwrap();
        let (mut w, mut orders, _says) = older(tmp.path());
        let before = (w.task.clone(), w.extra.clone());
        w.sleep_now();
        assert!(w.agent.is_some(), "not before its time");
        (w.sleeps.soon, w.sleeps.tight) = (Duration::ZERO, Duration::ZERO);
        (w.typed, w.used_tools) = (true, true);
        w.sleep_now();
        assert!(w.agent.is_some(), "it keeps the five minutes");
        // That was about this agent, and not about the next one.
        w.close();
        assert!(!w.typed && !w.used_tools && orders.try_recv() == Ok(In::Close));

        let ((tx, mut orders), (_says, rx)) = (unbounded_channel(), unbounded_channel());
        w.agent = Some(Session { tx, rx });
        w.sleep_now();
        assert!(w.agent.is_none());
        assert_eq!(orders.try_recv(), Ok(In::Close));
        assert!(orders.try_recv().is_err(), "nothing else is said to it");
        assert_eq!((w.task.clone(), w.extra.clone()), before);
        assert_eq!(w.extra.session.as_deref(), Some("s"));
        assert_eq!(w.e.hub.task(&w.task.id), Some(before.0));
        assert!(w.simply_goes_on(), "typing starts it again");
    }

    fn waiting(until: Option<Time>) -> Queued {
        let q = message("go on".into(), vec![], When::AfterStep).unwrap();
        Queued { until, ..q }
    }

    fn question() -> Question {
        Question {
            id: "q".into(),
            kind: QuestionKind::Choice,
            asked: time::now(),
            parts: vec![],
            step: None,
            steps: vec![],
            plan: None,
        }
    }

    fn step(kind: StepKind) -> Body {
        let step = Step {
            id: "s".into(),
            kind,
            title: "browser: open".into(),
            why: None,
            file: None,
            diff: None,
            more: vec![],
        };
        Body::StepStarted { step }
    }
}
