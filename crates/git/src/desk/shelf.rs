//! The lists of folders where an agent works, so the steps around one edit don't each read them from the disk again.
//!
//! The disk stays what counts. Everything is written there first, and a list from here is only used while the files on the
//! disk are exactly those that it was read from or written to: see `Book::is_current`. It's only touched by whoever has the
//! folder for itself (`Hold`), and it's away as long as that one works. What goes wrong there never comes back here.

use super::Desk;
use super::book::Book;
use crate::Git;
use protocol::Id;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// The lists that wait here for a next step take no more memory than this together, by our own count. About 110,000 files. A
/// larger one is read each time. The list of a step that goes on isn't here, so it doesn't count.
pub const MOST: usize = 32 << 20;

/// Only for measuring: as it was before this file was there, and before `Room::is_kept`.
#[cfg(test)]
pub static OLD_LIST: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
#[cfg(test)]
pub static OLD_KEEP: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[derive(Default)]
pub struct Shelf {
    inside: Mutex<Inside>,
}

#[derive(Default)]
struct Inside {
    /// How many agents are awake in each folder. Of others nothing is kept.
    awake: HashMap<Id, usize>,
    /// What was used last is at the end.
    books: Vec<(Id, Book)>,
}

/// An agent is awake in a folder. As long as this is there, the list of that folder can stay in memory.
#[must_use = "the list is let go with this"]
pub struct Awake {
    shelf: Arc<Shelf>,
    key: Id,
}

impl Git {
    /// The agent of a chat begins to work in this folder. Let go of the answer when it sleeps or stops.
    pub fn desk_awake(&self, desk: &Desk) -> Awake {
        *self.shelf.lock().awake.entry(desk.key.clone()).or_default() += 1;
        Awake { shelf: self.shelf.clone(), key: desk.key.clone() }
    }
}

impl Drop for Awake {
    fn drop(&mut self) {
        let gone = {
            let mut inside = self.shelf.lock();
            let left = inside.awake.get(&self.key).map_or(0, |n| n.saturating_sub(1));
            if left > 0 {
                inside.awake.insert(self.key.clone(), left);
                return;
            }
            inside.awake.remove(&self.key);
            inside.out(&self.key)
        };
        // A large list takes a moment, and then nobody has to wait for it.
        drop(gone);
    }
}

impl Shelf {
    fn lock(&self) -> MutexGuard<'_, Inside> {
        self.inside.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Nobody else can use it until it's put back.
    pub fn take(&self, key: &Id) -> Option<Book> {
        #[cfg(test)]
        if OLD_LIST.load(std::sync::atomic::Ordering::Relaxed) {
            return None;
        }
        self.lock().out(key)
    }

    pub fn put(&self, key: &Id, mut book: Book) {
        // Halfway through something that broke.
        if std::thread::panicking() || !book.can_stay() || !self.lock().awake.contains_key(key) {
            return;
        }
        book.weigh();
        if book.weight() > MOST {
            return;
        }
        let mut gone = vec![];
        let mut inside = self.lock();
        // The last agent can have gone while we counted.
        if !inside.awake.contains_key(key) {
            return;
        }
        gone.extend(inside.out(key));
        inside.books.push((key.clone(), book));
        while inside.weight() > MOST {
            gone.push(inside.books.remove(0).1);
        }
        drop(inside);
        drop(gone);
    }

    pub fn forget(&self, key: &Id) {
        let gone = self.lock().out(key);
        drop(gone);
    }

    #[cfg(test)]
    pub fn weight(&self) -> usize {
        self.lock().weight()
    }

    #[cfg(test)]
    pub fn has(&self, key: &str) -> bool {
        self.lock().books.iter().any(|b| b.0 == key)
    }
}

impl Inside {
    fn out(&mut self, key: &Id) -> Option<Book> {
        let at = self.books.iter().position(|b| b.0 == *key)?;
        Some(self.books.remove(at).1)
    }

    fn weight(&self) -> usize {
        self.books.iter().map(|b| b.1.weight()).sum()
    }
}
