//! Looks what changed in the folder, and decides by whom.
//!
//! A file that a step named is of that task. For commands we only know when they ran: a file that changed while a command of
//! one task ran is most likely of that task, and we say that it can be the user's. When nothing ran it's of the user. When
//! several ran it can be of either, and then we say that.

use super::Room;
use super::book::{Has, Known, Line, One, Side, Table, Why, nanos, now};
use super::clock::{self, Clock};
use super::names::{Names, Stamp, stamp};
use super::steps::{self, BEHIND, Busy};
use super::store::{BIG, From, Kept, NEXT, Rank, SMALL, is_same};
use super::sum;
use super::worth::{made, small_out, whole};
use crate::push::key_file;
use crate::scan::{can_save, is_env};
use crate::tree::ignored;
use crate::{other, run};
use protocol::{Id, Problem};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::Instant;

/// A file in the folder. What's in it wasn't read.
struct Found {
    path: String,
    time: u64,
    size: u64,
    id: u64,
    change: u64,
    online: bool,
    /// The project leaves it out.
    out: bool,
    program: bool,
    /// Why it's only in the table with its time and size, and never read.
    only: Option<Why>,
}

/// A file that isn't as the table says.
struct Differs {
    path: String,
    before: Option<Known>,
    found: Option<Found>,
    by: By,
    /// It's still the same file, but now we can read it.
    fill: bool,
    /// Its size and time are the same, but something of it changed. Mostly that's only its name or who may read it.
    touched: bool,
    out: bool,
}

impl Found {
    fn stamp(&self) -> Stamp {
        Stamp { size: self.size, id: self.id, time: self.time, change: self.change }
    }

    /// As the table says. What we don't read can't be compared, so its size and time have to be enough then.
    fn is(&self, k: &Known) -> bool {
        k.is(&self.stamp()) || (self.online || self.only.is_some()) && k.looks_like(&self.stamp())
    }
}

/// Whose a change is. The bools are as in [`One`].
#[derive(Default)]
struct By {
    tasks: Vec<Id>,
    maybe: bool,
    ran: bool,
}

/// When somebody changed a file, in nanoseconds since 1970.
#[derive(Debug, Clone, Copy)]
enum When {
    /// Its own time. 0: nobody knows.
    Wrote(u64),
    /// Its own time is as it was before, and this is when anything of it changed last. So it was written then or earlier.
    Touched(u64),
}

/// A step of an agent that is over.
pub struct Ended<'a> {
    pub task: &'a Id,
    /// How it left each of its files, in the same order. None: there was no such file.
    pub left: &'a [Option<Stamp>],
    /// When, by our clock.
    pub at: u64,
}

/// What ran since the last look, and what a time of a file says about that.
struct Past<'a> {
    busy: Vec<Busy<'a>>,
    /// The clock of this computer went back since then.
    back: bool,
    since: u64,
    now: u64,
    clock: Clock,
}

/// So far beside a step a time can still be of it, on a disk whose clock is nearly ours.
const NEAR: u64 = 2 * BEHIND;

/// A file that a step names: what we had of it, whose it is, and if the project leaves it out.
type Want = (String, Option<Known>, By, bool);

/// More files than this that the project leaves out are made by a program, so we keep no copy of them.
const OUT_FILES: usize = 2000;
/// Until this many in one such folder we do know when one changes.
const OUT_LIST: usize = 20_000;

impl Room<'_> {
    /// `snap`: a moment this task can go back to. Gives the number of this look.
    pub fn look(&mut self, snap: Option<&Id>) -> Result<String, Problem> {
        let (at, fresh) = (now(), self.book.fresh());
        let mut table = self.book.take_table();
        // Steps can name files before the first look is over.
        let early = if fresh { std::mem::take(&mut table) } else { Table::new() };
        if fresh {
            table = self.theirs_now()?;
        }
        if fresh {
            let _ = fs::remove_file(self.dir.join("checked"));
        }
        // From here on, what a step does is for the look after this one as well. Without this line only times say that.
        let _ = steps::add(&self.dir, &steps::Step::Look { at });
        let found = self.walk(&table)?;
        let mut learned = false;
        for f in &found {
            let Some(k) = table.get_mut(&f.path).filter(|k| f.is(k)) else { continue };
            if k.id == 0 && f.id != 0 {
                (k.id, learned) = (f.id, true);
            }
            if k.program != f.program {
                (k.program, learned) = (f.program, true);
            }
            if k.change != f.change && f.change != 0 {
                (k.change, learned) = (f.change, true);
            }
        }
        let later = |k: &Known| matches!(k.has, Has::Not(Why::Later | Why::Full));
        let spare = if table.values().any(later) { self.spare().wide } else { 0 };
        let mut differs = self.differs(&table, found, fresh, spare);
        differs.retain(|d| !early.contains_key(&d.path));
        learned |= self.only_touched(&mut table, &mut differs)?;
        let line = |dids| Line::Look { at, snap: snap.cloned(), full: true, dids };
        if differs.is_empty() && !fresh && learned {
            self.book.looked(line(vec![]), table)?;
            steps::shorten(&self.dir, at);
            return Ok(self.number());
        }
        if differs.is_empty() && !fresh {
            self.book.give_table(table);
            // Nothing is lost when this line is: then it's the same moment as the one before.
            self.book.add(line(vec![]), false)?;
            steps::shorten(&self.dir, at);
            return Ok(self.number());
        }

        self.read = true;
        // Everything that we have to read, with one `git`.
        let mut read = vec![];
        let mut places = vec![];
        for d in &differs {
            let new = d.found.as_ref().filter(|f| !f.online && f.only.is_none()).map(|f| {
                // What somebody touched comes before what is only there.
                let rank = match d.before.is_some() && !d.fill && !d.touched || !d.by.tasks.is_empty() {
                    true => Rank::Touched,
                    false if made(&d.path) => Rank::Made,
                    false => Rank::Wide,
                };
                read.push(From::File(self.top.join(&d.path), f.size, rank));
                read.len() - 1
            });
            let old = match &d.before {
                Some(Known { has: Has::Theirs(id), size, .. }) if !d.by.tasks.is_empty() => {
                    read.push(From::Theirs(id.clone(), *size));
                    Some(read.len() - 1)
                }
                _ => None,
            };
            places.push((new, old));
        }
        let kept = self.keep(read)?;
        let side = |k: &Kept| k.has.clone().map_or_else(Side::Not, Side::Blob);

        let mut dids = vec![];
        for (d, (new, old)) in differs.into_iter().zip(places) {
            let before = match (&d.before, old) {
                (_, Some(old)) => side(&kept[old]),
                (None, _) => Side::Gone,
                (Some(Known { has: Has::Own(id), .. }), _) => Side::Blob(id.clone()),
                (Some(Known { has: Has::Not(why), .. }), _) => Side::Not(*why),
                (Some(Known { has: Has::Theirs(_), .. }), _) => Side::Not(Why::Lost),
            };
            let after = match (&d.found, new) {
                (None, _) => Side::Gone,
                (_, Some(new)) => side(&kept[new]),
                (Some(Found { only: Some(why), .. }), _) => Side::Not(*why),
                // Online only, but still the same file as before.
                (Some(f), None) if d.before.as_ref().is_some_and(|b| b.size == f.size) => {
                    if let Some(k) = table.get_mut(&d.path) {
                        (k.time, k.id, k.change) = (f.time, f.id, f.change);
                    }
                    continue;
                }
                _ => Side::Not(Why::Online),
            };
            // It can't be read now, and no task can have done it. Then the next look tries it again.
            if d.touched && d.by.tasks.is_empty() && matches!(after, Side::Not(_)) {
                continue;
            }
            let program =
                [d.before.as_ref().map(|k| k.program), d.found.as_ref().map(|f| f.program)].contains(&Some(true));
            match (&d.found, &after) {
                (None, _) => drop(table.remove(&d.path)),
                (Some(f), Side::Blob(id)) => {
                    let time = new.map_or(f.time, |n| kept[n].time);
                    let size = new.map_or(f.size, |n| kept[n].size);
                    let (id, change, has) = (f.id, f.change, Has::Own(id.clone()));
                    table.insert(d.path.clone(), Known { time, size, id, change, has, out: d.out, program: f.program });
                }
                (Some(f), Side::Not(why)) => {
                    let Stamp { time, size, id, change } = f.stamp();
                    let has = Has::Not(*why);
                    table.insert(d.path.clone(), Known { time, size, id, change, has, out: d.out, program: f.program });
                }
                (Some(_), Side::Gone) => {}
            }
            let By { tasks, maybe, ran } = match d.fill && before != after {
                true => self.whose(&d.path, d.before.as_ref()),
                false => d.by,
            };
            if !tasks.is_empty() && (before != after || matches!(before, Side::Not(_)) && !d.fill) {
                dids.push(One {
                    path: d.path,
                    before,
                    after,
                    tasks,
                    maybe,
                    ran,
                    out: d.out,
                    program,
                    ..One::default()
                });
            }
        }
        for (path, known) in early {
            table.insert(path, known);
        }
        self.book.looked(line(dids), table)?;
        steps::shorten(&self.dir, at);
        Ok(self.number())
    }

    /// Takes out the files that somebody touched and that still have the same in them. That can be all of them at once, such as
    /// after a backup, so no Git is asked and nothing is kept for it. True: the table changed.
    fn only_touched(&self, table: &mut Table, differs: &mut Vec<Differs>) -> Result<bool, Problem> {
        /// What is known of one of them.
        #[derive(Clone, Copy, PartialEq)]
        enum Is {
            Same,
            /// There was no time for it.
            Later,
            /// It has something else in it, or it can't be read now.
            Other,
        }
        let (until, top) = (Instant::now() + NEXT, &self.top);
        let look = |d: &Differs| {
            let (Some(k), Some(f)) = (&d.before, &d.found) else { return Is::Other };
            match () {
                // Without a copy there is nothing to compare it with.
                () if f.size > BIG => Is::Same,
                // Nobody waits for these: the next look goes on with them.
                () if d.by.tasks.is_empty() && Instant::now() > until => Is::Later,
                () if fs::read(top.join(&d.path)).is_ok_and(|b| is_same(&b, &k.has)) => Is::Same,
                () => Is::Other,
            }
        };
        let touched: Vec<usize> = (0..differs.len()).filter(|i| differs[*i].touched).collect();
        if touched.is_empty() {
            return Ok(false);
        }
        // Several at a time: on Windows most of it is waiting for a file to open.
        let (next, found) = (AtomicUsize::new(0), Mutex::new(vec![None; differs.len()]));
        let all: &[Differs] = differs;
        let work = || {
            while let Some(i) = touched.get(next.fetch_add(1, Ordering::Relaxed)) {
                let is = look(&all[*i]);
                found.lock().unwrap_or_else(PoisonError::into_inner)[*i] = Some(is);
            }
        };
        match touched.len() {
            ..8 => work(),
            _ => std::thread::scope(|s| {
                for _ in 0..8 {
                    s.spawn(work);
                }
            }),
        }
        let mut found = found.into_inner().unwrap_or_else(PoisonError::into_inner).into_iter();
        let (mut same, mut theirs) = (vec![], vec![]);
        differs.retain(|d| {
            let Some(is) = found.next().flatten() else { return true };
            let (change, has) = (d.found.as_ref().map_or(0, |f| f.change), d.before.as_ref());
            match (is, has.map(|k| (&k.has, k.size))) {
                (Is::Same, _) => same.push((d.path.clone(), change)),
                (Is::Other, Some((Has::Theirs(id), size))) => {
                    theirs.push((d.path.clone(), change, From::Theirs(id.clone(), size)));
                }
                _ => {}
            }
            is == Is::Other
        });
        // The user's own Git can have only a note about a file, as with Git LFS. Then its size and time have to be enough.
        if !theirs.is_empty() {
            let (names, from): (Vec<_>, Vec<_>) =
                theirs.into_iter().map(|(path, change, from)| ((path, change), from)).unzip();
            let unknown: Vec<(String, u64)> =
                names.into_iter().zip(self.keep(from)?).filter(|(_, k)| k.has.is_err()).map(|(n, _)| n).collect();
            let gone: HashSet<&str> = unknown.iter().map(|u| u.0.as_str()).collect();
            differs.retain(|d| !gone.contains(d.path.as_str()));
            same.extend(unknown);
        }
        for (path, change) in &same {
            if let Some(k) = table.get_mut(path) {
                k.change = *change;
            }
        }
        Ok(!same.is_empty())
    }

    /// Of a file that we couldn't keep before: maybe a task changed it then. In that case this is how it became.
    fn whose(&self, path: &str, known: Option<&Known>) -> By {
        let Some(Known { has: Has::Not(why), .. }) = known else { return By::default() };
        let last = self.book.ones(0).filter(|o| o.path == path).last();
        let of = |o: &One| By { tasks: o.tasks.clone(), maybe: o.maybe, ran: o.ran };
        last.filter(|o| o.after == Side::Not(*why)).map_or_else(By::default, of)
    }

    /// After we put something there ourselves. No task did that, also not one whose command runs at this moment.
    pub fn look_at_ours(&mut self) -> Result<(), Problem> {
        self.ours = true;
        let done = self.look(None);
        self.ours = false;
        done.map(drop)
    }

    /// The bytes of these files, with what they were before. `who`: the task whose step just ended; what changed after that is
    /// for the next look. None: a step that will change them is about to begin, so what is in them now is of
    /// whoever did it.
    pub fn note(&mut self, ended: Option<Ended>, files: &[String]) -> Result<(), Problem> {
        let who = ended.as_ref().map(|e| e.task);
        let steps = steps::read(&self.dir);
        let past = self.past(&steps);
        // What each edit says about the clock of the disk: the file, its time, and since when it could be written.
        let mut times: Vec<(String, u64, u64)> = vec![];
        let mut want: Vec<Want> = vec![];
        // Only touched, as far as we know.
        let mut unsure: Vec<String> = vec![];
        let mut dids = vec![];
        let mut without = |path: &String, why: Why, out: bool, book: &super::Book| {
            let Some(task) = who else { return };
            let said = book.ones(0).any(|o| o.path == *path && o.tasks.contains(task) && o.after == Side::Not(why));
            if !said {
                let (before, after) = (Side::Not(why), Side::Not(why));
                dids.push(One { path: path.clone(), before, after, tasks: vec![task.clone()], out, ..One::default() });
            }
        };
        for (n, path) in files.iter().enumerate() {
            let path = &self.as_written(path);
            let name = path.rsplit('/').next().unwrap_or(path);
            if want.iter().any(|w| w.0 == *path) || !can_save(name) || !self.is_real(path) {
                continue;
            }
            let elsewhere = outside(path);
            if elsewhere && holds_keys(path) {
                without(path, Why::Keys, false, &self.book);
                continue;
            }
            let known = self.book.table().get(path).cloned();
            let full = self.top.join(path);
            let there = fs::symlink_metadata(&full).ok().filter(fs::Metadata::is_file);
            let time = there.as_ref().and_then(|m| m.modified().ok()).map_or(0, nanos);
            let is = there.as_ref().map(|m| {
                let more = stamp(&full).ok().flatten().unwrap_or(Stamp { size: 0, id: 0, time: 0, change: 0 });
                Stamp { time, size: m.len(), ..more }
            });
            let has = |test: fn(&Known, &Stamp) -> bool| {
                time > 0 && known.as_ref().zip(is.as_ref()).is_some_and(|(k, is)| test(k, is))
            };
            let same = has(Known::is);
            // The same as before, but we have no copy of it yet, and this is the last moment for one.
            let fill = same && who.is_none() && known.as_ref().is_some_and(|k| matches!(k.has, Has::Not(_)));
            if (same && !fill) || (known.is_none() && there.is_none()) {
                continue;
            }
            // Not as the step left it: somebody else is in it now. The time alone doesn't say that, because the disk can have
            // another clock than we have.
            if let Some((left, at)) = ended.as_ref().and_then(|e| Some((e.left.get(n)?, e.at))) {
                let as_left = match (left, stamp(&full).ok().flatten()) {
                    (Some(left), Some(is)) => left.is_file(&is),
                    // It's gone, or the disk doesn't say how it is. Then only its time is left.
                    (None, None) => there.is_none() || time <= at,
                    _ => false,
                };
                if !as_left {
                    continue;
                }
            }
            // Reading it would download it.
            if there.as_ref().is_some_and(online) {
                continue;
            }
            // It changed since the last look, and exactly these bytes are in our store already. So there is nothing to keep and
            // nothing to write down. Without this every next edit of a file would wait for a Git that finds that out.
            if let (Some(Known { has: Has::Own(id), .. }), Some(is)) = (&known, &is)
                && is.size <= SMALL
                && self.is_kept(&full, id)
            {
                continue;
            }
            // Something of it changed, but not what is in it.
            let touched = has(Known::looks_like) && !fill;
            let small = is.as_ref().is_some_and(|i| i.size <= BIG);
            if let (true, true, Some(k)) = (touched, small, &known)
                && fs::read(&full).is_ok_and(|b| is_same(&b, &k.has))
            {
                continue;
            }
            let out = match &known {
                Some(k) => k.out,
                None if elsewhere => false,
                None => is_env(name) || !ignored(self.tree().look(), &[path])?.is_empty(),
            };
            // It was there before the step, and we didn't have it: then the step didn't make it.
            let born = there.as_ref().and_then(|m| m.created().ok()).map_or(0, nanos);
            let new = known.is_none() && who.is_some();
            // With another clock nobody knows if it was there. Then we don't say that the step made it, or an Undo would delete it.
            let odd = past.clock == Clock::Other || time > past.now.saturating_add(BEHIND);
            let began = began(&past.busy, who, path);
            if new && out && (born <= past.since || odd) {
                without(path, if is_env(name) { Why::Env } else { Why::Ignored }, true, &self.book);
            } else if new && elsewhere && (odd || !began.is_some_and(|b| born >= b)) {
                // No look goes there, so only this says that the step made it.
                without(path, Why::Lost, false, &self.book);
            } else if known.is_some() || elsewhere || !self.book.fresh() {
                let by = match who {
                    Some(task) => By { tasks: vec![task.clone()], ..By::default() },
                    None if fill => self.whose(path, known.as_ref()),
                    None if out || elsewhere => By::default(),
                    None if touched => by(&past, path, When::Touched(is.map_or(0, |i| i.change)), false),
                    None => by(&past, path, When::Wrote(time), false),
                };
                if let (Some(from), true, false) = (began, there.is_some(), elsewhere || past.back) {
                    times.push((path.clone(), time, from));
                }
                if touched && who.is_none() {
                    unsure.push(path.clone());
                }
                want.push((path.clone(), known, by, out));
            }
        }
        let mut read = vec![];
        for (path, known, ..) in &want {
            if let Some(Known { has: Has::Theirs(id), size, .. }) = known {
                read.push(From::Theirs(id.clone(), *size));
            }
            if let Ok(m) = fs::symlink_metadata(self.top.join(path))
                && m.is_file()
            {
                read.push(From::File(self.top.join(path), m.len(), Rank::Touched));
            } else {
                // So that every file has its own answer, whatever happens to it now.
                read.push(From::File(self.top.join(path), 0, Rank::Touched));
            }
        }
        let mut kept = self.keep(read)?.into_iter();
        for (path, known, By { tasks, maybe, ran }, out) in want {
            let new = known.is_none();
            let is =
                fs::symlink_metadata(self.top.join(&path)).is_ok_and(|m| m.is_file() && crate::sys::is_program(&m));
            let program = is || known.as_ref().is_some_and(|k| k.program);
            let mut side = || kept.next().map_or(Side::Gone, |k| k.has.map_or_else(Side::Not, Side::Blob));
            let before = match known {
                Some(Known { has: Has::Theirs(_), .. }) => side(),
                Some(Known { has: Has::Own(id), .. }) => Side::Blob(id),
                Some(Known { has: Has::Not(why), .. }) => Side::Not(why),
                None => Side::Gone,
            };
            let mut after = side();
            if fs::symlink_metadata(self.top.join(&path)).is_err() || self.missing(&path) {
                after = Side::Gone;
            }
            // There is nothing to compare it with. See [`Room::only_touched`].
            if matches!(before, Side::Not(_)) && unsure.contains(&path) {
                continue;
            }
            // A file that can't be read now is for the next look.
            if before != after && (!matches!(after, Side::Not(_)) || new && who.is_none()) {
                if let (Some(ended), Some((_, time, from))) = (&ended, times.iter().find(|t| t.0 == path)) {
                    clock::learn(&self.dir, &self.top, *time, *from, ended.at);
                }
                dids.push(One { path, before, after, tasks, maybe, ran, out, program, ..One::default() });
            }
        }
        if dids.is_empty() {
            return Ok(());
        }
        self.book.add(Line::Look { at: now(), snap: None, full: false, dids }, true)
    }

    /// If this file has these bytes of our store now. It reads the file, so it doesn't matter when it changed. False when they
    /// aren't there as a file of their own: then Git says it, and keeps them again if it doesn't have them. Our copy itself
    /// isn't read, so one that is damaged stays as it is, here and in Git.
    fn is_kept(&self, file: &Path, id: &str) -> bool {
        #[cfg(test)]
        if super::shelf::OLD_KEEP.load(std::sync::atomic::Ordering::Relaxed) {
            return false;
        }
        let Some((folder, name)) = id.split_at_checked(2) else { return false };
        let object = self.dir.join("store.git").join("objects").join(folder).join(name);
        fs::metadata(object).is_ok_and(|m| m.is_file() && m.len() > 0)
            && fs::read(file).is_ok_and(|b| sum::of(&b) == id)
    }

    /// After a command: what is in these files now, as a look would find it. Someone can save them again before the next look,
    /// and then that would count for all of it. Only files that we know already, and not those that the project leaves out.
    pub fn note_named(&mut self, files: &[String]) -> Result<(), Problem> {
        let mut files: Vec<String> = files.iter().map(|f| self.as_written(f)).collect();
        files.retain(|f| self.book.table().get(f).is_some_and(|k| !k.out));
        match files.is_empty() {
            true => Ok(()),
            false => self.note(None, &files),
        }
    }

    /// Agents write a name sometimes with other capitals than the file has. For Windows that's the same file.
    fn as_written(&self, path: &str) -> String {
        if outside(path) {
            // One name for one file, without links on the way.
            return whole(Path::new(path));
        }
        if !cfg!(any(windows, target_os = "macos")) || self.book.table().contains_key(path) {
            return path.into();
        }
        let low = path.to_lowercase();
        if let Some(known) = self.book.table().keys().find(|k| k.len() == path.len() && k.to_lowercase() == low) {
            return known.clone();
        }
        let real = fs::canonicalize(&self.top).ok().zip(fs::canonicalize(self.top.join(path)).ok());
        let real = real.and_then(|(top, p)| Some(p.strip_prefix(top).ok()?.to_str()?.replace('\\', "/")));
        real.filter(|r| r.to_lowercase() == low).unwrap_or_else(|| path.into())
    }

    fn number(&self) -> String {
        // The folder is in it too: after a move to another one, this moment means nothing there.
        format!("{:024x}{:016x}", self.number_of_folder(), self.book.lines().len())
    }

    pub fn number_of_folder(&self) -> u64 {
        // FNV-1a
        let key = self.dir.file_name().unwrap_or_default().to_string_lossy();
        key.bytes().fold(0xcbf29ce484222325, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100000001b3))
    }

    /// If this name leads to a place in the folder, without a link on the way and not in `.git`.
    pub fn is_real(&self, path: &str) -> bool {
        if outside(path) {
            // What is before its name has no links in it already.
            let names = path.split('/').filter(|p| !p.is_empty()).skip(usize::from(cfg!(windows)));
            let link = fs::symlink_metadata(path).is_ok_and(|m| m.is_symlink());
            return !link && names.into_iter().all(|n| can_save(n) && n != "." && n != "..");
        }
        let mut at = self.top.clone();
        let parts: Vec<&str> = path.split('/').collect();
        let fine = |p: &&str| !p.is_empty() && *p != "." && *p != ".." && !p.contains(['\\', ':']);
        if !parts.iter().all(|p| fine(p) && !p.eq_ignore_ascii_case(".git")) {
            return false;
        }
        parts.iter().all(|p| {
            at.push(p);
            fs::symlink_metadata(&at).map_or(true, |m| !m.is_symlink())
        })
    }

    /// If no file has this name anymore. A folder that can't be read, or one that's a link now, says nothing about what is in
    /// it. A real folder with the name of the file does.
    fn missing(&self, path: &str) -> bool {
        match fs::symlink_metadata(self.top.join(path)) {
            Ok(m) => m.is_dir() && !m.is_symlink(),
            Err(e) => matches!(e.kind(), std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory),
        }
    }

    fn past<'a>(&self, steps: &'a [steps::Step]) -> Past<'a> {
        let since = self.book.last_look();
        let (busy, back) = steps::busy(steps, since);
        // Our own clock is as good as another one then.
        let clock = if back { Clock::Other } else { clock::of(&self.dir, &self.top) };
        Past { busy, back, since, now: now(), clock }
    }

    /// `spare`: the room for files that had to wait.
    fn differs(&self, table: &Table, found: Vec<Found>, fresh: bool, spare: u64) -> Vec<Differs> {
        // Read after the walk, so a file that a step just changed has that step.
        let steps = steps::read(&self.dir);
        let mut past = self.past(&steps);
        if fresh || self.ours {
            past.busy.clear();
        }
        let mut all = vec![];
        let mut there: HashSet<String> = HashSet::with_capacity(found.len());
        for f in found {
            there.insert(f.path.clone());
            let known = table.get(&f.path);
            let same = known.is_some_and(|k| f.is(k));
            let fill = match known.map(|k| &k.has) {
                Some(Has::Not(Why::Locked)) => same,
                Some(Has::Not(Why::Later | Why::Full)) => same && f.size <= spare,
                Some(Has::Not(Why::Online)) => same && !f.online,
                _ => false,
            };
            if same && !fill {
                continue;
            }
            let out = known.map_or(f.out, |k| k.out);
            let touched = !fill && known.is_some_and(|k| k.looks_like(&f.stamp()));
            let when = if touched { When::Touched(f.change) } else { When::Wrote(f.time) };
            let by = match fill || (out && known.is_none()) {
                true => By::default(),
                false => by(&past, &f.path, when, outside(&f.path)),
            };
            let before = known.cloned();
            all.push(Differs { path: f.path.clone(), before, found: Some(f), by, fill, touched, out });
        }
        let gone: Vec<&String> = table.keys().filter(|k| !there.contains(*k)).collect();
        if gone.is_empty() {
            return all;
        }
        let other_name: HashSet<String> = match cfg!(any(windows, target_os = "macos")) {
            true => there.iter().map(|t| t.to_lowercase()).collect(),
            false => HashSet::new(),
        };
        for path in gone {
            if self.missing(path) || other_name.contains(&path.to_lowercase()) {
                let by = by(&past, path, When::Wrote(0), outside(path));
                let before = table.get(path).cloned();
                let out = before.as_ref().is_some_and(|k| k.out);
                all.push(Differs { path: path.clone(), before, found: None, by, fill: false, touched: false, out });
            }
        }
        all
    }

    /// What the user's own Git knows of the files as they are now, so that we don't have to read them. Empty without Git.
    /// Only reads, and only the list of Git.
    fn theirs_now(&self) -> Result<Table, Problem> {
        let git = || self.git.git.user(&self.top);
        let ask = ["rev-parse", "--path-format=absolute", "--git-path", "index", "--git-path", "info/exclude"];
        let out = git().args(ask).run()?;
        if out.code != 0 {
            return match out.err.contains("not a git repository") {
                true => Ok(Table::new()),
                false => Err(run::failed(" rev-parse", &out)),
            };
        }
        let said = String::from_utf8_lossy(&out.out).into_owned();
        let mut said = said.lines().map(PathBuf::from);
        let (list, rules) = (said.next().unwrap_or_default(), said.next().unwrap_or_default());
        let to = self.dir.join("store.git").join("info").join("exclude");
        if crate::above::around(&self.top).is_some() {
            crate::text_file(&to, &self.git.rules_above(&self.top))?;
        } else if rules.is_file() {
            fs::copy(rules, to).map_err(|e| other("Savrion can't save in its own folder.", e))?;
        }
        let Ok(saved) = fs::metadata(&list).and_then(|m| m.modified()).map(nanos) else {
            return Ok(Table::new());
        };
        let out = git().args(["ls-files", "-s", "-z", "--debug"]).ok()?;
        let text = String::from_utf8_lossy(&out);
        // `<mode> <object> <stage>\t<name>\0` and then lines with numbers, the last one ending in `flags: ...`.
        let mut table = Table::new();
        let mut head: Option<(String, String, bool)> = None;
        for part in text.split('\0') {
            let next = part.rfind("flags: ").and_then(|i| Some(i + part[i..].find('\n')? + 1)).unwrap_or(0);
            let (numbers, entry) = part.split_at(next);
            if let Some((path, id, program)) = head.take() {
                let after =
                    |name: &str| numbers.split_once(name).map(|(_, r)| r.split_whitespace().next().unwrap_or(""));
                let time = after("mtime: ").and_then(|t| {
                    let (s, n) = t.split_once(':')?;
                    Some(s.parse::<u64>().ok()? * 1_000_000_000 + n.parse::<u64>().ok()?)
                });
                let size = after("size: ").and_then(|s| s.parse().ok());
                if let (Some(time), Some(size)) = (time, size) {
                    // Written at the moment of the list or later: then the same time doesn't say that it's the same file.
                    let time = if time >= saved { 0 } else { time };
                    table.insert(
                        path,
                        Known { time, size, id: 0, change: 0, has: Has::Theirs(id), out: false, program },
                    );
                }
            }
            if let Some((info, path)) = entry.split_once('\t') {
                let mut info = info.split(' ');
                let (mode, id, stage) = (info.next(), info.next(), info.next());
                if mode.is_some_and(|m| m.starts_with("100")) && stage == Some("0") {
                    head = Some((path.to_string(), id.unwrap_or_default().to_string(), mode == Some("100755")));
                }
            }
        }
        Ok(table)
    }

    /// Every file of the folder that counts, with the time and size that the list of the folder gives. Nothing is opened.
    fn walk(&self, known: &Table) -> Result<Vec<Found>, Problem> {
        let mut folders: HashSet<&str> = HashSet::new();
        for name in known.keys().filter(|n| !outside(n)) {
            let mut rest = name.as_str();
            while let Some((folder, _)) = rest.rsplit_once('/') {
                if !folders.insert(folder) {
                    break;
                }
                rest = folder;
            }
        }
        let (mut found, mut new, mut doubt) = (vec![], vec![], vec![]);
        // The few files somewhere else that a step named.
        for path in known.keys().filter(|n| outside(n)) {
            let Ok(m) = fs::symlink_metadata(path) else { continue };
            if m.is_file() {
                let more = stamp(Path::new(path)).ok().flatten();
                found.push(Found {
                    path: path.clone(),
                    time: m.modified().map_or(0, nanos),
                    size: m.len(),
                    id: more.map_or(0, |s| s.id),
                    change: more.map_or(0, |s| s.change),
                    online: online(&m),
                    program: crate::sys::is_program(&m),
                    out: false,
                    only: None,
                });
            }
        }
        let mut lists = Names::default();
        let mut to_read = vec![String::new()];
        while let Some(folder) = to_read.pop() {
            read(&mut lists, &self.top, &folder, &folders, known, &mut |path, file| match file {
                None if folders.contains(path.as_str()) => to_read.push(path),
                None => doubt.push(path),
                Some(f) if known.contains_key(&f.path) => found.push(f),
                Some(f) => new.push(f),
            });
        }
        let names: Vec<&str> = new.iter().map(|f| f.path.as_str()).chain(doubt.iter().map(String::as_str)).collect();
        let out = self.left_out(&names)?;
        let mut hidden = vec![];
        let mut sort = |new: &mut Vec<Found>, out: &HashSet<String>| {
            for mut f in new.drain(..) {
                f.out = out.contains(&f.path) || is_env(f.path.rsplit('/').next().unwrap_or(&f.path));
                if f.out { hidden.push(f) } else { found.push(f) }
            }
        };
        sort(&mut new, &out);
        // Folders that the project leaves out: a few files in one of them can be somebody's work. Of thousands we only know
        // when one changes.
        for folder in doubt.extract_if(.., |d| out.contains(d)).filter(|d| !made(d)) {
            let (mut got, mut next) = (vec![], vec![folder]);
            while let Some(folder) = next.pop() {
                read(&mut lists, &self.top, &folder, &folders, known, &mut |path, file| match file {
                    None if made(&path) => {}
                    None => next.push(path),
                    Some(f) => got.push(f),
                });
                if got.len() + next.len() > OUT_LIST {
                    got.clear();
                    break;
                }
            }
            if got.len() > OUT_FILES {
                got.iter_mut().for_each(|f| f.only = Some(Why::Ignored));
            }
            let names = got.iter().map(|f| f.path.clone()).collect();
            sort(&mut got, &names);
        }
        while let Some(folder) = doubt.pop() {
            read(&mut lists, &self.top, &folder, &folders, known, &mut |path, file| match file {
                None => doubt.push(path),
                Some(f) => new.push(f),
            });
        }
        let names: Vec<&str> = new.iter().map(|f| f.path.as_str()).collect();
        let out = self.left_out(&names)?;
        sort(&mut new, &out);
        // What programs make all the time isn't even worth a line.
        hidden.retain(|f| small_out(&f.path, 0));
        let kept = |k: &&Known| k.out && !matches!(k.has, Has::Not(Why::Ignored));
        let mut room = (2 * OUT_FILES).saturating_sub(known.values().filter(kept).count());
        hidden.sort_by_key(|f| (f.path.matches('/').count(), f.size));
        for f in hidden.iter_mut().filter(|f| f.only.is_none()) {
            match room > 0 && !f.online && small_out(&f.path, f.size) {
                true => room -= 1,
                false => f.only = Some(Why::Ignored),
            }
        }
        found.append(&mut hidden);
        if !self.top.is_dir() {
            return Err(crate::gone("The folder is gone.", &self.top));
        }
        Ok(found)
    }

    pub fn left_out(&self, names: &[&str]) -> Result<HashSet<String>, Problem> {
        match names.is_empty() {
            true => Ok(HashSet::new()),
            false => Ok(ignored(self.tree().look(), names)?.into_iter().collect()),
        }
    }
}

/// A whole path: a file somewhere else on the computer.
pub fn outside(path: &str) -> bool {
    Path::new(path).is_absolute()
}

/// Files outside the folder of the task that can have keys in them. We keep no copy of those.
fn holds_keys(path: &str) -> bool {
    let low = path.to_lowercase();
    let name = low.rsplit('/').next().unwrap_or_default();
    let folders = [".ssh", ".aws", ".gnupg", ".kube", ".docker", ".claude", ".codex", ".azure"];
    let names = [".npmrc", "credentials", "credentials.json", ".credentials.json", "auth.json", ".claude.json"];
    let ends = [".pem", ".key"];
    is_env(name)
        || key_file(name)
        || names.contains(&name)
        || ends.iter().any(|e| name.ends_with(e))
        || low.split('/').any(|p| folders.contains(&p))
}

/// If `name` is this file. Windows doesn't mind large letters.
fn same(name: &str, path: &str) -> bool {
    name == path || (cfg!(any(windows, target_os = "macos")) && name.to_lowercase() == path.to_lowercase())
}

/// When the step of this task began that names this file.
fn began(busy: &[Busy], who: Option<&Id>, path: &str) -> Option<u64> {
    let names = |o: &String| same(o, path) || same(&whole(Path::new(o)), path);
    let of = busy.iter().filter(|b| Some(b.task) == who && b.only.iter().any(names));
    of.map(|b| b.from).max()
}

/// Whose a change of this file can be. `named`: only a step that names it.
fn by(past: &Past, path: &str, when: When, named: bool) -> By {
    let (time, touched) = match when {
        When::Wrote(time) => (time, false),
        When::Touched(time) => (time, true),
    };
    let under = |n: &String| {
        let part = n.ends_with('/').then(|| path.get(..n.len())).flatten();
        part.is_some_and(|p| same(p, n))
    };
    // A file somewhere else can be named in more ways, such as through a link.
    let is = |o: &String| same(o, path) || named && same(&whole(Path::new(o)), path);
    let says = |b: &Busy| b.only.iter().any(is) || b.names.iter().any(|n| same(n, path) || under(n));
    let can: Vec<&Busy> = past.busy.iter().filter(|b| b.only.is_empty() && !named || says(b)).collect();
    // A time that is still to come is of another clock too.
    let odd = past.clock == Clock::Other || time > past.now.saturating_add(BEHIND);
    // A file that was moved or put back keeps its old time. Then we only know that it happened since the last look.
    let known = time > past.since && !odd;
    let during = |b: &Busy, more: u64| b.from <= time.saturating_add(more) && time <= b.to.saturating_add(more);
    // Nothing ran at that time, but the disk can have another clock, or a step wrote it before it was touched. Then we don't
    // know if a step did it. We say that, and an Undo of everything leaves the file alone.
    let missed = known
        && !can.iter().any(|b| during(b, 0))
        && match past.clock {
            _ if touched => true,
            Clock::Near => can.iter().any(|b| during(b, NEAR)),
            clock => clock == Clock::Unknown,
        };
    let mut tasks = vec![];
    let (mut sure, mut ran) = (true, true);
    for b in can {
        let then = !known || missed || during(b, 0);
        if then {
            sure &= !known || time <= b.sure || b.sure == b.to;
            ran &= !says(b);
            if !tasks.contains(b.task) {
                tasks.push(b.task.clone());
            }
        }
    }
    By {
        maybe: tasks.len() > 1 || !sure || (odd || missed || touched && !known) && !tasks.is_empty(),
        ran: ran && !tasks.is_empty(),
        tasks,
    }
}

/// Files that Office and Windows put next to yours for a while.
fn for_a_moment(name: &str) -> bool {
    ["Thumbs.db", "desktop.ini", ".DS_Store"].contains(&name) || name.starts_with("~$") || name.starts_with(".~lock.")
}

fn read(
    names: &mut Names,
    top: &Path,
    folder: &str,
    folders: &HashSet<&str>,
    known: &Table,
    each: &mut dyn FnMut(String, Option<Found>),
) {
    let odd = folder.split('/').any(|p| !p.is_empty() && !can_save(p));
    names.of(&top.join(folder), &mut |n| {
        let name = n.name;
        if name.eq_ignore_ascii_case(".git") {
            return;
        }
        let path = if folder.is_empty() { name.clone() } else { format!("{folder}/{name}") };
        if n.folder {
            if name != "node_modules" || folders.contains(path.as_str()) {
                each(path, None);
            }
            return;
        }
        let is_known = known.get(&path);
        if for_a_moment(&name) && is_known.is_none() {
            return;
        }
        let out = is_known.is_some_and(|k| k.out);
        let only = match is_known.map(|k| &k.has) {
            _ if odd || !can_save(&name) => Some(Why::Name),
            Some(Has::Not(Why::Ignored)) if out => Some(Why::Ignored),
            _ => None,
        };
        each(
            path.clone(),
            Some(Found {
                path,
                time: n.time,
                size: n.size,
                id: n.id,
                change: n.change,
                online: n.online,
                program: n.program,
                out,
                only,
            }),
        );
    });
}

/// OneDrive and others show files that aren't on this computer. Reading one downloads it.
#[cfg(windows)]
pub fn online(m: &fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    says_online(m.file_attributes())
}

#[cfg(windows)]
pub fn says_online(attributes: u32) -> bool {
    const OFFLINE: u32 = 0x1000;
    const RECALL_ON_OPEN: u32 = 0x0004_0000;
    const RECALL_ON_DATA_ACCESS: u32 = 0x0040_0000;
    attributes & (OFFLINE | RECALL_ON_OPEN | RECALL_ON_DATA_ACCESS) != 0
}

#[cfg(not(windows))]
pub fn online(_: &fs::Metadata) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECOND: u64 = 1_000_000_000;

    /// A command of A ran from 100 to 110, and the last look was at 90.
    fn whose(clock: Clock, when: When) -> (bool, bool) {
        let (task, steps) = ("a".to_string(), (100 * SECOND, 110 * SECOND));
        let busy = vec![Busy { task: &task, only: &[], names: &[], from: steps.0, to: steps.1, sure: steps.1 }];
        let is = by(&Past { busy, back: false, since: 90 * SECOND, now: 200 * SECOND, clock }, "a.txt", when, false);
        (!is.tasks.is_empty(), is.maybe)
    }

    #[test]
    fn a_time_counts_as_much_as_its_clock() {
        let (nobody, surely, maybe) = ((false, false), (true, false), (true, true));
        let (during, just_after, later) = (105 * SECOND, 110 * SECOND + BEHIND, 150 * SECOND);
        for (clock, is) in [
            (Clock::Ours, [surely, nobody, nobody]),
            (Clock::Near, [surely, maybe, nobody]),
            (Clock::Unknown, [surely, maybe, maybe]),
            (Clock::Other, [maybe, maybe, maybe]),
        ] {
            assert_eq!([during, just_after, later].map(|t| whose(clock, When::Wrote(t))), is, "{clock:?}");
            // It still has to come, so it's of another clock, whatever we thought.
            assert_eq!(whose(clock, When::Wrote(300 * SECOND)), maybe, "{clock:?}");
        }
        // Only this says that somebody wrote in it, and it can be from before that moment.
        let touched = |t| whose(Clock::Ours, When::Touched(t));
        assert_eq!([during, later, 50 * SECOND].map(touched), [surely, maybe, maybe]);
    }
}
