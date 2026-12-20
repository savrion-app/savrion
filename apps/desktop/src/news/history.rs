//! Only identities of alerts that reached the desktop this session. No text or audio.
use std::collections::{HashMap, HashSet};

#[derive(Debug, Hash, Eq, PartialEq)]
pub(super) enum Occurrence {
    Question {
        chat: String,
        id: String,
    },
    Result {
        chat: String,
        since: String,
        seq: u64,
        state: u8,
    },
    Run(String),
}

#[derive(Default)]
pub(super) struct History(HashMap<String, HashSet<Occurrence>>);

impl History {
    pub(super) fn first(&mut self, subject: &str, event: Occurrence) -> bool {
        self.0.entry(subject.to_owned()).or_default().insert(event)
    }

    #[cfg(test)]
    pub(super) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(super) fn forget(&mut self, subject: &str) {
        self.0.remove(subject);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reconnects_suppress_only_the_exact_occurrence() {
        let mut h = History::default();
        let question = |id: &str| Occurrence::Question {
            chat: "c".into(),
            id: id.into(),
        };
        assert!(h.first("a", question("q1")));
        assert!(h.first("a", question("q2")));
        assert!(!h.first("a", question("q1")));
        assert!(h.first("b", question("q1")));
        let result = |chat: &str, since: &str, seq, state| Occurrence::Result {
            chat: chat.into(),
            since: since.into(),
            seq,
            state,
        };
        assert!(h.first("a", result("c", "t", 10, 1)));
        assert!(!h.first("a", result("c", "t", 10, 1)));
        assert!(h.first("a", result("c", "t", 11, 1)));
        assert!(h.first("a", result("c", "t", 10, 2)));
        assert!(h.first("a", result("c", "u", 10, 1)));
        assert!(h.first("a", result("d", "t", 10, 1)));
        assert!(h.first("auto:a", Occurrence::Run("1".into())));
        assert!(h.first("auto:a", Occurrence::Run("2".into())));
        assert!(!h.first("auto:a", Occurrence::Run("1".into())));
        h.forget("a");
        assert!(h.first("a", question("q1")));
    }

    #[test]
    fn completed_task_ids_can_be_retired_without_scanning_the_rest() {
        let mut h = History::default();
        for i in 0..5000 {
            assert!(h.first(&i.to_string(), Occurrence::Run("1".into())));
        }
        for i in 0..5000 {
            assert!(!h.first(&i.to_string(), Occurrence::Run("1".into())));
            h.forget(&i.to_string());
        }
        assert!(h.is_empty());
    }
}
