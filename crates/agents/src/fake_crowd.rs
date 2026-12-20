//! Several pretend subagents at once, for the fake agent. Each goes through its own lines at its own speed, and asks for
//! its steps like a real one. Some go on after the answer of the agent, and each can be stopped alone.

use super::*;
use tokio::time::Instant as At;

#[derive(Deserialize, Clone)]
pub(super) struct Member {
    title: String,
    asked: String,
    role: Option<String>,
    model: Option<String>,
    /// The agent doesn't wait for this one.
    #[serde(default)]
    background: bool,
    /// How many tokens each step costs. None: never told.
    tokens: Option<u64>,
    /// Milliseconds before it begins.
    #[serde(default)]
    after: u64,
    does: Vec<Does>,
}

#[derive(Deserialize, Clone)]
#[serde(rename_all = "snake_case")]
enum Does {
    Say(String),
    Step(Box<Recorded>),
    Ask(Vec<Part>),
    /// It starts one of its own, and goes on meanwhile.
    Start(Box<Member>),
    /// It fails, for this reason.
    Fail(String),
}

pub(super) struct Running {
    id: Id,
    who: Member,
    parent: Option<Id>,
    begun: bool,
    /// The next line.
    at: usize,
    due: Option<At>,
    /// Its question, and the step it's about.
    ask: Option<(Id, Option<Step>)>,
    step: Option<(Step, Instant)>,
    used: u64,
}

impl Fake {
    pub(super) fn crowd_starts(&mut self, all: Vec<Member>, parent: Option<&Id>) {
        for who in all {
            let due = Some(self.soon(who.after));
            self.crowd.push(Running {
                id: new_id(),
                who,
                parent: parent.cloned(),
                begun: false,
                at: 0,
                due,
                ask: None,
                step: None,
                used: 0,
            });
        }
    }

    fn soon(&self, ms: u64) -> At {
        let ms = if self.speed > 0.0 {
            ms as f64 / self.speed
        } else {
            0.0
        };
        At::now() + Duration::from_secs_f64(ms / 1000.0)
    }

    pub(super) fn crowd_due(&self) -> Option<At> {
        self.crowd.iter().filter_map(|r| r.due).min()
    }

    /// Something the agent waits for still goes on.
    pub(super) fn crowd_waits(&self) -> bool {
        self.crowd.iter().any(|r| !r.who.background)
    }

    fn of(&self, id: &Id, body: Body) {
        let helper = Some(id.clone());
        self.send(Out::Body { helper, body });
    }

    /// Everything whose moment has come goes one thing further.
    pub(super) fn crowd_goes(&mut self) {
        let now = At::now();
        let due = |r: &&Running| r.due.is_some_and(|d| d <= now);
        let ids: Vec<Id> = self
            .crowd
            .iter()
            .filter(due)
            .map(|r| r.id.clone())
            .collect();
        for id in ids {
            self.goes(&id);
        }
    }

    fn goes(&mut self, id: &Id) {
        let Some(i) = self.crowd.iter().position(|r| r.id == *id) else {
            return;
        };
        self.crowd[i].due = None;
        if !self.crowd[i].begun {
            self.crowd[i].begun = true;
            let r = &self.crowd[i];
            self.send(Out::Body {
                helper: None,
                body: Body::HelperStarted {
                    id: id.clone(),
                    title: r.who.title.clone(),
                    parent: r.parent.clone(),
                    asked: Some(r.who.asked.clone()),
                    role: r.who.role.clone(),
                    model: r.who.model.clone().or_else(|| self.subagent_model.clone()),
                    stop: true,
                },
            });
        }
        if let Some((step, begun)) = self.crowd[i].step.take() {
            self.ends_step(i, step, begun);
        }
        // The integration test releases the two final reports once its window
        // has seen the main answer. Keep taking questions and Stop meanwhile.
        let r = &self.crowd[i];
        if r.who.background
            && r.at + 1 == r.who.does.len()
            && matches!(r.who.does.last(), Some(Does::Say(_)))
            && let Some(gate) = std::env::var_os("SAVRION_FAKE_BACKGROUND_GATE")
            && std::path::Path::new(&gate).exists()
        {
            self.crowd[i].due = Some(At::now() + Duration::from_millis(10));
            return;
        }
        let Some(does) = self.crowd[i].who.does.get(self.crowd[i].at).cloned() else {
            // It waits for those it started itself.
            if self.crowd.iter().any(|r| r.parent.as_ref() == Some(id)) {
                self.crowd[i].due = Some(self.soon(200).max(At::now() + Duration::from_millis(5)));
                return;
            }
            self.crowd.remove(i);
            return self.ended(id, HelperEnd::Done, None);
        };
        self.crowd[i].at += 1;
        match does {
            Does::Say(text) => {
                self.of(id, Body::Agent { id: new_id(), text });
                self.crowd[i].due = Some(self.soon(500));
            }
            Does::Start(who) => {
                self.crowd_starts(vec![*who], Some(id));
                self.crowd[i].due = Some(self.soon(100));
            }
            Does::Fail(why) => {
                self.crowd.remove(i);
                self.ended(id, HelperEnd::Failed, Some(why));
            }
            Does::Ask(parts) => {
                let ask = new_id();
                self.crowd[i].ask = Some((ask.clone(), None));
                let question = Question {
                    id: ask.clone(),
                    kind: QuestionKind::Choice,
                    asked: now(),
                    parts,
                    step: None,
                    steps: vec![],
                    plan: None,
                };
                let helper = Some(id.clone());
                self.send(Out::Ask {
                    ask,
                    helper,
                    question,
                });
            }
            Does::Step(r) => {
                let path = r.file.as_ref().map(|f| self.how.cwd.join(f));
                let diff = path.zip(r.new.as_ref()).map(|(path, new)| {
                    let before = std::fs::read_to_string(path).unwrap_or_default();
                    unified(&r.title, &before.replace("\r\n", "\n"), new)
                });
                let step = Step {
                    id: new_id(),
                    kind: r.kind,
                    title: r.title.clone(),
                    why: r.why.clone(),
                    file: r.file.clone(),
                    diff,
                    more: vec![],
                };
                let ask = new_id();
                self.crowd[i].ask = Some((ask.clone(), Some(step.clone())));
                self.send(Out::Step {
                    ask,
                    helper: Some(id.clone()),
                    step,
                    place: Place::Inside,
                    also: vec![],
                });
            }
        }
    }

    /// The line it's busy with.
    fn recorded(&self, i: usize) -> Option<&Recorded> {
        match self.crowd[i]
            .who
            .does
            .get(self.crowd[i].at.checked_sub(1)?)?
        {
            Does::Step(r) => Some(r),
            _ => None,
        }
    }

    fn ends_step(&mut self, i: usize, step: Step, begun: Instant) {
        let id = self.crowd[i].id.clone();
        let Some(r) = self.recorded(i).cloned() else {
            return;
        };
        let (mut ok, mut output) = (r.ok, r.output);
        if let (Some(file), Some(new)) = (&r.file, &r.new) {
            let path = self.how.cwd.join(file);
            let folder = path.parent().map_or(Ok(()), std::fs::create_dir_all);
            if let Err(e) = folder.and_then(|_| std::fs::write(&path, new)) {
                (ok, output) = (false, Some(e.to_string()));
            }
        }
        let code = (step.kind == StepKind::Command).then(|| r.code.unwrap_or(i32::from(!ok)));
        let ms = begun.elapsed().as_millis() as u64;
        self.of(
            &id,
            Body::StepDone {
                step,
                ok,
                ms,
                output,
                full: None,
                code,
            },
        );
        if let Some(cost) = self.crowd[i].who.tokens {
            self.crowd[i].used += cost;
            let info = Body::HelperInfo {
                id,
                model: None,
                tokens: Some(self.crowd[i].used),
                stop: None,
            };
            self.send(Out::Body {
                helper: None,
                body: info,
            });
        }
    }

    fn ended(&self, id: &Id, end: HelperEnd, why: Option<String>) {
        let body = Body::HelperDone {
            id: id.clone(),
            ok: end == HelperEnd::Done,
            end: Some(end),
            why,
        };
        self.send(Out::Body { helper: None, body });
    }

    /// Gives it back when it isn't for one of these.
    pub(super) fn crowd_hears(&mut self, said: In) -> Option<In> {
        if let In::StopHelper { helper } = &said {
            self.crowd_stops(Some(helper));
            return None;
        }
        let (In::Allow { ask } | In::Deny { ask, .. } | In::Answer { ask, .. }) = &said else {
            return Some(said);
        };
        let of = |r: &Running| r.ask.as_ref().is_some_and(|(a, _)| a == ask);
        let Some(i) = self.crowd.iter().position(of) else {
            return Some(said);
        };
        let id = self.crowd[i].id.clone();
        match (said, self.crowd[i].ask.take().and_then(|(_, step)| step)) {
            (In::Allow { .. }, Some(step)) => {
                let ms = self.recorded(i).map_or(0, |r| r.ms);
                self.of(&id, Body::StepStarted { step: step.clone() });
                self.crowd[i].step = Some((step, Instant::now()));
                self.crowd[i].due = Some(self.soon(ms));
            }
            (In::Deny { why, .. }, Some(step)) => {
                let (output, full) = (Some(why), None);
                self.of(
                    &id,
                    Body::StepDone {
                        step,
                        ok: false,
                        ms: 0,
                        output,
                        full,
                        code: None,
                    },
                );
                self.crowd[i].due = Some(self.soon(100));
            }
            _ => self.crowd[i].due = Some(self.soon(300)),
        }
        None
    }

    /// Ends one and those it started, or all of them.
    pub(super) fn crowd_stops(&mut self, only: Option<&Id>) {
        let mut gone: Vec<Id> = match only {
            Some(id) => vec![id.clone()],
            None => self.crowd.iter().map(|r| r.id.clone()).collect(),
        };
        let mut at = 0;
        while at < gone.len() {
            let of = |r: &&Running| r.parent.as_ref() == Some(&gone[at]) && !gone.contains(&r.id);
            let more: Vec<Id> = self.crowd.iter().filter(of).map(|r| r.id.clone()).collect();
            gone.extend(more);
            at += 1;
        }
        for id in gone.iter().rev() {
            let Some(i) = self.crowd.iter().position(|r| r.id == *id) else {
                continue;
            };
            let r = self.crowd.remove(i);
            if let Some((question, _)) = r.ask {
                self.send(Out::Body {
                    helper: None,
                    body: Body::Expired { question },
                });
            }
            if let Some((step, begun)) = r.step {
                let ms = begun.elapsed().as_millis() as u64;
                let (output, full) = (None, None);
                self.of(
                    id,
                    Body::StepDone {
                        step,
                        ok: false,
                        ms,
                        output,
                        full,
                        code: None,
                    },
                );
            }
            if r.begun {
                self.ended(id, HelperEnd::Stopped, None);
            }
        }
    }
}
