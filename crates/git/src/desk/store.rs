//! The bytes of files, in and out of our store. Files are read here and not by Git, so one that is locked by another program
//! is only that one file, and one that is only online stays there.

use super::book::{Has, Why, nanos};
use super::sum;
use super::worth::Spare;
use super::{DAMAGED, HELD, Room};
use crate::merge::{blobs, patient};
use crate::shift::without_returns;
use crate::{other, run};
use protocol::Problem;
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Files above this size aren't kept, unless the user's own Git has them.
pub const BIG: u64 = 100 * 1000 * 1000;
/// How long a look reads files that nobody touched: the first one, and the ones after that. A message waits for this, so
/// the rest comes next to it, and `ready.rs` waits for all of it before a command can change any file.
const FIRST: Duration = Duration::from_secs(1);
pub const NEXT: Duration = Duration::from_millis(500);
/// Files until this size are read several at a time.
pub const SMALL: u64 = 1 << 20;

/// What we read: its number in the store, and the time and size it had then.
pub struct Kept {
    pub has: Result<String, Why>,
    pub time: u64,
    pub size: u64,
}

/// Why a file is kept. What comes first is kept first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Rank {
    /// Someone changed it, or is about to.
    Touched,
    /// It's only there.
    Wide,
    /// It's only there, and a program can make it again.
    Made,
}

/// A file that will be read: its place in the answer, its size, and if it may wait.
type Reads<'a> = (usize, &'a Path, u64, bool);

pub enum From {
    File(PathBuf, u64, Rank),
    /// The user's Git has this object, and the file had this size.
    Theirs(String, u64),
    Bytes(Vec<u8>),
}

enum Read_ {
    Bytes(Vec<u8>, u64),
    Open(File, u64, u64),
    Not(Why, u64, u64),
}

impl Room<'_> {
    /// Puts all of these in the store, with one `git` however many there are. The answers are in the same order.
    pub fn keep(&self, from: Vec<From>) -> Result<Vec<Kept>, Problem> {
        #[cfg(test)]
        if let Some(store) = &self.pretend.store {
            return Ok(super::crash_tests::keep(store, from));
        }
        let mut kept: Vec<Option<Kept>> = from.iter().map(|_| None).collect();
        let theirs = self.theirs(&from)?;
        let files_here = from.iter().any(|f| matches!(f, From::File(_, 1.., _)));
        let mut left = if files_here { self.spare() } else { Spare { wide: 0, touched: 0 } };
        let until = Instant::now() + self.part.unwrap_or(if self.book.fresh() { FIRST } else { NEXT });
        let (mut files, mut bytes) = (vec![], vec![]);
        // The small ones first, so one large film doesn't keep a thousand letters out.
        let mut order: Vec<usize> = (0..from.len()).collect();
        order.sort_by_key(|i| match &from[*i] {
            From::File(_, size, rank) => (*rank, *size),
            _ => (Rank::Touched, 0),
        });
        for i in order {
            match &from[i] {
                From::File(path, size, rank) => {
                    let touched = *rank == Rank::Touched;
                    let room = if touched { &mut left.touched } else { &mut left.wide };
                    let why = match () {
                        () if *size > BIG => Some(Why::Big),
                        () if *size > *room => Some(if touched { Why::Full } else { Why::Later }),
                        () => None,
                    };
                    if let Some(why) = why {
                        kept[i] = Some(Kept { has: Err(why), time: 0, size: *size });
                    } else {
                        *room -= size;
                        files.push((i, path.as_path(), *size, !touched));
                    }
                }
                From::Bytes(b) => bytes.push((i, b.as_slice())),
                From::Theirs(id, size) => match theirs.get(&(id.clone(), *size)) {
                    Some(Some(b)) => bytes.push((i, b.as_slice())),
                    _ => kept[i] = Some(Kept { has: Err(Why::Lost), time: 0, size: *size }),
                },
            }
        }
        if files.is_empty() && bytes.is_empty() {
            return Ok(kept.into_iter().flatten().collect());
        }
        let marks = self.dir.join("marks");
        let _ = fs::remove_file(&marks);
        let import = ["fast-import", "--quiet", "--depth=0", "--done"];
        // A crash of the whole computer must not take the only copy of something.
        let tree = self.tree();
        let git = tree.run().set("core.fsync", "loose-object,pack,pack-metadata").set("pack.compression", "1");
        let git = git.args(import).args([format!("--export-marks={}", marks.to_string_lossy().replace('\\', "/"))]);
        let (code, err) = git.feed(|out| {
            let mut out = io::BufWriter::with_capacity(1 << 16, out);
            for (i, b) in &bytes {
                blob(&mut out, *i, b)?;
                kept[*i] = Some(Kept { has: Ok(String::new()), time: 0, size: b.len() as u64 });
            }
            read_all(&files, until, |i, read| {
                let one = match read {
                    Read_::Not(why, time, size) => Kept { has: Err(why), time, size },
                    Read_::Bytes(b, time) => {
                        blob(&mut out, i, &b)?;
                        Kept { has: Ok(String::new()), time, size: b.len() as u64 }
                    }
                    Read_::Open(mut f, time, size) => {
                        write!(out, "blob\nmark :{}\ndata {size}\n", i + 1)?;
                        let got = io::copy(&mut (&mut f).take(size), &mut out)?;
                        // It became shorter while we read it. Git gets its bytes, and we don't use them.
                        io::copy(&mut io::repeat(0).take(size - got), &mut out)?;
                        out.write_all(b"\n")?;
                        match got == size && time_of(&f) == time {
                            true => Kept { has: Ok(String::new()), time, size },
                            false => Kept { has: Err(Why::Locked), time: 0, size },
                        }
                    }
                };
                kept[i] = Some(one);
                Ok(())
            })?;
            out.write_all(b"done\n")?;
            out.flush()
        })?;
        if code != 0 {
            return Err(run::failed(" fast-import", &run::Out { code, out: vec![], err }));
        }
        let lost = || other("Savrion can't save in its own folder.", "fast-import gave no marks");
        let marks: HashMap<usize, String> = fs::read_to_string(&marks)
            .map_err(|e| other("Savrion can't save in its own folder.", e))?
            .lines()
            .filter_map(|l| l.strip_prefix(':')?.split_once(' '))
            .filter_map(|(n, id)| Some((n.parse::<usize>().ok()?, id.trim().to_string())))
            .collect();
        let mut done = vec![];
        for (i, one) in kept.into_iter().enumerate() {
            let mut one = one.ok_or_else(lost)?;
            if let Ok(id) = &mut one.has {
                *id = marks.get(&(i + 1)).cloned().ok_or_else(lost)?;
            }
            done.push(one);
        }
        Ok(done)
    }

    /// The bytes that files of the user's own Git had in the folder. Git can have changed the line ends; the size says so.
    /// None: we can't know them exactly.
    #[allow(clippy::type_complexity)]
    fn theirs(&self, from: &[From]) -> Result<HashMap<(String, u64), Option<Vec<u8>>>, Problem> {
        let mut want: Vec<(String, u64)> = vec![];
        for f in from {
            if let From::Theirs(id, size) = f {
                want.push((id.clone(), *size));
            }
        }
        want.sort();
        want.dedup();
        let mut got = HashMap::new();
        let ids: Vec<&str> = want.iter().map(|w| w.0.as_str()).collect();
        blobs(self.git.git.user(&self.top), ids.iter().copied(), |i, blob| {
            let size = want[i].1;
            let mut bytes = vec![];
            if let Some(b) = blob {
                b.read_to_end(&mut bytes)?;
            } else {
                got.insert(want[i].clone(), None);
                return Ok(());
            }
            let exact =
                if bytes.len() as u64 == size { Some(bytes) } else { fits(&bytes, size).then(|| with_returns(&bytes)) };
            got.insert(want[i].clone(), exact);
            Ok(())
        })?;
        Ok(got)
    }

    /// Which of these our store can't give, and why. Git ends at one that is damaged, so then it starts again for the ones
    /// that come after it.
    pub fn damaged<'i>(&self, ids: impl Iterator<Item = &'i str>) -> Result<HashMap<String, &'static str>, Problem> {
        let mut ids: Vec<&str> = ids.collect();
        ids.sort_unstable();
        ids.dedup();
        #[cfg(test)]
        if let Some(store) = &self.pretend.store {
            return Ok(super::crash_tests::damaged(store, &ids));
        }
        let (mut odd, mut from) = (vec![], 0);
        while from < ids.len() {
            let mut at = 0;
            let done = blobs(self.tree().look(), ids[from..].iter().copied(), |i, blob| {
                at = i;
                let (there, mut bytes) = (blob.is_some(), vec![]);
                if let Some(blob) = blob {
                    blob.read_to_end(&mut bytes)?;
                }
                // Git gives everything that it can unpack, also when it's something else by now.
                if !there || sum::of(&bytes) != ids[from + i] {
                    odd.push(ids[from + i]);
                }
                Ok(())
            });
            if done.is_ok() {
                break;
            }
            // When Git can't use the store at all, that says nothing about one of them.
            self.tree().look().args(["rev-parse", "--git-dir"]).ok()?;
            odd.push(ids[from + at]);
            from += at + 1;
        }
        odd.dedup();
        let mut bad = HashMap::new();
        let mut packs = None;
        for id in odd {
            // For Git a copy that another program holds is the same as none. That one isn't lost.
            let held = match self.is_held(&self.copy_of(id)) {
                None => *packs.get_or_insert_with(|| self.packs().iter().any(|p| self.is_held(p) == Some(true))),
                Some(held) => held,
            };
            if held {
                bad.insert(id.to_string(), HELD);
                continue;
            }
            let now = self.tree().look().args(["cat-file", "blob", id]).run()?;
            if now.code != 0 || sum::of(&now.out) != id {
                bad.insert(id.to_string(), DAMAGED);
            }
        }
        Ok(bad)
    }

    /// Makes our bad copies again from files that still have the same in them. Git doesn't do that: it sees that there is a copy
    /// and says that all is well. So the next edit would write over the only good one. `more`: files to look in, next to those
    /// that the table says. A copy that is in a pack stays as it is.
    pub fn heal(&self, more: &[&str]) {
        let bad = |id: &str| self.bad.borrow().get(id) == Some(&DAMAGED);
        let known = self.book.table().iter().filter(|(_, k)| matches!(&k.has, Has::Own(id) if bad(id)));
        for path in known.map(|(p, _)| p.as_str()).chain(more.iter().copied()) {
            let full = self.top.join(path);
            let there = fs::symlink_metadata(&full).is_ok_and(|m| m.is_file() && !super::look::online(&m));
            if !there || !self.is_real(path) {
                continue;
            }
            let Ok(bytes) = fs::read(&full) else { continue };
            let id = sum::of(&bytes);
            if !bad(&id) {
                continue;
            }
            // Only out of the way, for if it can't be made again.
            let copy = self.copy_of(&id);
            let old = copy.with_extension("old");
            let away = fs::rename(&copy, &old).is_ok();
            let good = self.keep(vec![From::Bytes(bytes)]).is_ok()
                && self.damaged(std::iter::once(id.as_str())).is_ok_and(|bad| bad.is_empty());
            if good {
                self.bad.borrow_mut().remove(&id);
            }
            if away && good {
                let _ = fs::remove_file(&old);
            } else if away && !copy.exists() {
                let _ = fs::rename(&old, &copy);
            }
        }
    }

    fn objects(&self) -> PathBuf {
        self.dir.join("store.git").join("objects")
    }

    /// Where Git has this one when it's a file of its own.
    fn copy_of(&self, id: &str) -> PathBuf {
        let (folder, name) = id.split_at_checked(2).unwrap_or((id, ""));
        self.objects().join(folder).join(name)
    }

    /// The files in which Git has many copies together.
    fn packs(&self) -> Vec<PathBuf> {
        let all = fs::read_dir(self.objects().join("pack")).into_iter().flatten().flatten();
        all.map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "pack" || e == "idx")).collect()
    }

    /// If another program keeps us from opening this file, also after a moment. Only Windows does that. None: there is no such
    /// file.
    fn is_held(&self, file: &Path) -> Option<bool> {
        match patient(|| File::open(file)) {
            Ok(_) => Some(false),
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            // No access, or held in two ways. The first can also be for good: see `Room::finish`.
            Err(e) => Some(cfg!(windows) && matches!(e.raw_os_error(), Some(5 | 32 | 33))),
        }
    }

    /// The bytes of these objects of our store.
    pub fn bytes(&self, ids: &[&str]) -> Result<Vec<Vec<u8>>, Problem> {
        #[cfg(test)]
        if let Some(store) = &self.pretend.store {
            return super::crash_tests::bytes(store, ids);
        }
        let mut all = vec![];
        let tree = self.tree();
        blobs(tree.look(), ids.iter().copied(), |_, blob| {
            let mut bytes = vec![];
            blob.ok_or(io::ErrorKind::NotFound)?.read_to_end(&mut bytes)?;
            all.push(bytes);
            Ok(())
        })?;
        Ok(all)
    }
}

/// If a file of this size can be these bytes of Git, with the line ends of Windows.
pub fn fits(bytes: &[u8], size: u64) -> bool {
    let more = bytes.iter().filter(|b| **b == b'\n').count();
    (bytes.len() + more) as u64 == size && !bytes.contains(&b'\r')
}

pub fn with_returns(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len() + bytes.len() / 16);
    for b in bytes {
        if *b == b'\n' {
            out.push(b'\r');
        }
        out.push(*b);
    }
    out
}

/// If these bytes are what the table says. The user's own Git can have them with other line ends.
pub fn is_same(bytes: &[u8], has: &Has) -> bool {
    match has {
        Has::Own(id) => sum::of(bytes) == *id,
        Has::Theirs(id) => {
            let bare = without_returns(bytes);
            sum::of(bytes) == *id || with_returns(&bare) == bytes && sum::of(&bare) == *id
        }
        Has::Not(_) => false,
    }
}

fn blob(out: &mut impl Write, i: usize, bytes: &[u8]) -> io::Result<()> {
    write!(out, "blob\nmark :{}\ndata {}\n", i + 1, bytes.len())?;
    out.write_all(bytes)?;
    out.write_all(b"\n")
}

fn time_of(f: &File) -> u64 {
    f.metadata().and_then(|m| m.modified()).map_or(0, nanos)
}

fn read(path: &Path) -> Read_ {
    let f = match File::open(path) {
        Ok(f) => f,
        Err(_) => return Read_::Not(Why::Locked, 0, 0),
    };
    let (time, size) = (time_of(&f), f.metadata().map_or(0, |m| m.len()));
    if size > BIG {
        return Read_::Not(Why::Big, time, size);
    }
    if size > SMALL {
        return Read_::Open(f, time, size);
    }
    let mut bytes = Vec::with_capacity(size as usize);
    match (&f).take(BIG).read_to_end(&mut bytes) {
        // Somebody writes it right now. It's read again with the next look.
        Ok(_) if time_of(&f) != time || bytes.len() as u64 != size => Read_::Bytes(bytes, 0),
        Ok(_) => Read_::Bytes(bytes, time),
        Err(_) => Read_::Not(Why::Locked, time, size),
    }
}

/// Reading a small file is mostly waiting for the virus scanner of Windows, so many at a time is much faster.
/// What may wait isn't read anymore after `until`.
fn read_all(files: &[Reads], until: Instant, mut each: impl FnMut(usize, Read_) -> io::Result<()>) -> io::Result<()> {
    let (small, large): (Vec<Reads>, Vec<Reads>) = files.iter().partition(|f| f.2 <= SMALL);
    let read = |f: &Reads| match f.3 && Instant::now() > until {
        true => Read_::Not(Why::Later, 0, f.2),
        false => read(f.1),
    };
    if small.len() < 8 {
        for f in &small {
            each(f.0, read(f))?;
        }
    } else {
        let next = &std::sync::atomic::AtomicUsize::new(0);
        std::thread::scope(|s| {
            let (tx, rx) = std::sync::mpsc::sync_channel(64);
            for _ in 0..8 {
                let tx = tx.clone();
                let (small, read) = (&small, &read);
                s.spawn(move || {
                    while let Some(f) = small.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                        if tx.send((f.0, read(f))).is_err() {
                            return;
                        }
                    }
                });
            }
            drop(tx);
            rx.into_iter().try_for_each(|(i, r)| each(i, r))
        })?;
    }
    for f in &large {
        each(f.0, read(f))?;
    }
    Ok(())
}
