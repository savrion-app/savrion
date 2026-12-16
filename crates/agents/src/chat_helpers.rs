//! The subagents of Claude. Claude tells when one starts, what it uses and how it ends, and one can be stopped alone with
//! `stop_task`. There is no way to send one a message: only Claude itself can do that.

use super::*;

/// How often what a subagent uses is told at most. Claude says it after every step, and each time is a saved line.
const TELL: Duration = Duration::from_secs(5);

/// Its agent was stopped or ended, and the subagent with it.
pub(super) fn stopped_helper(id: &Id) -> Body {
    Body::HelperDone {
        id: id.clone(),
        ok: false,
        end: Some(HelperEnd::Stopped),
        why: None,
    }
}

impl Chat {
    fn helper_at(&self, v: &Value) -> Option<usize> {
        let (task, tool) = (text(&v["task_id"]), text(&v["tool_use_id"]));
        let by_task = |h: &Helper| !task.is_empty() && h.task == task;
        let by_tool = |h: &Helper| !tool.is_empty() && h.tools.iter().any(|t| t == tool);
        let at = self.helpers.iter().position(by_task);
        at.or_else(|| self.helpers.iter().position(by_tool))
    }

    /// The subagent of a message or of `task_started`. A new one is told at once.
    pub(super) fn helper(&mut self, v: &Value) -> Id {
        let (task, tool) = (text(&v["task_id"]), text(&v["tool_use_id"]));
        if let Some(i) = self.helper_at(v) {
            let h = &mut self.helpers[i];
            if h.task.is_empty() && !task.is_empty() {
                h.task = task.into();
            }
            if !tool.is_empty() && !h.tools.iter().any(|t| t == tool) {
                h.tools.push(tool.into());
            }
            return h.id.clone();
        }
        let id = new_id();
        self.helpers.push(Helper {
            tools: vec![tool.into()],
            task: task.into(),
            id: id.clone(),
            done: false,
            title: text(&v["description"]).into(),
            model: String::new(),
            tokens: (0, 0),
            told: Instant::now(),
            parent: self.parent_of(v),
        });
        self.tell_helper(&id, v);
        id
    }

    /// The subagent whose step started this one. None: Claude itself did.
    fn parent_of(&self, v: &Value) -> Option<Id> {
        let task = v["parent_task_id"].as_str();
        let by_task = self.helpers.iter().find(|h| task == Some(&h.task));
        let by_step = || self.steps.get(text(&v["tool_use_id"]))?.helper.clone();
        by_task.map(|h| h.id.clone()).or_else(by_step)
    }

    fn tell_helper(&self, id: &Id, v: &Value) {
        let Some(h) = self.helpers.iter().find(|h| h.id == *id) else {
            return;
        };
        let said = |key: &str| v[key].as_str().filter(|s| !s.is_empty()).map(Into::into);
        let started = Body::HelperStarted {
            id: h.id.clone(),
            title: h.title.clone(),
            parent: h.parent.clone(),
            asked: said("prompt"),
            role: said("subagent_type"),
            model: Some(h.model.clone()).filter(|m| !m.is_empty()),
            stop: !h.task.is_empty(),
        };
        self.body(None, started);
    }

    pub(super) fn helper_started(&mut self, v: &Value) {
        let Some(i) = self.helper_at(v) else {
            self.helper(v);
            return;
        };
        // It was known from a message of its own, or it was done and goes on.
        let (id, parent, title) = (self.helper(v), self.parent_of(v), text(&v["description"]));
        let h = &mut self.helpers[i];
        h.done = false;
        h.parent = h.parent.take().or(parent);
        if h.title.is_empty() {
            h.title = title.into();
        }
        self.tell_helper(&id, v);
    }

    pub(super) fn helper_used(&mut self, v: &Value) {
        let tokens = v["usage"]["total_tokens"].as_u64().unwrap_or(0);
        let Some(i) = self.helper_at(v) else { return };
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

    pub(super) fn helper_ended(&mut self, v: &Value) {
        let Some(i) = self.helper_at(v).filter(|i| !self.helpers[*i].done) else {
            return;
        };
        let tokens = v["usage"]["total_tokens"].as_u64().unwrap_or(0);
        self.helpers[i].tokens.0 = self.helpers[i].tokens.0.max(tokens);
        self.tell_used(i);
        let id = self.helpers[i].id.clone();
        self.helpers[i].done = true;
        let end = match text(&v["status"]) {
            "completed" => HelperEnd::Done,
            "stopped" => HelperEnd::Stopped,
            _ => HelperEnd::Failed,
        };
        if end != HelperEnd::Done {
            self.close_of(&id);
        }
        let why = v["summary"].as_str().filter(|s| !s.trim().is_empty());
        let done = Body::HelperDone {
            id,
            ok: end == HelperEnd::Done,
            end: Some(end),
            why: why.filter(|_| end == HelperEnd::Failed).map(Into::into),
        };
        self.body(None, done);
        // Claude had answered already, and what the subagents ran went on for them.
        if !self.busy && self.helpers.iter().all(|h| h.done) && !self.leaves(None) {
            self.sweep();
        }
    }

    /// Ends one subagent and those it started. Claude hears it, and does the rest itself.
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
        // The deepest first, so that none of them hears that its own subagent is gone and starts another.
        for id in all.iter().rev() {
            let open = |h: &&Helper| h.id == *id && !h.done && !h.task.is_empty();
            let Some(task) = self.helpers.iter().find(open).map(|h| h.task.clone()) else {
                continue;
            };
            self.close_of(id);
            self.request(json!({ "subtype": "stop_task", "task_id": task }));
        }
    }

    /// Nobody has to answer for this subagent anymore, and none of its steps goes on.
    fn close_of(&mut self, id: &Id) {
        let of = |tool: &String| self.steps.get(tool).and_then(|o| o.helper.as_ref()) == Some(id);
        let asks = self.asks.iter().filter(|(_, a)| of(&a.tool));
        let asks: Vec<Id> = asks.map(|(q, _)| q.clone()).collect();
        let allowed: Vec<String> = self.allowed.keys().filter(|t| of(t)).cloned().collect();
        for tool in allowed {
            self.allowed.remove(&tool);
        }
        for question in asks {
            if let Some(ask) = self.asks.remove(&question) {
                self.refuse(
                    &ask.request,
                    ask.gate == Gate::Hook,
                    "This subagent was stopped.",
                );
            }
            self.body(None, Body::Expired { question });
        }
        let mut cut = vec![];
        for open in self.steps.values_mut() {
            if open.closed || open.helper.as_ref() != Some(id) {
                continue;
            }
            open.closed = true;
            if let (Some(step), Some(begun)) = (&open.step, open.begun) {
                cut.push((step.clone(), begun.elapsed().as_millis() as u64));
            }
        }
        for (step, ms) in cut {
            let done = Body::StepDone {
                step,
                ok: false,
                ms,
                output: None,
                full: None,
                code: None,
            };
            self.body(Some(id.clone()), done);
        }
    }
}
