//! Limits on use that the user sets. There is none until then, and nothing suggests one. What counts is only what agents
//! really say: tokens, dollars when it's paid per use, and how much of a plan is used as its maker tells it.
//!
//! What was used comes from the chats, so it also knows what was before the limit. What a turn uses while it goes on is
//! added to that until the turn is over. The limits are in `caps.json`. What happens at one is in `task/capped.rs`.

use crate::auto::{Clock, DAY, weekday};
use crate::engine::{Engine, disk, nobody};
use crate::hub::lock;
use crate::{problem, time, used};
use protocol::*;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

const HOUR: i64 = 3_600_000;

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    all: Vec<Cap>,
    raised: Vec<Raised>,
}

/// What the user added after a limit was reached. It counts for one task, one day, one week or until the plan starts again.
#[derive(Clone, Serialize, Deserialize)]
struct Raised {
    cap: Id,
    during: String,
    /// None: without this limit for now.
    more: Option<f64>,
}

#[derive(Clone, Copy, Default, PartialEq, Debug)]
struct Use {
    tokens: f64,
    cost: f64,
}

/// Whether an answer counts for this too. For a plan it is the account and when the limit starts again, and one agent writes
/// that moment in more than one way.
fn same(a: &str, b: &str) -> bool {
    fn parts(during: &str) -> (&str, &str) {
        let during = during.trim();
        during.rsplit_once(' ').unwrap_or(("", during))
    }
    let ((one, a), (other, b)) = (parts(a), parts(b));
    one == other && time::same(a, b)
}

impl Use {
    fn add(&mut self, more: Use) {
        self.tokens += more.tokens;
        self.cost += more.cost;
    }
    fn of(&self, unit: CapUnit) -> f64 {
        if unit == CapUnit::Money {
            self.cost
        } else {
            self.tokens
        }
    }
}

#[derive(Default)]
struct Counted {
    /// By agent and hour, over at least the last week.
    hours: HashMap<(AgentKind, i64), Use>,
    /// Everything that a task used, by agent. Read when it's first needed.
    tasks: HashMap<Id, HashMap<AgentKind, Use>>,
    /// Of turns that go on now, by task.
    live: HashMap<Id, (AgentKind, Use)>,
    read: bool,
}

pub struct Caps {
    file: PathBuf,
    kept: Mutex<Kept>,
    counted: Mutex<Counted>,
    clock: Clock,
}

/// One that is used up for this task.
#[derive(Clone, Debug)]
pub struct Reached {
    pub cap: Cap,
    /// For `raise`: what the answer counts for.
    pub during: String,
    pub used: f64,
}

impl Caps {
    pub fn open(data: &Path, fake: bool) -> Caps {
        let file = data.join("caps.json");
        let kept = Mutex::new(computer::load(&file).unwrap_or_default());
        Caps {
            file,
            kept,
            counted: Mutex::default(),
            clock: Clock::new(fake),
        }
    }

    fn change(&self, how: impl FnOnce(&mut Kept) -> Result<(), Problem>) -> Result<(), Problem> {
        let mut kept = lock(&self.kept);
        let mut new = kept.clone();
        how(&mut new)?;
        computer::save(&self.file, &serde_json::to_vec_pretty(&new).map_err(disk)?)
            .map_err(disk)?;
        *kept = new;
        Ok(())
    }

    pub fn any(&self) -> bool {
        !lock(&self.kept).all.is_empty()
    }

    /// Whether somebody counts in money, so that the agent is asked for that while it works.
    pub fn in_money(&self, agent: AgentKind) -> bool {
        lock(&self.kept)
            .all
            .iter()
            .any(|c| c.unit == CapUnit::Money && c.agent.is_none_or(|a| a == agent))
    }

    // ---------- what was used

    /// Reads the last week from the chats, once, and only when there is a limit that needs it.
    fn read(&self, e: &Engine) {
        let mut c = lock(&self.counted);
        if c.read {
            return;
        }
        c.read = true;
        let Ok(Reply::Usage { rows, .. }) = used::read(e, 8) else {
            return;
        };
        for r in rows {
            let one = Use {
                tokens: (r.input + r.output) as f64,
                cost: r.cost,
            };
            c.hours
                .entry((r.agent, r.hour as i64))
                .or_default()
                .add(one);
        }
    }

    /// Everything this task used, from its chat.
    fn of_task(&self, e: &Engine, task: &Task) -> HashMap<AgentKind, Use> {
        if let Some(known) = lock(&self.counted).tasks.get(&task.id) {
            return known.clone();
        }
        let mut all: HashMap<AgentKind, Use> = HashMap::new();
        for r in used::of_task(e, task) {
            all.entry(r.agent).or_default().add(Use {
                tokens: (r.input + r.output) as f64,
                cost: r.cost,
            });
        }
        lock(&self.counted)
            .tasks
            .entry(task.id.clone())
            .or_insert(all)
            .clone()
    }

    /// A turn that goes on used this until now.
    pub fn uses(&self, e: &Engine, task: &Id, agent: AgentKind, tokens: u64, cost: Option<f64>) {
        if !self.any() {
            return;
        }
        let cost =
            cost.unwrap_or_else(|| lock(&self.counted).live.get(task).map_or(0.0, |l| l.1.cost));
        lock(&self.counted).live.insert(
            task.clone(),
            (
                agent,
                Use {
                    tokens: tokens as f64,
                    cost,
                },
            ),
        );
        self.show(e);
    }

    /// What a turn used, all of it. It's in the chat from here on.
    pub fn used(&self, e: &Engine, task: &Id, agent: AgentKind, body: &Body) {
        if matches!(body, Body::Usage { .. }) {
            lock(&self.counted).live.remove(task);
        }
        self.used_aside(e, task, agent, body);
    }

    /// The same for a question on the side. A turn that goes on meanwhile still counts with what it said last.
    pub fn used_aside(&self, e: &Engine, task: &Id, agent: AgentKind, body: &Body) {
        let Body::Usage {
            input,
            output,
            cost,
            ..
        } = body
        else {
            return;
        };
        let one = Use {
            tokens: (input + output) as f64,
            cost: cost.unwrap_or(0.0),
        };
        self.add(task, agent, one);
        if self.any() {
            self.show(e);
        }
    }

    fn add(&self, task: &Id, agent: AgentKind, one: Use) {
        let hour = self.clock.now().div_euclid(HOUR);
        let mut c = lock(&self.counted);
        // What wasn't read yet is read from the chats later, with this in it.
        if c.read {
            c.hours.entry((agent, hour)).or_default().add(one);
        }
        if let Some(t) = c.tasks.get_mut(task) {
            t.entry(agent).or_default().add(one);
        }
    }

    /// Its turn is over. An agent that was ended by force doesn't say what it used, so then the last it said counts.
    pub fn over(&self, task: &Id) {
        let mut c = lock(&self.counted);
        let Some((agent, one)) = c.live.remove(task) else {
            return;
        };
        let hour = self.clock.now().div_euclid(HOUR);
        if c.read {
            c.hours.entry((agent, hour)).or_default().add(one);
        }
        if let Some(t) = c.tasks.get_mut(task) {
            t.entry(agent).or_default().add(one);
        }
    }

    /// When this day or this week began, on the clock of this computer. A week begins on Monday.
    fn begin(&self, per: CapPer) -> i64 {
        let now = self.clock.now();
        let wall = now + self.clock.zone(now);
        let mut day = wall.div_euclid(DAY);
        if per == CapPer::Week {
            day -= weekday(day);
        }
        let begin = day * DAY;
        begin - self.clock.zone(begin - self.clock.zone(now))
    }

    fn since(&self, cap: &Cap) -> f64 {
        // Whole hours, also in the few places where a day begins at half past.
        let from = self.begin(cap.per).div_euclid(HOUR);
        let c = lock(&self.counted);
        let mine = |a: AgentKind| cap.agent.is_none_or(|of| of == a);
        let past = c
            .hours
            .iter()
            .filter(|((a, h), _)| mine(*a) && *h >= from)
            .map(|(_, u)| u.of(cap.unit));
        let now = c
            .live
            .values()
            .filter(|(a, _)| mine(*a))
            .map(|(_, u)| u.of(cap.unit));
        past.chain(now).sum()
    }

    /// What counts for one limit now, and for how long it counts. None: not known.
    fn now(&self, e: &Engine, cap: &Cap, task: Option<&Task>) -> Option<(f64, String)> {
        match (cap.unit, cap.per) {
            (CapUnit::Percent, _) => {
                let (agent, name) = (cap.agent?, cap.limit.as_ref()?);
                let of = |account: &Id| {
                    e.limits(agent, account)
                        .into_iter()
                        .find(|l| l.name == *name)
                };
                let limit = match task {
                    Some(t) => of(&t.account),
                    None => {
                        let others = e.accounts.all(agent).into_iter().map(|o| o.id);
                        let all = others.chain([Id::new()]).filter_map(|id| of(&id));
                        all.max_by(|a, b| a.used.total_cmp(&b.used))
                    }
                }?;
                // It started again, and nobody said yet how much of it is used.
                let over = limit
                    .resets
                    .as_deref()
                    .and_then(time::millis)
                    .is_some_and(|r| r as i64 <= self.clock.now());
                let account = task.map(|t| t.account.clone()).unwrap_or_default();
                let during = format!("{account} {}", limit.resets.unwrap_or_default());
                Some((if over { 0.0 } else { f64::from(limit.used) }, during))
            }
            (_, CapPer::Task) => {
                let task = task?;
                let mine = |a: &AgentKind| cap.agent.is_none_or(|of| of == *a);
                let mut sum: f64 = self
                    .of_task(e, task)
                    .iter()
                    .filter(|(a, _)| mine(a))
                    .map(|(_, u)| u.of(cap.unit))
                    .sum();
                let live = lock(&self.counted).live.get(&task.id).copied();
                sum += live
                    .filter(|(a, _)| mine(a))
                    .map_or(0.0, |(_, u)| u.of(cap.unit));
                Some((sum, task.id.clone()))
            }
            (_, per) => {
                self.read(e);
                Some((self.since(cap), self.begin(per).to_string()))
            }
        }
    }

    fn room(&self, cap: &Cap, during: &str) -> Option<f64> {
        let kept = lock(&self.kept);
        let raised = kept
            .raised
            .iter()
            .find(|r| r.cap == cap.id && same(&r.during, during));
        match raised {
            Some(r) => Some(cap.amount + r.more?),
            None => Some(cap.amount),
        }
    }

    /// The first limit that this task is at. None: it can go on.
    pub fn reached(&self, e: &Engine, task: &Task) -> Option<Reached> {
        let all = lock(&self.kept).all.clone();
        let counts = |c: &Cap| c.agent.is_none_or(|a| a == task.agent);
        all.into_iter().filter(counts).find_map(|cap| {
            let (used, during) = self.now(e, &cap, Some(task))?;
            let most = self.room(&cap, &during)?;
            (used >= most).then_some(Reached { cap, during, used })
        })
    }

    /// How far "more" goes: as much again, or ten percent of a plan.
    pub fn step(&self, r: &Reached) -> f64 {
        match r.cap.unit {
            CapUnit::Percent => ((r.used / 10.0).floor() * 10.0 + 10.0).min(100.0),
            _ => r.cap.amount,
        }
    }

    /// The user's answer at a limit. `free`: without it for now.
    pub fn raise(&self, e: &Arc<Engine>, r: &Reached, free: bool) -> Result<(), Problem> {
        let more = match r.cap.unit {
            CapUnit::Percent => self.step(r) - r.cap.amount,
            // It can be over it by a lot, when one step was big.
            _ => {
                ((r.used - r.cap.amount) / r.cap.amount).floor().max(0.0) * r.cap.amount
                    + r.cap.amount
            }
        };
        self.change(|k| {
            k.raised
                .retain(|x| x.cap != r.cap.id || !same(&x.during, &r.during));
            k.raised.push(Raised {
                cap: r.cap.id.clone(),
                during: r.during.clone(),
                more: (!free).then_some(more),
            });
            // Only the last ones can still count.
            let old = k.raised.len().saturating_sub(500);
            k.raised.drain(..old);
            Ok(())
        })?;
        self.show(e);
        self.wake(e, Some(&r.cap.id));
        Ok(())
    }

    /// Tasks that wait at a limit go on when it isn't reached anymore.
    fn wake(&self, e: &Arc<Engine>, cap: Option<&Id>) {
        for t in e.hub.tasks_where(|t| t.capped.is_some()) {
            if let Some(c) = t
                .capped
                .clone()
                .filter(|c| cap.is_none_or(|id| *id == c.cap))
            {
                let given = vec![Given {
                    answers: vec!["again".into()],
                    text: None,
                }];
                e.call(
                    Call::TaskAnswer {
                        task: t.id,
                        question: c.question,
                        given,
                    },
                    nobody(),
                );
            }
        }
    }

    // ---------- the list

    /// With what is used now.
    pub fn list(&self, e: &Engine) -> Vec<Cap> {
        let mut all = lock(&self.kept).all.clone();
        for c in &mut all {
            let now = if c.per == CapPer::Task && c.unit != CapUnit::Percent {
                None
            } else {
                self.now(e, c, None)
            };
            c.more = now
                .as_ref()
                .and_then(|(_, during)| {
                    let kept = lock(&self.kept);
                    kept.raised
                        .iter()
                        .find(|r| r.cap == c.id && same(&r.during, during))?
                        .more
                })
                .unwrap_or(0.0);
            // One number behind the comma is enough to look at, and it keeps the windows quiet.
            c.used = now.map(|(used, _)| {
                if c.unit == CapUnit::Money {
                    (used * 100.0).round() / 100.0
                } else {
                    used.round()
                }
            });
        }
        all
    }

    /// Tells the windows, when something in it is different.
    pub fn show(&self, e: &Engine) {
        let caps = self.list(e);
        if e.hub.caps() != caps {
            e.hub.change(Change::Caps { caps });
        }
    }

    pub fn set(&self, e: &Arc<Engine>, mut cap: Cap) -> Result<Reply, Problem> {
        (cap.used, cap.more) = (None, 0.0);
        cap.limit = cap.limit.filter(|_| cap.unit == CapUnit::Percent);
        let fits = cap.amount.is_finite()
            && cap.amount > 0.0
            && (cap.unit != CapUnit::Percent || cap.amount <= 100.0);
        if !fits {
            return Err(problem("Type a number above zero.", None));
        }
        if cap.unit == CapUnit::Tokens {
            cap.amount = cap.amount.round().max(1.0);
        }
        if cap.unit == CapUnit::Percent && (cap.agent.is_none() || cap.limit.is_none()) {
            return Err(problem(
                "Choose an agent and one of the limits of its plan.",
                None,
            ));
        }
        let agents = e.hub.agents();
        if let Some(agent) = cap.agent {
            let info = agents.iter().find(|a| a.kind == agent);
            let says = match cap.unit {
                CapUnit::Percent => info.is_some_and(|a| {
                    !a.limits.is_empty() || a.accounts.iter().any(|o| !o.limits.is_empty())
                }),
                unit => info.is_some_and(|a| a.counts.contains(&unit)),
            };
            if !says {
                let text = format!(
                    "{} doesn’t say this number, so Savrion can’t keep to it.",
                    agents::name(agent)
                );
                return Err(problem(&text, None));
            }
        }
        self.change(|k| {
            if cap.id.is_empty() {
                cap.id = time::new_id();
                k.all.push(cap);
            } else {
                let old = k.all.iter_mut().find(|c| c.id == cap.id);
                let old =
                    old.ok_or_else(|| problem("This limit isn’t in the list anymore.", None))?;
                // Another number starts again, without what was added to the old one.
                if *old != cap {
                    k.raised.retain(|r| r.cap != cap.id);
                }
                *old = cap;
            }
            Ok(())
        })?;
        self.show(e);
        self.wake(e, None);
        Ok(Reply::Done)
    }

    pub fn remove(&self, e: &Arc<Engine>, id: &Id) -> Result<Reply, Problem> {
        self.change(|k| {
            k.all.retain(|c| c.id != *id);
            k.raised.retain(|r| r.cap != *id);
            Ok(())
        })?;
        self.show(e);
        self.wake(e, None);
        Ok(Reply::Done)
    }
}

/// `1.5 million`, `200,000`, `$3.20`, `80%`.
pub fn amount(unit: CapUnit, n: f64) -> String {
    match unit {
        CapUnit::Percent => format!("{n:.0}%"),
        CapUnit::Money if n < 0.1 => format!("${n:.3}"),
        CapUnit::Money => format!("${n:.2}"),
        CapUnit::Tokens if n >= 1_000_000.0 => {
            let text = format!("{:.2}", n / 1_000_000.0);
            format!(
                "{} million tokens",
                text.trim_end_matches('0').trim_end_matches('.')
            )
        }
        CapUnit::Tokens => {
            let digits = format!("{:.0}", n.round());
            let mut out = String::new();
            for (i, d) in digits.chars().enumerate() {
                if i > 0 && (digits.len() - i) % 3 == 0 {
                    out.push(',');
                }
                out.push(d);
            }
            format!("{out} tokens")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn amounts_read_as_people_write_them() {
        let all = [
            (CapUnit::Percent, 80.0, "80%"),
            (CapUnit::Money, 5.0, "$5.00"),
            (CapUnit::Money, 0.02, "$0.020"),
            (CapUnit::Tokens, 950.0, "950 tokens"),
            (CapUnit::Tokens, 200_000.0, "200,000 tokens"),
            (CapUnit::Tokens, 1_500_000.0, "1.5 million tokens"),
            (CapUnit::Tokens, 2_000_000.0, "2 million tokens"),
        ];
        for (unit, n, text) in all {
            assert_eq!(amount(unit, n), text);
        }
    }

    #[test]
    fn a_question_on_the_side_leaves_the_turn_that_goes_on() {
        let dir = tempfile::tempdir().unwrap();
        let clock = dir.path().join("clock");
        std::fs::write(&clock, "2026-12-15T23:30:00Z 60\n").unwrap();
        let caps = Caps {
            file: dir.path().join("caps.json"),
            kept: Mutex::default(),
            counted: Mutex::default(),
            clock: Clock::Pretend(clock),
        };
        let one = |tokens| Use { tokens, cost: 0.0 };
        let task: Id = "t".into();
        {
            let mut c = lock(&caps.counted);
            c.read = true;
            let now = (AgentKind::Claude, one(1000.0));
            c.live.insert(task.clone(), now);
        }
        caps.add(&task, AgentKind::Claude, one(10.0));
        let c = lock(&caps.counted);
        assert_eq!(c.live[&task].1.tokens, 1000.0);
        assert_eq!(c.hours.values().map(|u| u.tokens).sum::<f64>(), 10.0);
    }

    #[test]
    fn days_and_weeks_begin_on_the_clock_of_the_user() {
        let dir = tempfile::tempdir().unwrap();
        let clock = dir.path().join("clock");
        // Wednesday 16 December 2026, 00:30 in Amsterdam: in UTC it's still Tuesday.
        std::fs::write(&clock, "2026-12-15T23:30:00Z 60\n").unwrap();
        let caps = Caps {
            file: dir.path().join("caps.json"),
            kept: Mutex::default(),
            counted: Mutex::default(),
            clock: Clock::Pretend(clock),
        };
        let at = |t: &str| time::millis(t).unwrap() as i64;
        assert_eq!(caps.begin(CapPer::Day), at("2026-12-15T23:00:00.000Z"));
        assert_eq!(caps.begin(CapPer::Week), at("2026-12-13T23:00:00.000Z"));
        // Only what came since then, of the agent that it's about, and what goes on now.
        let hour = |t: &str| at(t) / HOUR;
        let one = |tokens| Use { tokens, cost: 1.0 };
        {
            let mut c = lock(&caps.counted);
            c.hours.insert(
                (AgentKind::Claude, hour("2026-12-15T22:00:00.000Z")),
                one(100.0),
            );
            c.hours.insert(
                (AgentKind::Claude, hour("2026-12-15T23:00:00.000Z")),
                one(10.0),
            );
            c.hours.insert(
                (AgentKind::Codex, hour("2026-12-15T23:00:00.000Z")),
                one(1.0),
            );
            c.live.insert("t".into(), (AgentKind::Claude, one(1000.0)));
        }
        let cap = |agent, per, unit| Cap {
            id: "c".into(),
            agent,
            unit,
            per,
            limit: None,
            amount: 5.0,
            used: None,
            more: 0.0,
        };
        assert_eq!(
            caps.since(&cap(Some(AgentKind::Claude), CapPer::Day, CapUnit::Tokens)),
            1010.0
        );
        assert_eq!(caps.since(&cap(None, CapPer::Day, CapUnit::Tokens)), 1011.0);
        assert_eq!(
            caps.since(&cap(None, CapPer::Week, CapUnit::Tokens)),
            1111.0
        );
        assert_eq!(caps.since(&cap(None, CapPer::Week, CapUnit::Money)), 4.0);
    }

    #[test]
    fn more_counts_for_now_only() {
        let dir = tempfile::tempdir().unwrap();
        let caps = Caps::open(dir.path(), false);
        let cap = Cap {
            id: "c".into(),
            agent: None,
            unit: CapUnit::Tokens,
            per: CapPer::Day,
            limit: None,
            amount: 100.0,
            used: None,
            more: 0.0,
        };
        caps.change(|k| {
            k.all.push(cap.clone());
            k.raised.push(Raised {
                cap: "c".into(),
                during: "today".into(),
                more: Some(300.0),
            });
            k.raised.push(Raised {
                cap: "c".into(),
                during: "then".into(),
                more: None,
            });
            Ok(())
        })
        .unwrap();
        let caps = Caps::open(dir.path(), false);
        assert_eq!(caps.room(&cap, "today"), Some(400.0));
        assert_eq!(caps.room(&cap, "then"), None);
        assert_eq!(caps.room(&cap, "tomorrow"), Some(100.0));
    }

    #[test]
    fn more_of_a_plan_counts_however_its_reset_is_written() {
        let dir = tempfile::tempdir().unwrap();
        let caps = Caps::open(dir.path(), false);
        let cap = Cap {
            id: "c".into(),
            agent: Some(AgentKind::Claude),
            unit: CapUnit::Percent,
            per: CapPer::Day,
            limit: Some("5 hours".into()),
            amount: 80.0,
            used: None,
            more: 0.0,
        };
        // As the check of all agents tells it. A chat writes the same moment with its milliseconds.
        for account in ["", "work"] {
            let raised = Raised {
                cap: "c".into(),
                during: format!("{account} 2026-12-22T01:00:00Z"),
                more: None,
            };
            lock(&caps.kept).raised = vec![raised];
            let room = |account: &str, at: &str| caps.room(&cap, &format!("{account} {at}"));
            for at in [
                "2026-12-22T01:00:00Z",
                "2026-12-22T01:00:00.000Z",
                "2026-12-22T00:59:59.730000+00:00",
            ] {
                assert_eq!(room(account, at), None, "{account} {at}");
            }
            // The next window, another account, and a plan that doesn't say when.
            assert_eq!(room(account, "2026-12-22T06:00:00.000Z"), Some(80.0));
            assert_eq!(room("other", "2026-12-22T01:00:00Z"), Some(80.0));
            assert_eq!(room(account, ""), Some(80.0));
        }
    }
}
