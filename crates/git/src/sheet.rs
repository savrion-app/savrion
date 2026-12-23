//! All changes between two states with one `git`, cut per file. Review asks for the changes file by file, and starting Git is
//! nearly all of what one file costs.
//!
//! The first question starts that Git, and the file it asks for comes out first. The others wait for theirs, or find it
//! already here. Each answer has the same bytes as Git gives for that file alone. Where that isn't sure, there is no answer
//! here and Git is asked for the one file, as before:
//! - a name that isn't valid text,
//! - a file in the place of a folder, or the other way around: Git then also gives what was in that folder,
//! - what comes after the first [`MOST`] bytes.

use crate::run::Run;
use crate::wait;
use protocol::Problem;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::io::{self, BufRead, BufReader, Read};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

/// So many bytes of changes are kept, for all chats together.
const MOST: usize = 20 * 1000 * 1000;
const HEAD: &[u8] = b"diff --git ";

/// Whose changes: a task or a folder, from where, and to where. For the same three the answer never changes.
#[derive(Debug, Clone, PartialEq)]
pub struct Key {
    pub of: String,
    pub from: String,
    pub to: String,
}

/// The newest last.
#[derive(Default)]
pub struct Sheets {
    list: Mutex<Vec<(Key, Arc<Sheet>)>>,
    /// Only for tests: asks per file, as before.
    pub off: AtomicBool,
    /// Only for tests: how many files came from here, and how many from a Git of their own.
    here: AtomicUsize,
    alone: AtomicUsize,
}

#[derive(Default)]
pub struct Sheet {
    inner: Mutex<Inner>,
    news: Condvar,
}

#[derive(Default)]
struct Inner {
    texts: HashMap<String, String>,
    size: usize,
    /// The files that will come. None: not known yet.
    comes: Option<HashSet<String>>,
    over: bool,
    /// Git couldn't be started, or someone ended it.
    failed: Option<Problem>,
}

fn lock<T>(it: &Mutex<T>) -> MutexGuard<'_, T> {
    it.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Sheets {
    pub fn find(&self, key: &Key) -> Option<Arc<Sheet>> {
        lock(&self.list).iter().find(|(k, _)| k == key).map(|(_, s)| s.clone())
    }

    /// The task or the folder starts again, or is gone.
    pub fn forget(&self, of: &str) {
        lock(&self.list).retain(|(k, _)| k.of != of);
    }

    /// Only for tests.
    pub fn clear(&self) {
        lock(&self.list).clear();
    }

    /// Only for tests.
    pub fn count(&self, here: bool) {
        let to = if here { &self.here } else { &self.alone };
        to.fetch_add(1, Ordering::Relaxed);
    }

    /// Only for tests.
    pub fn came(&self) -> (usize, usize) {
        (self.here.load(Ordering::Relaxed), self.alone.load(Ordering::Relaxed))
    }

    fn drop_one(&self, sheet: &Arc<Sheet>) {
        lock(&self.list).retain(|(_, s)| !Arc::ptr_eq(s, sheet));
    }

    /// Starts Git behind the scenes. `git`: with the settings for this folder and without arguments. `first`: this file
    /// comes before the others. `hold`: nobody else may work there until Git is done.
    pub fn begin(
        self: &Arc<Self>,
        key: Key,
        git: Run<'static>,
        from: &str,
        first: &str,
        hold: impl Send + 'static,
    ) -> Arc<Sheet> {
        let sheet = Arc::new(Sheet::default());
        {
            let mut list = lock(&self.list);
            // The same question about an older state.
            list.retain(|(k, _)| k.of != key.of || k.from != key.from);
            list.push((key.clone(), sheet.clone()));
        }
        let args = ["diff-tree", "-r", "-z", "-M", "--raw", "-p", "--no-color", "--no-ext-diff", "--no-textconv"];
        let first = format!("--rotate-to={first}");
        let git = git.set("core.quotePath", "false").args(args).args([first.as_str(), from, key.to.as_str(), "--"]);
        let (all, one, here) = (self.clone(), sheet.clone(), wait::now());
        std::thread::spawn(move || {
            // Whatever happens, nobody waits for it any longer.
            let _over = Over(&one);
            let _hold = hold;
            let mut enough = false;
            let mut last = None;
            let said = wait::during(here, || git.stream(|out| read(out, &one, &mut enough, &mut last)));
            let nothing = lock(&one.inner).comes.is_none();
            match said {
                _ if enough => {}
                Ok((0, _)) => last.into_iter().for_each(|(name, text)| one.put(name, text)),
                // Such as a file that isn't in these changes. The next question is about another one.
                Ok(_) if nothing => all.drop_one(&one),
                Ok(_) => {}
                Err(p) => {
                    lock(&one.inner).failed = Some(p);
                    all.drop_one(&one);
                }
            }
            all.keep_few();
        });
        sheet
    }

    /// The oldest go first.
    fn keep_few(&self) {
        let mut list = lock(&self.list);
        let mut size: usize = list.iter().map(|(_, s)| lock(&s.inner).size).sum();
        while size > MOST && list.len() > 1 {
            size -= lock(&list.remove(0).1.inner).size;
        }
    }
}

struct Over<'a>(&'a Sheet);

impl Drop for Over<'_> {
    fn drop(&mut self) {
        lock(&self.0.inner).over = true;
        self.0.news.notify_all();
    }
}

impl Sheet {
    fn put(&self, name: String, text: Vec<u8>) {
        let mut it = lock(&self.inner);
        it.size += text.len();
        it.texts.insert(name, String::from_utf8_lossy(&text).into_owned());
        self.news.notify_all();
    }

    /// The change of this file, once it's there. None: ask for it alone. `began`: this one started the Git, so what it waits
    /// for is already on the list of the work.
    pub fn wait(&self, file: &str, began: bool) -> Result<Option<String>, Problem> {
        let mut it = lock(&self.inner);
        let mut going = None;
        loop {
            if let Some(text) = it.texts.get(file) {
                return Ok(Some(text.clone()));
            }
            if it.over {
                return it.failed.clone().map_or(Ok(None), Err);
            }
            if it.comes.as_ref().is_some_and(|c| !c.contains(file)) {
                return Ok(None);
            }
            if !began {
                going.get_or_insert_with(wait::turn).check()?;
            }
            it = self.news.wait_timeout(it, Duration::from_millis(50)).unwrap_or_else(PoisonError::into_inner).0;
        }
    }
}

/// One changed file in the list that Git gives before the changes.
#[derive(Debug)]
struct Entry {
    /// None: this one isn't sure.
    name: Option<String>,
    /// How the change of this file begins.
    head: Vec<u8>,
    /// A file that became a link is two changes: one goes and one comes.
    parts: usize,
}

fn odd(why: &str) -> io::Error {
    io::Error::other(format!("Git gave a list that Savrion doesn't know: {why}"))
}

/// `enough`: the rest isn't needed, so how Git ends says nothing. `last`: the change of the last file. Only when Git ended
/// well is it whole; of the others the next one says so.
fn read(out: &mut dyn Read, sheet: &Sheet, enough: &mut bool, last: &mut Option<(String, Vec<u8>)>) -> io::Result<()> {
    let mut out = BufReader::with_capacity(1 << 16, out);
    let Ok(entries) = list(&mut out) else {
        *enough = true;
        return Ok(());
    };
    if entries.is_empty() {
        return Ok(());
    }
    lock(&sheet.inner).comes = Some(entries.iter().filter_map(|e| e.name.clone()).collect());
    // Those that don't come needn't wait.
    sheet.news.notify_all();
    let mut line = vec![];
    out.read_until(b'\n', &mut line)?;
    let (count, mut size) = (entries.len(), 0);
    for (n, e) in entries.into_iter().enumerate() {
        let mut text = vec![];
        for _ in 0..e.parts {
            if line.is_empty() {
                return Ok(());
            }
            if line != e.head {
                // Better no answer than one of another file.
                *enough = true;
                return Ok(());
            }
            loop {
                text.append(&mut line);
                // Every line of a file has a sign in front of it, so this is always the next change.
                if out.read_until(b'\n', &mut line)? == 0 || line.starts_with(HEAD) {
                    break;
                }
            }
        }
        size += text.len();
        if n + 1 == count {
            *last = e.name.filter(|_| line.is_empty()).map(|name| (name, text));
            return Ok(());
        }
        // Git stopped halfway.
        if line.is_empty() {
            return Ok(());
        }
        if let Some(name) = e.name {
            sheet.put(name, text);
        }
        if size > MOST {
            *enough = true;
            return Ok(());
        }
    }
    Ok(())
}

/// Until the next zero. None: there is nothing more.
fn word(out: &mut impl BufRead) -> io::Result<Option<Vec<u8>>> {
    let mut word = vec![];
    out.read_until(0, &mut word)?;
    Ok((word.pop() == Some(0)).then_some(word))
}

fn list(out: &mut impl BufRead) -> io::Result<Vec<Entry>> {
    let mut found: Vec<(Vec<u8>, Option<Vec<u8>>, usize)> = vec![];
    // An empty word stands between the list and the changes.
    while let Some(info) = word(out)?.filter(|w| !w.is_empty()) {
        let info = String::from_utf8_lossy(&info).into_owned();
        // `:<mode> <mode> <object> <object> <what happened>`
        let parts: Vec<&str> = info.strip_prefix(':').unwrap_or_default().split(' ').collect();
        let [was, now, _, _, what] = parts[..] else { return Err(odd(&info)) };
        let mut name = || word(out)?.ok_or_else(|| odd("a name is missing"));
        let (name, old) = match what.as_bytes().first() {
            Some(b'A' | b'D' | b'M' | b'T') => (name()?, None),
            Some(b'R') => {
                let old = name()?;
                (name()?, Some(old))
            }
            _ => return Err(odd(&info)),
        };
        let kind = |mode: &str| mode.get(..2).map(String::from);
        let both = !was.starts_with("000000") && !now.starts_with("000000");
        found.push((name, old, if both && kind(was) != kind(now) { 2 } else { 1 }));
    }
    let all: BTreeSet<&[u8]> =
        found.iter().flat_map(|(n, o, _)| [Some(n), o.as_ref()]).flatten().map(|n| &n[..]).collect();
    let sure = |name: &[u8], old: Option<&[u8]>| {
        [Some(name), old].into_iter().flatten().all(|n| {
            let mut folder = n.to_vec();
            folder.push(b'/');
            let mut under = all.range::<&[u8], _>(&folder[..]..).take_while(|p| p.starts_with(&folder));
            // The one in the list can be the lossy form of another name.
            std::str::from_utf8(n).is_ok_and(|n| !n.contains('\u{fffd}'))
                && under.all(|p| *p == name || Some(*p) == old)
        })
    };
    let entry = |(name, old, parts): &(Vec<u8>, Option<Vec<u8>>, usize)| Entry {
        name: sure(name, old.as_deref()).then(|| String::from_utf8_lossy(name).into_owned()),
        head: head(old.as_deref().unwrap_or(name), name),
        parts: *parts,
    };
    Ok(found.iter().map(entry).collect())
}

/// The first line of a change, as Git writes it with `core.quotePath=false`.
fn head(old: &[u8], new: &[u8]) -> Vec<u8> {
    let mut line = HEAD.to_vec();
    quote(&mut line, b"a/", old);
    line.push(b' ');
    quote(&mut line, b"b/", new);
    line.push(b'\n');
    line
}

fn quote(to: &mut Vec<u8>, side: &[u8], name: &[u8]) {
    let plain = |b: &u8| *b >= b' ' && !b"\"\\\x7f".contains(b);
    if name.iter().all(plain) {
        to.extend_from_slice(side);
        to.extend_from_slice(name);
        return;
    }
    to.push(b'"');
    to.extend_from_slice(side);
    for b in name {
        let short = match b {
            7 => b'a',
            8 => b'b',
            b'\t' => b't',
            b'\n' => b'n',
            11 => b'v',
            12 => b'f',
            b'\r' => b'r',
            b'"' | b'\\' => *b,
            _ if plain(b) => {
                to.push(*b);
                continue;
            }
            _ => {
                to.extend_from_slice(format!("\\{b:03o}").as_bytes());
                continue;
            }
        };
        to.extend_from_slice(&[b'\\', short]);
    }
    to.push(b'"');
}

/// A name that can't be given to a program at all.
pub fn no_name(file: &str) -> bool {
    file.is_empty() || file.contains('\0')
}
