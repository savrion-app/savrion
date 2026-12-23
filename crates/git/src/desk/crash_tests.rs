//! Every way we could think of in which an Undo is cut off, with the real `write` and `finish` on real files. Only Git is
//! left out: the store here is a folder with a file for each copy, and as with Git a copy that is there is never written again.
//!
//! For each kind of work: a crash before, halfway and after each file, one thing that the user does then, each combination of
//! damaged copies, and a clean-up that is cut off too.

use super::book::{Book, Line, One, Side};
use super::store::{From, Kept};
use super::{DAMAGED, Room, sum};
use crate::{Git, other};
use protocol::Problem;
use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::{fs, io};

/// What a test puts in a [`Room`].
#[derive(Default)]
pub struct Pretend {
    /// The folder with the copies, instead of Git.
    pub store: Option<PathBuf>,
    /// After so many files everything stops.
    stop: Cell<Option<usize>>,
}

const STOPPED: &str = "Everything stopped here.";

impl Pretend {
    pub fn step(&self) -> Result<(), Problem> {
        match self.stop.get() {
            None => Ok(()),
            Some(0) => Err(other(STOPPED, "")),
            Some(n) => {
                self.stop.set(Some(n - 1));
                Ok(())
            }
        }
    }
}

fn copy_of(store: &Path, id: &str) -> PathBuf {
    store.join(&id[..2]).join(&id[2..])
}

fn is_good(store: &Path, id: &str) -> bool {
    fs::read(copy_of(store, id)).is_ok_and(|b| sum::of(&b) == id)
}

pub fn keep(store: &Path, from: Vec<From>) -> Vec<Kept> {
    let one = |f: From| {
        let From::Bytes(bytes) = f else { panic!("only bytes are kept here") };
        let id = sum::of(&bytes);
        let copy = copy_of(store, &id);
        if !copy.exists() {
            fs::create_dir_all(copy.parent().unwrap()).unwrap();
            fs::write(&copy, &bytes).unwrap();
        }
        Kept { has: Ok(id), time: 0, size: bytes.len() as u64 }
    };
    from.into_iter().map(one).collect()
}

pub fn bytes(store: &Path, ids: &[&str]) -> Result<Vec<Vec<u8>>, Problem> {
    let one = |id: &&str| match is_good(store, id) {
        true => Ok(fs::read(copy_of(store, id)).unwrap()),
        false => Err(other("Git can't read this copy.", id)),
    };
    ids.iter().map(one).collect()
}

pub fn damaged(store: &Path, ids: &[&str]) -> HashMap<String, &'static str> {
    ids.iter().filter(|id| !is_good(store, id)).map(|id| (id.to_string(), DAMAGED)).collect()
}

const TEXT: &str = "text of the user\n";
const OTHER: &str = "other text of the user\n";
const AGENT: &str = "the agent wrote this\n";
const BOTH: &str = "text of the user\nand agent\n";
const NEW: &str = "new words of the user\n";

/// A file, what is in it before the Undo, and after it.
type File = (&'static str, Option<&'static str>, Option<&'static str>);

struct Work {
    what: &'static str,
    files: &'static [File],
    /// The first text of the user can be in the folder all the time.
    stays: bool,
}

const fn work(what: &'static str, stays: bool, files: &'static [File]) -> Work {
    Work { what, files, stays }
}

const WORK: [Work; 15] = [
    work("an edit", false, &[("x", Some(AGENT), Some(TEXT))]),
    work("two edits", false, &[("x", Some(AGENT), Some(TEXT)), ("y", Some(BOTH), Some(OTHER))]),
    work("a new file", false, &[("n", Some(AGENT), None)]),
    work("a deleted file", false, &[("x", None, Some(TEXT))]),
    work("a new name", true, &[("b", Some(TEXT), None), ("a", None, Some(TEXT))]),
    work("a new name in a folder", true, &[("d/b", Some(TEXT), None), ("a", None, Some(TEXT))]),
    work("a new name and other text", false, &[("b", Some(BOTH), None), ("a", None, Some(TEXT))]),
    work("over another file", true, &[("x", None, Some(TEXT)), ("y", Some(TEXT), Some(OTHER))]),
    work("over another file before it", true, &[("y", None, Some(TEXT)), ("x", Some(TEXT), Some(OTHER))]),
    work("swapped names", false, &[("x", Some(OTHER), Some(TEXT)), ("y", Some(TEXT), Some(OTHER))]),
    work("other capitals", false, &[("A", Some(TEXT), None), ("a", None, Some(TEXT))]),
    work("a file that became a folder", false, &[("lib/x", Some(AGENT), None), ("lib", None, Some(TEXT))]),
    work("a folder that became a file", false, &[("lib", Some(AGENT), None), ("lib/x", None, Some(TEXT))]),
    work(
        "a new name and an edit",
        true,
        &[("b", Some(TEXT), None), ("a", None, Some(TEXT)), ("z", Some(AGENT), Some(OTHER))],
    ),
    work(
        "a file that became a folder and an edit",
        false,
        &[("lib/x", Some(AGENT), None), ("lib", None, Some(TEXT)), ("z", Some(AGENT), Some(OTHER))],
    ),
];

#[derive(Debug, Clone, Copy, PartialEq)]
enum Half {
    No,
    /// Of the text.
    Text,
    /// Only the folder for it is there.
    Folder,
}

/// What the user does after the crash.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Act {
    Nothing,
    Writes,
    Empties,
    Shortens,
    Deletes,
    /// The text from before the Undo again.
    PutsBack,
    /// A file with the name of the folder that this one is in.
    InTheWay,
}

#[derive(Debug, Clone)]
struct Case {
    what: &'static str,
    /// The number of the file at which it stops.
    crash: usize,
    half: Half,
    act: Act,
    on: &'static str,
    damaged: Vec<&'static str>,
    /// The clean-up stops after so many files as well, and only then the copies are damaged.
    stop: Option<usize>,
}

impl Work {
    fn texts(&self) -> Vec<&'static str> {
        let all: BTreeSet<&str> = self.files.iter().flat_map(|f| [f.1, f.2]).flatten().collect();
        all.into_iter().collect()
    }

    /// `order`: the files as the Undo writes them.
    fn cases(&self, order: &[File]) -> Vec<Case> {
        let texts = self.texts();
        let mut acts = vec![(Act::Nothing, "")];
        for (path, ..) in self.files {
            let all = [Act::Writes, Act::Empties, Act::Shortens, Act::Deletes, Act::PutsBack];
            acts.extend(all.map(|a| (a, *path)));
            if path.contains('/') {
                acts.push((Act::InTheWay, *path));
            }
        }
        let mut crashes = vec![(order.len(), Half::No)];
        for (n, (path, before, after)) in order.iter().enumerate() {
            crashes.push((n, Half::No));
            if after.is_some() {
                crashes.push((n, Half::Text));
                if before.is_none() && path.contains('/') {
                    crashes.push((n, Half::Folder));
                }
            }
        }
        let mut all = vec![];
        for (crash, half) in crashes {
            for &(act, on) in &acts {
                for which in 0..1_usize << texts.len() {
                    let damaged: Vec<&str> =
                        texts.iter().enumerate().filter(|(n, _)| (which >> n) & 1 == 1).map(|(_, t)| *t).collect();
                    for stop in [None, Some(0), Some(1), Some(2)] {
                        let (what, damaged) = (self.what, damaged.clone());
                        all.push(Case { what, crash, half, act, on, damaged, stop });
                    }
                }
            }
        }
        all
    }
}

struct Place {
    _dir: tempfile::TempDir,
    git: Git,
    top: PathBuf,
    /// Of Savrion.
    dir: PathBuf,
    store: PathBuf,
}

impl Place {
    fn new() -> Place {
        // In memory where that is possible. Nothing here is about the disk.
        let memory = Path::new("/dev/shm");
        let dir = if memory.is_dir() { tempfile::tempdir_in(memory) } else { tempfile::tempdir() };
        let dir = dir.unwrap();
        let git = Git::new(dir.path().join("data")).unwrap();
        let (top, own) = (dir.path().join("shop"), dir.path().join("own"));
        Place { _dir: dir, git, top, store: own.join("store.git").join("objects"), dir: own }
    }

    /// As Savrion has it after a new start. `stop`: see [`Pretend`].
    fn room(&self, stop: Option<usize>) -> Room<'_> {
        Room {
            git: &self.git,
            top: self.top.clone(),
            dir: self.dir.clone(),
            hold: self.git.hold("desk", &"p".to_string()).unwrap(),
            book: Book::open(&self.dir).unwrap(),
            excludes: None,
            ours: false,
            part: None,
            read: false,
            bad: Default::default(),
            key: "p".into(),
            pretend: Pretend { store: Some(self.store.clone()), stop: Cell::new(stop) },
        }
    }

    fn put(&self, path: &str, text: &str) -> io::Result<()> {
        let full = self.top.join(path);
        fs::create_dir_all(full.parent().unwrap())?;
        fs::write(full, text)
    }

    /// Every file in the folder.
    fn all(&self) -> BTreeMap<String, String> {
        fn walk(folder: &Path, name: &str, all: &mut BTreeMap<String, String>) {
            for e in fs::read_dir(folder).unwrap() {
                let e = e.unwrap();
                let path = format!("{name}{}", e.file_name().to_string_lossy());
                match e.file_type().unwrap().is_dir() {
                    true => walk(&e.path(), &format!("{path}/"), all),
                    false => drop(all.insert(path, fs::read_to_string(e.path()).unwrap())),
                }
            }
        }
        let mut all = BTreeMap::new();
        walk(&self.top, "", &mut all);
        all
    }

    /// Begins anew, and does this Undo until the file with that number. Gives the files in the order of the Undo.
    fn write(&self, work: &Work, crash: usize) -> Vec<File> {
        for folder in [&self.top, &self.dir] {
            if folder.exists() {
                fs::remove_dir_all(folder).unwrap();
            }
            fs::create_dir_all(folder).unwrap();
        }
        for (path, before, _) in work.files {
            if let Some(text) = before {
                self.put(path, text).unwrap();
            }
        }
        let mut room = self.room(Some(crash));
        let side = |text: &Option<&str>| match text {
            None => Side::Gone,
            Some(t) => Side::Blob(room.keep(vec![From::Bytes(t.as_bytes().to_vec())]).unwrap().remove(0).has.unwrap()),
        };
        let one = |(path, before, after): &File| {
            let (before, after) = (side(before), side(after));
            One { path: path.to_string(), before, after, tasks: vec!["task-a".into()], ..One::default() }
        };
        let plan: Vec<One> = work.files.iter().map(one).collect();
        let said = room.write(plan, &vec![]).unwrap_err();
        assert_eq!(said.text, STOPPED, "{}: {said:?}", work.what);
        let Some(Some(Line::Undo { files, .. })) = room.book.lines().last() else {
            panic!("there is no Undo in the log")
        };
        files.iter().map(|o| *work.files.iter().find(|f| f.0 == o.path).unwrap()).collect()
    }

    /// False: this can't be done here.
    fn act(&self, work: &Work, act: Act, on: &str) -> bool {
        let full = self.top.join(on);
        let is = fs::read_to_string(&full).ok();
        match act {
            Act::Nothing => true,
            Act::Writes => self.put(on, NEW).is_ok(),
            Act::Empties => self.put(on, "").is_ok(),
            Act::Shortens => is.filter(|t| t.len() > 4).is_some_and(|t| fs::write(full, &t[..4]).is_ok()),
            Act::Deletes => is.is_some() && fs::remove_file(full).is_ok(),
            Act::PutsBack => {
                let before = work.files.iter().find(|f| f.0 == on).and_then(|f| f.1);
                before.is_some_and(|t| self.put(on, t).is_ok())
            }
            Act::InTheWay => {
                let folder = on.split('/').next().unwrap();
                !self.top.join(folder).exists() && self.put(folder, NEW).is_ok()
            }
        }
    }

    /// False: there is no such case.
    fn check(&self, work: &Work, case: &Case) -> bool {
        let order = self.write(work, case.crash);
        if case.half != Half::No {
            let (path, before, after) = order[case.crash];
            let after = after.unwrap();
            match (case.half, before) {
                (Half::Folder, _) => fs::create_dir_all(self.top.join(path).parent().unwrap()).unwrap(),
                (_, None) => self.put(path, &after[..after.len() / 2]).unwrap(),
                (_, Some(before)) => {
                    let mut text = after[..after.len() / 2].to_string();
                    text.extend(before.chars().chain(std::iter::repeat('\0')).skip(text.len()).take(after.len()));
                    text.truncate(after.len());
                    self.put(path, &text).unwrap();
                }
            }
        }
        if !self.act(work, case.act, case.on) {
            return false;
        }
        if case.stop.is_some() {
            match self.room(case.stop).finish() {
                // It was done before that.
                Ok(()) => return false,
                Err(e) => assert_eq!(e.text, STOPPED, "stuck without any damage: {case:?} {e:?}"),
            }
        }
        let was = self.all();
        let has = |all: &BTreeMap<String, String>, text: &str| all.values().any(|t| t == text);
        if work.stays && case.act == Act::Nothing {
            assert!(has(&was, TEXT), "only the store had it: {case:?} {was:?}");
        }
        for text in &case.damaged {
            fs::write(copy_of(&self.store, &sum::of(text.as_bytes())), "damaged").unwrap();
        }
        if let Err(e) = self.room(None).finish() {
            assert!(!case.damaged.is_empty(), "stuck without any damage: {case:?} {e:?}");
        }
        // It says once what is wrong, and then the work goes on.
        let again = self.room(None).finish();
        assert!(again.is_ok(), "stuck for good: {case:?} {again:?}");
        let is = self.all();
        let good = |text: &str| is_good(&self.store, &sum::of(text.as_bytes()));
        for text in [TEXT, OTHER] {
            let lost = has(&was, text) && !has(&is, text) && !good(text);
            assert!(!lost, "the last good text is gone: {case:?} {was:?} {is:?}");
        }
        assert!(!has(&was, NEW) || has(&is, NEW), "what the user wrote is gone: {case:?} {was:?} {is:?}");
        // The next edit writes over it.
        for (path, text) in
            is.iter().filter(|(p, t)| work.files.iter().any(|f| f.0 == *p) && work.texts().contains(&t.as_str()))
        {
            assert!(good(text), "only the folder has it: {path} {case:?}");
        }
        if case.damaged.is_empty() && case.act == Act::Nothing {
            let before: BTreeMap<String, String> =
                work.files.iter().filter_map(|f| Some((f.0.to_string(), f.1?.to_string()))).collect();
            assert_eq!(is, before, "it isn't as it was before the Undo: {case:?}");
        }
        true
    }
}

#[test]
fn an_undo_that_is_cut_off_anywhere_never_loses_a_text_or_stops_the_work() {
    const THREADS: usize = 4;
    // A real disk takes much longer, so there it's one of so many.
    let each = if Path::new("/dev/shm").is_dir() { 1 } else { 7 };
    let begin = std::time::Instant::now();
    let some = |me: usize| {
        let (place, mut n, mut done) = (Place::new(), 0, 0);
        for work in &WORK {
            let order = place.write(work, 0);
            for case in work.cases(&order) {
                n += 1;
                if n % (THREADS * each) == me && place.check(work, &case) {
                    done += 1;
                }
            }
        }
        done
    };
    let done: usize = std::thread::scope(|s| {
        let all: Vec<_> = (0..THREADS).map(|me| s.spawn(move || some(me))).collect();
        all.into_iter().map(|t| t.join().unwrap()).sum()
    });
    println!("MEASURED {done} Undos that were cut off: {} ms", begin.elapsed().as_millis());
    assert!(done * each > 3000, "only {done}, so this says little");
}
