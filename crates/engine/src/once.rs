//! One press of Send is one number (`send`), and one number starts one task. When the answer got lost and the window asks
//! again, it gets the task that is there already.

use crate::engine::Engine;
use crate::hub::lock;
use crate::problem;
use protocol::*;
use sha2::{Digest, Sha256};

/// A number of a window that can count. Without one everything goes as it did before there were numbers.
pub fn number(send: Option<String>) -> Option<String> {
    send.filter(|s| !s.is_empty() && s.len() <= 100)
}

/// To see if a number comes back with other words. Only 16 bits of the hash are kept: nobody can find a password in the
/// words with that.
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

    /// `said`: see `Extra::said`. Other words with the same number are never dropped in silence.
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

#[cfg(test)]
mod tests {
    use super::*;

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
