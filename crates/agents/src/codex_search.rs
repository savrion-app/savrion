//! Searching the web. OpenAI's own computers do it: the hook never hears of a search, so nobody can be asked about one.
//! That's why it's on only in a setting where a search goes without a question anyway (`rules.rs` of the engine), and off
//! in the others. Codex takes this only when it starts.

use super::*;

/// What Codex gets as `web_search`. With `live` it can open any address, and an address can carry text from the project:
/// Automatic asks about that. With `cached` it only sees what OpenAI saved of the web before.
pub(super) fn level(setting: Setting) -> &'static str {
    match setting {
        Setting::OnItsOwn => "live",
        Setting::Automatic => "cached",
        Setting::AskMe | Setting::PlanFirst => OFF_WEB,
    }
}
pub(super) const OFF_WEB: &str = "disabled";

fn reach(level: &str) -> u8 {
    match level {
        "live" => 2,
        "cached" => 1,
        _ => 0,
    }
}

const STRICTER: &str = "The user chose a stricter setting, and nobody can be asked about a web search of Codex. So your turn \
    was stopped for a moment, and searching is limited or off from now on. Go on with what you were doing.";

impl Chat {
    /// The setting changed. What runs now can still search, so with a stricter one it stops, and goes on in another
    /// process. A freer one counts from the next message on.
    pub(super) fn search_changed(&mut self) {
        let less = reach(level(self.how.setting)) < reach(self.search);
        if !less || !self.busy || self.stop.is_some() {
            return;
        }
        self.queue.push_front(Waiting {
            id: None,
            text: STRICTER.into(),
            pictures: vec![],
            when: When::Now,
        });
        self.stop(true);
    }

    /// Whether this process searches as the setting says. If not, another one has to take the next message.
    pub(super) fn searches_right(&self) -> bool {
        self.search == level(self.how.setting)
    }

    /// It searched. What for is only known afterwards.
    pub(super) fn searched(&mut self, thread: &str, item: &str, i: &Value, done: bool) {
        if self.search == OFF_WEB {
            return self.escaped(item);
        }
        let (id, begun) = self.text_id(item);
        if !done {
            return;
        }
        self.texts.remove(item);
        let main = self.main.as_deref() == Some(thread);
        // After Stop a last one may still come. The user doesn't see a turn anymore.
        if main && self.turn.is_none() {
            return;
        }
        let mut step = web_step(i);
        step.id = id;
        let (helper, ms) = (self.helper_of(thread), begun.elapsed().as_millis() as u64);
        self.body(helper.clone(), Body::StepStarted { step: step.clone() });
        self.step_done(helper, step, true, ms, None, None);
    }
}

/// Named after what it looked for, as with every other agent.
fn web_step(i: &Value) -> Step {
    let action = &i["action"];
    let all: Vec<&str> = list(&action["queries"]).map(text).collect();
    let words = [&action["query"], &i["query"]].map(text);
    let title: String = match text(&action["type"]) {
        "openPage" | "open_page" | "findInPage" | "find_in_page" => text(&action["url"]).into(),
        _ if all.len() > 1 => all.join(" · "),
        _ => words
            .into_iter()
            .find(|w| !w.is_empty())
            .unwrap_or_default()
            .into(),
    };
    let title = if title.trim().is_empty() {
        "Searched the web".to_string()
    } else {
        title
    };
    let mut step = step(StepKind::Web, &title, None);
    let looks = text(&action["pattern"]);
    if !looks.is_empty() {
        step.more.push(format!("Looked for: {looks}"));
    }
    step
}

#[cfg(test)]
mod tests {
    use super::super::tests::{Alone, alone};
    use super::*;

    fn steps(a: &mut Alone) -> Vec<(bool, Step)> {
        let all = std::iter::from_fn(|| a.out.try_recv().ok());
        all.filter_map(|o| match o {
            Out::Body { body, .. } => match body {
                Body::StepStarted { step } => Some((false, step)),
                Body::StepDone { step, .. } => Some((true, step)),
                _ => None,
            },
            _ => None,
        })
        .collect()
    }

    fn search(a: &mut Alone, id: &str, action: Value) {
        for (method, action) in [("item/started", Value::Null), ("item/completed", action)] {
            let item = json!({ "type": "webSearch", "id": id, "query": "", "action": action });
            a.says(json!({ "method": method, "params": { "threadId": "t", "turnId": "turn", "item": item } }));
        }
    }

    fn set(a: &mut Alone, setting: Setting) {
        a.chat.command(In::Set {
            setting: Some(setting),
            model: None,
            effort: None,
        });
    }

    #[test]
    fn it_is_on_only_where_a_search_would_not_ask() {
        assert_eq!(level(Setting::OnItsOwn), "live");
        assert_eq!(level(Setting::Automatic), "cached");
        assert_eq!(level(Setting::AskMe), "disabled");
        assert_eq!(level(Setting::PlanFirst), "disabled");
    }

    #[test]
    fn a_search_becomes_a_web_step_with_what_it_looked_for() {
        let mut a = alone(Setting::OnItsOwn);
        steps(&mut a);
        search(
            &mut a,
            "1",
            json!({ "type": "search", "query": "tides today" }),
        );
        search(
            &mut a,
            "2",
            json!({ "type": "search", "queries": ["one", "two"] }),
        );
        search(
            &mut a,
            "3",
            json!({ "type": "openPage", "url": "https://example.com/a" }),
        );
        search(
            &mut a,
            "4",
            json!({ "type": "findInPage", "url": "https://example.com/a", "pattern": "high" }),
        );
        search(&mut a, "5", json!({ "type": "other" }));
        let all = steps(&mut a);
        assert!(a.chat.over.is_none());
        assert_eq!(all.len(), 10);
        for pair in all.chunks(2) {
            assert!(!pair[0].0 && pair[1].0 && pair[0].1 == pair[1].1);
            assert_eq!(pair[0].1.kind, StepKind::Web);
        }
        let titles: Vec<&str> = all
            .iter()
            .step_by(2)
            .map(|(_, s)| s.title.as_str())
            .collect();
        let page = "https://example.com/a";
        assert_eq!(
            titles,
            ["tides today", "one · two", page, page, "Searched the web"]
        );
        assert_eq!(all[6].1.more, ["Looked for: high"]);
    }

    /// With searching off it can't happen. If it does, a new Codex works in another way and nothing of it can be trusted.
    #[test]
    fn a_search_while_it_is_off_ends_codex() {
        let mut a = alone(Setting::AskMe);
        search(&mut a, "1", json!({ "type": "search", "query": "x" }));
        assert!(a.chat.over.is_some());
    }

    #[test]
    fn a_stricter_setting_stops_a_turn_that_can_search() {
        let mut a = alone(Setting::OnItsOwn);
        set(&mut a, Setting::AskMe);
        assert!(a.chat.stop.as_ref().is_some_and(|s| s.again));
        assert!(a.chat.queue.front().is_some_and(|w| w.text == STRICTER));
        a.says(json!({ "method": "turn/completed", "params": { "threadId": "t", "turn": { "id": "turn", "status": "interrupted" } } }));
        std::thread::sleep(SWEEP);
        a.chat.tick();
        assert!(a.chat.restart && !a.chat.busy, "another process goes on");
        assert_eq!(a.chat.queue.len(), 1);
    }

    #[test]
    fn a_freer_setting_waits_for_the_next_message() {
        let mut a = alone(Setting::AskMe);
        set(&mut a, Setting::OnItsOwn);
        assert!(a.chat.stop.is_none() && !a.chat.restart);
        a.chat.busy = false;
        a.chat.command(In::Send {
            id: "m".into(),
            text: "look it up".into(),
            files: vec![],
            when: When::WhenDone,
        });
        assert!(a.chat.restart && !a.chat.busy);
        assert_eq!(a.chat.queue.len(), 1);
    }
}
