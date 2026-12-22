//! A copy of every file, before a command that can change any of them. Nothing here has a time limit: it goes on until
//! every file that can have a copy has one.

use super::book::{Has, Known, Line, Side, Why, now};
use super::look::outside;
use super::{Desk, Room};
use crate::Git;
use crate::merge::blobs;
use protocol::{LeftAlone, Problem};
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// How long one part reads files. In between, the steps that name their files go on.
const PART: Duration = Duration::from_secs(1);
/// When a look took longer than this, the user can have saved something during it.
const LONG: Duration = Duration::from_millis(300);
/// Longer than someone else waits before they try again, see `Hold`.
const TURN: Duration = Duration::from_millis(20);
/// What Git LFS puts in the place of a file. It has the file itself.
const LFS: &[u8] = b"version https://git-lfs";

impl Git {
    /// Looks at the folder, and keeps what is in every file that has no copy yet. `each` hears after every part how many
    /// files have one, and of how many; with `false` it ends there. Gives the files that nobody has a copy of, the largest
    /// first. What the project leaves out (`.gitignore`) isn't in that, and what only an agent ever wrote.
    pub fn desk_ready(&self, desk: &Desk, each: &mut dyn FnMut(u32, u32) -> bool) -> Result<Vec<LeftAlone>, Problem> {
        let (mut before, mut again) = (usize::MAX, true);
        loop {
            let begun = Instant::now();
            let mut room = self.room(desk)?;
            room.part = Some(PART);
            room.look(None)?;
            room.check_theirs()?;
            let (own, waits) = room.waits();
            let (read, without) = (room.read, if waits == 0 || waits >= before { room.without() } else { vec![] });
            drop(room);
            let go = each(own as u32, (own + waits) as u32);
            // When nothing came to it, the rest can't have a copy now.
            if !go || (waits == 0 || waits >= before) && !(again && read && begun.elapsed() > LONG) {
                return Ok(without);
            }
            if waits == 0 || waits >= before {
                again = false;
            }
            before = waits;
            std::thread::sleep(TURN);
        }
    }
}

impl Room<'_> {
    /// How many files have a copy in our store, and how many can still get one.
    fn waits(&self) -> (usize, usize) {
        let own = self.book.table().values().filter(|k| matches!(k.has, Has::Own(_))).count();
        let later = |k: &&Known| matches!(k.has, Has::Not(Why::Later | Why::Full));
        let mut sizes: Vec<u64> = self.book.table().values().filter(later).map(|k| k.size).collect();
        if sizes.is_empty() {
            return (own, 0);
        }
        sizes.sort();
        let mut room = self.spare().wide;
        let fits = |size: &&u64| {
            let fits = **size <= room;
            room = room.saturating_sub(**size);
            fits
        };
        (own, sizes.iter().take_while(fits).count())
    }

    fn without(&self) -> Vec<LeftAlone> {
        // A film that a command of the agent makes is its own to change, until somebody else does.
        let mut made: HashMap<&String, u64> = HashMap::new();
        for line in self.book.lines().iter().flatten() {
            let Line::Look { at, dids, .. } = line else { continue };
            for one in dids {
                let surely = !one.tasks.is_empty() && !one.maybe && !one.ran;
                if !surely {
                    made.remove(&one.path);
                } else if one.before == Side::Gone || made.contains_key(&one.path) {
                    made.insert(&one.path, *at);
                }
            }
        }
        let mut all: Vec<(&String, u64, Why)> = vec![];
        let ours = |(p, k): &(&String, &Known)| !k.out && !outside(p) && !made.get(p).is_some_and(|at| k.time <= *at);
        for (path, k) in self.book.table().iter().filter(ours) {
            if let Has::Not(why) = k.has {
                all.push((path, k.size, why));
            }
        }
        all.sort_by(|a, b| (b.1, a.0).cmp(&(a.1, b.0)));
        all.into_iter().map(|(path, _, why)| LeftAlone { path: path.clone(), why: why.words().into() }).collect()
    }

    /// The user's own Git has most files of a project, so we have no second copy of those. But some it has in another form:
    /// with other line ends, or in another alphabet. Then the exact bytes are only in the folder, and we keep them too.
    fn check_theirs(&mut self) -> Result<(), Problem> {
        let mark = self.dir.join("checked");
        if mark.exists() {
            return Ok(());
        }
        let theirs = self.book.table().iter().filter_map(|(path, k)| match &k.has {
            Has::Theirs(id) => Some((path.clone(), id.clone(), k.size)),
            _ => None,
        });
        let theirs: Vec<(String, String, u64)> = theirs.collect();
        let git = || self.git.git.user(&self.top);
        let ask: String = theirs.iter().map(|t| format!("{}\n", t.1)).collect();
        let sizes = match theirs.is_empty() {
            true => String::new(),
            false => git().args(["cat-file", "--batch-check=%(objectsize)"]).input(ask).text()?,
        };
        let mut sizes = sizes.lines().map(|l| l.trim().parse::<u64>().ok());
        let other: Vec<(String, String, u64)> =
            theirs.into_iter().filter(|t| sizes.next().flatten() != Some(t.2)).collect();
        let mut odd = vec![];
        blobs(git(), other.iter().map(|t| t.1.as_str()), |i, blob| {
            let mut bytes = vec![];
            if let Some(b) = blob {
                b.read_to_end(&mut bytes)?;
            }
            if !bytes.starts_with(LFS) && !super::store::fits(&bytes, other[i].2) {
                odd.push(other[i].0.clone());
            }
            Ok(())
        })?;
        if !odd.is_empty() {
            let mut table = self.book.table().clone();
            for path in odd {
                if let Some(k) = table.get_mut(&path) {
                    k.has = Has::Not(Why::Later);
                }
            }
            self.book.looked(Line::Look { at: now(), snap: None, full: false, dids: vec![] }, table)?;
        }
        crate::text_file(&mark, "1")
    }
}
