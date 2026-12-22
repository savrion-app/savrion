//! Measures what the file list of a folder costs: one open, one save and a whole edit, with a short and a long log. It says
//! nothing about right or wrong, so it only runs when it's asked for, on a computer of GitHub:
//! `cargo test --release -p git --lib -- --ignored --nocapture measures_the_file_list`

use super::Desk;
use super::book::{self, Book, Line, One, Side};
use super::store::{From, Rank};
use crate::{Git, sys};
use protocol::Id;
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering::Relaxed;
use std::time::Instant;

/// As long as a real one.
const TASK: &str = "0192f0c1-7b1e-7cc3-98c4-0f6a5d3b2a10";
/// The long log.
const LINES: usize = 2000;
const EDITS: usize = 50;
const OPENS: usize = 50;
const SAVES: usize = 15;
const LOOKS: usize = 5;

struct World {
    dir: tempfile::TempDir,
    top: PathBuf,
    git: Git,
    desk: Desk,
    task: Id,
    files: usize,
}

/// Files that lie as in a real project, with names of a normal length.
fn name(i: usize) -> String {
    format!("packages/area-{:02}/src/part-{}/component-{i:06}.ts", i % 25, i / 25 % 8)
}

fn text(i: usize, round: usize) -> String {
    let lines = (0..8).map(|n| format!("export const value{n} = {};\n", i * 31 + n));
    format!("// file {i}, round {round}\n{}", lines.collect::<String>())
}

fn ms(work: impl FnOnce()) -> f64 {
    let begun = Instant::now();
    work();
    begun.elapsed().as_secs_f64() * 1000.0
}

fn middle(all: &[f64]) -> f64 {
    let mut all = all.to_vec();
    all.sort_by(f64::total_cmp);
    all[all.len() / 2]
}

fn users(top: &Path, args: &[&str], input: Option<&Path>) {
    let mut c = sys::command(Path::new("git"));
    c.current_dir(top).args(args);
    if let Some(file) = input {
        c.stdin(File::open(file).unwrap());
    }
    let o = c.output().unwrap();
    assert!(o.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&o.stderr));
}

impl World {
    fn new(files: usize) -> World {
        let dir = tempfile::tempdir().unwrap();
        let top = dir.path().join("shop");
        fs::create_dir(&top).unwrap();
        users(&top, &["init", "-q", "-b", "main"], None);
        users(&top, &["config", "core.autocrlf", "false"], None);
        let stream = dir.path().join("stream");
        let mut out = BufWriter::new(File::create(&stream).unwrap());
        for i in 0..files {
            let text = text(i, 0);
            write!(out, "blob\nmark :{}\ndata {}\n{text}\n", i + 1, text.len()).unwrap();
        }
        write!(out, "commit refs/heads/main\ncommitter Jan <jan@example.invalid> 1700000000 +0000\ndata 4\nmany\n")
            .unwrap();
        for i in 0..files {
            writeln!(out, "M 100644 :{} {}", i + 1, name(i)).unwrap();
        }
        out.flush().unwrap();
        drop(out);
        users(&top, &["fast-import", "--quiet"], Some(&stream));
        users(&top, &["reset", "-q", "--hard"], None);
        let git = Git::new(dir.path().join("data")).unwrap();
        let (desk, task) = (Desk { key: "p".into(), top: top.clone() }, TASK.to_string());
        git.sit(&desk, &task).unwrap();
        // As when a message goes out.
        git.desk_look(&desk, Some(&task)).unwrap();
        git.desk_ready(&desk, &mut |_, _| true).unwrap();
        let w = World { dir, top, git, desk, task, files };
        assert_eq!(book::table(&w.own()).unwrap().1.len(), files);
        w
    }

    fn own(&self) -> PathBuf {
        self.git.desk_dir(&self.desk.key)
    }

    fn lines(&self) -> usize {
        fs::read(self.own().join("log")).unwrap().iter().filter(|b| **b == b'\n').count()
    }

    /// A log as after a long chat: of ten lines six are of an edit, one is of a message and three are looks before commands.
    /// The table is of after all that.
    fn lengthen(&self) {
        let own = self.own();
        let mut log = fs::read(own.join("log")).unwrap();
        for i in 0..LINES - self.lines() {
            let blob = |n: usize| Side::Blob(format!("{n:040x}"));
            let (at, tasks) = (book::now(), vec![self.task.clone()]);
            let one =
                One { path: name(i * 7 % self.files), before: blob(i), after: blob(i + 1), tasks, ..One::default() };
            let line = match i % 10 {
                0..6 => Line::Look { at, snap: None, full: false, dids: vec![one] },
                n => Line::Look { at, snap: (n == 6).then(|| self.task.clone()), full: true, dids: vec![] },
            };
            serde_json::to_writer(&mut log, &line).unwrap();
            log.push(b'\n');
        }
        fs::write(own.join("log"), log).unwrap();
        let table = fs::read(own.join("table")).unwrap();
        let number = table.iter().position(|b| *b == 0).unwrap();
        let mut new = self.lines().to_string().into_bytes();
        new.extend_from_slice(&table[number..]);
        fs::write(own.join("table"), new).unwrap();
    }

    fn show(&self, what: &str, lines: usize, all: &[f64]) {
        let raw = serde_json::json!({ "what": what, "files": self.files, "lines": lines, "ms": all });
        let mut all = all.to_vec();
        all.sort_by(f64::total_cmp);
        let at = |part: f64| all[((all.len() - 1) as f64 * part).round() as usize];
        let (files, count) = (self.files, all.len());
        println!(
            "{what:<44} {files:>7} {lines:>5} {:>9.2} {:>9.2} {:>9.2} {:>9.2} {count:>4}",
            at(0.5),
            at(0.1),
            at(0.9),
            at(1.0)
        );
        println!("RAW {raw}");
    }

    /// One open and its parts, and one save and its parts. In a second folder, so the real log stays as it is. Gives the
    /// middle of what a remembered list could save on one open.
    fn open_and_save(&self, lines: usize) -> f64 {
        let own = self.dir.path().join(format!("second-{lines}"));
        fs::create_dir(&own).unwrap();
        for file in ["log", "table"] {
            fs::copy(self.own().join(file), own.join(file)).unwrap();
        }
        let (mut open, mut free, mut check) = (vec![], vec![], vec![]);
        let (mut read_table, mut table, mut read_log, mut log) = (vec![], vec![], vec![], vec![]);
        for _ in 0..OPENS {
            let mut book = None;
            open.push(ms(|| book = Some(Book::open(&own).unwrap())));
            free.push(ms(|| drop(book)));
            check.push(ms(|| {
                for file in ["log", "table", "table.new"] {
                    let _ = std::hint::black_box(fs::metadata(own.join(file)));
                }
            }));
            read_table.push(ms(|| drop(std::hint::black_box(fs::read(own.join("table")).unwrap()))));
            table.push(ms(|| drop(std::hint::black_box(book::table(&own).unwrap()))));
            let mut bytes = vec![];
            read_log.push(ms(|| bytes = fs::read(own.join("log")).unwrap()));
            log.push(ms(|| {
                let all = bytes.split(|b| *b == b'\n').filter(|l| !l.is_empty());
                let all: Vec<Option<Line>> = all.map(|l| serde_json::from_slice(l).ok()).collect();
                drop(std::hint::black_box(all));
            }));
        }
        self.show("open: all", lines, &open);
        self.show("open: letting go of it", lines, &free);
        self.show("open: only read the table", lines, &read_table);
        self.show("open: read and parse the table, let go", lines, &table);
        self.show("open: only read the log", lines, &read_log);
        self.show("open: parse the log, let go", lines, &log);
        self.show("open: only ask size and time of 3 files", lines, &check);

        let mut book = Book::open(&own).unwrap();
        let line = || Line::Look { at: book::now(), snap: None, full: true, dids: vec![] };
        let bytes = fs::read(own.join("table")).unwrap();
        let (mut save, mut flat, mut sure, mut plain) = (vec![], vec![], vec![], vec![]);
        for _ in 0..SAVES {
            let table = book.table().clone();
            save.push(ms(|| book.looked(line(), table).unwrap()));
            flat.push(ms(|| {
                let mut f = File::create(own.join("flat")).unwrap();
                f.write_all(&bytes).unwrap();
                f.sync_all().unwrap();
            }));
            sure.push(ms(|| book.add(line(), true).unwrap()));
            plain.push(ms(|| book.add(line(), false).unwrap()));
        }
        self.show("save: all", lines, &save);
        self.show("save: only these bytes, and wait for the disk", lines, &flat);
        self.show("save: one line, and wait for the disk", lines, &sure);
        self.show("save: one line, without waiting", lines, &plain);
        println!("size of the table: {} bytes, of the log: {} bytes", bytes.len(), {
            fs::metadata(own.join("log")).unwrap().len()
        });
        middle(&open) + middle(&free) - middle(&check)
    }

    /// What `engine/src/task/direct.rs` does around an edit of an agent. Every file gets two edits. `from`: other files than
    /// the time before.
    fn edits(&self, lines: usize, from: usize, open: f64) {
        let before_all = self.lines();
        let (mut all, mut waits, mut first, mut again) = (vec![], vec![], vec![], vec![]);
        let (mut begins, mut ends, mut shares) = (vec![], vec![], vec![]);
        for i in 0..EDITS {
            let (file, step) = ((from + i / 2) * 11, format!("toolu_{lines}_{i}"));
            let files = [name(file)];
            let before = ms(|| self.git.desk_before(&self.desk, &files).unwrap());
            let begin = ms(|| self.git.desk_begin(&self.desk, &self.task, &step, &files).unwrap());
            fs::write(self.top.join(&files[0]), text(file, i + 1)).unwrap();
            let end = ms(|| self.git.desk_end(&self.desk, &self.task, &step, &files).unwrap());
            let shared = ms(|| assert!(!self.git.desk_shared(&self.desk, &self.task, &files).unwrap()));
            all.push(before + begin + end + shared);
            waits.push(before + begin);
            if i % 2 == 0 {
                first.push(before)
            } else {
                again.push(before)
            }
            begins.push(begin);
            ends.push(end);
            shares.push(shared);
        }
        println!("{EDITS} edits gave {} lines, which has to be the same", self.lines() - before_all);
        self.show("edit: all", lines, &all);
        self.show("edit: what the agent waits for", lines, &waits);
        self.show("edit: before, first edit of a file", lines, &first);
        self.show("edit: before, second edit of a file", lines, &again);
        self.show("edit: begin", lines, &begins);
        self.show("edit: end", lines, &ends);
        self.show("edit: shared", lines, &shares);
        let (win, of) = (3.0 * open, middle(&all));
        println!(
            "MOST THAT CAN BE WON per edit with {} files and {lines} lines: {win:.2} ms of {of:.2} ms, {:.2} ms of it before the go-ahead",
            self.files, open
        );
    }

    /// Git, that keeps the bytes. This stays, whatever happens to the list.
    fn git_alone(&self, lines: usize) {
        let room = self.git.room(&self.desk).unwrap();
        let (mut keep, path) = (vec![], self.top.join(name(3)));
        let size = fs::metadata(&path).unwrap().len();
        for _ in 0..SAVES {
            keep.push(ms(|| drop(room.keep(vec![From::File(path.clone(), size, Rank::Touched)]).unwrap())));
        }
        self.show("git keeps one file", lines, &keep);
    }

    fn looks(&self, lines: usize) {
        self.git.desk_look(&self.desk, None).unwrap();
        let (mut nothing, mut one) = (vec![], vec![]);
        for i in 0..LOOKS {
            nothing.push(ms(|| drop(self.git.desk_look(&self.desk, None).unwrap())));
            let file = self.files - 1 - i;
            fs::write(self.top.join(name(file)), text(file, lines + i + 1)).unwrap();
            one.push(ms(|| drop(self.git.desk_look(&self.desk, None).unwrap())));
        }
        self.show("look: nothing changed", lines, &nothing);
        self.show("look: one file changed, so it saves", lines, &one);
    }
}

/// What is switched on in one block of edits.
#[derive(Clone, Copy, PartialEq)]
enum With {
    Old,
    /// The list stays in memory.
    List,
    /// And no Git before the next edit of a file.
    Both,
}

impl With {
    fn set(self) {
        super::shelf::OLD_LIST.store(self == With::Old, Relaxed);
        super::shelf::OLD_KEEP.store(self != With::Both, Relaxed);
    }

    fn word(self) -> &'static str {
        match self {
            With::Old => "old",
            With::List => "list",
            With::Both => "both",
        }
    }
}

/// The times of all edits with one way of working.
#[derive(Default)]
struct Times {
    all: Vec<f64>,
    first: Vec<f64>,
    again: Vec<f64>,
    end: Vec<f64>,
    shared: Vec<f64>,
}

impl World {
    /// As `edits`, and `from` says which files.
    fn block(&self, with: With, from: usize, to: &mut Times) {
        with.set();
        // So every first edit of a file is one.
        self.git.desk_look(&self.desk, None).unwrap();
        let had = self.lines();
        for i in 0..EDITS {
            let (file, step) = ((from + i / 2) * 3, format!("toolu_{from}_{i}"));
            let files = [name(file)];
            let mut before = ms(|| self.git.desk_before(&self.desk, &files).unwrap());
            before += ms(|| self.git.desk_begin(&self.desk, &self.task, &step, &files).unwrap());
            fs::write(self.top.join(&files[0]), text(file, i + 1)).unwrap();
            let end = ms(|| self.git.desk_end(&self.desk, &self.task, &step, &files).unwrap());
            let shared = ms(|| assert!(!self.git.desk_shared(&self.desk, &self.task, &files).unwrap()));
            to.all.push(before + end + shared);
            let waits = if i % 2 == 0 { &mut to.first } else { &mut to.again };
            waits.push(before);
            to.end.push(end);
            to.shared.push(shared);
        }
        assert_eq!(self.lines() - had, EDITS, "every edit is one line");
    }
}

/// How much memory this program has now, on Linux.
fn memory() -> Option<usize> {
    let pages = fs::read_to_string("/proc/self/statm").ok()?.split_whitespace().nth(1)?.parse::<usize>().ok()?;
    Some(pages * 4096)
}

#[test]
#[ignore = "measures"]
fn measures_the_file_list_old_and_new() {
    let sizes = std::env::var("FILELIST_FILES").unwrap_or("1000,20000,100000".into());
    println!(
        "{:<44} {:>7} {:>5} {:>9} {:>9} {:>9} {:>9} {:>4}",
        "milliseconds", "files", "lines", "middle", "10%", "90%", "worst", "runs"
    );
    for files in sizes.split(',').map(|n| n.trim().parse::<usize>().unwrap()) {
        With::Old.set();
        let w = World::new(files);
        let _awake = w.git.desk_awake(&w.desk);
        for lines in [0, LINES] {
            if lines > 0 {
                w.lengthen();
            }
            let mut times = [Times::default(), Times::default(), Times::default()];
            let order = [With::Old, With::List, With::Both, With::Both, With::List, With::Old];
            for (n, with) in order.into_iter().enumerate() {
                let from = (n + if lines > 0 { order.len() } else { 0 }) * EDITS / 2;
                w.block(with, from, &mut times[with as usize]);
            }
            for with in [With::Old, With::List, With::Both] {
                let (t, word) = (&times[with as usize], with.word());
                w.show(&format!("{word}: whole edit"), lines, &t.all);
                w.show(&format!("{word}: go-ahead, first edit of a file"), lines, &t.first);
                w.show(&format!("{word}: go-ahead, next edit of it"), lines, &t.again);
                w.show(&format!("{word}: end"), lines, &t.end);
                w.show(&format!("{word}: shared"), lines, &t.shared);
            }
            let (mut nothing, mut one) = ([vec![], vec![]], [vec![], vec![]]);
            for (n, with) in [With::Old, With::Both, With::Both, With::Old].into_iter().enumerate() {
                with.set();
                w.git.desk_look(&w.desk, None).unwrap();
                let at = usize::from(with == With::Both);
                for i in 0..LOOKS {
                    nothing[at].push(ms(|| drop(w.git.desk_look(&w.desk, None).unwrap())));
                    let file = files - 1 - i;
                    fs::write(w.top.join(name(file)), text(file, lines + n * LOOKS + i + 1)).unwrap();
                    one[at].push(ms(|| drop(w.git.desk_look(&w.desk, None).unwrap())));
                }
            }
            for (at, word) in ["old", "both"].into_iter().enumerate() {
                w.show(&format!("{word}: look, nothing changed"), lines, &nothing[at]);
                w.show(&format!("{word}: look, one file changed, saves"), lines, &one[at]);
            }
            With::Both.set();
            w.git.desk_look(&w.desk, None).unwrap();
            println!(
                "in memory with {files} files and {} lines, by our count: {} bytes",
                w.lines(),
                w.git.shelf.weight()
            );
            if let Some(before) = memory() {
                let books: Vec<Book> = (0..4).map(|_| Book::open(&w.own()).unwrap()).collect();
                let more = memory().unwrap().saturating_sub(before) / books.len();
                println!("and by the count of Linux: {more} bytes each, of {} at the same time", books.len());
            }
        }
    }
    With::Both.set();
}
#[test]
#[ignore = "measures"]
fn measures_the_file_list() {
    let sizes = std::env::var("FILELIST_FILES").unwrap_or("1000,20000,100000".into());
    println!(
        "{:<44} {:>7} {:>5} {:>9} {:>9} {:>9} {:>9} {:>4}",
        "milliseconds", "files", "lines", "middle", "10%", "90%", "worst", "runs"
    );
    for files in sizes.split(',').map(|n| n.trim().parse::<usize>().unwrap()) {
        let begun = Instant::now();
        let w = World::new(files);
        println!("made {files} files and their list in {:.1} s", begun.elapsed().as_secs_f64());
        for (lines, from) in [(0, 0), (LINES, 30)] {
            if lines > 0 {
                w.lengthen();
            }
            println!("the log has {} lines", w.lines());
            let open = w.open_and_save(lines);
            w.git_alone(lines);
            w.edits(lines, from, open);
            w.looks(lines);
        }
    }
}
