//! One press of Send is one number (`send`), and one number starts one task or sends one message. When the answer got lost
//! and the window asks again, it hears what came of it the first time.

use crate::engine::Engine;
use crate::hub::lock;
use crate::task::KEEP;
use crate::{problem, time};
use protocol::*;
use sha2::{Digest, Sha256};

/// A number of a window that can count. Without one everything goes as it did before there were numbers.
pub fn number(send: Option<String>) -> Option<String> {
    send.filter(|s| !s.is_empty() && s.len() <= 100)
}

/// To see if a number comes back with other words. Only 16 bits of the hash are kept, too few to find a long password in
/// the words. Something short, like a PIN, could be guessed with them by who can read the data folder, so nothing is kept
/// when a value of an `.env` file is in the words.
pub fn words(text: &str, files: &[String]) -> u16 {
    let mut hash = Sha256::new();
    for part in std::iter::once(text).chain(files.iter().map(String::as_str)) {
        hash.update((part.len() as u64).to_le_bytes());
        hash.update(part);
    }
    let hash = hash.finalize();
    u16::from_le_bytes([hash[0], hash[1]])
}

impl Engine {
    /// The task that the number of this call started before, also when it's deleted now. It's only there once it's saved,
    /// so after a full disk the same number still counts as new.
    pub(crate) fn started(&self, call: &Call) -> Result<Option<Task>, Problem> {
        let (Call::TaskStart {
            send, text, files, ..
        }
        | Call::TaskSchedule {
            send, text, files, ..
        }
        | Call::TaskStartAt {
            send, text, files, ..
        }) = call
        else {
            return Ok(None);
        };
        self.started_with(number(send.clone()).as_deref(), Some(words(text, files)))
    }

    /// `said`: see `Extra::said`. Other words with the same number are refused, not dropped in silence. Only when `said` is
    /// missing they can't be seen: the task is of an older version, or had a hidden value in its words.
    pub(crate) fn started_with(
        &self,
        send: Option<&str>,
        said: Option<u16>,
    ) -> Result<Option<Task>, Problem> {
        let Some(send) = send else { return Ok(None) };
        let Some(task) = self.hub.task_of_send(send) else {
            return Ok(None);
        };
        let first = lock(&self.extras).get(&task.id).and_then(|x| x.said);
        if first.is_some() && said.is_some() && first != said {
            return Err(problem(
                "This message already started a task, with other words. Savrion started nothing new. Send these words as a \
                 new message.",
                None,
            ));
        }
        Ok(Some(task))
    }
}

/// As long as a deleted task stays, a number that was taken back stays.
pub fn forget_old(gone: &mut Vec<Id>) {
    let now = time::millis_now();
    gone.retain(|id| time::made(id).is_some_and(|at| at + KEEP > now));
}

/// Only for tests: a pretend Savrion ends at exactly this place, as when the computer loses its power.
pub fn end_at(e: &Engine, place: &str) {
    if e.fake && std::env::var("SAVRION_FAKE_END").is_ok_and(|wanted| wanted == place) {
        std::process::exit(9);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_id_tells_when_it_was_made() {
        let now = time::millis_now();
        let made = time::made(&time::new_id()).unwrap();
        assert!(made >= now && made < now + 60_000);
        for no in [
            "",
            "one",
            "01MAJQPJRRVK8NHJAVFZ8KR6H",
            "81MAJQPJRRVK8NHJAVFZ8KR6H3",
            "01MAJQPJRRVK8NHJAVFZ8KR6HU",
        ] {
            assert_eq!(time::made(no), None, "{no}");
        }
        let old = time::ulid(u128::from(now - KEEP - 1) << 80);
        let new = time::new_id();
        let mut gone = vec![old, new.clone(), "odd".into()];
        forget_old(&mut gone);
        assert_eq!(gone, [new]);
    }

    #[test]
    fn other_words_or_files_are_seen() {
        let files = |all: &[&str]| all.iter().map(|f| f.to_string()).collect::<Vec<_>>();
        let first = words("fix it", &files(&["a.txt", "b.txt"]));
        assert_eq!(first, words("fix it", &files(&["a.txt", "b.txt"])));
        assert_ne!(first, words("fix it now", &files(&["a.txt", "b.txt"])));
        assert_ne!(first, words("fix it", &files(&["a.txt"])));
        assert_ne!(first, words("fix it", &files(&["a.txtb.txt"])));
    }

    #[test]
    fn a_number_that_cannot_count_is_none() {
        assert_eq!(number(Some(String::new())), None);
        assert_eq!(number(Some("x".repeat(101))), None);
        assert_eq!(number(Some("x".repeat(100))), Some("x".repeat(100)));
        assert_eq!(number(None), None);
    }
}
