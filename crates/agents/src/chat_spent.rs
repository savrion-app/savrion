//! What a turn of Claude uses while it goes on, for the limits that a user can set. The numbers at the end of a turn are the
//! exact ones (`count` in `chat_told.rs`); these come with each answer of the model, also those of helpers.

use super::*;

#[derive(Default)]
pub(super) struct Spent {
    /// Only when it's paid per use.
    money: bool,
    /// What Claude had counted in dollars before this turn. None: not heard yet.
    before: Option<f64>,
    cost: Option<f64>,
    tokens: u64,
    /// An answer of a helper comes in pieces, each with the same number and all of its use.
    pieces: HashMap<String, u64>,
}

/// New or written. What is read again from the memory of the model isn't in it.
fn fresh(usage: &Value) -> u64 {
    let of = |key: &str| usage[key].as_u64().unwrap_or(0);
    of("input_tokens") + of("cache_creation_input_tokens") + of("output_tokens")
}

impl Chat {
    /// Before anything is said, so that the first answer is what it cost before.
    pub(super) fn count_money(&mut self) {
        self.spent.money = true;
        self.ask_cost();
    }

    fn ask_cost(&mut self) {
        if self.spent.money {
            let ask = json!({ "subtype": "get_usage" });
            self.write(json!({ "type": "control_request", "request_id": "cost", "request": ask }));
        }
    }

    pub(super) fn cost_heard(&mut self, answer: &Value) {
        let Some(now) = answer["session"]["total_cost_usd"].as_f64() else {
            return;
        };
        match self.spent.before {
            None if self.turn.is_none() => self.spent.before = Some(now),
            // A chat that goes on and whose beginning wasn't heard. Only what comes from here on is known.
            None => self.spent.before = Some(now),
            Some(before) => {
                self.spent.cost = Some((now - before).max(0.0));
                self.tell_spent();
            }
        }
    }

    /// The main agent: its stream says it at the begin and at the end of each answer.
    pub(super) fn spends(&mut self, usage: &Value, over: bool) {
        self.spent.tokens += match over {
            true => usage["output_tokens"].as_u64().unwrap_or(0),
            false => fresh(usage) - usage["output_tokens"].as_u64().unwrap_or(0),
        };
        if over {
            self.tell_spent();
            self.ask_cost();
        }
    }

    pub(super) fn helper_spends(&mut self, message: &Value) {
        let (id, now) = (text(&message["id"]), fresh(&message["usage"]));
        if !id.is_empty() && now > 0 {
            let had = self.spent.pieces.insert(id.into(), now).unwrap_or(0);
            self.spent.tokens += now.saturating_sub(had);
            self.tell_spent();
        }
    }

    fn tell_spent(&self) {
        if self.turn.is_some() {
            self.emit(Out::Used {
                tokens: self.spent.tokens,
                cost: self.spent.cost,
            });
        }
    }

    /// The turn is over. Gives what it cost.
    pub(super) fn spent_all(&mut self, result: &Value) -> Option<f64> {
        (self.spent.tokens, self.spent.cost) = (0, None);
        self.spent.pieces.clear();
        let now = result["total_cost_usd"].as_f64()?;
        let before = self.spent.before.replace(now);
        self.spent
            .money
            .then(|| before.map(|b| (now - b).max(0.0)))
            .flatten()
    }
}
