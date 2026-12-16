//! What tasks used in the last days, from the chats on this computer. Nothing is counted apart, so it also knows what
//! happened before this page existed.

use crate::engine::{Engine, disk};
use crate::time;
use protocol::*;
use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::time::{Duration, SystemTime};

const HOUR: u64 = 3_600_000;
/// A line about use is short. A longer one is a step with its output, and that isn't read as JSON at all.
const SHORT: usize = 4096;

type Key = (AgentKind, Option<String>, u64);

#[derive(Default)]
struct Sum {
    rows: HashMap<Key, UsageRow>,
    limits: HashMap<(AgentKind, Id, String, u64), f32>,
}

pub fn read(e: &Engine, days: u32) -> Result<Reply, Problem> {
    let span = u64::from(days.max(1)) * 24 * HOUR;
    let from = time::millis(&time::now()).unwrap_or(0).saturating_sub(span);
    let (mut rows, mut limits) = (vec![], HashMap::new());
    let tasks = e.store.tasks().map_err(disk)?;
    // What the user went back from was used too.
    fn chats(t: &Task) -> impl Iterator<Item = (&Task, &Id)> {
        std::iter::once(&t.chat)
            .chain(t.kept.iter().map(|k| &k.id))
            .map(move |c| (t, c))
    }
    for (task, id) in tasks.iter().flat_map(|(t, _)| chats(t)) {
        let file = e.data.join("chats").join(id).join("events.jsonl");
        // Nothing was said in this chat in those days.
        let old = SystemTime::now() - Duration::from_millis(span);
        if std::fs::metadata(&file)
            .and_then(|m| m.modified())
            .is_ok_and(|at| at < old)
        {
            continue;
        }
        let sum = chat(&file, task, id, from);
        rows.extend(sum.rows.into_values());
        for (key, used) in sum.limits {
            let most: &mut f32 = limits.entry(key).or_default();
            *most = most.max(used);
        }
    }
    rows.sort_by(|a: &UsageRow, b| (a.hour, &a.task).cmp(&(b.hour, &b.task)));
    let mut limits: Vec<UsageLimit> = limits
        .into_iter()
        .map(|((agent, account, name, hour), used)| UsageLimit {
            agent,
            account,
            name,
            hour,
            used,
        })
        .collect();
    limits.sort_by(|a, b| (a.hour, &a.name).cmp(&(b.hour, &b.name)));
    Ok(Reply::Usage { rows, limits })
}

/// Everything that one task used, from its chats.
pub fn of_task(e: &Engine, task: &Task) -> Vec<UsageRow> {
    let all = [&task.chat]
        .into_iter()
        .chain(task.kept.iter().map(|k| &k.id));
    let file = |id: &Id| e.data.join("chats").join(id).join("events.jsonl");
    all.flat_map(|id| chat(&file(id), task, id, 0).rows.into_values())
        .collect()
}

/// Which agent and model worked when, from the changes that the chat tells. Before the first change the model isn't known.
/// A chat that began as a part of another one has the lines of that one, and they are counted there.
fn chat(file: &Path, task: &Task, id: &Id, from: u64) -> Sum {
    let mut sum = Sum::default();
    let Ok(open) = std::fs::File::open(file) else {
        return sum;
    };
    let mut all: Vec<Event> = vec![];
    let mut lines = BufReader::with_capacity(1 << 16, open);
    let mut line = vec![];
    let wanted = [
        "\"type\":\"usage\"",
        "\"type\":\"plan.limit\"",
        "\"type\":\"turn.done\"",
        "\"type\":\"setting.changed\"",
        "\"type\":\"agent.moved\"",
        "\"type\":\"chat.point\"",
    ];
    loop {
        line.clear();
        match lines.read_until(b'\n', &mut line) {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
        // The type stands before the data, near the start of the line. A handover can be long, so only the start is looked at.
        let start = String::from_utf8_lossy(&line[..line.len().min(400)]);
        if wanted.iter().any(|w| start.contains(w))
            && (line.len() < SHORT || start.contains(wanted[4]))
            && let Ok(event) = serde_json::from_slice(&line)
        {
            all.push(event);
        }
    }
    let changed = |ev: &&Event| {
        matches!(
            &ev.body,
            Body::Moved { .. } | Body::SettingChanged { model: Some(_), .. }
        )
    };
    let first = all.iter().find(changed).map(|ev| &ev.body);
    let (mut agent, mut model) = match first {
        None => (task.agent, task.model.clone()),
        Some(Body::Moved { from, .. }) => (*from, None),
        Some(_) => (
            all.iter()
                .find_map(|ev| match &ev.body {
                    Body::Moved { from, .. } => Some(*from),
                    _ => None,
                })
                .unwrap_or(task.agent),
            None,
        ),
    };
    let mut account = all.iter().find_map(|ev| match &ev.body {
        Body::Moved { account, .. } => Some(
            account
                .as_ref()
                .map(|a| a.from.id.clone())
                .unwrap_or_default(),
        ),
        _ => None,
    });
    let mut account = account.take().unwrap_or_else(|| task.account.clone());
    for ev in all {
        let at = time::millis(&ev.at).unwrap_or(0);
        let hour = at / HOUR;
        match ev.body {
            Body::Moved {
                to,
                model: m,
                account: a,
                ..
            } => (agent, model, account) = (to, m, a.map(|a| a.to.id).unwrap_or_default()),
            Body::SettingChanged { model: Some(m), .. } => model = Some(m),
            Body::Point {
                agent: a, model: m, ..
            } => (agent, model) = (a, m.or(model)),
            _ if at < from || ev.chat != *id => {}
            Body::PlanLimit { limits } => {
                for l in limits {
                    let most = sum
                        .limits
                        .entry((agent, account.clone(), l.name, hour))
                        .or_default();
                    *most = most.max(l.used);
                }
            }
            body => {
                let row = sum
                    .rows
                    .entry((agent, model.clone(), hour))
                    .or_insert_with(|| UsageRow {
                        task: task.id.clone(),
                        project: task.project.clone(),
                        title: task.title.clone(),
                        agent,
                        model: model.clone(),
                        hour,
                        input: 0,
                        cached: 0,
                        output: 0,
                        turns: 0,
                        ms: 0,
                        cost: 0.0,
                    });
                match body {
                    Body::Usage {
                        input,
                        cached,
                        output,
                        cost,
                    } => {
                        row.cost += cost.unwrap_or(0.0);
                        row.input += input;
                        row.cached += cached;
                        row.output += output;
                    }
                    Body::TurnDone { ms, .. } => {
                        row.turns += 1;
                        row.ms += ms;
                    }
                    _ => {}
                }
            }
        }
    }
    sum
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn use_is_counted_per_hour_agent_and_model() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("events.jsonl");
        let task: Task = serde_json::from_value(serde_json::json!({
            "id": "t", "project": "p", "chat": "c", "title": "T", "agent": "codex", "model": "sol", "effort": null,
            "setting": "ask_me", "state": "working", "since": "2026-12-14T13:19:08Z", "created": "2026-12-14T13:19:08Z",
            "now": null, "lines": {"files":0,"added":0,"removed":0}, "seq": 0, "queue": [], "question": null,
            "problem": null, "merge": null, "context": null, "deleted": null
        }))
        .unwrap();
        let mut text = String::new();
        let mut add = |at: &str, body: serde_json::Value| {
            let mut ev = serde_json::json!({"v":1,"seq":1,"at":at,"task":"t","chat":"c","turn":1,"helper":null});
            ev.as_object_mut()
                .unwrap()
                .extend(body.as_object().unwrap().clone());
            // The order of the engine: the type before the data.
            let (kind, data) = (ev["type"].clone(), ev["data"].clone());
            text += &format!(
                "{{\"v\":1,\"seq\":1,\"at\":\"{at}\",\"task\":\"t\",\"chat\":\"c\",\"turn\":1,\"helper\":null,\"type\":{kind},\"data\":{data}}}\n"
            );
        };
        let usage = |n: u64| serde_json::json!({"type":"usage","data":{"input":n,"cached":10*n,"output":1}});
        add("2026-12-10T10:00:00.000Z", usage(500));
        add("2026-12-14T10:05:00.000Z", usage(5));
        add("2026-12-14T10:50:00.000Z", usage(7));
        add("2026-12-14T11:01:00.000Z", usage(1));
        add(
            "2026-12-14T11:02:00.000Z",
            serde_json::json!({"type":"plan.limit","data":{"limits":[{"name":"5 hours","used":41.0,"resets":null}]}}),
        );
        add(
            "2026-12-14T11:03:00.000Z",
            serde_json::json!({"type":"agent.moved","data":{"from":"claude","to":"codex","model":"sol","handover":"x","notes":"y"}}),
        );
        add("2026-12-14T11:04:00.000Z", usage(3));
        text += "half a li";
        std::fs::write(&file, text).unwrap();
        let sum = chat(
            &file,
            &task,
            &task.chat,
            time::millis("2026-12-13T00:00:00.000Z").unwrap(),
        );
        let hour = time::millis("2026-12-14T10:00:00.000Z").unwrap() / HOUR;
        let row = |a, m: Option<&str>, h| {
            sum.rows
                .get(&(a, m.map(String::from), h))
                .map(|r| (r.input, r.cached, r.output))
        };
        assert_eq!(sum.rows.len(), 3, "what is too old doesn't count");
        assert_eq!(row(AgentKind::Claude, None, hour), Some((12, 120, 2)));
        assert_eq!(row(AgentKind::Claude, None, hour + 1), Some((1, 10, 1)));
        assert_eq!(
            row(AgentKind::Codex, Some("sol"), hour + 1),
            Some((3, 30, 1))
        );
        assert_eq!(
            sum.limits[&(AgentKind::Claude, Id::new(), "5 hours".into(), hour + 1)],
            41.0
        );
        assert!(
            chat(&dir.path().join("gone"), &task, &task.chat, 0)
                .rows
                .is_empty()
        );
    }
}
