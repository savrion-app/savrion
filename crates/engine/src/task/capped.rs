//! What happens at a limit on use that the user set (`caps.rs`). The agent finishes the step it's in, everything stays, and
//! one question comes: go on with more, hand it to another agent, or stop here. Nobody answers that one but the user.

use super::*;
use crate::caps::{Reached, amount};

/// What the agent hears after a yes. It was stopped between two steps, so nothing is half done.
const MORE: &str = "You were stopped between two steps because a limit on use was reached. The user lets you go on. \
    Continue where you stopped.";

#[derive(Default)]
pub struct Capping {
    /// It was reached while the agent works, and this turn ends after the step that runs now.
    over: Option<Reached>,
    /// The question that shows now.
    asks: Option<Reached>,
    /// The turn was cut off for it, so a yes goes on with the work.
    cut: bool,
}

impl Worker {
    /// What the agent used in this turn until now.
    pub(super) fn uses(&mut self, tokens: u64, cost: Option<f64>) {
        self.e
            .caps
            .uses(&self.e, &self.task.id, self.task.agent, tokens, cost);
        self.mind_caps();
    }

    /// An agent did something beside this chat, see `errand.rs`. What it used is saved in the chat when it's the agent of the
    /// task, because a line about use doesn't say whose it is. For another one only the limits of the user count it.
    pub(super) fn beside(
        &mut self,
        agent: AgentKind,
        account: &Id,
        used: Vec<Body>,
        note: Option<String>,
    ) -> Result<(), Problem> {
        for body in used {
            if agent == self.task.agent && *account == self.task.account {
                self.save_body(None, body);
            } else {
                self.e.caps.used(&self.e, &self.task.id, agent, &body);
            }
        }
        if let Some(text) = note {
            self.add(None, Body::Note { text });
        }
        self.publish()
    }

    /// Looks if the agent has to stop after its step.
    pub(super) fn mind_caps(&mut self) {
        if self.capping.over.is_none() && self.turn && self.stopping.is_none() && self.e.caps.any()
        {
            self.capping.over = self.e.caps.reached(&self.e, &self.task);
        }
    }

    /// Nothing runs at this moment, so it can stop here. True: it does, and nothing new may begin.
    pub(super) fn stops_here(&mut self) -> bool {
        self.mind_caps();
        if self.capping.over.is_none() || !self.turn {
            return false;
        }
        if self.stopping.is_none() && self.running.is_empty() && self.questions.is_empty() {
            self.tell(In::Stop);
            self.stopping = Some(Instant::now() + STOP);
        }
        true
    }

    /// The turn ended. What the chat says about a stop for a limit.
    pub(super) fn limit_words(&self) -> Option<String> {
        let r = self.capping.over.as_ref()?;
        Some(format!("Stopped at your limit of {}", said(r)))
    }

    /// The agent stopped, and it was for a limit. True: the question is there.
    pub(super) fn stopped_at_limit(&mut self) -> bool {
        let Some(r) = self.capping.over.take() else {
            return false;
        };
        self.close();
        self.capping.cut = true;
        self.cut_off = true;
        self.ask_for_more(r);
        self.count_if_copied();
        true
    }

    /// Before a turn begins. True: it waits for the user.
    pub(super) fn cap_first(&mut self) -> bool {
        self.capping.over = None;
        if self.task.capped.is_some() {
            return true;
        }
        if !self.e.caps.any() {
            return false;
        }
        match self.e.caps.reached(&self.e, &self.task) {
            Some(r) => {
                self.ask_for_more(r);
                true
            }
            None => false,
        }
    }

    fn ask_for_more(&mut self, r: Reached) {
        let question = question(&self.e, &r, &self.task);
        self.task.capped = Some(Capped {
            cap: r.cap.id.clone(),
            question: question.id.clone(),
        });
        self.capping.asks = Some(r);
        self.ask(None, question);
    }

    /// None: this is another question.
    pub(super) fn cap_answered(
        &mut self,
        id: &Id,
        given: &[Given],
        by: &str,
    ) -> Option<Result<Reply, Problem>> {
        let capped = self.task.capped.clone().filter(|c| c.question == *id)?;
        let choice = given
            .first()
            .and_then(|g| g.answers.first())
            .map_or("", String::as_str);
        match choice {
            "more" | "free" => {
                if let Some(r) = self.capping.asks.clone()
                    && let Err(p) = self.e.caps.raise(&self.e, &r, choice == "free")
                {
                    return Some(Err(p));
                }
            }
            // Something changed: another task got more, or the limit itself is another one now.
            "again"
                if self
                    .e
                    .caps
                    .reached(&self.e, &self.task)
                    .is_some_and(|r| r.cap.id == capped.cap) =>
            {
                return Some(Ok(Reply::Done));
            }
            "again" | "stop" => {}
            // The window asks which agent, and then the task moves.
            _ => return Some(Err(problem("Choose one of the answers.", None))),
        }
        self.questions.retain(|q| q.id != *id);
        (self.task.capped, self.capping.asks) = (None, None);
        let cut = std::mem::take(&mut self.capping.cut);
        // The limit went away by itself: the question closes without an answer.
        let body = match choice {
            "again" => Body::Expired {
                question: id.clone(),
            },
            _ => Body::Answered {
                question: id.clone(),
                given: given.to_vec(),
                by: by.into(),
            },
        };
        if !self.add(None, body) {
            return Some(Err(problem(
                "Your answer couldn't be saved, so the task was stopped.",
                None,
            )));
        }
        if choice == "stop" {
            self.hold();
            self.nudge = None;
            self.state(TaskState::Stopped, None);
            return Some(Ok(Reply::Task {
                task: self.task.clone(),
            }));
        }
        if cut {
            self.nudge = Some((MORE.into(), When::AfterStep));
        }
        self.state(TaskState::Starting, None);
        self.next();
        Some(Ok(Reply::Task {
            task: self.task.clone(),
        }))
    }

    /// Stop, or a move to another agent.
    pub(super) fn cap_closed(&mut self) {
        self.task.capped = None;
        (self.capping.asks, self.capping.cut) = (None, false);
    }

    /// The agent was ready before it heard that it has to stop, or the user stopped it. The next turn looks again.
    pub(super) fn cap_passed(&mut self, done: bool) {
        if self.capping.over.take().is_some() && done {
            self.stopping = None;
        }
    }
}

/// `200,000 tokens today`
fn said(r: &Reached) -> String {
    let n = amount(r.cap.unit, r.cap.amount);
    match (r.cap.unit, r.cap.per) {
        (CapUnit::Percent, _) => format!(
            "{n} of the plan ({})",
            r.cap.limit.as_deref().unwrap_or_default()
        ),
        (_, CapPer::Task) => format!("{n} for a task"),
        (_, CapPer::Day) => format!("{n} a day"),
        (_, CapPer::Week) => format!("{n} a week"),
    }
}

fn question(e: &Engine, r: &Reached, task: &Task) -> Question {
    let who = r
        .cap
        .agent
        .map_or_else(|| "everything".into(), agents::name);
    let used = amount(r.cap.unit, r.used);
    let line = match (r.cap.unit, r.cap.per) {
        (CapUnit::Percent, _) => {
            let account = match task.account.is_empty() {
                true => String::new(),
                false => format!(
                    ", with the account {}",
                    e.accounts.name(task.agent, &task.account)
                ),
            };
            format!(
                "{who} used {used} of it now{account}. That is everything on this plan, also outside Savrion. Nothing is lost, and the agent finished its step."
            )
        }
        (_, CapPer::Task) => {
            format!("This task used {used}. Nothing is lost, and the agent finished its step.")
        }
        (_, per) => {
            let when = if per == CapPer::Day {
                "Today"
            } else {
                "This week"
            };
            format!("{when}, {who} used {used}. Nothing is lost, and the agent finished its step.")
        }
    };
    let step = e.caps.step(r);
    let more = match r.cap.unit {
        CapUnit::Percent => format!("Go on until {}", amount(r.cap.unit, step)),
        _ => format!("Go on with {} more", amount(r.cap.unit, step)),
    };
    let free = match (r.cap.unit, r.cap.per) {
        (CapUnit::Percent, _) => "Go on without this limit until the plan starts again",
        (_, CapPer::Task) => "Go on without this limit in this task",
        (_, CapPer::Day) => "Go on without this limit today",
        (_, CapPer::Week) => "Go on without this limit this week",
    };
    let answer = |id: &str, label: String| Answer {
        id: id.into(),
        label,
        line: None,
        main: false,
        preview: None,
        picture: None,
    };
    let mut answers = vec![
        answer("more", more),
        answer("free", free.into()),
        answer("other", "Hand it to another agent".into()),
        answer("stop", "Stop here".into()),
    ];
    if r.cap.unit == CapUnit::Percent && r.used >= 100.0 {
        // The plan itself ends here.
        answers.remove(0);
    }
    Question {
        id: time::new_id(),
        kind: QuestionKind::Choice,
        asked: time::now(),
        parts: vec![Part {
            title: format!(
                "Your limit of {} is reached. How should this go on?",
                said(r)
            ),
            line: Some(line),
            answers,
            many: false,
            free: false,
        }],
        step: None,
        steps: vec![],
        plan: None,
    }
}
