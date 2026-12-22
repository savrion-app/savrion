//! A question on the side: about a chat, without disturbing it. A temporary copy of the agent's own chat answers it, once,
//! and is gone after that. The chat itself doesn't hear of it, and the agent's program doesn't keep it.
//!
//! Only for agents whose program officially has such a copy: Claude Code (`--fork-session` with
//! `--no-session-persistence`) and Codex (`thread/fork` with `ephemeral`). It starts with the same model, effort and tools
//! as the chat, because then the agent's company still knows the chat from just before (its cache) and most of it counts
//! for little. So the tools aren't taken away: each step comes by here, and only reading in the project is allowed.
//!
//! The copy ends where the last turn was over. A turn that goes on now is never read halfway from the agent's own file:
//! what was said and done in it goes along as text.

use crate::back;
use crate::engine::{Asker, Engine, blocking, disk};
use crate::hub::{Window, busy, lock};
use crate::rules::{Place, Verdict, decide};
use crate::{allow, lost, problem, task};
use agents::{In, Out, Session, one_line};
use protocol::*;
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use store::Extra;
use tokio::sync::Notify;

/// How often it looks if somebody still waits for the answer.
const LOOK: Duration = Duration::from_secs(1);
/// So many of the last steps of the turn that goes on are named.
const STEPS: usize = 40;

const RULES: &str = "The user asks you something on the side. You are a temporary copy of this chat, and the work goes on \
    without you. Answer only the question below, short and in plain words. Use what you know from this chat. You can read \
    files of the project when you need to. Change nothing, run no commands, start no subagents, and don't go on with the \
    work or the plan: every such step is refused.";
const NO: &str = "This is only a question on the side: you can read files of the project and nothing else. Answer with \
    what you know.";

/// The questions that are being answered now.
#[derive(Default)]
pub struct Asides(Mutex<HashMap<Id, Now>>);

struct Now {
    task: Id,
    agent: AgentKind,
    stop: Arc<Notify>,
}

impl Asides {
    pub fn stop(&self, id: &Id) {
        if let Some(now) = lock(&self.0).get(id) {
            now.stop.notify_one();
        }
    }

    /// The task of one that this agent answers now: its program can't be replaced then.
    pub fn with(&self, agent: AgentKind) -> Option<Id> {
        let all = lock(&self.0);
        let one = all.values().find(|n| n.agent == agent);
        one.map(|n| n.task.clone())
    }
}

/// Takes it off the list, however it ends.
struct Listed<'a>(&'a Asides, Id);
impl Drop for Listed<'_> {
    fn drop(&mut self) {
        lock(&self.0.0).remove(&self.1);
    }
}

pub fn can(agent: AgentKind) -> bool {
    matches!(
        agent,
        AgentKind::Claude | AgentKind::Codex | AgentKind::Fake
    )
}

pub struct Question {
    pub id: Id,
    pub task: Id,
    pub text: String,
    /// What was asked and answered on the side before this.
    pub before: Vec<AsideSaid>,
}

/// What the copy begins with.
#[derive(Debug, PartialEq)]
struct Origin {
    /// The agent's own chat and its place in it. None: it can't go there, and `words` has all of it.
    cut: Option<(String, String)>,
    words: String,
}

pub async fn ask(e: Arc<Engine>, q: Question, to: Asker) {
    let window = to.window.clone();
    to.reply(answer(&e, q, &window).await);
}

async fn answer(e: &Arc<Engine>, q: Question, window: &Arc<Window>) -> Result<Reply, Problem> {
    let gone = || problem("This task is gone.", None);
    let task = e.hub.task(&q.task).ok_or_else(gone)?;
    let extra = lock(&e.extras).get(&q.task).cloned().ok_or_else(gone)?;
    if task.deleted.is_some() {
        return Err(problem("This task is deleted. Bring it back first.", None));
    }
    if !can(task.agent) {
        let name = agents::name(task.agent);
        return Err(problem(
            &format!("{name} can't answer something on the side."),
            None,
        ));
    }
    if !extra.copy.is_dir() {
        let text = "The folder of this task isn't there anymore, so nothing can be asked about it.";
        return Err(problem(text, None));
    }
    if q.text.trim().is_empty() {
        return Err(problem("The question is empty.", None));
    }
    if e.caps.reached(e, &task).is_some() {
        let text = "You are at a limit that you set yourself, so nothing new starts. You can change it in Settings, Usage.";
        return Err(problem(text, None));
    }
    let stop = Arc::new(Notify::new());
    let now = Now {
        task: task.id.clone(),
        agent: task.agent,
        stop: stop.clone(),
    };
    lock(&e.asides.0).insert(q.id.clone(), now);
    let _listed = Listed(&e.asides, q.id.clone());
    // After it's in the list, so that an update that begins just now sees it.
    if e.updates.any() == Some(task.agent) {
        let name = agents::name(task.agent);
        let text = format!("{name} is being updated. Ask it again when that's done.");
        return Err(problem(&text, None));
    }

    let (reads, t, x) = (e.clone(), task.clone(), extra.clone());
    let mut from = blocking(move || {
        let (events, _) = reads.store.read(&t.chat, None, u32::MAX).map_err(disk)?;
        begins(&events, &t, &x)
    })
    .await?;
    loop {
        let one = One {
            e,
            task: &task,
            extra: &extra,
            q: &q,
            window,
        };
        match one.run(&from, &stop).await {
            // The agent can't find that place anymore. Then all of it goes along as text, once.
            Err(p) if p.kind == ProblemKind::ChatLost && from.cut.is_some() => {
                let (reads, t) = (e.clone(), task.clone());
                from = blocking(move || {
                    let (events, _) = reads.store.read(&t.chat, None, u32::MAX).map_err(disk)?;
                    Ok(all(&events))
                })
                .await?;
            }
            // What went wrong is in the words of the agent, and those can have a password in them.
            Err(mut p) => {
                p.text = e.store.hidden(&task.chat, &p.text);
                p.detail = p.detail.map(|d| e.store.hidden(&task.chat, &d));
                return Err(p);
            }
            done => return done,
        }
    }
}

/// Where the copy begins, and what it hasn't got from there.
fn begins(events: &[Event], task: &Task, x: &Extra) -> Result<Origin, Problem> {
    let spoke = |e: &Event| matches!(e.body, Body::User { .. } | Body::Agent { .. });
    if !events.iter().any(spoke) {
        return Err(problem("Nothing was said in this chat yet.", None));
    }
    if !busy(task.state) && task.state != TaskState::Question {
        let (part, _) = back::until(events, task, x, None, false)?;
        if let Some(cut) = part.cut {
            let words = part.words.map(|w| w.0).unwrap_or_default();
            return Ok(Origin {
                cut: Some(cut),
                words,
            });
        }
        return Ok(all(events));
    }
    // It works. The last place that the agent told is just before the message that this turn began with.
    let own = |e: &Event| e.helper.is_none();
    let at = events
        .iter()
        .rposition(|e| own(e) && matches!(e.body, Body::Point { whole: true, .. }));
    let Some((
        i,
        Body::Point {
            agent,
            account,
            session: Some(session),
            at: Some(at),
            ..
        },
    )) = at.map(|i| (i, &events[i].body))
    else {
        return Ok(all(events));
    };
    let since = &events[i + 1..];
    // Something else happened to the agent's own chat meanwhile, so that place may not be there or not mean the same.
    let other = |e: &Event| {
        matches!(
            e.body,
            Body::Moved { .. } | Body::Back { .. } | Body::Compacted {}
        )
    };
    let same =
        *agent == task.agent && *account == task.account && x.session.as_ref() == Some(session);
    if !same || since.iter().any(|e| own(e) && other(e)) {
        return Ok(all(events));
    }
    let words = format!(
        "Since then the work went on, and this isn't in your own copy of the chat:{}{}\n",
        lost::words(since).0,
        steps(since)
    );
    let cut = Some((session.clone(), at.clone()));
    Ok(Origin { cut, words })
}

/// The whole chat as text, for when the agent has no place to begin from.
fn all(events: &[Event]) -> Origin {
    let began = events
        .iter()
        .rposition(|e| matches!(e.body, Body::TurnStarted {}));
    let over = |b: &Body| {
        matches!(
            b,
            Body::TurnDone { .. } | Body::TurnStopped { .. } | Body::TurnFailed { .. }
        )
    };
    let now = began.filter(|i| !events[*i..].iter().any(|e| over(&e.body)));
    let doing = now.map(|i| steps(&events[i..])).unwrap_or_default();
    let (words, longer) = lost::words(events);
    let more = longer.map_or("", |_| "\n\nThat isn't all of it. Say so when the answer could be in the part that is left out.");
    Origin {
        cut: None,
        words: format!("This is the chat so far, as Savrion saved it.{words}{doing}{more}\n"),
    }
}

/// What the agent did in a turn that goes on, each step on a line.
fn steps(events: &[Event]) -> String {
    let done = |id: &Id| {
        let end = events.iter().find_map(|e| match &e.body {
            Body::StepDone { step, ok, .. } if step.id == *id => Some(*ok),
            _ => None,
        });
        end.map_or("still running", |ok| if ok { "done" } else { "failed" })
    };
    let all: Vec<String> = events
        .iter()
        .filter(|e| e.helper.is_none())
        .filter_map(|e| match &e.body {
            Body::StepStarted { step } => Some(format!(
                "\n- {:?}: {} ({})",
                step.kind,
                one_line(&step.title),
                done(&step.id)
            )),
            _ => None,
        })
        .collect();
    if all.is_empty() {
        return String::new();
    }
    let from = all.len().saturating_sub(STEPS);
    format!("\n\nThe last steps of the work:{}", all[from..].concat())
}

/// What the copy is asked.
fn message(from: &Origin, q: &Question) -> String {
    let mut text = format!("{RULES}\n\n{}", from.words);
    for (i, s) in q.before.iter().enumerate() {
        if i == 0 {
            text += "\nThis was asked on the side before:\n";
        }
        text += &format!(
            "\nThe user asked:\n{}\n\nThe answer was:\n{}\n",
            agents::fenced(&s.question),
            agents::fenced(&s.answer)
        );
    }
    text + &format!("\nThe user's question on the side:\n{}", q.text.trim())
}

/// Only reading, only in the project, and not what looks like a key or a password.
fn allows(copy: &Path, task: &Task, step: &Step, place: Place) -> bool {
    let clear = allow::judge(
        (copy, task.works),
        task.agent,
        step,
        place,
        |_| true,
        |_| true,
    )
    .risk
    .is_none();
    step.kind == StepKind::Read
        && place == Place::Inside
        && decide(Setting::PlanFirst, step.kind, place, clear) == Verdict::Allow
}

struct One<'a> {
    e: &'a Arc<Engine>,
    task: &'a Task,
    extra: &'a Extra,
    q: &'a Question,
    window: &'a Arc<Window>,
}

impl One<'_> {
    async fn run(&self, from: &Origin, stop: &Notify) -> Result<Reply, Problem> {
        let (mut agent, pass) = self.start(from).await?;
        let mut use_ = Used::default();
        let done = self
            .listen(&mut agent, message(from, self.q), stop, &mut use_)
            .await;
        // Dropping it ends the agent with everything it started.
        drop(agent);
        drop(pass);
        self.count(&use_);
        done.map(|text| Reply::Aside {
            text,
            input: use_.input,
            cached: use_.cached,
            output: use_.output,
        })
    }

    async fn start(&self, from: &Origin) -> Result<(Session, Option<::connect::Pass>), Problem> {
        let mut how = task::start_of(self.e, self.task, self.extra);
        how.aside = true;
        // The agent asks about each step with every setting, and here only `allows` answers. So it keeps the one of the
        // chat: with Full access the instructions of the agent are others, and then nothing of the chat would be reused.
        // Plan first would make a plan instead of an answer.
        if how.setting == Setting::PlanFirst {
            how.setting = Setting::AskMe;
        }
        if let Some((session, at)) = &from.cut {
            (how.resume, how.fork, how.at) = (Some(session.clone()), true, Some(at.clone()));
        }
        let kind = self.e.plays(self.task.agent);
        if let Some(p) = self.e.own.refuse(self.task.agent) {
            return Err(p);
        }
        let account = self.e.accounts.find(self.task.agent, &self.task.account)?;
        if let Some(one) = &account {
            how.env.extend(agents::account_env(one.agent, &one.folder));
        }
        let model = how.model.clone();
        let (through, pass) =
            crate::connect::way_of(self.e, self.task.agent, model.as_deref()).await?;
        let (e, task) = (self.e.clone(), self.task.clone());
        let how = blocking(move || {
            let mut how = how;
            let project = match task.works {
                WorksIn::Alone => None,
                _ => Some(
                    e.hub
                        .project(&task.project)
                        .ok_or_else(|| problem("This project is gone.", None))?,
                ),
            };
            task::outfit(&e, &task, project, account, &mut how)?;
            how.plugs.through = through;
            Ok(how)
        })
        .await?;
        let subagents = self.task.subagent_model.clone();
        let agent = agents::start_with_subagent_model(kind, how, subagents).await?;
        Ok((agent, pass))
    }

    /// Until it answered. Ok: what it said, all of it.
    async fn listen(
        &self,
        agent: &mut Session,
        text: String,
        stop: &Notify,
        used: &mut Used,
    ) -> Result<String, Problem> {
        let (e, chat) = (self.e, &self.task.chat);
        let id = agents_id(&self.q.id);
        let _ = agent.tx.send(In::Send {
            id,
            text,
            files: vec![],
            when: When::Now,
        });
        let mut said: Vec<String> = vec![];
        // The text that comes now: which one, and the end of it that could be the beginning of a secret.
        let mut live: Option<(Id, String)> = None;
        let tell = |add: String, doing: Option<String>| {
            if !add.is_empty() || doing.is_some() {
                self.window.change(Change::Aside {
                    id: self.q.id.clone(),
                    add,
                    doing,
                });
            }
        };
        let mut look = tokio::time::interval(LOOK);
        loop {
            let out = tokio::select! {
                out = agent.rx.recv() => out.unwrap_or(Out::Gone { problem: None }),
                _ = stop.notified() => return Err(problem("You stopped this.", None)),
                _ = look.tick() => {
                    let there = e.hub.task(&self.task.id).is_some_and(|t| t.deleted.is_none());
                    if !there || !e.hub.has_window(self.window) {
                        return Err(problem("Nobody waits for this answer anymore.", None));
                    }
                    continue;
                }
            };
            match out {
                Out::Step {
                    ask,
                    step,
                    place,
                    also,
                    ..
                } => {
                    let copy = &self.extra.copy;
                    let fine = allows(copy, self.task, &step, place)
                        && also.iter().all(|(s, p)| allows(copy, self.task, s, *p));
                    let _ = agent.tx.send(match fine {
                        true => In::Allow { ask },
                        false => In::Deny {
                            ask,
                            why: NO.into(),
                        },
                    });
                }
                Out::Ask { ask, .. } => {
                    let _ = agent.tx.send(In::Deny {
                        ask,
                        why: NO.into(),
                    });
                }
                Out::Delta {
                    id,
                    kind: DeltaKind::Text,
                    add,
                } => {
                    if live.as_ref().is_none_or(|l| l.0 != id) {
                        if !said.is_empty() {
                            tell("\n\n".into(), None);
                        }
                        live = Some((id, String::new()));
                    }
                    if let Some((_, text)) = &mut live {
                        text.push_str(&add);
                        tell(e.store.hidden_live(chat, text), None);
                    }
                }
                Out::Used { tokens, cost } => (used.now, used.cost_now) = (tokens, cost),
                Out::Body { helper: None, body } => match body {
                    Body::Agent { text, .. } => {
                        // The rest of it, or all of it when the agent didn't tell it in pieces.
                        let rest = match live.take() {
                            Some((_, rest)) => e.store.hidden(chat, &rest),
                            None if said.is_empty() => e.store.hidden(chat, &text),
                            None => format!("\n\n{}", e.store.hidden(chat, &text)),
                        };
                        tell(rest, None);
                        said.push(e.store.hidden(chat, &text));
                    }
                    Body::StepStarted { step } => {
                        tell(String::new(), Some(e.store.hidden(chat, &step.title)))
                    }
                    Body::Usage {
                        input,
                        cached,
                        output,
                        cost,
                    } => {
                        used.input += input;
                        used.cached += cached;
                        used.output += output;
                        used.cost = cost.map_or(used.cost, |c| Some(used.cost.unwrap_or(0.0) + c));
                        used.now = 0;
                    }
                    Body::TurnDone { .. } if said.is_empty() => {
                        return Err(problem("The agent gave no answer.", None));
                    }
                    Body::TurnDone { .. } => return Ok(said.join("\n\n")),
                    Body::TurnFailed { problem } => return Err(problem),
                    Body::TurnStopped { text, .. } => {
                        return Err(problem("The agent stopped before it answered.", text));
                    }
                    _ => {}
                },
                Out::Gone { problem: p } => {
                    return Err(p.unwrap_or_else(|| {
                        problem("The agent stopped before it answered.", None)
                    }));
                }
                _ => {}
            }
        }
    }

    /// What it used counts with the chat that it was about, for the page about use and for the limits of the user. Only the
    /// numbers are kept.
    fn count(&self, used: &Used) {
        let body = used.body();
        if let Some(body) = body {
            let task = self.task.id.clone();
            self.e.call(
                Call::TaskAsideUsed {
                    task,
                    agent: self.task.agent,
                    body,
                },
                crate::engine::nobody(),
            );
        }
    }
}

/// The agent wants a number of its own for each message.
fn agents_id(id: &Id) -> Id {
    format!("aside-{id}")
}

#[derive(Default)]
struct Used {
    input: u64,
    cached: u64,
    output: u64,
    cost: Option<f64>,
    /// Said halfway. It only counts when the end never came.
    now: u64,
    cost_now: Option<f64>,
}

impl Used {
    fn body(&self) -> Option<Body> {
        let half = self.now > 0;
        let (input, cost) = match half {
            true => (self.input + self.now, self.cost_now.or(self.cost)),
            false => (self.input, self.cost),
        };
        (input + self.cached + self.output > 0).then_some(Body::Usage {
            input,
            cached: self.cached,
            output: self.output,
            cost,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_agents_with_a_copy_that_isnt_kept_can() {
        assert!(can(AgentKind::Claude) && can(AgentKind::Codex));
        let other = AgentKind::Acp(AcpId::new("other").unwrap());
        assert!(!can(AgentKind::OpenCode) && !can(other));
    }

    fn task() -> Task {
        serde_json::from_value(serde_json::json!({
            "id": "t", "project": "p", "chat": "c", "title": "T", "agent": "claude", "model": null, "effort": null,
            "setting": "on_its_own", "state": "working", "since": "", "created": "",
            "lines": { "files": 0, "added": 0, "removed": 0 }, "queue": [], "seq": 0
        }))
        .unwrap()
    }
    fn step(kind: StepKind, title: &str) -> Step {
        Step {
            id: title.into(),
            kind,
            title: title.into(),
            why: None,
            file: None,
            diff: None,
            more: vec![],
        }
    }

    #[test]
    fn it_only_reads_and_only_in_the_project_also_with_full_access() {
        let (dir, task) = (tempfile::tempdir().unwrap(), task());
        let may = |kind, title: &str, place| allows(dir.path(), &task, &step(kind, title), place);
        assert!(may(StepKind::Read, "src/cart.js", Place::Inside));
        assert!(!may(StepKind::Read, "C:/other/notes.txt", Place::Outside));
        assert!(!may(StepKind::Read, "src/cart.js", Place::Unknown));
        assert!(!may(StepKind::Edit, "src/cart.js", Place::Inside));
        assert!(!may(StepKind::Command, "git status", Place::Inside));
    }

    fn chat(all: Vec<Body>) -> Vec<Event> {
        let one = |(n, body)| Event {
            v: 1,
            seq: n as u64 + 1,
            at: "2026-12-14T13:19:08Z".into(),
            task: "t".into(),
            chat: "c".into(),
            turn: 1,
            helper: None,
            body,
        };
        all.into_iter().enumerate().map(one).collect()
    }
    fn says(text: &str) -> Body {
        Body::User {
            id: text.into(),
            text: text.into(),
            files: vec![],
        }
    }

    /// The agent's own file is never read in the middle of a turn: what happened in it goes along as text.
    #[test]
    fn while_it_works_the_copy_ends_before_this_turn() {
        let point = Body::Point {
            agent: AgentKind::Claude,
            account: Id::new(),
            model: None,
            effort: None,
            session: Some("s".into()),
            at: Some("place".into()),
            whole: true,
        };
        let events = chat(vec![
            says("FIRST"),
            point,
            says("SECOND"),
            Body::TurnStarted {},
            Body::StepStarted {
                step: step(StepKind::Command, "npm test"),
            },
        ]);
        let x = Extra {
            session: Some("s".into()),
            ..Extra::default()
        };
        let from = begins(&events, &task(), &x).unwrap();
        assert_eq!(from.cut, Some(("s".into(), "place".into())));
        assert!(from.words.contains("SECOND") && !from.words.contains("FIRST"));
        assert!(from.words.contains("npm test (still running)"));
        // Without that place, or in another chat of the agent, all of it goes along instead.
        let elsewhere = begins(&events, &task(), &Extra::default()).unwrap();
        assert_eq!(elsewhere.cut, None);
        assert!(elsewhere.words.contains("FIRST") && elsewhere.words.contains("SECOND"));
        assert!(begins(&[], &task(), &x).is_err(), "nothing was said yet");
    }
}
