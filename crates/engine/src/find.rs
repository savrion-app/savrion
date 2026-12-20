//! `@` in the message box: files and folders by a few letters of their name, also in a project with 100,000 files.
//! The names are read once and kept for a while. An answer comes from what is kept, and when that is a moment old, it's
//! read again behind it. So a key never waits for the disk, except the very first one.

use crate::engine::{Engine, blocking};
use crate::hub::lock;
use crate::problem;
use git::Names as Read;
use protocol::{Hit, Id, Problem, Project, Reply, WorksIn};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Names younger than this are as good as new.
const FRESH: Duration = Duration::from_millis(1500);
/// How long they stay after the last question.
const KEEP: Duration = Duration::from_secs(600);

#[derive(Default)]
pub struct Finder(Mutex<HashMap<Source, Arc<Place>>>);

#[derive(Clone, Eq, Hash, PartialEq)]
enum Source {
    Task(Id),
    Project(Id),
    Empty,
}

/// A move keeps the ID. A branch switch can also keep the folder.
/// A new copy sees committed files only, unlike work in the folder itself.
#[derive(PartialEq)]
enum Location {
    Task(std::path::PathBuf, String),
    Project {
        folder: String,
        base: Option<String>,
        copy: bool,
    },
    Empty,
}

/// The copy of a task, or what a new task of a project begins with.
struct Place {
    location: Location,
    /// Held while the names are read for the first time, so that a second question waits for the same names.
    first: Mutex<()>,
    now: Mutex<Kept>,
}

struct Kept {
    names: Option<Arc<Names>>,
    commit: Option<String>,
    read: Instant,
    asked: Instant,
    reading: bool,
}

/// None: nothing changed since the commit `had`.
fn read(
    e: &Engine,
    project: Option<&Project>,
    task: Option<&Id>,
    had: Option<&str>,
) -> Result<Option<Read>, Problem> {
    if let Some(task) = task {
        return Ok(Some(e.git.names(task)?));
    }
    // A chat without a folder that hasn't begun.
    match project {
        Some(p) => e.git.names_at_start(p, had),
        None => Ok(None),
    }
}

impl Finder {
    /// Runs on a thread that may wait.
    pub fn find(
        e: &Arc<Engine>,
        project: &Id,
        task: Option<&Id>,
        text: &str,
        first: &[String],
        limit: u32,
    ) -> Result<Reply, Problem> {
        // A task that is just starting has no copy yet. It will have the files of a new one.
        let started = task.and_then(|t| {
            lock(&e.extras)
                .get(t)
                .filter(|x| !x.copy.as_os_str().is_empty())
                .map(|x| (t, Location::Task(x.copy.clone(), x.start.clone())))
        });
        // Take one snapshot for both the cache key and the read. The user's
        // choice can change again before a background reader starts.
        let (key, location, project, task) = if let Some((id, location)) = started {
            (Source::Task(id.clone()), location, None, Some(id))
        } else if project.is_empty() {
            (Source::Empty, Location::Empty, None, None)
        } else {
            let p = e
                .hub
                .project(project)
                .ok_or_else(|| problem("This project is gone.", None))?;
            let location = Location::Project {
                folder: p.folder.clone(),
                base: p.base.clone(),
                copy: p.works == Some(WorksIn::Copy),
            };
            (Source::Project(p.id.clone()), location, Some(p), None)
        };
        let place = e.finder.place(e, &key, location);
        {
            let _first = lock(&place.first);
            if lock(&place.now).names.is_none() {
                let new = read(e, project.as_ref(), task, None)?.unwrap_or_default();
                let (commit, names) = (new.commit.clone(), Arc::new(Names::new(new)));
                let mut now = lock(&place.now);
                (now.names, now.commit, now.read) = (Some(names), commit, Instant::now());
            }
        }
        let (names, commit, fresh, begin) = {
            let mut now = lock(&place.now);
            now.asked = Instant::now();
            let old = now.read.elapsed() > FRESH;
            let begin = old && !now.reading;
            now.reading |= begin;
            (
                now.names.clone().unwrap_or_default(),
                now.commit.clone(),
                !old,
                begin,
            )
        };
        if begin {
            let (e, task) = (e.clone(), task.cloned());
            let work = move || {
                let new = read(&e, project.as_ref(), task.as_ref(), commit.as_deref());
                let new = new.map(|n| n.map(|n| (n.commit.clone(), Arc::new(Names::new(n)))));
                let mut now = lock(&place.now);
                // When it can't be read, the old names still help.
                if let Ok(Some((commit, names))) = new {
                    (now.names, now.commit) = (Some(names), commit);
                }
                (now.read, now.reading) = (Instant::now(), false);
                Ok(())
            };
            tokio::runtime::Handle::current().spawn(blocking(work));
        }
        Ok(Reply::Found {
            hits: names.find(text, first, limit as usize),
            fresh,
        })
    }

    fn place(&self, e: &Arc<Engine>, key: &Source, location: Location) -> Arc<Place> {
        let mut all = lock(&self.0);
        if let Some(p) = all.get(key).filter(|p| p.location == location) {
            return p.clone();
        }
        let now = Instant::now();
        let kept = Kept {
            names: None,
            commit: None,
            read: now,
            asked: now,
            reading: false,
        };
        let place = Arc::new(Place {
            location,
            first: Mutex::default(),
            now: Mutex::new(kept),
        });
        // Drop the previous index even when moving back. A pending reader
        // can only update its old Arc. Keep one expiry timer per ID.
        if all.insert(key.clone(), place.clone()).is_some() {
            return place;
        }
        let (e, key) = (Arc::downgrade(e), key.clone());
        tokio::runtime::Handle::current().spawn(async move {
            loop {
                tokio::time::sleep(KEEP).await;
                let Some(e) = e.upgrade() else { return };
                let mut all = lock(&e.finder.0);
                if all
                    .get(&key)
                    .is_none_or(|p| lock(&p.now).asked.elapsed() >= KEEP)
                {
                    all.remove(&key);
                    return;
                }
            }
        });
        place
    }
}

/// Every file and folder of one place, ready to be searched.
#[derive(Default)]
pub struct Names {
    all: Vec<Name>,
    by_path: HashMap<Box<str>, u32>,
    /// What was written last.
    latest: Vec<u32>,
}

struct Name {
    path: Box<str>,
    /// The same signs in small letters, one for one.
    low: Box<str>,
    /// Where the last part begins, in signs.
    base: u32,
    /// Which letters are in it, to leave out most names at once.
    has: u64,
    files: Option<u32>,
    /// Found when you type it, but never in front: made by a program, or only settings.
    aside: bool,
}

/// Folders that a program fills, files that only a program writes, and everything that begins with a dot.
fn aside(path: &str) -> bool {
    const MADE: [&str; 9] = [
        "dist",
        "build",
        "out",
        "target",
        "coverage",
        "vendor",
        "node_modules",
        "__pycache__",
        "storybook-static",
    ];
    let (folders, name) = path.rsplit_once('/').unwrap_or(("", path));
    let lock =
        name.ends_with(".lock") || name.ends_with("-lock.json") || name.ends_with("-lock.yaml");
    let made = |f: &str| MADE.contains(&f.to_ascii_lowercase().as_str());
    lock || name.starts_with('.') || folders.split('/').any(|f| f.starts_with('.') || made(f))
}

fn small(c: char) -> char {
    if c.is_ascii() {
        c.to_ascii_lowercase()
    } else {
        c.to_lowercase().next().unwrap_or(c)
    }
}

fn letters(text: &str) -> u64 {
    text.chars().fold(0, |all, c| {
        all | 1
            << match c {
                'a'..='z' => c as u32 - 'a' as u32,
                '0'..='9' => 26 + c as u32 - '0' as u32,
                _ => 36 + c as u32 % 28,
            }
    })
}

impl Names {
    pub fn new(read: Read) -> Names {
        let files = read.all;
        let mut folders = BTreeMap::<&str, u32>::new();
        for f in &files {
            for (i, _) in f.match_indices('/') {
                *folders.entry(&f[..=i]).or_default() += 1;
            }
        }
        let folders: Vec<(String, u32)> = folders
            .into_iter()
            .map(|(f, n)| (f.to_string(), n))
            .collect();
        let one = |path: String, files| {
            let low: String = path.chars().map(small).collect();
            let top = path.trim_end_matches('/').rfind('/').map_or(0, |i| i + 1);
            let (base, has) = (path[..top].chars().count() as u32, letters(&low));
            Name {
                base,
                has,
                files,
                aside: aside(&path),
                low: low.into(),
                path: path.into(),
            }
        };
        let all: Vec<Name> = files
            .into_iter()
            // A name that Git couldn't give as text would name another file.
            .filter(|f| !f.contains('\u{FFFD}'))
            .map(|f| one(f, None))
            .chain(folders.into_iter().map(|(f, n)| one(f, Some(n))))
            .collect();
        let by_path: HashMap<Box<str>, u32> = all
            .iter()
            .enumerate()
            .map(|(i, n)| (n.path.clone(), i as u32))
            .collect();
        let latest = read
            .latest
            .iter()
            .filter_map(|f| by_path.get(f.as_str()).copied())
            .filter(|i| !all[*i as usize].aside)
            .collect();
        Names {
            all,
            by_path,
            latest,
        }
    }

    /// The best first.
    pub fn find(&self, text: &str, first: &[String], limit: usize) -> Vec<Hit> {
        if limit == 0 {
            return vec![];
        }
        let hit = |i: u32, at: Vec<u32>| {
            let n = &self.all[i as usize];
            Hit {
                path: n.path.to_string(),
                files: n.files,
                at,
            }
        };
        let wanted: Vec<u32> = first
            .iter()
            .filter_map(|f| self.by_path.get(f.as_str()).copied())
            .collect();
        let text: String = text.replace('\\', "/").chars().map(small).collect();
        let words: Vec<Vec<char>> = text
            .split_whitespace()
            .map(|w| w.chars().collect())
            .collect();
        let bytes: Vec<Vec<u8>> = text
            .split_whitespace()
            .map(|w| w.bytes().collect())
            .collect();
        if words.is_empty() {
            let mut top: Vec<u32> = (0..self.all.len() as u32)
                .filter(|i| {
                    !self.all[*i as usize]
                        .path
                        .trim_end_matches('/')
                        .contains('/')
                })
                .collect();
            top.sort_by_key(|i| {
                let n = &self.all[*i as usize];
                (n.aside, n.files.is_none(), &n.low)
            });
            // What was written last, what the window had open, the folders those are in, and then the top of the project.
            let near: Vec<u32> = self
                .latest
                .iter()
                .take(12)
                .chain(&wanted)
                .copied()
                .collect();
            let folder = |i: &u32| {
                let n = &self.all[*i as usize];
                let (folder, _) = n.path.trim_end_matches('/').rsplit_once('/')?;
                (!n.aside).then(|| self.by_path.get(format!("{folder}/").as_str()).copied())?
            };
            let mut folders: Vec<u32> = vec![];
            for f in near.iter().filter_map(folder) {
                if !folders.contains(&f) && folders.len() < 4 {
                    folders.push(f);
                }
            }
            let mut seen = HashSet::new();
            return near
                .into_iter()
                .chain(folders)
                .chain(top)
                .filter(|i| seen.insert(*i))
                .take(limit)
                .map(|i| hit(i, vec![]))
                .collect();
        }
        let has = letters(&text.split_whitespace().collect::<String>());
        let mut higher = HashMap::<u32, i32>::new();
        for (n, i) in wanted.iter().chain(&self.latest).enumerate() {
            higher.entry(*i).or_insert((170 - 3 * n as i32).max(80));
        }
        let look = |from: usize, part: &[Name]| {
            let (mut low, mut raw, mut best, mut room) = (vec![], vec![], vec![], Room::default());
            for (i, n) in part.iter().enumerate().filter(|(_, n)| n.has & has == has) {
                // First the cheap question. Most names end here.
                if !bytes.iter().all(|w| in_order(w, n.low.bytes())) {
                    continue;
                }
                let (base, folder, size) = (n.base as usize, n.files.is_some(), n.low.len());
                let score = if n.path.is_ascii() {
                    score(
                        &bytes,
                        n.low.as_bytes(),
                        n.path.as_bytes(),
                        base,
                        folder,
                        &mut room,
                        None,
                    )
                } else {
                    low.clear();
                    low.extend(n.low.chars());
                    raw.clear();
                    raw.extend(n.path.chars());
                    score(&words, &low, &raw, base, folder, &mut room, None)
                };
                let i = (from + i) as u32;
                if let Some(score) = score {
                    room.found |= score >= 440;
                    let more = higher.get(&i).copied().unwrap_or(0) - 40 * n.aside as i32;
                    best.push((-(score + more), size, i));
                }
            }
            best
        };
        let workers = std::thread::available_parallelism()
            .map_or(1, |n| n.get())
            .min(6);
        let size = self.all.len().div_ceil(workers).max(2000);
        let mut best = std::thread::scope(|s| {
            let parts: Vec<_> = self
                .all
                .chunks(size)
                .enumerate()
                .map(|(n, part)| s.spawn(move || look(n * size, part)))
                .collect();
            parts
                .into_iter()
                .flat_map(|p| p.join().unwrap_or_default())
                .collect::<Vec<_>>()
        });
        // When the letters stand next to each other somewhere, names where they are only spread around mean something else.
        if best.iter().any(|b| b.0 <= -440) {
            best.retain(|b| b.0 <= -320);
        }
        if best.len() > limit {
            best.select_nth_unstable(limit - 1);
            best.truncate(limit);
        }
        best.sort_by(|a, b| {
            (a.0, a.1, &self.all[a.2 as usize].path).cmp(&(b.0, b.1, &self.all[b.2 as usize].path))
        });
        let marks = |(_, _, i): (i32, usize, u32)| {
            let n = &self.all[i as usize];
            let (low, raw): (Vec<char>, Vec<char>) =
                (n.low.chars().collect(), n.path.chars().collect());
            let mut at = vec![];
            score(
                &words,
                &low,
                &raw,
                n.base as usize,
                n.files.is_some(),
                &mut Room::default(),
                Some(&mut at),
            );
            at.sort_unstable();
            at.dedup();
            // JavaScript counts some signs as two.
            let mut wide = 0;
            let place: Vec<u32> = raw
                .iter()
                .map(|c| {
                    wide += c.len_utf16() as u32;
                    wide - c.len_utf16() as u32
                })
                .collect();
            hit(i, at.into_iter().map(|a| place[a as usize]).collect())
        };
        best.into_iter().map(marks).collect()
    }
}

/// A sign of a name: a byte when all of it is plain ASCII, which is much faster, and otherwise a whole letter.
trait Sign: Copy + PartialEq {
    fn sign(self) -> char;
    fn is(self, c: char) -> bool {
        self.sign() == c
    }
}
impl Sign for u8 {
    fn sign(self) -> char {
        self as char
    }
}
impl Sign for char {
    fn sign(self) -> char {
        self
    }
}

/// How well all the words fit. None: at least one doesn't. The name of the file counts more than its folders, the begin of
/// a word more than the middle, and signs next to each other more than spread ones.
fn score<T: Sign>(
    words: &[Vec<T>],
    low: &[T],
    raw: &[T],
    base: usize,
    folder: bool,
    room: &mut Room,
    mut marks: Option<&mut Vec<u32>>,
) -> Option<i32> {
    let mut sum = 0;
    for word in words {
        let (score, at) = one(word, low, raw, base, folder, room)?;
        sum += score;
        if let Some(marks) = marks.as_deref_mut() {
            match at {
                Where::Run(from) => marks.extend((from..from + word.len()).map(|i| i as u32)),
                Where::Spread(from) => {
                    let mut at = vec![];
                    spread(word, &low[from..], &raw[from..], room, Some(&mut at));
                    marks.extend(at.into_iter().map(|i| (from + i) as u32));
                }
            }
        }
    }
    // Files before folders with the same name, and what is near the top before what is deep.
    let deep = low[..base].iter().filter(|c| c.is('/')).count().min(10) as i32;
    Some(sum / words.len() as i32 - deep * 2 - if folder { 25 } else { 0 })
}

/// Whether all signs of the word are there in this order.
fn in_order<T: Sign>(word: &[T], mut name: impl Iterator<Item = T>) -> bool {
    word.iter().all(|w| name.any(|c| c == *w))
}

/// Kept from one name to the next, so that a search doesn't ask for memory 100,000 times.
#[derive(Default)]
struct Room {
    row: Vec<i32>,
    new: Vec<i32>,
    /// There is a name with the signs next to each other, so the weakest ones don't count anymore.
    found: bool,
}

enum Where {
    Run(usize),
    /// From here on, found again with `spread`.
    Spread(usize),
}

fn one<T: Sign>(
    word: &[T],
    low: &[T],
    raw: &[T],
    base: usize,
    folder: bool,
    room: &mut Room,
) -> Option<(i32, Where)> {
    if word == low {
        return Some((1200, Where::Run(0)));
    }
    let name = &low[base..low.len() - usize::from(folder)];
    // The first place where it begins a word, otherwise the first place.
    let run = |from: usize, part: &[T]| {
        let mut any = None;
        for (i, w) in part.windows(word.len()).enumerate() {
            if w == word {
                if begins(raw, from + i) {
                    return Some((from + i, true));
                }
                any = any.or(Some((from + i, false)));
            }
        }
        any
    };
    let rest = (name.len() as i32 - word.len() as i32).min(60);
    if let Some((at, word_begins)) = run(base, name) {
        let stem = name
            .iter()
            .position(|c| c.is('.'))
            .filter(|i| *i > 0)
            .unwrap_or(name.len());
        let score = match (at == base, word_begins) {
            (true, _) if word.len() == name.len() && !folder => 1100,
            (true, _) if word.len() == stem => 1050,
            (true, _) => 950,
            (_, true) => 820,
            _ => 680,
        };
        return Some((score - rest, Where::Run(at)));
    }
    if let Some((at, word_begins)) = run(0, low) {
        // What stands right in that folder before what is deeper in it.
        let after = low[at + word.len()..]
            .iter()
            .filter(|c| c.is('/'))
            .count()
            .min(10) as i32;
        let score = if word_begins { 560 } else { 440 };
        return Some((
            score - after * 12 - (low.len() as i32 / 8).min(40),
            Where::Run(at),
        ));
    }
    if let Some(q) = spread(word, name, &raw[base..], room, None) {
        return Some((300 + q - rest / 2, Where::Spread(base)));
    }
    // These come after all others, and only when there is nothing better.
    if room.found {
        return None;
    }
    spread(word, low, raw, room, None).map(|q| (q, Where::Spread(0)))
}

/// Whether a word begins at this sign: after a sign that isn't a letter or digit, or at a capital in `myFile`.
fn begins<T: Sign>(raw: &[T], i: usize) -> bool {
    let Some(before) = i.checked_sub(1).map(|b| raw[b].sign()) else {
        return true;
    };
    let now = raw[i].sign();
    !before.is_alphanumeric()
        || (now.is_uppercase() && !before.is_uppercase())
        || (now.is_numeric() != before.is_numeric())
}

/// All signs of the word in this order, with others in between. From 0 to 200, and None when they are so far apart that
/// nobody means it. `marks`: where they are.
fn spread<T: Sign>(
    word: &[T],
    low: &[T],
    raw: &[T],
    room: &mut Room,
    marks: Option<&mut Vec<usize>>,
) -> Option<i32> {
    const NO: i32 = i32::MIN / 2;
    let (n, m) = (word.len(), low.len());
    if n > m || !in_order(word, low.iter().copied()) {
        return None;
    }
    // `row[j]`: the best with the last sign exactly at `j`.
    let (Room { row, new, .. }, mut came) = (room, vec![]);
    row.clear();
    row.resize(m, NO);
    for (i, w) in word.iter().enumerate() {
        new.clear();
        new.resize(m, NO);
        let mut from = if marks.is_some() {
            vec![usize::MAX; m]
        } else {
            vec![]
        };
        // The best place of the sign before, with one less for each sign in between.
        let (mut best, mut best_at) = match i {
            0 => (NO, usize::MAX),
            _ => (row[i - 1].max(NO + 3) - 3, i - 1),
        };
        for j in i..m {
            if low[j] == *w {
                let here = if begins(raw, j) { 10 } else { 0 };
                let next = if i > 0 && j > 0 { row[j - 1] + 8 } else { NO };
                let (score, at) = match i {
                    0 => (here - (j as i32).min(4), usize::MAX),
                    _ if next >= best => (next + here, j - 1),
                    _ => (best + here, best_at),
                };
                new[j] = if score < NO / 2 { NO } else { score };
                if let Some(from) = from.get_mut(j) {
                    *from = at;
                }
            }
            best = if best > NO / 2 { best - 1 } else { NO };
            if i > 0 && row[j] - 3 > best {
                (best, best_at) = (row[j] - 3, j);
            }
        }
        std::mem::swap(row, new);
        if marks.is_some() {
            came.push(from);
        }
    }
    let (end, best) = row
        .iter()
        .copied()
        .enumerate()
        .max_by_key(|(j, s)| (*s, std::cmp::Reverse(*j)))?;
    if let Some(marks) = marks {
        let mut at = end;
        for from in came.iter().rev() {
            marks.push(at);
            at = from[at];
        }
    }
    let each = best * 10 / n as i32;
    // Below this they are only there by chance.
    (each >= 25 || n == 1).then(|| (each * 200 / 180).clamp(0, 200))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(all: &[&str]) -> Names {
        Names::new(Read {
            all: all.iter().map(|s| s.to_string()).collect(),
            ..Read::default()
        })
    }

    fn found(n: &Names, text: &str, first: &[&str]) -> Vec<String> {
        let first: Vec<String> = first.iter().map(|s| s.to_string()).collect();
        n.find(text, &first, 60)
            .into_iter()
            .map(|h| h.path)
            .collect()
    }

    const SHOP: [&str; 14] = [
        "src/calendar/Calendar.tsx",
        "src/calendar/calendar.css",
        "src/calendar/days.ts",
        "src/calendar/week/Week.tsx",
        "tests/calendar.test.ts",
        "src/payments/RetryQueue.ts",
        "src/payments/refund.ts",
        "src/login/session-store.ts",
        "package.json",
        "packages/ui/package.json",
        "README.md",
        "docs/My notes (old).md",
        "docs/straße/Überblick.md",
        "app/routes/$id.tsx",
    ];

    #[test]
    fn the_name_of_a_file_counts_more_than_its_folder() {
        let n = names(&SHOP);
        let cal = found(&n, "cal", &[]);
        assert_eq!(
            cal[..4],
            [
                "src/calendar/Calendar.tsx",
                "src/calendar/calendar.css",
                "tests/calendar.test.ts",
                "src/calendar/"
            ]
            .map(String::from),
            "{cal:?}"
        );
        assert!(cal.iter().position(|p| p.ends_with("days.ts")) > Some(3));
        assert_eq!(
            found(&n, "package.json", &[])[..2],
            ["package.json", "packages/ui/package.json"]
        );
        for (text, want) in [
            ("readme", "README.md"),
            ("rq", "src/payments/RetryQueue.ts"),
            ("retryq", "src/payments/RetryQueue.ts"),
            ("sestore", "src/login/session-store.ts"),
            ("pay/ref", "src/payments/refund.ts"),
            ("pay\\ref", "src/payments/refund.ts"),
            ("payments refund", "src/payments/refund.ts"),
            ("refund pay", "src/payments/refund.ts"),
            ("srccalday", "src/calendar/days.ts"),
            ("notes old", "docs/My notes (old).md"),
            ("ÜBER", "docs/straße/Überblick.md"),
            ("$id", "app/routes/$id.tsx"),
            ("calendar.tsx", "src/calendar/Calendar.tsx"),
        ] {
            assert_eq!(
                found(&n, text, &[]).first().map(String::as_str),
                Some(want),
                "{text}"
            );
        }
        assert_eq!(found(&n, "zzz", &[]), [""; 0]);
        assert_eq!(found(&n, "calendarq", &[]), [""; 0]);
    }

    #[test]
    fn what_changed_comes_first_but_never_before_a_better_name() {
        let n = names(&SHOP);
        assert_eq!(
            found(&n, "cal", &["src/calendar/calendar.css"])[0],
            "src/calendar/calendar.css"
        );
        assert_eq!(
            found(&n, "refund", &["src/payments/RetryQueue.ts"])[0],
            "src/payments/refund.ts"
        );
        // Without letters: those, then the top of the project with folders first. What is gone isn't there.
        let all = found(&n, " ", &["src/payments/refund.ts", "gone.ts", "README.md"]);
        let want = [
            "src/payments/refund.ts",
            "README.md",
            "src/payments/",
            "app/",
            "docs/",
            "packages/",
            "src/",
            "tests/",
            "package.json",
        ];
        assert_eq!(all, want);
    }

    #[test]
    fn what_a_program_made_comes_last_and_what_you_wrote_first() {
        let all = [
            ".github/workflows/ci.yml",
            ".gitignore",
            "dist/index.html",
            "package-lock.json",
            "package.json",
            "src/index.html",
            "src/shop/cart.ts",
            "docs/a.md",
        ];
        let n = Names::new(Read {
            all: all.map(String::from).into(),
            latest: ["dist/index.html", "src/shop/cart.ts"]
                .map(String::from)
                .into(),
            commit: None,
        });
        let want = [
            "src/shop/cart.ts",
            "src/shop/",
            "docs/",
            "src/",
            "package.json",
            ".github/",
            "dist/",
            ".gitignore",
            "package-lock.json",
        ];
        assert_eq!(found(&n, "", &[]), want);
        assert_eq!(
            found(&n, "index", &[]),
            ["src/index.html", "dist/index.html"]
        );
        assert_eq!(found(&n, "dist", &[])[0], "dist/");
        assert_eq!(found(&n, "ci", &[])[0], ".github/workflows/ci.yml");
    }

    #[test]
    fn a_folder_shows_what_is_in_it() {
        let n = names(&SHOP);
        let all = found(&n, "src/calendar/", &[]);
        assert_eq!(all.len(), 6, "{all:?}");
        assert!(
            all[0] == "src/calendar/" && all[4..].iter().all(|p| p.contains("week")),
            "{all:?}"
        );
        assert!(
            found(&n, "calendar", &[])
                .iter()
                .position(|p| p == "src/calendar/")
                == Some(3)
        );
        assert_eq!(
            n.find("src/cal", &[], 60)
                .iter()
                .find(|h| h.path == "src/calendar/")
                .unwrap()
                .files,
            Some(4)
        );
    }

    #[test]
    fn marks_are_where_javascript_expects_them() {
        let n = names(&["src/\u{1F680}launch/Rocket.ts"]);
        assert_eq!(n.find("rock", &[], 1)[0].at, [13, 14, 15, 16]);
        assert_eq!(
            names(&["src/RetryQueue.ts"]).find("rq", &[], 1)[0].at,
            [4, 9]
        );
        assert_eq!(
            names(&["İstanbul/a.ts"]).find("a.ts", &[], 1)[0].at,
            [9, 10, 11, 12]
        );
    }

    /// In a project with 100,000 files an answer is there within 50 ms, also in this slow build of the tests it stays
    /// below half a second. `cargo test -p engine --release how_long -- --nocapture` prints the real numbers.
    #[test]
    fn how_long_a_key_takes_with_100_000_files() {
        let words = [
            "cart", "order", "login", "session", "calendar", "invoice", "report", "parser",
            "token", "stream",
        ];
        let files = (0..100_000_usize)
            .map(|i| {
                let w = |n: usize| words[(i / n) % 10];
                format!(
                    "packages/{}-{}/src/{}/{}{}View{i}.tsx",
                    w(1000),
                    i / 5000,
                    w(100),
                    w(10),
                    w(1)
                )
            })
            .collect();
        let t = Instant::now();
        let n = Names::new(Read {
            all: files,
            ..Read::default()
        });
        println!("ready in {:?}", t.elapsed());
        let mut slowest = Duration::ZERO;
        for text in [
            "c",
            "ca",
            "cal",
            "calv",
            "calendarview",
            "pkgcalinv",
            "src/login/ses",
            "invoice 4242",
            "e",
        ] {
            let t = Instant::now();
            let found = n.find(text, &[], 60).len();
            let took = t.elapsed();
            println!("{text}: {found} in {took:?}");
            slowest = slowest.max(took);
        }
        let most = if cfg!(debug_assertions) { 2000 } else { 50 };
        assert!(slowest < Duration::from_millis(most), "{slowest:?}");
    }
}
