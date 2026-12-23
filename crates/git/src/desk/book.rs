//! The log and the table of a folder.
//!
//! A look writes `table.new`, then its line in the log, and then gives the table its name. So after a crash the number in
//! `table.new` says whether that look counted.
//!
//! A book can also stay in memory (`shelf.rs`). Then it knows how its files were when it was last the same as they are, and
//! [`Book::is_current`] says if they still are. Every line has its own time in it and is only ever added, so no look, edit
//! or Undo of anyone leaves the log as long as it was with the same end.

use super::names::{Stamp, stamp};
use crate::other;
use protocol::{Id, Problem};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// What was in a file.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    /// No such file.
    #[default]
    Gone,
    /// These exact bytes, in our store.
    Blob(String),
    /// There was a file, and we don't have its bytes.
    Not(Why),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Why {
    Ignored,
    Env,
    Online,
    Locked,
    Big,
    Later,
    /// No room on the disk.
    Full,
    Lost,
    /// Git can't have a file with this name, such as `aux.c`.
    Name,
    /// It can hold keys, and it's outside the folder of the task.
    Keys,
}

/// One file that changed, and who did it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct One {
    /// From the top of the folder with `/`. A whole path is a file somewhere else that a step named.
    pub path: String,
    pub before: Side,
    pub after: Side,
    pub tasks: Vec<Id>,
    /// It can also be of another task, or nobody knows if the step still went on.
    #[serde(default)]
    pub maybe: bool,
    /// It changed while a command ran that didn't name it. So it's most likely of that command, and it can be the user's.
    #[serde(default)]
    pub ran: bool,
    /// The project leaves it out (`.gitignore`, `.env`), so it never goes into a commit.
    #[serde(default)]
    pub out: bool,
    /// It has the mark of a program, on a Mac and Linux. So it gets that again when it comes back.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub program: bool,
    /// An Undo of it was cut off, and nobody can say what is in it now. An older Savrion only sees that it has no version of it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cut: bool,
}

/// Times are nanoseconds since 1970, as Windows gives them for files.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "is", rename_all = "snake_case")]
pub enum Line {
    /// `full`: of the whole folder. Otherwise only of the files that a step named.
    Look {
        at: u64,
        snap: Option<Id>,
        full: bool,
        dids: Vec<One>,
    },
    /// We are going to write these files: from `before` to `after`.
    Undo {
        at: u64,
        files: Vec<One>,
    },
    /// A task was going to delete this, and it was moved to `to`. It's away for as long as it's there.
    Aside {
        at: u64,
        task: Id,
        path: String,
        to: PathBuf,
        folder: bool,
    },
    Returned {
        at: u64,
        task: Id,
        paths: Vec<String>,
    },
    /// That is over, and this is what became of it. Empty: all of it was put back.
    Undone {
        at: u64,
        dids: Vec<One>,
    },
}

/// What we know of a file that is there.
#[derive(Debug, Clone, PartialEq)]
pub struct Known {
    /// 0: look at the bytes again.
    pub time: u64,
    pub size: u64,
    /// The number that the disk gave this file, so another one with this name shows. 0: not known.
    pub id: u64,
    /// When anything of it changed last, see [`Stamp`]. A program can write in a file and put its old time back, and then
    /// mostly only this says so. 0: not known.
    pub change: u64,
    pub has: Has,
    /// As in [`One`].
    pub out: bool,
    /// As in [`One`].
    pub program: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Has {
    Own(String),
    /// The user's own Git has it, maybe with other line ends. Only copied when it's needed.
    Theirs(String),
    Not(Why),
}

impl Known {
    /// The same file with the same size and time. Files from one zip can have the same size and time, and then swap names.
    pub fn looks_like(&self, is: &Stamp) -> bool {
        (self.time, self.size) == (is.time, is.size) && (self.id == is.id || self.id == 0 || is.id == 0)
    }

    /// Nothing says that somebody wrote in it. Without a copy there is nothing to compare it with, so then its size and time
    /// have to be enough.
    pub fn is(&self, is: &Stamp) -> bool {
        let as_then = self.change == is.change || self.change == 0 || is.change == 0;
        self.looks_like(is) && (as_then || matches!(self.has, Has::Not(_)))
    }
}

pub type Table = HashMap<String, Known>;

/// Only this file changes what is in it, so what is in memory and what is on the disk can't grow apart.
#[derive(Default)]
pub struct Book {
    dir: PathBuf,
    /// The line with number n is at n - 1. None: from a newer Savrion.
    lines: Vec<Option<Line>>,
    table: Table,
    /// There was no look yet.
    fresh: bool,
    /// The files, as they were when all of this was in them. None: nobody knows, so the next one reads them.
    seen: Option<Seen>,
    /// A look has the table now, and changes it.
    lent: bool,
    /// How much memory the table takes. 0: not counted yet.
    heavy: usize,
}

/// How the files of a book were.
#[derive(Debug, Clone, PartialEq)]
struct Seen {
    /// None: there is none yet.
    log: Option<Stamp>,
    table: Option<Stamp>,
    /// Where the last line begins, and how. Its time is in there.
    last: (u64, Vec<u8>),
}

/// So much of the last line says that it's still that one.
const BEGIN: usize = 4096;

pub fn now() -> u64 {
    nanos(SystemTime::now())
}

pub fn nanos(t: SystemTime) -> u64 {
    t.duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64)
}

pub fn failed(e: impl ToString) -> Problem {
    other("Savrion can't save in its own folder.", e)
}

/// The number of the look it's from, and the files.
pub fn table(dir: &Path) -> Option<(usize, Table)> {
    read_table(&dir.join("table"))
}

fn read_table(path: &Path) -> Option<(usize, Table)> {
    let text = String::from_utf8(fs::read(path).ok()?).ok()?;
    // The numbers of the files come after the end, in the same order. An older Savrion doesn't write or read them.
    let more = text.split_once("\0\0").map_or("", |(_, more)| more);
    // Behind those a sign for each file that says if it's a program. And behind that when each of them changed. An older
    // Savrion skips what it doesn't know.
    let (ids, more) = more.split_once('\0').unwrap_or((more, ""));
    let (marks, changes) = more.split_once('\0').unwrap_or((more, ""));
    let (mut ids, mut marks, mut changes) = (ids.split(' '), marks.chars(), changes.split(' '));
    let mut parts = text.split('\0');
    let n = parts.next()?.parse().ok()?;
    let mut table = HashMap::new();
    loop {
        let path = parts.next()?;
        if path.is_empty() {
            // The end is there, so all of it is.
            return Some((n, table));
        }
        let (time, size, has) = (parts.next()?.parse().ok()?, parts.next()?.parse().ok()?, parts.next()?);
        let (kind, rest) = has.split_at_checked(1)?;
        let out = kind.starts_with(|c: char| c.is_uppercase());
        let number = |n: Option<&str>| n.and_then(|n| u64::from_str_radix(n, 16).ok()).unwrap_or(0);
        let (id, change) = (number(ids.next()), number(changes.next()));
        let has = match kind.to_lowercase().as_str() {
            "o" => Has::Own(rest.into()),
            "t" => Has::Theirs(rest.into()),
            _ => Has::Not(serde_json::from_str(rest).unwrap_or(Why::Lost)),
        };
        let program = marks.next() == Some('x');
        table.insert(path.to_string(), Known { time, size, id, change, has, out, program });
    }
}

/// How the log and the table are now. None: the disk doesn't say.
fn stamps(dir: &Path) -> Option<(Option<Stamp>, Option<Stamp>)> {
    #[cfg(test)]
    if super::shelf::OLD_LIST.load(std::sync::atomic::Ordering::Relaxed) {
        return None;
    }
    Some((stamp(&dir.join("log")).ok()?, stamp(&dir.join("table")).ok()?))
}

fn begin(line: &[u8]) -> Vec<u8> {
    line[..line.len().min(BEGIN)].to_vec()
}

/// What this table takes in memory: its places, and the texts with what the system adds to each.
fn heavy(table: &Table) -> usize {
    const EACH: usize = 16;
    let place = size_of::<(String, Known)>() + 1;
    let texts = table.iter().map(|(path, k)| {
        let has = match &k.has {
            Has::Own(id) | Has::Theirs(id) => id.capacity() + EACH,
            Has::Not(_) => 0,
        };
        path.capacity() + EACH + has
    });
    // One place in eight stays free.
    table.capacity() / 7 * 8 * place + texts.sum::<usize>()
}

impl Book {
    pub fn open(dir: &Path) -> Result<Book, Problem> {
        let log = dir.join("log");
        let mut before = stamps(dir);
        let text = match fs::read(&log) {
            Ok(b) => b,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => vec![],
            Err(e) => return Err(other("Savrion can't read its own data of this folder.", e)),
        };
        let whole = text.iter().rposition(|b| *b == b'\n').map_or(0, |i| i + 1);
        if whole < text.len() {
            // Half a line, from a crash. It never counted.
            before = None;
            File::options().write(true).open(&log).and_then(|f| f.set_len(whole as u64)).map_err(failed)?;
        }
        let lines: Vec<Option<Line>> = text[..whole]
            .split(|b| *b == b'\n')
            .filter(|l| !l.is_empty())
            .map(|l| serde_json::from_slice(l).ok())
            .collect();
        let (new, path) = (dir.join("table.new"), dir.join("table"));
        if new.exists() {
            before = None;
            match read_table(&new) {
                Some((n, _)) if n == lines.len() => computer::rename(&new, &path).map_err(failed)?,
                _ => fs::remove_file(&new).map_err(failed)?,
            }
        }
        let read = read_table(&path);
        let fresh = read.is_none();
        let (n, table) = read.unwrap_or_default();
        let mut book = Book { dir: dir.into(), table, fresh, ..Book::default() };
        for line in lines.iter().skip(n).flatten() {
            book.learn(line);
        }
        book.lines = lines;
        // Only when nothing was put right, and nobody wrote in them meanwhile.
        if let Some((log, table)) = before
            && stamps(dir) == before
            && log.map_or(0, |l| l.size) == text.len() as u64
            // A table that is there and can't be read now can be fine the next time.
            && table.is_none() == fresh
        {
            let end = text.len().saturating_sub(1);
            let from = text[..end].iter().rposition(|b| *b == b'\n').map_or(0, |i| i + 1);
            book.seen = Some(Seen { log, table, last: (from as u64, begin(&text[from..])) });
        }
        Ok(book)
    }

    /// If the files are still exactly those that this book is of. Doubt is a no.
    pub fn is_current(&self) -> bool {
        let Some(seen) = &self.seen else { return false };
        // From a crash of somebody else. Whether it counts is for `open` to say.
        if !matches!(self.dir.join("table.new").try_exists(), Ok(false)) {
            return false;
        }
        if stamps(&self.dir) != Some((seen.log, seen.table)) {
            return false;
        }
        let (from, last) = &seen.last;
        let mut is = vec![0; last.len()];
        let mut read = || {
            let mut f = File::open(self.dir.join("log"))?;
            f.seek(SeekFrom::Start(*from))?;
            f.read_exact(&mut is)
        };
        last.is_empty() || (read().is_ok() && is == *last)
    }

    /// If this is what is on the disk, as far as this one knows.
    pub fn can_stay(&self) -> bool {
        self.seen.is_some() && !self.lent
    }

    /// Counts its table, for [`Book::weight`].
    pub fn weigh(&mut self) {
        if self.heavy == 0 {
            self.heavy = heavy(&self.table);
        }
    }

    /// About how many bytes of memory it takes.
    pub fn weight(&self) -> usize {
        // What was read of a line takes less than three times its text.
        let text = self.seen.as_ref().and_then(|s| s.log).map_or(0, |l| l.size as usize);
        self.heavy + self.lines.capacity() * size_of::<Option<Line>>() + 3 * text
    }

    pub fn lines(&self) -> &[Option<Line>] {
        &self.lines
    }

    pub fn table(&self) -> &Table {
        &self.table
    }

    pub fn fresh(&self) -> bool {
        self.fresh
    }

    /// For a look, that changes it. Until [`Book::looked`] or [`Book::give_table`] this book doesn't stay.
    pub fn take_table(&mut self) -> Table {
        self.lent = true;
        std::mem::take(&mut self.table)
    }

    /// Back as it was, because nothing changed.
    pub fn give_table(&mut self, table: Table) {
        (self.table, self.lent) = (table, false);
    }

    /// Adds a line. `sure`: only comes back once it's really on the disk.
    pub fn add(&mut self, line: Line, sure: bool) -> Result<(), Problem> {
        // When it breaks halfway, nobody knows what is there.
        let seen = self.seen.take();
        let text = self.write(line, sure)?;
        self.seen = seen.and_then(|s| {
            let now = self.after(&s, &text)?;
            (now.table == s.table).then_some(now)
        });
        Ok(())
    }

    /// How the files are after we added this line. None: that isn't what we expect.
    fn after(&self, seen: &Seen, text: &[u8]) -> Option<Seen> {
        let from = seen.log.map_or(0, |l| l.size);
        let (log, table) = stamps(&self.dir)?;
        (log?.size == from + text.len() as u64).then(|| Seen { log, table, last: (from, begin(text)) })
    }

    fn write(&mut self, line: Line, sure: bool) -> Result<Vec<u8>, Problem> {
        let mut text = serde_json::to_vec(&line).map_err(failed)?;
        text.push(b'\n');
        let mut f = File::options().create(true).append(true).open(self.dir.join("log")).map_err(failed)?;
        f.write_all(&text).map_err(failed)?;
        if sure {
            f.sync_data().map_err(failed)?;
        }
        // Closed first: only then Windows writes down when it changed.
        drop(f);
        self.learn(&line);
        self.lines.push(Some(line));
        Ok(text)
    }

    /// Adds the line of a look that found `table`.
    pub fn looked(&mut self, line: Line, table: Table) -> Result<(), Problem> {
        let seen = self.seen.take();
        let new = self.dir.join("table.new");
        let write = || {
            let mut f = BufWriter::with_capacity(1 << 20, File::create(&new)?);
            write!(f, "{}\0", self.lines.len() + 1)?;
            for (path, k) in &table {
                let has = match &k.has {
                    Has::Own(id) => format!("o{id}"),
                    Has::Theirs(id) => format!("t{id}"),
                    Has::Not(why) => format!("n{}", serde_json::to_string(why)?),
                };
                // A large letter for what the project leaves out.
                let has = if k.out { has[..1].to_uppercase() + &has[1..] } else { has };
                write!(f, "{path}\0{}\0{}\0{has}\0", k.time, k.size)?;
            }
            f.write_all(b"\0")?;
            for k in table.values() {
                write!(f, "{:x} ", k.id)?;
            }
            f.write_all(b"\0")?;
            for k in table.values() {
                f.write_all(if k.program { b"x" } else { b"-" })?;
            }
            f.write_all(b"\0")?;
            for k in table.values() {
                write!(f, "{:x} ", k.change)?;
            }
            f.into_inner()?.sync_all()
        };
        write().map_err(failed)?;
        let made = stamp(&new).ok().flatten();
        let text = self.write(line, true)?;
        computer::rename(&new, self.dir.join("table")).map_err(failed)?;
        (self.table, self.fresh, self.lent) = (table, false, false);
        self.seen = seen.and_then(|s| {
            let now = self.after(&s, &text)?;
            now.table?.is_file(&made?).then_some(now)
        });
        self.heavy = 0;
        Ok(())
    }

    /// What a line says about files that the table doesn't have yet.
    fn learn(&mut self, line: &Line) {
        let (Line::Look { dids, .. } | Line::Undone { dids, .. }) = line else { return };
        for one in dids {
            match &one.after {
                Side::Gone => drop(self.table.remove(&one.path)),
                Side::Blob(id) => {
                    let known = Known {
                        time: 0,
                        size: 0,
                        id: 0,
                        change: 0,
                        has: Has::Own(id.clone()),
                        out: one.out,
                        program: one.program,
                    };
                    self.table.insert(one.path.clone(), known);
                }
                // Seen just before a step, and it can't be kept. Later nobody may say that the step made it.
                Side::Not(why) if one.tasks.is_empty() => {
                    let known = Known {
                        time: 0,
                        size: 0,
                        id: 0,
                        change: 0,
                        has: Has::Not(*why),
                        out: one.out,
                        program: one.program,
                    };
                    self.table.insert(one.path.clone(), known);
                }
                // What isn't kept on purpose isn't in the table either, or it's there already.
                Side::Not(_) => {}
            }
        }
    }

    /// Everything that happened after the line with this number.
    pub fn ones(&self, from: usize) -> impl Iterator<Item = &One> {
        self.lines.iter().skip(from).flatten().flat_map(|l| match l {
            Line::Look { dids, .. } | Line::Undone { dids, .. } => dids.as_slice(),
            _ => &[],
        })
    }

    /// When the whole folder was last looked at.
    pub fn last_look(&self) -> u64 {
        let at = |l: &Option<Line>| match l {
            Some(Line::Look { at, full: true, .. }) => Some(*at),
            _ => None,
        };
        self.lines.iter().rev().find_map(at).unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The numbers of the files came later, so a table of an older Savrion has none.
    #[test]
    fn a_table_with_and_without_numbers() {
        let tmp = tempfile::tempdir().unwrap();
        let one = |n: u64| Known {
            time: n,
            size: n,
            id: n << 40,
            change: n << 50,
            has: Has::Own(format!("{n:040x}")),
            out: n == 2,
            program: n == 3,
        };
        let table: Table = (1..5).map(|n| (format!("in/{n}.txt"), one(n))).collect();
        let mut book = Book::open(tmp.path()).unwrap();
        book.looked(Line::Look { at: 1, snap: None, full: true, dids: vec![] }, table.clone()).unwrap();
        assert_eq!(super::table(tmp.path()).unwrap(), (1, table.clone()));
        let path = tmp.path().join("table");
        let text = fs::read_to_string(&path).unwrap();
        let end = text.find("\0\0").unwrap() + 2;
        // As the last version wrote it, with a program among them: without the times of the changes.
        fs::write(&path, &text[..text.rfind('\0').unwrap()]).unwrap();
        let last = super::table(tmp.path()).unwrap().1;
        assert_eq!(last, table.iter().map(|(p, k)| (p.clone(), Known { change: 0, ..k.clone() })).collect::<Table>());
        fs::write(&path, &text[..end]).unwrap();
        let old = super::table(tmp.path()).unwrap().1;
        assert!(old.values().all(|k| k.id == 0 && k.change == 0 && !k.program));
        let without = |t: Table| -> Table {
            t.into_iter().map(|(p, k)| (p, Known { id: 0, change: 0, program: false, ..k })).collect()
        };
        assert_eq!(old, without(table));
        // Half a table is none.
        fs::write(&path, &text[..end - 9]).unwrap();
        assert!(super::table(tmp.path()).is_none());
    }
}
