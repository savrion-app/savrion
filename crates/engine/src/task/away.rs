//! In Full access nothing stands still for an answer. A question still shows, and after a while without the user the agent
//! hears that it decides itself. A plan does wait, also one that is missing: whoever chose Plan first wants to read it.

use super::*;

/// How long a question waits. The test agent can be told another time.
const WAIT: u64 = 60_000;

/// What the agent hears. Also when it wants something that only the user has.
const DECIDE: &str = "The user is away, so decide this yourself. Take what is easiest to change later, go on, and name the \
    choice and why at the end of your answer. If it needs something that only the user can do or know, such as signing in, a \
    password or paying, don't make anything up: work around it, and name it at the end of your answer under the heading \
    Left for you.";

#[derive(Default)]
pub struct Away {
    /// The question that shows now.
    question: Id,
    /// None: it waits for the user.
    at: Option<Instant>,
}

impl Worker {
    /// When the question that shows now is answered without the user. Goes on counting only as long as nothing changed.
    pub(super) fn away_at(&mut self) -> Option<Instant> {
        let first = self.questions.first();
        let first = first.map(|q| {
            (
                q.id.clone(),
                q.kind == QuestionKind::Choice && !crate::plan::unsure(q),
            )
        });
        let counts =
            |choice| choice && self.task.setting == Setting::OnItsOwn && self.task.capped.is_none();
        match first {
            Some((id, choice)) if counts(choice) => {
                if self.away.question != id {
                    self.away = Away {
                        question: id.clone(),
                        at: None,
                    };
                    // Someone who just took an answer back is there.
                    if self.reopened.as_ref() != Some(&id) && !self.e.allowed.waits() {
                        let ms = match self.e.fake {
                            true => std::env::var("SAVRION_FAKE_AWAY")
                                .ok()
                                .and_then(|t| t.parse().ok())
                                .unwrap_or(WAIT),
                            false => WAIT,
                        };
                        self.away.at = Some(Instant::now() + Duration::from_millis(ms));
                        self.add(
                            None,
                            Body::Waits {
                                question: id,
                                until: Some(time::after(ms)),
                            },
                        );
                    }
                }
            }
            Some(_) => self.stay(),
            None => self.away = Away::default(),
        }
        self.away.at
    }

    /// The user is there, or chose a setting that asks.
    fn stay(&mut self) {
        if self.away.at.take().is_some() {
            let question = self.away.question.clone();
            self.add(
                None,
                Body::Waits {
                    question,
                    until: None,
                },
            );
        }
    }

    pub(super) fn wait_for_me(&mut self, question: &Id) {
        if self.away.question == *question {
            self.stay();
        }
    }

    pub(super) fn decide_yourself(&mut self) {
        self.away.at = None;
        let Some(q) = self.questions.first().cloned() else {
            return;
        };
        let offers = |id: &str| {
            q.parts
                .first()
                .is_some_and(|p| p.answers.iter().any(|a| a.id == id))
        };
        let choose = |id: &str| {
            q.parts
                .iter()
                .map(|_| Given {
                    answers: vec![id.into()],
                    text: None,
                })
                .collect()
        };
        let setup = self
            .task
            .setup
            .as_ref()
            .and_then(|s| s.ask.as_ref())
            .filter(|a| a.question == q.id);
        let given: Vec<Given> = match setup {
            // The agent can do the same itself in this setting. Code of someone else is another matter.
            Some(a) if a.pull.is_none() => choose("once"),
            Some(_) => choose("skip"),
            // A tool wants something of the user, and nobody makes that up.
            None if offers(agents::TO_NOBODY) => choose(agents::TO_NOBODY),
            None => q
                .parts
                .iter()
                .map(|_| Given {
                    answers: vec![],
                    text: Some(DECIDE.into()),
                })
                .collect(),
        };
        if let Err(p) = self.answer_by(q.id, given, AWAY) {
            self.add(None, Body::Note { text: p.text });
        }
    }
}
