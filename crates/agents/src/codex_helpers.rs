//! The subagents of Codex. Each is a conversation of its own, so it has its own turns, its own count of what it used and
//! its own `turn/interrupt`. Codex refuses a message for one from anybody but the agent that started it.

use super::*;

const TELL: Duration = Duration::from_secs(5);

/// Its agent was stopped or ended, and the subagent with it.
pub(super) fn stopped_helper(id: Id) -> Body {
    Body::HelperDone {
        id,
        ok: false,
        end: Some(HelperEnd::Stopped),
        why: None,
    }
}

fn blank(thread: &str) -> Helper {
    Helper {
        thread: thread.into(),
        id: new_id(),
        title: String::new(),
        done: false,
        parent: None,
        asked: None,
        role: None,
        model: None,
        tokens: (0, 0),
        told: Instant::now(),
    }
}

/// The first line of what it was asked, short enough for a name.
fn name_from(asked: &str) -> String {
    let line = asked.lines().map(str::trim).find(|l| !l.is_empty());
    let line = line.unwrap_or_default();
    match line.char_indices().nth(60) {
        None => line.into(),
        Some((end, _)) => {
            let cut = line[..end].rfind(' ').unwrap_or(end);
            format!("{}…", line[..cut].trim_end())
        }
    }
}

impl Chat {
    pub(super) fn helper(&mut self, thread: &str) -> Id {
        if let Some(h) = self.helpers.iter().find(|h| h.thread == thread) {
            return h.id.clone();
        }
        let new = blank(thread);
        let id = new.id.clone();
        self.helpers.push(new);
        self.tell_helper(self.helpers.len() - 1);
        id
    }

    fn tell_helper(&self, i: usize) {
        let h = &self.helpers[i];
        let started = Body::HelperStarted {
            id: h.id.clone(),
            title: h.title.clone(),
            parent: h.parent.clone(),
            asked: h.asked.clone(),
            role: h.role.clone(),
            model: h.model.clone(),
            stop: true,
        };
        self.body(None, started);
    }

    /// More became known about it. It's told again only when something is new, and never once it's done: then it would
    /// look as if it goes on.
    fn learn(&mut self, thread: &str, more: impl FnOnce(&mut Helper)) {
        let new = !self.helpers.iter().any(|h| h.thread == thread);
        if new {
            let last = self.helpers.len();
            self.helpers.push(blank(thread));
            more(&mut self.helpers[last]);
            return self.tell_helper(last);
        }
        let Some(i) = self.helpers.iter().position(|h| h.thread == thread) else {
            return;
        };
        let known = |h: &Helper| {
            let (parent, asked) = (h.parent.clone(), h.asked.clone());
            (
                h.title.clone(),
                parent,
                asked,
                h.role.clone(),
                h.model.clone(),
            )
        };
        let before = known(&self.helpers[i]);
        more(&mut self.helpers[i]);
        if known(&self.helpers[i]) != before && !self.helpers[i].done {
            self.tell_helper(i);
        }
    }

    fn parent_at(&self, thread: &str) -> Option<Id> {
        let of = |h: &&Helper| h.thread == thread;
        self.helpers.iter().find(of).map(|h| h.id.clone())
    }

    /// `collabAgentToolCall`: one or more were started with the same words.
    pub(super) fn spawned(&mut self, i: &Value) {
        let parent = self.parent_at(text(&i["senderThreadId"]));
        let asked = text(&i["prompt"]).to_string();
        let model = i["model"].as_str().filter(|m| !m.is_empty());
        let new: Vec<String> = list(&i["receiverThreadIds"])
            .map(|t| text(t).into())
            .collect();
        for thread in new {
            self.learn(&thread, |h| {
                if h.title.is_empty() {
                    h.title = name_from(&asked);
                }
                h.parent = h.parent.take().or(parent.clone());
                h.asked = h
                    .asked
                    .take()
                    .or(Some(asked.clone()).filter(|a| !a.is_empty()));
                h.model = h.model.take().or(model.map(Into::into));
            });
        }
    }

    /// `subAgentActivity`: Codex gives it a name, but not what it was asked.
    pub(super) fn spawned_at(&mut self, by: &str, i: &Value) {
        let path = text(&i["agentPath"]);
        let name = path.rsplit('/').next().unwrap_or(path).replace('_', " ");
        let parent = self.parent_at(by);
        let model = i["model"].as_str().filter(|m| !m.is_empty());
        self.learn(text(&i["agentThreadId"]), |h| {
            if !name.is_empty() {
                h.title = name;
            }
            h.parent = h.parent.take().or(parent);
            h.model = h.model.take().or(model.map(Into::into));
        });
    }

    /// `thread/started` of another conversation than ours.
    pub(super) fn helper_thread(&mut self, t: &Value) {
        let Some(by) = t["parentThreadId"].as_str().filter(|_| self.stop.is_none()) else {
            return;
        };
        let parent = self.parent_at(by);
        let role = t["agentRole"].as_str();
        let role = role.filter(|r| !r.is_empty() && *r != "default");
        self.learn(text(&t["id"]), |h| {
            h.parent = h.parent.take().or(parent);
            h.role = h.role.take().or(role.map(Into::into));
        });
    }

    pub(super) fn helper_goes(&mut self, thread: &str) {
        self.helper(thread);
        let of = |h: &Helper| h.thread == thread && h.done;
        if let Some(i) = self.helpers.iter().position(of) {
            self.helpers[i].done = false;
            self.tell_helper(i);
        }
    }

    pub(super) fn helper_ended(&mut self, thread: &str, turn: &Value) {
        let of = |h: &Helper| h.thread == thread && !h.done;
        let Some(i) = self.helpers.iter().position(of) else {
            return;
        };
        let end = match text(&turn["status"]) {
            "completed" => HelperEnd::Done,
            "interrupted" => HelperEnd::Stopped,
            _ => HelperEnd::Failed,
        };
        self.tell_used(i);
        self.helpers[i].done = true;
        let id = self.helpers[i].id.clone();
        // What still ran in that turn ended with it.
        let mut cut = vec![];
        for open in self.steps.values_mut() {
            if open.closed || open.turn != text(&turn["id"]) {
                continue;
            }
            if let Some(begun) = open.begun {
                open.closed = true;
                let ms = begun.elapsed().as_millis() as u64;
                cut.extend(open.steps.iter().map(|s| (s.clone(), ms)));
            }
        }
        for (step, ms) in cut {
            self.step_done(Some(id.clone()), step, false, ms, None, None);
        }
        let why = turn["error"]["message"].as_str();
        let done = Body::HelperDone {
            id,
            ok: end == HelperEnd::Done,
            end: Some(end),
            why: why.filter(|_| end == HelperEnd::Failed).map(Into::into),
        };
        self.body(None, done);
    }

    /// `total`: of the whole conversation of the subagent. What it read from the cache counts as nothing, as in Codex.
    pub(super) fn helper_used(&mut self, turn: &str, total: &Value) {
        let number = |key: &str| total[key].as_u64().unwrap_or(0);
        let fresh = number("inputTokens").saturating_sub(number("cachedInputTokens"));
        let tokens = fresh + number("outputTokens");
        let Some(thread) = self.turns.iter().find(|(_, t)| *t == turn) else {
            return;
        };
        let Some(i) = self.helpers.iter().position(|h| h.thread == *thread.0) else {
            return;
        };
        let h = &mut self.helpers[i];
        h.tokens.0 = h.tokens.0.max(tokens);
        if h.tokens.1 == 0 || h.told.elapsed() >= TELL {
            self.tell_used(i);
        }
    }

    fn tell_used(&mut self, i: usize) {
        let h = &mut self.helpers[i];
        if h.tokens.0 == h.tokens.1 {
            return;
        }
        h.tokens.1 = h.tokens.0;
        h.told = Instant::now();
        let info = Body::HelperInfo {
            id: h.id.clone(),
            model: None,
            tokens: Some(h.tokens.0),
            stop: None,
        };
        self.body(None, info);
    }

    /// Ends one subagent and those it started. The agent hears it from Codex, and goes on.
    pub(super) fn stop_helper(&mut self, id: &Id) {
        let mut all = vec![id.clone()];
        let mut at = 0;
        while at < all.len() {
            let of = |h: &&Helper| h.parent.as_ref() == Some(&all[at]);
            let more: Vec<Id> = self
                .helpers
                .iter()
                .filter(of)
                .map(|h| h.id.clone())
                .collect();
            all.extend(
                more.into_iter()
                    .filter(|m| !all.contains(m))
                    .collect::<Vec<_>>(),
            );
            at += 1;
        }
        for id in all.iter().rev() {
            let open = |h: &&Helper| h.id == *id && !h.done;
            let Some(thread) = self.helpers.iter().find(open).map(|h| h.thread.clone()) else {
                continue;
            };
            let waits = self
                .steps
                .iter()
                .filter(|(_, o)| o.helper.as_ref() == Some(id) && !o.closed && o.begun.is_none());
            for item in waits.map(|(i, _)| i.clone()).collect::<Vec<_>>() {
                self.refuse(&item, "This subagent was stopped.");
            }
            // Without a turn it's still starting, and then Codex takes an empty one.
            let turn = self.turns.get(&thread).cloned().unwrap_or_default();
            self.cut(&thread, &turn);
        }
    }
}
