//! The subagents of a chat, worked out from its saved lines. So the list is the same while they work, in another window
//! and after a restart.

use crate::engine::disk;
use protocol::*;
use std::collections::HashSet;
use std::path::PathBuf;
use store::Store;

/// How much of what one said last goes along with the list.
const SAID: usize = 240;

/// Check the requested agent, not the one impersonating it in a test. Only
/// the recording has a verified fallback and a single, fixed account.
pub fn check_model(
    fake: bool,
    agent: AgentKind,
    account: Option<&str>,
    model: Option<&str>,
) -> Result<(), Problem> {
    let Some(id) = model else { return Ok(()) };
    if fake
        && agent == AgentKind::Fake
        && account == Some("")
        && agents::subagent_models(agent).contains(&id)
    {
        return Ok(());
    }
    Err(crate::problem(
        "That subagent model isn't available for this agent and account. Let the agent choose.",
        None,
    ))
}

#[derive(Default)]
pub struct Subagents(Vec<One>);

struct One {
    shown: Subagent,
    /// Their number, for when one ends that isn't the last.
    running: Vec<Step>,
    files: HashSet<PathBuf>,
    /// All its questions, for when an answer is taken back.
    asked: Vec<Id>,
}

/// Only what the list needs: the changes of an edit can be long.
fn short(step: &Step) -> Step {
    Step {
        diff: None,
        more: vec![],
        title: cut(&step.title, SAID),
        ..step.clone()
    }
}

fn cut(text: &str, most: usize) -> String {
    match text.char_indices().nth(most) {
        None => text.into(),
        Some((end, _)) => format!("{}…", text[..end].trim_end()),
    }
}

/// The first part of a text that says something.
fn said(text: &str) -> Option<String> {
    let part = text.split("\n\n").map(str::trim).find(|p| !p.is_empty())?;
    Some(cut(part, SAID))
}

impl Subagents {
    pub fn read(store: &Store, chat: &Id, current: AgentKind, fake: bool) -> Result<Self, Problem> {
        let mut all = Self::default();
        let (events, _) = store.read(chat, None, u32::MAX).map_err(disk)?;
        // The current agent may have taken over after a helper finished.
        // A saved checkpoint also records the agent at that point in a branch.
        let mut agent = events
            .iter()
            .find_map(|e| match e.body {
                Body::Moved { from, .. } => Some(from),
                _ => None,
            })
            .unwrap_or(current);
        for e in &events {
            match e.body {
                Body::Moved { to, .. } | Body::Point { agent: to, .. } => agent = to,
                _ => {
                    all.add(e, agent, fake);
                }
            }
        }
        Ok(all)
    }

    /// The one that this event changed.
    pub fn add(&mut self, e: &Event, agent: AgentKind, fake: bool) -> Option<&Subagent> {
        let i = match &e.body {
            Body::HelperStarted { id, .. }
            | Body::HelperInfo { id, .. }
            | Body::HelperDone { id, .. } => self.at(id, e),
            Body::Answered { question, .. }
            | Body::Expired { question }
            | Body::Reopened { question, .. } => {
                let of = |o: &One| o.asked.contains(question);
                self.0.iter().position(of)?
            }
            _ => self.at(e.helper.as_ref()?, e),
        };
        let one = &mut self.0[i];
        let s = &mut one.shown;
        s.seq = e.seq;
        match &e.body {
            Body::HelperStarted {
                title,
                parent,
                asked: _,
                role,
                model,
                stop,
                ..
            } => {
                if s.state != SubagentState::Working {
                    // It was done, and goes on.
                    (s.state, s.ended, s.began) = (SubagentState::Working, None, e.at.clone());
                }
                if !title.is_empty() {
                    s.title = title.clone();
                }
                s.parent = parent.clone().or(s.parent.take());
                // Later starts can just add detail to the same helper.
                if !fake && agent != AgentKind::Fake {
                    s.agent.get_or_insert(agent);
                }
                s.role = role.clone().or(s.role.take());
                s.model = model.clone().or(s.model.take());
                s.can_stop |= stop;
            }
            Body::HelperInfo {
                model,
                tokens,
                stop,
                ..
            } => {
                s.model = model.clone().or(s.model.take());
                s.tokens = tokens.or(s.tokens);
                s.can_stop = stop.unwrap_or(s.can_stop);
            }
            Body::HelperDone { ok, end, why, .. } => {
                s.state = match end {
                    Some(HelperEnd::Stopped) => SubagentState::Stopped,
                    Some(HelperEnd::Failed) => SubagentState::Failed,
                    Some(HelperEnd::Done) => SubagentState::Done,
                    None if *ok => SubagentState::Done,
                    None => SubagentState::Stopped,
                };
                s.ended = Some(e.at.clone());
                (s.doing, s.asks) = (false, None);
                s.said = why.as_deref().and_then(said).or(s.said.take());
                one.running.clear();
            }
            Body::StepStarted { step } => {
                s.steps += 1;
                one.running.push(short(step));
                (s.step, s.doing) = (one.running.last().cloned(), true);
            }
            Body::StepDone { step, ok, .. } => {
                one.running.retain(|r| r.id != step.id);
                if let (true, StepKind::Edit, Some(file)) = (*ok, step.kind, &step.file) {
                    one.files.insert(file.into());
                    s.files = one.files.len() as u32;
                }
                s.doing = !one.running.is_empty();
                if s.doing {
                    s.step = one.running.last().cloned();
                }
            }
            Body::Asked { question } => {
                one.asked.push(question.id.clone());
                s.asks = Some(question.id.clone());
            }
            Body::Answered { question, .. } | Body::Expired { question } => {
                if s.asks.as_ref() == Some(question) {
                    s.asks = None;
                }
            }
            Body::Reopened { question, .. } if s.state == SubagentState::Working => {
                s.asks = Some(question.clone());
            }
            Body::Agent { text, .. } => s.said = said(text).or(s.said.take()),
            _ => {}
        }
        Some(s)
    }

    fn at(&mut self, id: &Id, e: &Event) -> usize {
        if let Some(i) = self.0.iter().position(|o| o.shown.id == *id) {
            return i;
        }
        self.0.push(One {
            shown: Subagent {
                id: id.clone(),
                agent: None,
                title: String::new(),
                parent: None,
                role: None,
                model: None,
                state: SubagentState::Working,
                began: e.at.clone(),
                ended: None,
                steps: 0,
                files: 0,
                tokens: None,
                step: None,
                doing: false,
                asks: None,
                said: None,
                can_stop: false,
                seq: e.seq,
            },
            running: vec![],
            files: HashSet::new(),
            asked: vec![],
        });
        self.0.len() - 1
    }

    /// The one that this event changed last.
    pub fn changed_by(&self, seq: u64) -> Option<&Subagent> {
        self.0.iter().map(|o| &o.shown).find(|s| s.seq == seq)
    }

    pub fn working(&self) -> impl Iterator<Item = &Subagent> {
        let shown = self.0.iter().map(|o| &o.shown);
        shown.filter(|s| s.state == SubagentState::Working)
    }

    /// `alive`: some of them can still work. If not, one without an end was cut off with Savrion itself.
    pub fn list(self, alive: bool) -> Vec<Subagent> {
        let mut all: Vec<Subagent> = self.0.into_iter().map(|o| o.shown).collect();
        for s in all
            .iter_mut()
            .filter(|s| !alive && s.state == SubagentState::Working)
        {
            (s.state, s.doing, s.asks) = (SubagentState::Stopped, false, None);
        }
        all
    }
}

/// One part of a chat: what one subagent did, or everything but what they did. Their questions are in both.
pub fn read_part(
    store: &Store,
    chat: &Id,
    before: Option<u64>,
    limit: u32,
    helper: Option<&Id>,
) -> Result<(Vec<Event>, bool), Problem> {
    let closes = |e: &Event| match &e.body {
        Body::Answered { question, .. }
        | Body::Expired { question }
        | Body::Reopened { question, .. } => Some(question.clone()),
        _ => None,
    };
    let wanted = |e: &Event| match (helper, &e.body) {
        (
            Some(h),
            Body::HelperStarted { id, .. }
            | Body::HelperInfo { id, .. }
            | Body::HelperDone { id, .. },
        ) => id == h,
        // Which of these are about a question of this one is known only once that question was read.
        (Some(h), _) => e.helper.as_ref() == Some(h) || closes(e).is_some(),
        (None, Body::Asked { .. }) => true,
        (None, _) => e.helper.is_none() || closes(e).is_some(),
    };
    let (mut kept, mut from): (Vec<Vec<Event>>, _) = (vec![], before);
    let (mut count, mut more) = (0, true);
    while more && count <= limit as usize {
        let (events, older) = store.read(chat, from, 2000.max(limit)).map_err(disk)?;
        (from, more) = (events.first().map(|e| e.seq), older);
        let part: Vec<Event> = events.into_iter().filter(wanted).collect();
        count += part.len();
        kept.push(part);
    }
    let mut all: Vec<Event> = kept.into_iter().rev().flatten().collect();
    if helper.is_some() {
        let asked: HashSet<Id> = all
            .iter()
            .filter_map(|e| match &e.body {
                Body::Asked { question } => Some(question.id.clone()),
                _ => None,
            })
            .collect();
        all.retain(|e| closes(e).is_none_or(|q| asked.contains(&q)));
    }
    let cut = all.len().saturating_sub(limit as usize);
    all.drain(..cut);
    Ok((all, more || cut > 0))
}

#[cfg(test)]
#[path = "subagents_tests.rs"]
mod tests;
