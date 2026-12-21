//! Saved resets of a plan. Only Codex tells them to other programs (`agents::resets`). Claude Code doesn't, so there is
//! nothing about Claude here: the window only opens Anthropic's own page.
//!
//! A reset is worth money and can't be undone, so it is used once per yes of the user, whatever happens in between. The user
//! says yes to an offer, and that has one key. The key and the chosen reset are on the disk (`resets.json`) before Codex
//! gets them, and stay there until an answer says how it ended. Until then every new try, also after a restart, asks with
//! the same key, and OpenAI never takes a second reset for a key it knows. All of it goes one by one per account, and a key
//! that is done isn't sent again. So a double click and a second window change nothing.
//!
//! Only `reset.use` of a window uses one. Automations, slash commands and agents have no way to it.

use crate::engine::{Asker, Engine, disk, nobody};
use crate::hub::lock;
use crate::{problem, time};
use agents::resets::{Credit, NoPlan, Plan, PlanTalk, Used, Who};
use protocol::*;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

type Of = (AgentKind, Id);

/// One that was asked for, and of which nobody told yet how it ended.
#[derive(Clone, Serialize, Deserialize)]
struct Open {
    key: Id,
    agent: AgentKind,
    account: Id,
    /// None: Codex only told how many there are.
    credit: Option<String>,
    reset: SavedReset,
    who: Who,
}

#[derive(Clone)]
struct Offer {
    open: Open,
    /// How full the limits were when the user looked.
    limits: Vec<Limit>,
    /// It was asked for before.
    again: bool,
    /// How it ended. Then it's never sent again.
    end: Option<ResetEnd>,
}

#[derive(Default)]
struct One {
    /// Everything about one account, one by one.
    turn: Arc<tokio::sync::Mutex<()>>,
    offer: Option<Offer>,
    /// The keys of the uses that go on now, also those that wait for their turn.
    using: Vec<Id>,
    /// Who was signed in when Codex last told it.
    who: Option<Who>,
    /// This Codex refused to use one as something it doesn't know, so they don't show until Savrion starts again.
    cannot: bool,
}

pub struct Saved {
    file: PathBuf,
    /// Those without an answer.
    open: Mutex<Vec<Open>>,
    all: Mutex<HashMap<Of, One>>,
    /// The notes were there and nobody could read them. A new key could then use a second reset, so none is made.
    unread: bool,
    /// Only with `--fake`: the pretend Codex.
    pretend: Option<PathBuf>,
}

/// Lets others know when the use is over, however it ends.
struct Using<'a>(&'a Saved, Of, Id);

impl Drop for Using<'_> {
    fn drop(&mut self) {
        if let Some(one) = lock(&self.0.all).get_mut(&self.1)
            && let Some(at) = one.using.iter().position(|k| *k == self.2)
        {
            one.using.remove(at);
        }
    }
}

impl Saved {
    pub fn open(data: &Path, fake: bool) -> Saved {
        let file = data.join("resets.json");
        let there = file.exists();
        let open: Option<Vec<Open>> = computer::load(&file);
        // What can't be read is put aside under this name, and still counts after the next start.
        let aside = |f: std::fs::DirEntry| {
            f.file_name()
                .to_string_lossy()
                .starts_with("resets broken ")
        };
        let broken = std::fs::read_dir(data).is_ok_and(|all| all.flatten().any(aside));
        Saved {
            unread: there && open.is_none() || broken,
            open: Mutex::new(open.unwrap_or_default()),
            file,
            all: Mutex::default(),
            pretend: std::env::var_os("SAVRION_FAKE_CODEX")
                .filter(|_| fake)
                .map(Into::into),
        }
    }

    /// The pretend Codex, for a test engine that has one.
    pub fn pretend(&self) -> Option<&Path> {
        self.pretend.as_deref()
    }

    /// The one without an answer, of who is signed in there now. One of somebody else stays for when they are back.
    fn opened(&self, of: &Of) -> Option<Open> {
        let who = lock(&self.all).get(of).and_then(|o| o.who);
        let mine = |o: &&Open| {
            (o.agent, &o.account) == (of.0, &of.1) && who.is_none_or(|w| !w.differs(&o.who))
        };
        lock(&self.open).iter().find(mine).cloned()
    }

    /// Keeps what was asked for of this account. On the disk first.
    fn keep(&self, now: &Open) -> Result<(), Problem> {
        self.change(&now.key, Some(now))
    }

    /// It's known how this one ended.
    fn forget(&self, key: &Id) {
        // If this can't be written, the next look finds out that it's gone, or the same key is asked again.
        let _ = self.change(key, None);
    }

    fn change(&self, key: &Id, now: Option<&Open>) -> Result<(), Problem> {
        let mut open = lock(&self.open);
        let mut new = open.clone();
        new.retain(|o| o.key != *key);
        new.extend(now.cloned());
        computer::save(&self.file, &serde_json::to_vec_pretty(&new).map_err(disk)?)
            .map_err(disk)?;
        *open = new;
        Ok(())
    }

    /// Whether the end of an earlier one isn't known. For the list of agents, which a check makes anew each time.
    pub fn mark(&self, agents: &mut [AgentInfo]) {
        for a in agents.iter_mut() {
            let kind = a.kind;
            self.mark_one(&(kind, Id::new()), &mut a.resets);
            for one in &mut a.accounts {
                self.mark_one(&(kind, one.id.clone()), &mut one.resets);
            }
        }
    }

    fn mark_one(&self, of: &Of, resets: &mut Option<Resets>) {
        if lock(&self.all).get(of).is_some_and(|o| o.cannot) {
            *resets = None;
        }
        match (self.opened(of).is_some(), resets.as_mut()) {
            (true, Some(r)) => r.unsure = true,
            (true, None) => {
                *resets = Some(Resets {
                    unsure: true,
                    ..Default::default()
                })
            }
            (false, Some(r)) => {
                r.unsure = false;
                if r.count == 0 {
                    *resets = None;
                }
            }
            (false, None) => {}
        }
    }

    fn turn(&self, of: &Of) -> Arc<tokio::sync::Mutex<()>> {
        lock(&self.all).entry(of.clone()).or_default().turn.clone()
    }

    fn offer(&self, of: &Of) -> Option<Offer> {
        lock(&self.all).get(of)?.offer.clone()
    }

    fn set_offer(&self, of: &Of, offer: Option<Offer>) {
        lock(&self.all).entry(of.clone()).or_default().offer = offer;
    }

    async fn talk(&self, e: &Engine, of: &Of) -> Result<(PlanTalk, Plan), Problem> {
        if of.0 != AgentKind::Codex {
            let text = "Only Codex tells Savrion about saved resets.";
            return Err(problem(text, None));
        }
        let env = e.accounts.find(of.0, &of.1)?;
        let env = env.map_or(vec![], |o| agents::account_env(o.agent, &o.folder));
        let exe = match e.fake {
            true => self.pretend.clone(),
            false => agents::codex_program(),
        };
        let missing = || problem("Codex isn’t installed on this computer.", None);
        let mut talk = PlanTalk::open(&exe.ok_or_else(missing)?, &env)
            .await
            .map_err(no_plan)?;
        let plan = talk.plan().await.map_err(no_plan)?;
        lock(&self.all).entry(of.clone()).or_default().who = Some(plan.who);
        Ok((talk, plan))
    }

    /// What Codex said now counts everywhere at once. It's all of it, so nothing older stays next to it.
    fn show(&self, e: &Engine, of: &Of, plan: &Plan) {
        self.show_as(e, of, Some(&plan.limits), plan.resets());
    }

    /// `limits` None: they started again, and nobody said yet how much of them is used.
    fn show_as(&self, e: &Engine, of: &Of, limits: Option<&[Limit]>, resets: Option<Resets>) {
        e.hub.update_agents(|agents| {
            let Some(a) = agents.iter_mut().find(|a| a.kind == of.0) else {
                return false;
            };
            let (l, r) = match of.1.is_empty() {
                true => (&mut a.limits, &mut a.resets),
                false => match a.accounts.iter_mut().find(|o| o.id == of.1) {
                    Some(one) => (&mut one.limits, &mut one.resets),
                    None => return false,
                },
            };
            match limits {
                Some([]) => {}
                Some(new) => *l = new.to_vec(),
                None => l.clear(),
            }
            *r = resets;
            self.mark_one(of, r);
            true
        });
        if e.caps.any() {
            e.caps.show(e);
        }
    }

    /// Whether the one without an answer was used after all, now that Codex says what is there. True: it was.
    fn settle(&self, of: &Of, plan: &Plan) -> bool {
        let Some(open) = self.opened(of) else {
            return false;
        };
        let over = |t: &Time| time::millis(t) <= time::millis(&time::now());
        let expired = open.reset.until.as_ref().is_some_and(over);
        let gone = match (&open.credit, &plan.credits, plan.count) {
            // OpenAI is still busy with it.
            (Some(id), ..) if plan.busy.contains(id) => return false,
            (_, _, Some(0)) => true,
            // The list can be shorter than what is there. Then it says nothing about one that isn't in it.
            (Some(id), Some(list), Some(n)) if list.len() >= n as usize => {
                !list.iter().any(|c| c.id == *id)
            }
            _ => false,
        };
        if gone || expired {
            self.forget(&open.key);
        }
        gone && !expired
    }

    async fn look(&self, e: &Arc<Engine>, of: Of) -> Result<Reply, Problem> {
        let turn = self.turn(&of);
        let _turn = turn.lock().await;
        let (_talk, plan) = self.talk(e, &of).await?;
        let used = self.settle(&of, &plan);
        self.show(e, &of, &plan);
        if used {
            lift(e, &of, &[], &plan.limits, free(&plan));
        }
        let open = self.opened(&of);
        let count = plan.count.unwrap_or(0);
        let cannot = lock(&self.all).get(&of).is_some_and(|o| o.cannot);
        if open.is_none() && (count == 0 || cannot) {
            self.set_offer(&of, None);
            return Ok(Reply::ResetOffer { offer: None, used });
        }
        let again = open.is_some();
        if self.unread {
            let text = "Savrion can’t read its notes about an earlier reset, so it uses none, to be sure that it never takes two. You can still use it in Codex itself, with /usage.";
            return Err(problem(text, None));
        }
        // The one that expires first. Two windows that look get the same key, so together they use one at most.
        let first = plan.credits.as_ref().and_then(|c| c.first());
        let before = self.offer(&of).filter(|o| {
            let same = o.open.credit.as_ref() == first.map(|c| &c.id);
            o.end.is_none() && same && !o.open.who.differs(&plan.who)
        });
        let open = open
            .or(before.map(|o| o.open))
            .unwrap_or_else(|| new_open(&of, first, plan.who));
        self.set_offer(
            &of,
            Some(Offer {
                open: open.clone(),
                limits: plan.limits.clone(),
                again,
                end: None,
            }),
        );
        let offer = ResetOffer {
            key: open.key,
            agent: of.0,
            account: of.1,
            limits: plan.limits,
            count,
            reset: open.reset,
            again,
        };
        Ok(Reply::ResetOffer {
            offer: Some(offer),
            used,
        })
    }

    async fn use_one(&self, e: &Arc<Engine>, of: Of, key: Id) -> Result<Reply, Problem> {
        // Somebody pressed twice, or in two windows: that hears how the first one ended, and never sends anything.
        let second = {
            let mut all = lock(&self.all);
            let one = all.entry(of.clone()).or_default();
            let second = one.using.contains(&key);
            one.using.push(key.clone());
            second
        };
        let _using = Using(self, of.clone(), key.clone());
        let turn = self.turn(&of);
        let _turn = turn.lock().await;
        let now = |end: ResetEnd| Reply::ResetUsed {
            end,
            limits: e.limits(of.0, &of.1),
            left: left(e, &of),
            tasks: 0,
        };
        let old =
            "Savrion looked at this reset too long ago, so nothing was used. Look again first.";
        let offer = self.offer(&of).filter(|o| o.open.key == key);
        if let Some(end) = offer.as_ref().and_then(|o| o.end) {
            return Ok(now(match end {
                ResetEnd::Used => ResetEnd::Already,
                end => end,
            }));
        }
        if second {
            return match self.opened(&of).is_some_and(|o| o.key == key) {
                true => Ok(now(ResetEnd::Unsure)),
                false => Err(problem(old, None)),
            };
        }
        // After a restart only what is on the disk is left of it. That was a yes for this same key.
        let offer = offer.or_else(|| {
            let open = self.opened(&of).filter(|o| o.key == key)?;
            Some(Offer {
                open,
                limits: vec![],
                again: true,
                end: None,
            })
        });
        let Some(offer) = offer else {
            return Err(problem(old, None));
        };

        let (mut talk, before) = self.talk(e, &of).await?;
        let open = offer.open.clone();
        if open.who.differs(&before.who) {
            self.settle(&of, &before);
            self.set_offer(&of, None);
            self.show(e, &of, &before);
            let text = "Codex is signed in with another account now, so nothing was used. Look again first.";
            return Err(problem(text, None));
        }
        if offer.again || self.opened(&of).is_some() {
            if self.settle(&of, &before) {
                self.end(&of, &offer, ResetEnd::Already);
                self.show(e, &of, &before);
                let tasks = lift(e, &of, &offer.limits, &before.limits, free(&before));
                return Ok(ended(ResetEnd::Already, &before, tasks));
            }
        } else {
            self.show(e, &of, &before);
            if !there(&open, &before) {
                self.set_offer(&of, None);
                return Ok(ended(ResetEnd::Gone, &before, 0));
            }
            // The limit started again by itself while the question was open: that wasn't what the user said yes to.
            if fullest(&before.limits) + 5.0 < fullest(&offer.limits) {
                self.set_offer(&of, None);
                let text =
                    "The limit changed since you looked, so nothing was used. Look again first.";
                return Err(problem(text, None));
            }
        }

        // Savrion doesn't end between the question and its answer, also when the last window closes now.
        let _busy = crate::engine::job();
        self.keep(&open)?;
        match talk.consume(&key, open.credit.as_deref()).await {
            used @ (Used::Reset | Used::Already) => {
                let end = match used {
                    Used::Reset => ResetEnd::Used,
                    _ => ResetEnd::Already,
                };
                self.forget(&key);
                self.end(&of, &offer, end);
                let after = after(&mut talk, &before, end).await;
                Ok(self.done(e, &of, end, &before, after))
            }
            Used::Nothing => {
                self.forget(&key);
                self.set_offer(&of, None);
                self.show(e, &of, &before);
                Ok(ended(ResetEnd::Nothing, &before, 0))
            }
            Used::NoCredit => {
                self.forget(&key);
                self.set_offer(&of, None);
                let now = talk.plan().await.unwrap_or(before);
                self.show(e, &of, &now);
                Ok(ended(ResetEnd::Gone, &now, 0))
            }
            // The first try can still have worked, so its key stays.
            Used::Refused(words) if offer.again => {
                self.show(e, &of, &before);
                let text = "Codex didn’t say how your last reset ended. Nothing more was used.";
                Err(problem(text, Some(words)))
            }
            Used::Refused(words) => {
                self.forget(&key);
                self.set_offer(&of, None);
                let old = words.contains("unknown variant") || words.contains("not found");
                if old {
                    lock(&self.all).entry(of.clone()).or_default().cannot = true;
                }
                self.show(e, &of, &before);
                Err(match old {
                    true => problem(
                        "This version of Codex can’t use a saved reset. Nothing was used. Update Codex, then start Savrion again.",
                        Some(words),
                    ),
                    false => problem("Codex refused, so nothing was used.", Some(words)),
                })
            }
            Used::Unsure(_) => {
                drop(talk);
                // One more look, with a new Codex: often that already tells it. It uses nothing.
                let plan = self.talk(e, &of).await.map(|(_, plan)| plan);
                if let Ok(plan) = &plan
                    && self.settle(&of, plan)
                {
                    self.end(&of, &offer, ResetEnd::Used);
                    return Ok(self.done(e, &of, ResetEnd::Used, &before, Some(plan.clone())));
                }
                let again = Offer {
                    again: true,
                    ..offer
                };
                self.set_offer(&of, Some(again));
                let plan = plan.unwrap_or(before);
                self.show(e, &of, &plan);
                Ok(ended(ResetEnd::Unsure, &plan, 0))
            }
        }
    }

    fn end(&self, of: &Of, offer: &Offer, end: ResetEnd) {
        self.set_offer(
            of,
            Some(Offer {
                end: Some(end),
                ..offer.clone()
            }),
        );
    }

    fn done(
        &self,
        e: &Arc<Engine>,
        of: &Of,
        end: ResetEnd,
        before: &Plan,
        after: Option<Plan>,
    ) -> Reply {
        if let Some(plan) = after.filter(|p| !p.limits.is_empty()) {
            self.show(e, of, &plan);
            let tasks = lift(e, of, &before.limits, &plan.limits, free(&plan));
            return ended(end, &plan, tasks);
        }
        // It worked, but Codex didn't say how it is now. The old numbers aren't true anymore.
        let left = before.count.map(|n| n.saturating_sub(1));
        let resets = before.resets().map(|mut r| {
            r.count = r.count.saturating_sub(1);
            r.list = r.list.into_iter().skip(1).collect();
            r
        });
        self.show_as(e, of, None, resets);
        let tasks = lift(e, of, &before.limits, &[], true);
        Reply::ResetUsed {
            end,
            limits: vec![],
            left,
            tasks,
        }
    }

    /// The user may have used a reset on Claude's own page. Only Claude Code's own answer about its limits counts.
    async fn back(&self, e: &Arc<Engine>, of: Of) -> Result<Reply, Problem> {
        let turn = self.turn(&of);
        let _turn = turn.lock().await;
        let before = e.limits(of.0, &of.1);
        let (now, free) = match of.0 {
            AgentKind::Codex => {
                let (_, plan) = self.talk(e, &of).await?;
                self.show(e, &of, &plan);
                let free = free(&plan);
                (plan.limits, free)
            }
            AgentKind::Claude if !e.fake => {
                let env = e.accounts.find(of.0, &of.1)?;
                let env = env.map_or(vec![], |o| agents::account_env(o.agent, &o.folder));
                let now = agents::check_one(of.0, &env).await.limits;
                self.show_as(e, &of, Some(&now), None);
                let free = !now.is_empty() && fullest(&now) < 100.0;
                (now, free)
            }
            _ => return Ok(Reply::Done),
        };
        lift(e, &of, &before, &now, free);
        Ok(Reply::Done)
    }

    /// Asks once more what this account has, because its limit was just reached. Uses nothing.
    pub async fn refresh(&self, e: &Engine, agent: AgentKind, account: Id) {
        let of = (agent, account);
        if agent != AgentKind::Codex || e.fake && self.pretend.is_none() {
            return;
        }
        let turn = self.turn(&of);
        let _turn = turn.lock().await;
        if let Ok((_, plan)) = self.talk(e, &of).await {
            let resets = plan.resets();
            // The limits came from the chat this moment, and those of a plan can be a little behind.
            self.show_as(e, &of, Some(&[]), resets);
        }
    }
}

/// The numbers after a reset. OpenAI can need a moment before they are right. One that was used already is in the numbers
/// from before this try.
async fn after(talk: &mut PlanTalk, before: &Plan, end: ResetEnd) -> Option<Plan> {
    let already = end == ResetEnd::Already;
    let lower = |p: &Plan| already || fullest(&p.limits) < fullest(&before.limits).max(1.0);
    let mut got = already.then(|| before.clone());
    for pause in [0, 700, 1500] {
        tokio::time::sleep(Duration::from_millis(pause)).await;
        match talk.plan().await {
            Ok(plan) if free(&plan) && lower(&plan) => return Some(plan),
            Ok(plan) => got = Some(plan),
            Err(_) => {}
        }
    }
    got
}

fn free(plan: &Plan) -> bool {
    plan.free.unwrap_or(fullest(&plan.limits) < 100.0)
}

fn fullest(limits: &[Limit]) -> f32 {
    limits.iter().map(|l| l.used).fold(0.0, f32::max)
}

fn there(open: &Open, plan: &Plan) -> bool {
    let count = plan.count.unwrap_or(0);
    match (&open.credit, &plan.credits) {
        (Some(id), Some(list)) => count > 0 && list.iter().any(|c| c.id == *id),
        _ => count > 0,
    }
}

fn new_open(of: &Of, credit: Option<&Credit>, who: Who) -> Open {
    Open {
        key: uuid(time::random()),
        agent: of.0,
        account: of.1.clone(),
        credit: credit.map(|c| c.id.clone()),
        reset: credit.map_or(
            SavedReset {
                name: None,
                about: None,
                until: None,
                dated: false,
            },
            |c| c.reset.clone(),
        ),
        who,
    }
}

/// A random UUID, which is what OpenAI recommends for the key.
fn uuid(n: u128) -> String {
    let n = n & !(0xf << 76) & !(0x3 << 62) | (4 << 76) | (2 << 62);
    let t = format!("{n:032x}");
    [&t[..8], &t[8..12], &t[12..16], &t[16..20], &t[20..]].join("-")
}

fn left(e: &Engine, of: &Of) -> Option<u32> {
    let a = e.hub.agents().into_iter().find(|a| a.kind == of.0)?;
    let resets = match of.1.is_empty() {
        true => a.resets,
        false => a.accounts.into_iter().find(|o| o.id == of.1)?.resets,
    };
    Some(resets.map_or(0, |r| r.count))
}

fn ended(end: ResetEnd, plan: &Plan, tasks: u32) -> Reply {
    Reply::ResetUsed {
        end,
        limits: plan.limits.clone(),
        left: plan.count,
        tasks,
    }
}

fn no_plan(why: NoPlan) -> Problem {
    match why {
        NoPlan::Missing => problem("Codex couldn’t start. Is it still installed?", None),
        NoPlan::Silent => problem("Codex didn’t answer. Try again in a moment.", None),
        NoPlan::Refused(words) => problem(
            "Codex didn’t say what this account has. Are you signed in with a ChatGPT plan?",
            Some(words),
        ),
    }
}

/// What waited for a limit of this account goes on, each as the user set it: a task that a limit stopped only when it may
/// go on by itself, and messages and tasks that were put away until that limit. How many tasks go on.
fn lift(e: &Arc<Engine>, of: &Of, before: &[Limit], after: &[Limit], free: bool) -> u32 {
    if !free {
        return 0;
    }
    let of_it = |t: &Task| {
        let here = t.deleted.is_none() && t.put.archived.is_none();
        here && t.agent == of.0 && t.account == of.1
    };
    // A limit that isn't in the new numbers, or that went down, started again.
    let fresh = |name: &String| {
        let used = |l: &[Limit]| l.iter().find(|l| l.name == *name).map(|l| l.used);
        match (used(before), used(after)) {
            (b, Some(a)) => a <= 1.0 || b.is_some_and(|b| a < b),
            (_, None) => true,
        }
    };
    let mut names: Vec<String> = vec![];
    let tasks = e.hub.tasks_where(of_it);
    let waits = tasks.iter().flat_map(|t| {
        let queued = t.queue.iter().filter_map(|q| q.limit.clone());
        queued.chain(t.put.later.as_ref().and_then(|l| l.limit.clone()))
    });
    names.extend(waits.filter(|n| fresh(n)));
    let mut n = 0;
    for t in tasks {
        let named = |l: &Option<String>| l.as_ref().is_some_and(|l| names.contains(l));
        let stopped = t.state == TaskState::Failed
            && t.goes_on.is_some()
            && t.problem
                .as_ref()
                .is_some_and(|p| p.kind == ProblemKind::PlanLimit);
        let held = t.queue.iter().any(|q| named(&q.limit));
        if t.put.later.as_ref().is_some_and(|l| named(&l.limit)) {
            let back = Call::TaskLater {
                task: t.id.clone(),
                later: None,
            };
            e.call(back, nobody());
        }
        if stopped || held {
            n += 1;
            let call = Call::TaskLifted {
                task: t.id,
                limits: names.clone(),
            };
            e.call(call, nobody());
        }
    }
    n
}

pub fn call(e: &Arc<Engine>, call: Call, to: Asker) {
    let e = e.clone();
    tokio::spawn(async move {
        to.reply(match call {
            Call::ResetLook { agent, account } => e.resets.look(&e, (agent, account)).await,
            Call::ResetUse {
                agent,
                account,
                key,
            } => e.resets.use_one(&e, (agent, account), key).await,
            Call::ResetBack { agent, account } => e.resets.back(&e, (agent, account)).await,
            _ => Err(problem("This doesn’t work yet.", None)),
        })
    });
}
