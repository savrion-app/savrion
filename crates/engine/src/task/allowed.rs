//! Steps that go without a question: because of the setting, or because the user allowed this before. And what happens
//! with them when the setting changes.

use super::*;
use crate::allow::{self, Judged, Offer};
use crate::own_data;
use crate::rules::Yes;

#[derive(Default)]
pub struct Letting {
    /// The questions about a step, also one that can be taken back.
    asked: HashMap<Id, Asked>,
    /// What may run and isn't done yet.
    going: Vec<Going>,
    /// What was moved away before a command deleted it, and isn't in the chat yet.
    pub(super) moved: super::rescue::Said,
}

struct Going {
    step: Step,
    place: Place,
    /// The user said yes to this very step, so no setting stops it.
    yes: bool,
}

struct Asked {
    steps: Vec<(Step, Place)>,
    /// With a line for the list. None: this can't be allowed from now on.
    offers: Option<Vec<(Offer, Option<String>)>>,
}

impl Worker {
    fn judge(&self, step: &Step, place: Place) -> Judged {
        let (e, task) = (&self.e, &self.task);
        // With --fake the recording plays every agent.
        let agent = e.plays(task.agent);
        let ignored = |file: &str| {
            // When nobody can tell, it counts as left out, and then it asks.
            let names = [file.to_string()];
            e.git
                .ignored(&task.id, &names)
                .map_or(true, |i| !i.is_empty())
        };
        let secret = |text: &str| e.store.hidden(&task.chat, text) != text;
        if task.spot.is_some() {
            return crate::spot::judge(&self.extra.copy, agent, step, place, secret);
        }
        // Git and large files take a moment.
        tokio::task::block_in_place(|| {
            let mut j = allow::judge(
                (&self.extra.copy, task.works),
                agent,
                step,
                place,
                ignored,
                secret,
            );
            // What the user gave to the agent isn't a secret for it.
            if step.kind == StepKind::Read && self.is_given(step) {
                j.risk = None;
            }
            j
        })
    }

    fn verdict(&self, setting: Setting, step: &Step, place: Place, judged: &Judged) -> Verdict {
        rules::decide(setting, step.kind, place, judged.risk.is_none())
    }

    /// Whether all of these go, are refused, or need the user. `steps` is one edit of several files, or one step.
    pub(super) fn decide(&mut self, ask: Id, helper: Option<Id>, steps: Vec<(Step, Place)>) {
        let (agent, spot) = (self.e.plays(self.task.agent), self.task.spot.as_ref());
        let refuses = |s: &Step| own_data::refuses(&self.e.data, &self.extra.copy, spot, agent, s);
        // Before every setting. It follows links on this computer, and of a share it only looks up which computer that is.
        if let Some(why) = steps.iter().find_map(|(s, _)| refuses(s)) {
            return self.tell(In::Deny {
                ask,
                why: why.into(),
            });
        }
        let setting = self.task.setting;
        // What an automation wants to say on GitHub waits for the user, in every setting.
        if steps
            .iter()
            .any(|(s, _)| self.e.auto.refuses(&self.task.id, s))
        {
            return self.tell(In::Deny {
                ask,
                why: crate::auto::LEAVE_IT.into(),
            });
        }
        if setting == Setting::OnItsOwn {
            return self.let_go(ask, steps);
        }
        let judged: Vec<Judged> = steps.iter().map(|(s, p)| self.judge(s, *p)).collect();
        let mut by = vec![];
        let mut asks = false;
        for ((step, place), j) in steps.iter().zip(&judged) {
            match self.verdict(setting, step, *place, j) {
                Verdict::Allow => {}
                Verdict::Deny(why) => {
                    return self.tell(In::Deny {
                        ask,
                        why: why.into(),
                    });
                }
                Verdict::Ask => {
                    let offer = j.offer.as_ref().ok().filter(|_| !self.moving(j));
                    match offer.and_then(|o| self.e.allowed.covers(&self.task, o)) {
                        // In Plan first nothing changes, whatever was allowed before.
                        Some(rule) if setting != Setting::PlanFirst => {
                            by.push((step.id.clone(), rule))
                        }
                        _ => asks = true,
                    }
                }
            }
        }
        if !asks {
            for (step, (rule, task)) in &by {
                let (step, rule, task) = (step.clone(), rule.clone(), *task);
                if !self.add(helper.clone(), Body::StepAllowed { step, rule, task }) {
                    return;
                }
            }
            if !by.is_empty() {
                let mut rules: Vec<Id> = by.into_iter().map(|(_, (rule, _))| rule).collect();
                rules.dedup();
                self.e.allowed.used(&rules);
                allow::show(&self.e);
            }
            return self.let_go(ask, steps);
        }
        let Some(mut q) = crate::many::question(ask.clone(), steps.clone(), time::now()) else {
            return;
        };
        let project = self.e.hub.project(&self.task.project);
        // A chat without a project has only itself.
        let name = project.as_ref().map(|p| p.name.as_str());
        let works = self.task.works;
        let offers = allow::words(&mut q, &steps, judged, setting, works, name);
        self.letting.asked.insert(ask, Asked { steps, offers });
        self.ask(helper, q)
    }

    /// An edit that goes on now can still change a file that the command depends on.
    fn moving(&self, j: &Judged) -> bool {
        let edited = |f: &String| {
            let edits = self.letting.going.iter().map(|g| &g.step);
            edits
                .filter(|s| s.kind == StepKind::Edit)
                .any(|s| s.file.as_deref().is_some_and(|e| e.eq_ignore_ascii_case(f)))
        };
        j.offer.as_ref().is_ok_and(|o| o.files().any(edited))
    }

    fn let_go(&mut self, ask: Id, steps: Vec<(Step, Place)>) {
        for (step, _) in &steps {
            self.keep(step);
        }
        self.begin_steps(steps.clone(), false);
        let rescue = self.rescue_alone(&steps);
        self.let_steps_go(In::Allow { ask }, &steps, rescue)
    }

    /// For steps that go without a yes of the user. In the other settings the user saw what they delete.
    pub(super) fn rescue_alone(&self, steps: &[(Step, Place)]) -> Option<super::rescue::Rescue> {
        let alone = matches!(self.task.setting, Setting::OnItsOwn | Setting::Automatic);
        alone
            .then(|| self.rescue(steps, &self.letting.moved))
            .flatten()
    }

    pub(super) fn say_moved(&mut self) {
        self.say_rescued(&self.letting.moved.clone());
    }

    fn begin_steps(&mut self, steps: Vec<(Step, Place)>, yes: bool) {
        let all = steps
            .into_iter()
            .map(|(step, place)| Going { step, place, yes });
        self.letting.going.extend(all);
    }

    /// This question got a yes. `yes`: of the user, and not of the setting.
    pub(super) fn goes(&mut self, question: &Id, yes: bool) {
        if let Some(asked) = self.letting.asked.get(question) {
            self.begin_steps(asked.steps.clone(), yes);
        }
    }

    pub(super) fn is_going(&self, id: &Id) -> bool {
        self.letting.going.iter().any(|g| g.step.id == *id)
    }

    /// The steps that this question is about.
    pub(super) fn asked_steps(&self, question: &Id) -> Vec<(Step, Place)> {
        let asked = self.letting.asked.get(question);
        asked.map(|a| a.steps.clone()).unwrap_or_default()
    }

    pub(super) fn step_over(&mut self, id: &Id) {
        self.letting.going.retain(|g| g.step.id != *id);
    }

    pub(super) fn turn_over(&mut self) {
        self.letting.going.clear();
        let open = self.reopened.clone();
        self.letting.asked.retain(|id, _| Some(id) == open.as_ref());
    }

    /// Makes the rules of this answer. Before the agent hears it, so nothing is allowed that couldn't be saved.
    pub(super) fn allow_from_now_on(
        &mut self,
        question: &Id,
        yes: Yes,
    ) -> Result<Vec<Id>, Problem> {
        if yes == Yes::Once {
            return Ok(vec![]);
        }
        let offers = self
            .letting
            .asked
            .get(question)
            .and_then(|a| a.offers.clone());
        let offers = offers.ok_or_else(|| {
            problem(
                "This can't be allowed from now on. Choose Allow or Decline.",
                None,
            )
        })?;
        let ids = self
            .e
            .allowed
            .add(&self.task, yes == Yes::Project, offers)?;
        allow::show(&self.e);
        Ok(ids)
    }

    /// Questions that are open and that the setting or a new rule wouldn't ask anymore.
    pub(super) fn ask_again(&mut self) {
        let setting = self.task.setting;
        let by = match setting {
            Setting::OnItsOwn => "full_access",
            Setting::Automatic => "automatic",
            _ => "rule",
        };
        for id in self
            .questions
            .iter()
            .map(|q| q.id.clone())
            .collect::<Vec<_>>()
        {
            if self.reopened.as_ref() == Some(&id) || setting == Setting::PlanFirst {
                continue;
            }
            let Some(asked) = self.letting.asked.get(&id) else {
                continue;
            };
            let goes = setting == Setting::OnItsOwn
                || asked.steps.iter().all(|(step, place)| {
                    let j = self.judge(step, *place);
                    self.verdict(setting, step, *place, &j) == Verdict::Allow
                        || !self.moving(&j)
                            && j.offer
                                .is_ok_and(|o| self.e.allowed.covers(&self.task, &o).is_some())
                });
            if goes && self.stopping.is_none() {
                let given = Given {
                    answers: vec!["allow".into()],
                    text: None,
                };
                if self.answer_by(id, vec![given], by).is_err() {
                    return;
                }
            }
        }
    }

    /// A step that runs now and that the new setting would have asked about, or an agent that nobody can hold anymore.
    pub(super) fn goes_too_far(&self, from: Setting, to: Setting) -> bool {
        if self.keeps_access() && access(to) < access(from) {
            return true;
        }
        let asks = |g: &Going| {
            let j = self.judge(&g.step, g.place);
            self.verdict(to, &g.step, g.place, &j) != Verdict::Allow
                && !j
                    .offer
                    .is_ok_and(|o| self.e.allowed.covers(&self.task, &o).is_some())
        };
        to != Setting::OnItsOwn && self.letting.going.iter().filter(|g| !g.yes).any(asks)
    }

    /// Codex on another computer gets what it may do once, when a turn begins, and asks nothing after that. So there is no step
    /// to judge, and only the end of the turn takes it away. In the cloud no setting counts: that is its own computer.
    pub(super) fn keeps_access(&self) -> bool {
        let there = |s: &Spot| s.kind != SpotKind::Cloud;
        self.task.agent == AgentKind::Codex && self.task.spot.as_ref().is_some_and(there)
    }

    pub(super) fn remember_setting(&mut self, old: Setting, new: Setting) {
        if new == Setting::PlanFirst && old != new {
            self.extra.before_plan = Some(old);
        }
    }

    /// What an approved plan goes on with: what it was before Plan first. A task that began with Plan first got the
    /// user's usual one from the window.
    pub(super) fn after_plan(&self) -> Setting {
        after_plan(&self.extra)
    }
}

/// How much an agent may do that never asks: only look, change its own folder, or everything.
fn access(setting: Setting) -> u8 {
    match setting {
        Setting::PlanFirst | Setting::AskMe => 0,
        Setting::Automatic => 1,
        Setting::OnItsOwn => 2,
    }
}

/// Shared with the review of a scheduled first message.
pub(super) fn after_plan(extra: &Extra) -> Setting {
    extra.before_plan.unwrap_or(Setting::OnItsOwn)
}
