//! Where a chat can be cut: what stays in it, what the agent still knows there, and what doesn't go back. Only reads.
//! `task/back.rs` does it, and `branch.rs` makes a new chat from the first part.

use crate::problem;
use protocol::*;
use store::Extra;

/// The first part of a chat, made whole.
#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    /// The last event in it. 0: nothing.
    pub upto: u64,
    pub turn: u32,
    /// What was open there ends with these.
    pub closing: Vec<Body>,
    /// Who worked at that moment.
    pub agent: AgentKind,
    pub account: Id,
    pub model: Option<String>,
    pub effort: Option<Effort>,
    pub context: Option<Context>,
    /// The steps that are in it.
    pub steps: Vec<Id>,
    /// The agent goes back itself: its chat, and its own number of the place.
    pub cut: Option<(String, String)>,
    /// What it's told with the next message, and the whole chat for a file when that is longer.
    pub words: Option<(String, Option<String>)>,
    pub forgets: Forgets,
}

/// What goes out of the chat.
#[derive(Debug, Clone, PartialEq)]
pub struct Rest {
    pub text: String,
    pub messages: u32,
    /// The files just before the message. None: they can't go back, and `stay` says why.
    pub commit: Option<String>,
    pub stay: Option<String>,
    pub notes: Vec<String>,
}

type Place<'a> = (
    &'a AgentKind,
    &'a Id,
    &'a Option<String>,
    &'a Option<Effort>,
    &'a Option<String>,
    &'a Option<String>,
    bool,
);

fn place(b: &Body) -> Option<Place<'_>> {
    match b {
        Body::Point {
            agent,
            account,
            model,
            effort,
            session,
            at,
            whole,
        } => Some((agent, account, model, effort, session, at, *whole)),
        _ => None,
    }
}

pub const NEW: &str = "The user goes on with a chat from here. You don't have your own copy of it, so this is what was said until now, as \
    Savrion saved it.";
const HALF: &str = "In between, this was said. It isn't in your own copy of the chat.";
/// When the files stayed as they are now, or a part of them.
pub const FILES: &str = "The user went back to an earlier moment of this chat, and the files didn't go back with it. So they can have \
    changes that you don't know of. Look at a file again before you change it.";

/// Everything before this message of the user, and what comes out of the chat with it.
pub fn before(events: &[Event], task: &Task, message: &Id) -> Result<(Part, Rest), Problem> {
    let own = |e: &Event| e.helper.is_none();
    let is = |e: &Event| matches!(&e.body, Body::User { id, .. } if id == message);
    let Some(i) = events.iter().position(|e| own(e) && is(e)) else {
        return Err(problem("This message isn't in this chat anymore.", None));
    };
    let (mut commit, mut point, mut start) = (None, None, i);
    while let Some(e) = start.checked_sub(1).map(|n| &events[n]) {
        match &e.body {
            Body::Snapshot { commit: c } => commit = commit.or(Some(c.clone())),
            Body::Point { .. } if point.is_none() => point = Some(&e.body),
            _ => break,
        }
        start -= 1;
    }
    let rest = &events[i..];
    let said = || {
        rest.iter()
            .filter(|e| own(e))
            .filter_map(|e| match &e.body {
                Body::User { text, .. } => Some(text),
                _ => None,
            })
    };
    let has = |f: fn(&Body) -> bool| rest.iter().any(|e| f(&e.body));
    let stay = if has(|b| matches!(b, Body::MergeDone { .. })) {
        Some("This work was merged after this message, so the files stay as they are now.")
    } else if has(|b| matches!(b, Body::Placed { .. })) {
        Some(
            "This task moved to another place after this message, so the files stay as they are now.",
        )
    } else if commit.as_deref().is_none_or(|c| c == crate::gitless::NONE) {
        Some("Savrion has no copy of the files from that moment, so they stay as they are now.")
    } else {
        None
    };
    let mut notes = vec![];
    let commits = rest
        .iter()
        .filter(|e| matches!(e.body, Body::Committed { .. }))
        .count();
    match commits {
        0 => {}
        1 => notes.push("1 commit from after this message stays in Git.".into()),
        n => notes.push(format!("{n} commits from after this message stay in Git.")),
    }
    let ran = |e: &&Event| matches!(&e.body, Body::StepStarted { step } if step.kind == StepKind::Command);
    match rest.iter().filter(ran).count() {
        0 => {}
        1 => notes
            .push("1 command ran after this message. What it did outside the files stays.".into()),
        n => notes.push(format!(
            "{n} commands ran after this message. What they did outside the files stays."
        )),
    }
    let rest = Rest {
        text: said().next().cloned().unwrap_or_default(),
        messages: said().count() as u32,
        commit: commit.filter(|_| stay.is_none()),
        stay: stay.map(Into::into),
        notes,
    };
    Ok((part(events, start, point.and_then(place), task), rest))
}

/// What a new chat begins with. None: all of it. The reply also says which files fit with it: the moment, or None for now.
pub fn until(
    events: &[Event],
    task: &Task,
    extra: &Extra,
    upto: Option<&Id>,
    works: bool,
) -> Result<(Part, Option<String>), Problem> {
    let now = || {
        let (session, at) = (extra.session.as_ref()?, extra.at.as_ref()?);
        let fits = at.1 && !works && !extra.is_old() && extra.cut.is_none();
        fits.then(|| Body::Point {
            agent: task.agent,
            account: task.account.clone(),
            model: task.model.clone(),
            effort: task.effort,
            session: Some(session.clone()),
            at: Some(at.0.clone()),
            whole: true,
        })
    };
    let own = |e: &&Event| e.helper.is_none();
    let Some(id) = upto else {
        let point = now();
        return Ok((
            part(events, events.len(), point.as_ref().and_then(place), task),
            None,
        ));
    };
    if events
        .iter()
        .filter(own)
        .any(|e| matches!(&e.body, Body::User { id: u, .. } if u == id))
    {
        let (part, rest) = before(events, task, id)?;
        return Ok((part, rest.commit));
    }
    let Some(i) = events.iter().position(|e| {
        e.helper.is_none() && matches!(&e.body, Body::Agent { id: a, .. } if a == id)
    }) else {
        return Err(problem("This message isn't in this chat anymore.", None));
    };
    let over = |b: &Body| {
        matches!(
            b,
            Body::TurnDone { .. } | Body::TurnStopped { .. } | Body::TurnFailed { .. }
        )
    };
    let more = |b: &Body| {
        matches!(
            b,
            Body::Agent { .. } | Body::StepStarted { .. } | Body::User { .. }
        )
    };
    let rest = || {
        events[i + 1..]
            .iter()
            .enumerate()
            .filter(|(_, e)| e.helper.is_none())
    };
    let next = rest().find(|(_, e)| over(&e.body) || more(&e.body));
    // It was the last thing of its turn, so the turn is whole in the new chat.
    let Some((n, _)) = next.filter(|(_, e)| over(&e.body)) else {
        return Ok((part(events, i + 1, None, task), None));
    };
    let end = i + 1 + n + 1;
    let after = &events[end..];
    let next = after
        .iter()
        .position(|e| e.helper.is_none() && matches!(e.body, Body::User { .. }));
    let Some(next) = next else {
        let point = now();
        return Ok((
            part(events, end, point.as_ref().and_then(place), task),
            None,
        ));
    };
    let near = after[..next]
        .iter()
        .rev()
        .take_while(|e| matches!(e.body, Body::Snapshot { .. } | Body::Point { .. }));
    let near: Vec<&Body> = near.map(|e| &e.body).collect();
    let commit = near.iter().find_map(|b| match b {
        Body::Snapshot { commit } => Some(commit.clone()),
        _ => None,
    });
    // Something else can have happened in between, such as a move to another agent. Then the place isn't this one.
    let plain = after[..next]
        .iter()
        .all(|e| !matches!(e.body, Body::Moved { .. } | Body::Back { .. }));
    let point = near.iter().find_map(|b| place(b)).filter(|p| plain && p.6);
    Ok((part(events, end, point, task), commit))
}

fn part(events: &[Event], end: usize, point: Option<Place>, task: &Task) -> Part {
    let (first, after) = events.split_at(end);
    let own = || first.iter().filter(|e| e.helper.is_none()).map(|e| &e.body);
    let moved = after.iter().find_map(|e| match &e.body {
        Body::Moved { from, .. } => Some(*from),
        _ => None,
    });
    let (agent, account, model, effort) = match &point {
        Some(p) => (*p.0, p.1.clone(), p.2.clone(), *p.3),
        None if moved.is_some_and(|m| m != task.agent) => {
            (moved.unwrap_or(task.agent), Id::new(), None, None)
        }
        None => (
            task.agent,
            task.account.clone(),
            task.model.clone(),
            task.effort,
        ),
    };
    let said = own().any(|b| matches!(b, Body::User { .. } | Body::Agent { .. }));
    // Claude puts its newest messages behind a summary. So a place from before one can come with a summary of what came later.
    let summed = agent == AgentKind::Claude
        && after
            .iter()
            .any(|e| e.helper.is_none() && matches!(e.body, Body::Compacted {}));
    let cut = point
        .filter(|_| !summed && said)
        .and_then(|p| Some(((p.4.clone()?, p.5.clone()?), p.6)));
    let began = first
        .iter()
        .rposition(|e| matches!(e.body, Body::TurnStarted {}));
    // The last thing before this message was a move. What the agent got with it then goes along again.
    let moved = own()
        .rev()
        .take_while(|b| !matches!(b, Body::User { .. }))
        .find_map(|b| match b {
            Body::Moved { handover, .. } => Some(handover.clone()),
            _ => None,
        });
    let (cut, words, forgets) = match (cut, moved) {
        _ if !said => (None, None, Forgets::Fresh),
        (Some((cut, true)), None) => (Some(cut), None, Forgets::Cut),
        // The agent can only go back to before this turn. The message that began it stands just before its start.
        (Some((cut, false)), None) => {
            let from = began.unwrap_or(0);
            let from = first[..from]
                .iter()
                .rposition(|e| matches!(e.body, Body::User { .. }))
                .unwrap_or(from);
            let (words, all) = crate::lost::words(&first[from..]);
            (
                Some(cut),
                Some((format!("{HALF}{words}\n"), all)),
                Forgets::Cut,
            )
        }
        (_, Some(handover)) => (None, Some((handover, None)), Forgets::Told),
        (None, None) => {
            let (words, all) = crate::lost::words(first);
            (None, Some((format!("{NEW}{words}\n"), all)), Forgets::Told)
        }
    };
    Part {
        upto: first.last().map_or(0, |e| e.seq),
        turn: first.last().map_or(0, |e| e.turn),
        closing: closing(first),
        agent,
        account,
        model,
        effort,
        context: own().rev().find_map(|b| match b {
            Body::ContextSize { context } => Some(*context),
            _ => None,
        }),
        steps: own()
            .filter_map(|b| match b {
                Body::StepDone { step, .. } | Body::CheckDone { step, .. } => Some(step.id.clone()),
                _ => None,
            })
            .collect(),
        cut,
        words,
        forgets,
    }
}

/// Ends what goes on at the end of this part, so nothing in it seems to work forever.
fn closing(first: &[Event]) -> Vec<Body> {
    let mut all = vec![];
    let began = first
        .iter()
        .rposition(|e| matches!(e.body, Body::TurnStarted {}));
    let over = |b: &Body| {
        matches!(
            b,
            Body::TurnDone { .. } | Body::TurnStopped { .. } | Body::TurnFailed { .. }
        )
    };
    let open = began.filter(|b| !first[*b..].iter().any(|e| over(&e.body)));
    let (mut asked, mut helpers): (Vec<&Id>, Vec<&Id>) = (vec![], vec![]);
    for e in first {
        match &e.body {
            Body::Asked { question } => asked.push(&question.id),
            Body::Reopened { question, .. } => asked.push(question),
            Body::Answered { question, .. } | Body::Expired { question } => {
                asked.retain(|q| *q != question)
            }
            Body::HelperStarted { id, .. } => helpers.push(id),
            Body::HelperDone { id, .. } => helpers.retain(|h| *h != id),
            _ => {}
        }
    }
    all.extend(asked.into_iter().map(|q| Body::Expired {
        question: q.clone(),
    }));
    all.extend(helpers.into_iter().map(|id| Body::HelperDone {
        id: id.clone(),
        ok: false,
        end: Some(HelperEnd::Stopped),
        why: None,
    }));
    if let Some(began) = open {
        let at = |e: Option<&Event>| e.and_then(|e| crate::time::millis(&e.at)).unwrap_or(0);
        let ms = at(first.last()).saturating_sub(at(first.get(began)));
        all.push(Body::TurnStopped {
            ms,
            text: Some("The chat was cut off here.".into()),
        });
    }
    all
}

/// Nothing was said since the user went back, so this chat has nothing that the kept one doesn't have. Gives that one.
pub fn nothing_new(events: &[Event], task: &Task) -> Option<Id> {
    let back = events
        .iter()
        .rposition(|e| matches!(e.body, Body::Back { .. }))?;
    let Body::Back {
        kept: Some(kept),
        brought: false,
        ..
    } = &events[back].body
    else {
        return None;
    };
    let quiet = |b: &Body| {
        matches!(
            b,
            Body::Snapshot { .. } | Body::SettingChanged { .. } | Body::Point { .. }
        )
    };
    let same = events[back + 1..].iter().all(|e| quiet(&e.body)) && task.queue.is_empty();
    (same && task.kept.iter().any(|k| k.id == *kept)).then(|| kept.clone())
}

/// What was said since this chat began to differ from the others: how many messages, and the first one.
pub fn newer(events: &[Event], task: &Task) -> (u32, String) {
    let back = events
        .iter()
        .rposition(|e| matches!(e.body, Body::Back { .. }))
        .map_or(0, |b| b + 1);
    let said: Vec<&String> = events[back..]
        .iter()
        .filter(|e| e.helper.is_none())
        .filter_map(|e| match &e.body {
            Body::User { text, .. } => Some(text),
            _ => None,
        })
        .chain(task.queue.iter().map(|q| &q.text))
        .collect();
    (
        said.len() as u32,
        said.first().map(|t| t.to_string()).unwrap_or_default(),
    )
}

/// The first words, for a list.
pub fn short(text: &str) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    match line.char_indices().nth(200) {
        Some((end, _)) => format!("{}…", &line[..end]),
        None => line,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn task(agent: AgentKind) -> Task {
        serde_json::from_value(serde_json::json!({
            "id": "t", "project": "p", "chat": "c", "title": "T", "agent": agent, "model": null, "effort": null,
            "setting": "ask_me", "state": "done", "since": "2026-12-14T13:19:08Z", "created": "2026-12-14T13:19:08Z",
            "lines": { "files": 0, "added": 0, "removed": 0 }, "queue": [], "seq": 0
        }))
        .unwrap()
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
    fn says(id: &str) -> Body {
        Body::User {
            id: id.into(),
            text: id.into(),
            files: vec![],
        }
    }
    fn at(agent: AgentKind, place: &str, whole: bool) -> Body {
        let (session, at) = (Some("s".into()), Some(place.into()));
        Body::Point {
            agent,
            account: Id::new(),
            model: None,
            effort: None,
            session,
            at,
            whole,
        }
    }
    fn saved() -> Body {
        Body::Snapshot {
            commit: "before".into(),
        }
    }

    #[test]
    fn a_summary_afterwards_means_that_claude_is_told_and_codex_goes_back() {
        for (agent, forgets) in [
            (AgentKind::Claude, Forgets::Told),
            (AgentKind::Codex, Forgets::Cut),
        ] {
            let events = chat(vec![
                says("one"),
                Body::TurnStarted {},
                at(agent, "7", true),
                saved(),
                says("two"),
                Body::Compacted {},
            ]);
            let (part, rest) = before(&events, &task(agent), &"two".into()).unwrap();
            assert_eq!((part.upto, part.forgets, rest.messages), (2, forgets, 1));
            assert_eq!(rest.commit.as_deref(), Some("before"));
            assert!(
                matches!(part.closing[..], [Body::TurnStopped { .. }]),
                "the turn that was open there ends"
            );
        }
    }

    #[test]
    fn commits_and_commands_after_the_message_are_named() {
        let commit = Body::Committed {
            commit: "c".into(),
            branch: "main".into(),
            message: "M".into(),
            lines: Lines::default(),
        };
        let events = chat(vec![says("one"), saved(), says("two"), commit]);
        let (_, rest) = before(&events, &task(AgentKind::Codex), &"two".into()).unwrap();
        assert_eq!((rest.notes.len(), rest.stay), (1, None));
        assert!(rest.notes[0].contains("stays in Git"), "{:?}", rest.notes);
        assert!(before(&events, &task(AgentKind::Codex), &"three".into()).is_err());
    }

    #[test]
    fn the_first_message_begins_fresh() {
        let events = chat(vec![saved(), says("one"), says("two")]);
        let (part, rest) = before(&events, &task(AgentKind::Claude), &"one".into()).unwrap();
        assert_eq!(
            (part.upto, part.forgets, part.words, rest.messages),
            (0, Forgets::Fresh, None, 2)
        );
    }
}
