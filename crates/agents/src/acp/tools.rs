//! One thing that an agent does, as it told it until now: first a name, then what it's about, then how it went.

use super::steps::{Read, text};
use protocol::{Id, Step, StepKind};
use serde_json::Value;
use std::collections::HashMap;
use std::time::Instant;

pub struct Tool {
    /// Everything the agent said about it, the newest of each.
    pub call: Value,
    /// What it was called first. OpenCode gives the name of the tool there.
    pub name: String,
    pub steps: Vec<Step>,
    pub begun: Option<Instant>,
    pub closed: bool,
    /// What got a yes, written out.
    pub passed: Option<String>,
    pub refused: bool,
    /// What may still be asked of us because of that yes.
    pub yes: Vec<Yes>,
    pub since: Instant,
    pub output: String,
    pub code: Option<i32>,
    /// The agent told what goes in, and not only which tool it is.
    pub told: bool,
}

/// What we may do for the agent without another question.
pub enum Yes {
    Write { file: String, after: String },
    Read { file: String },
    Run { line: String, powershell: bool },
}

impl Tool {
    pub fn new(u: &Value) -> Tool {
        Tool {
            call: serde_json::json!({}),
            name: text(&u["title"]).into(),
            steps: vec![],
            begun: None,
            closed: false,
            passed: None,
            refused: false,
            yes: vec![],
            since: Instant::now(),
            output: String::new(),
            code: None,
            told: false,
        }
    }

    pub fn merge(&mut self, u: &Value) {
        merge(&mut self.call, u);
        let given = u["rawInput"].as_object();
        self.told |= given.is_some_and(|g| g.keys().any(|k| k != "cwd"));
    }

    /// It runs, and nobody saw it yet.
    pub fn hidden(&self) -> bool {
        self.call["status"] == "in_progress"
            && self.begun.is_none()
            && !self.closed
            && !self.refused
    }

    /// `said`: its whole output until now, as an agent tells it every time. Gives what is new, for the step on the screen.
    pub fn hears(&mut self, said: String) -> Option<(Id, String)> {
        let add = said
            .strip_prefix(self.output.as_str())
            .unwrap_or_default()
            .to_string();
        let over = matches!(text(&self.call["status"]), "completed" | "failed");
        self.output = said;
        let step = self.steps.first().filter(|s| s.kind == StepKind::Command)?;
        let runs = self.begun.is_some() && !self.closed && !over;
        (runs && !add.is_empty()).then(|| (step.id.clone(), add))
    }
}

/// What these steps are, without their own numbers. The same again needs no second question.
pub fn key(steps: &[Read]) -> String {
    let one = |r: &Read| {
        let s = &r.step;
        format!(
            "{:?}|{}|{:?}|{:?}|{:?}",
            s.kind, s.title, s.file, s.diff, s.more
        )
    };
    steps.iter().map(one).collect::<Vec<_>>().join("\n")
}

pub fn only_reads(steps: &[Read]) -> bool {
    steps
        .iter()
        .all(|r| matches!(r.step.kind, StepKind::Read | StepKind::Web))
}

/// Each part takes the place of what was there, as the protocol has it. Only the inputs are put together, because the
/// question about a step can have less of them than the step itself.
pub fn merge(call: &mut Value, new: &Value) {
    for key in ["title", "kind", "content", "locations", "status"] {
        let empty = new[key].as_array().is_some_and(Vec::is_empty) || new[key] == "";
        if !new[key].is_null() && !empty {
            call[key] = new[key].clone();
        }
    }
    match (&mut call["rawInput"], &new["rawInput"]) {
        (_, Value::Null) => {}
        (Value::Object(all), Value::Object(new)) => all.extend(new.clone()),
        (all, new) => *all = new.clone(),
    }
}

/// It's done. It stays known, because an agent can still say something about it.
pub fn tool_over(tools: &mut HashMap<String, Tool>, id: &str) {
    if let Some(t) = tools.get_mut(id) {
        t.closed = true;
        t.output.clear();
        t.yes.clear();
    }
}
