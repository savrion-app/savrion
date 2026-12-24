//! Text in all files where a task works. The names come from Git, as for `@`, so what it ignores is never opened. A few
//! threads read the files, and what they find goes to the window in the order of the names, while the rest is still read.

use crate::engine::{Engine, blocking_light};
use crate::files::{LARGEST, decode, real_path};
use crate::hub::{Window, lock};
use crate::problem;
use crate::tree::copy_of;
use memchr::{memchr, memchr_iter, memchr2, memrchr};
use protocol::{Change, Id, Problem, Reply, SearchEnd, SearchFile, SearchLine};
use std::borrow::Cow;
use std::collections::{BTreeMap, HashSet};
use std::io::Read;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Nobody reads more lines than this, and a letter in a large project would find millions.
const MOST: usize = 5000;
/// How long what was found waits for more, so that a window draws it together.
const TOGETHER: Duration = Duration::from_millis(60);
/// A longer line is cut around the first place, with so much in front of it.
const WIDE: usize = 240;
const BEFORE: usize = 40;

pub struct Want {
    pub text: String,
    pub exact: bool,
    pub word: bool,
}

/// The search that each window has going, with its stop.
#[derive(Default)]
pub struct Searches(Mutex<Vec<(Arc<Window>, Arc<AtomicBool>)>>);

impl Searches {
    pub fn stop(&self, window: &Arc<Window>) {
        lock(&self.0).retain(|(w, stop)| {
            let its = Arc::ptr_eq(w, window);
            if its {
                stop.store(true, Ordering::Relaxed);
            }
            !its
        });
    }

    fn begin(&self, window: &Arc<Window>) -> Arc<AtomicBool> {
        self.stop(window);
        let stop = Arc::new(AtomicBool::new(false));
        lock(&self.0).push((window.clone(), stop.clone()));
        stop
    }

    fn over(&self, stop: &Arc<AtomicBool>) {
        lock(&self.0).retain(|(_, s)| !Arc::ptr_eq(s, stop));
    }
}

pub fn start(
    e: &Arc<Engine>,
    window: &Arc<Window>,
    task: Id,
    id: Id,
    want: Want,
) -> Result<Reply, Problem> {
    let needle = Needle::new(&want)
        .ok_or_else(|| problem("Type the text to look for, on one line.", None))?;
    copy_of(e, &task)?;
    let stop = e.searches.begin(window);
    // It may have gone while we began.
    if !e.hub.has_window(window) {
        e.searches.stop(window);
    }
    let (e, window) = (e.clone(), window.clone());
    tokio::spawn(async move {
        let (engine, w, s, name) = (e.clone(), window.clone(), stop.clone(), id.clone());
        // Only reads: the engine can end before it's done.
        let done = blocking_light(move || {
            let top = copy_of(&engine, &task)?;
            let kept: HashSet<String> = engine.git.kept_out(&task)?.into_iter().collect();
            let mut names = engine.git.names(&task)?.all;
            names.retain(|n| !kept.contains(n));
            names.sort_unstable();
            let send = |files| {
                let id = name.clone();
                w.change(Change::Search {
                    id,
                    files,
                    end: None,
                });
            };
            Ok(look(&top, &names, &needle, &s, &send))
        })
        .await;
        e.searches.over(&stop);
        if !stop.load(Ordering::Relaxed) {
            let end = done.unwrap_or_else(|p| SearchEnd {
                problem: Some(p),
                ..Default::default()
            });
            window.change(Change::Search {
                id,
                files: vec![],
                end: Some(end),
            });
        }
    });
    Ok(Reply::Done)
}

/// What the threads found, and what still waits for a file in front of it.
struct Out<'a> {
    next: usize,
    waits: BTreeMap<usize, Option<SearchFile>>,
    found: Vec<SearchFile>,
    lines: usize,
    more: bool,
    sent: Option<Instant>,
    send: &'a (dyn Fn(Vec<SearchFile>) + Sync),
}

impl Out<'_> {
    fn put(&mut self, at: usize, file: Option<SearchFile>) {
        self.waits.insert(at, file);
        while let Some(file) = self.waits.remove(&self.next) {
            self.next += 1;
            let Some(mut file) = file else { continue };
            let room = MOST - self.lines;
            if file.lines.len() > room {
                file.lines.truncate(room);
                self.more = true;
            }
            self.lines += file.lines.len();
            if !file.lines.is_empty() {
                self.found.push(file);
            }
        }
        // The first one at once: that is what somebody waits for.
        if !self.found.is_empty() && self.sent.is_none_or(|t| t.elapsed() > TOGETHER) {
            self.flush();
        }
    }

    fn flush(&mut self) {
        if !self.found.is_empty() {
            (self.send)(std::mem::take(&mut self.found));
            self.sent = Some(Instant::now());
        }
    }
}

fn look(
    top: &Path,
    names: &[String],
    needle: &Needle,
    stop: &AtomicBool,
    send: &(dyn Fn(Vec<SearchFile>) + Sync),
) -> SearchEnd {
    let Ok(real) = top.canonicalize() else {
        return SearchEnd {
            problem: Some(problem("The folder is gone.", None)),
            ..Default::default()
        };
    };
    let out = Mutex::new(Out {
        next: 0,
        waits: BTreeMap::new(),
        found: vec![],
        lines: 0,
        more: false,
        sent: None,
        send,
    });
    let (next, looked, large) = (AtomicUsize::new(0), AtomicU32::new(0), AtomicU32::new(0));
    let full = AtomicBool::new(false);
    // Half of the processor stays for the agents and for you.
    let threads = std::thread::available_parallelism().map_or(2, |n| n.get().div_ceil(2).min(8));
    let work = || {
        let mut room = Vec::new();
        loop {
            if stop.load(Ordering::Relaxed) || full.load(Ordering::Relaxed) {
                return;
            }
            let at = next.fetch_add(1, Ordering::Relaxed);
            let Some(name) = names.get(at) else { return };
            let found = match read(&real, name, &mut room) {
                Got::Text => {
                    looked.fetch_add(1, Ordering::Relaxed);
                    needle.lines(&text_of(&room))
                }
                Got::Large => {
                    large.fetch_add(1, Ordering::Relaxed);
                    vec![]
                }
                Got::Nothing => vec![],
            };
            let path = name.clone();
            let file = (!found.is_empty()).then_some(SearchFile { path, lines: found });
            let mut out = lock(&out);
            out.put(at, file);
            if out.more || out.lines == MOST {
                full.store(true, Ordering::Relaxed);
            }
        }
    };
    std::thread::scope(|s| {
        for _ in 1..threads.min(names.len()) {
            s.spawn(work);
        }
        work();
    });
    let mut out = lock(&out);
    if !stop.load(Ordering::Relaxed) {
        out.flush();
    }
    SearchEnd {
        looked: looked.into_inner(),
        large: large.into_inner(),
        more: out.more || out.lines == MOST && next.into_inner() < names.len(),
        problem: None,
    }
}

enum Got {
    Text,
    Large,
    /// Gone, not text, or not where its name says.
    Nothing,
}

/// The names never go through a link. A program can put one there in the meantime, so the opened file says where it is.
fn read(real: &Path, name: &str, room: &mut Vec<u8>) -> Got {
    room.clear();
    let whole = real.join(
        if cfg!(windows) {
            Cow::Owned(name.replace('/', "\\"))
        } else {
            Cow::Borrowed(name)
        }
        .as_ref(),
    );
    let Ok((open, is)) = computer::look_plain(&whole) else {
        return Got::Nothing;
    };
    let size = is.len();
    if size == 0 {
        return Got::Nothing;
    }
    let mut start = [0; 1024];
    let Ok(n) = (&open).read(&mut start) else {
        return Got::Nothing;
    };
    // `join` takes `..` out by itself in such a path on Windows, so being the same isn't enough.
    let here = real_path(&open, &whole).is_ok_and(|p| p == whole && p.starts_with(real));
    if !here || !is_text(&start[..n]) {
        return Got::Nothing;
    }
    if size > LARGEST {
        return Got::Large;
    }
    room.extend_from_slice(&start[..n]);
    match (&open).take(LARGEST).read_to_end(room) {
        Ok(_) if is_text(room) => Got::Text,
        _ => Got::Nothing,
    }
}

/// UTF-16 has zeros, other text doesn't.
fn is_text(bytes: &[u8]) -> bool {
    memchr(0, bytes).is_none() || is_wide(bytes)
}

fn is_wide(bytes: &[u8]) -> bool {
    matches!(bytes, [0xff, 0xfe, ..] | [0xfe, 0xff, ..])
        || matches!(bytes, [a, 0, b, 0, ..] | [0, a, 0, b, ..] if *a != 0 && *b != 0)
}

/// Text in UTF-8 is searched as it lies there.
fn text_of(bytes: &[u8]) -> Cow<'_, str> {
    if is_wide(bytes) {
        return Cow::Owned(decode(bytes));
    }
    match std::str::from_utf8(bytes) {
        Ok(s) => Cow::Borrowed(s.strip_prefix('\u{feff}').unwrap_or(s)),
        Err(_) => Cow::Owned(decode(bytes)),
    }
}

/// How often a letter stands in text and code, the most first. Looking for the rarest letter of a word skips the most.
const OFTEN: &[u8] = b" etaoinsrlcdumpfhg_.bvy-=\"'(),/wxk:;";

pub struct Needle {
    /// In small letters when capitals don't count.
    text: String,
    /// The same, for text with other letters than those of ASCII.
    chars: Vec<char>,
    exact: bool,
    word: bool,
    /// It can be looked for byte by byte.
    plain: bool,
    /// The place of the rarest byte, and how it can look.
    rare: usize,
    looks: (u8, u8),
}

fn small(c: char) -> char {
    c.to_lowercase().next().unwrap_or(c)
}

impl Needle {
    pub fn new(want: &Want) -> Option<Self> {
        if want.text.trim().is_empty() || want.text.contains(['\n', '\r', '\0']) {
            return None;
        }
        let text = match want.exact {
            true => want.text.clone(),
            false => want.text.chars().map(small).collect(),
        };
        let rank = |b: &u8| {
            let b = b.to_ascii_lowercase();
            OFTEN.iter().position(|o| *o == b).unwrap_or(OFTEN.len())
        };
        let (rare, b) = text.bytes().enumerate().max_by_key(|(_, b)| rank(b))?;
        let other = if want.exact {
            b
        } else {
            b.to_ascii_uppercase()
        };
        Some(Self {
            chars: text.chars().collect(),
            exact: want.exact,
            word: want.word,
            // As it was typed: the small letter of `İ` is a plain `i` here.
            plain: want.exact || want.text.is_ascii(),
            rare,
            looks: (b, other),
            text,
        })
    }

    /// The next place at or after `from`.
    fn next(&self, text: &str, from: usize) -> Option<(usize, usize)> {
        let mut from = from;
        loop {
            let (a, b) = if self.plain {
                self.bytes(text.as_bytes(), from)?
            } else {
                self.letters(text, from)?
            };
            let part = |c: char| c.is_alphanumeric() || c == '_';
            let whole = !text[..a].chars().next_back().is_some_and(part)
                && !text[b..].chars().next().is_some_and(part);
            if !self.word || whole {
                return Some((a, b));
            }
            from = a + text[a..].chars().next().map_or(1, char::len_utf8);
        }
    }

    fn bytes(&self, hay: &[u8], from: usize) -> Option<(usize, usize)> {
        let (want, mut at) = (self.text.as_bytes(), from + self.rare);
        while at < hay.len() {
            at += memchr2(self.looks.0, self.looks.1, &hay[at..])?;
            let a = at - self.rare;
            let here = hay.get(a..a + want.len())?;
            if here == want || !self.exact && here.eq_ignore_ascii_case(want) {
                return Some((a, a + want.len()));
            }
            at += 1;
        }
        None
    }

    fn letters(&self, text: &str, from: usize) -> Option<(usize, usize)> {
        let first = *self.chars.first()?;
        text[from..].char_indices().find_map(|(i, c)| {
            if small(c) != first {
                return None;
            }
            let (mut end, mut rest) = (from + i, text[from + i..].chars());
            for want in &self.chars {
                let c = rest.next().filter(|c| small(*c) == *want)?;
                end += c.len_utf8();
            }
            Some((from + i, end))
        })
    }

    fn lines(&self, text: &str) -> Vec<SearchLine> {
        let (bytes, mut all) = (text.as_bytes(), vec![]);
        let (mut line, mut counted, mut from) = (1u32, 0, 0);
        while let Some((a, b)) = self.next(text, from) {
            let start = memrchr(b'\n', &bytes[..a]).map_or(0, |i| i + 1);
            let end = memchr(b'\n', &bytes[b..]).map_or(text.len(), |i| b + i);
            line += memchr_iter(b'\n', &bytes[counted..start]).count() as u32;
            counted = start;
            let whole = text[start..end].trim_end();
            let mut places = vec![(a - start, b - start)];
            // Such as one long line of a small file: the rest of it isn't shown anyway.
            while let Some((a, b)) = self.next(text, start + places[places.len() - 1].1) {
                if b > end || places.len() == 50 {
                    break;
                }
                places.push((a - start, b - start));
            }
            all.push(shown(line, whole, &places));
            // One more than can be shown says that there is more.
            if all.len() > MOST || end == text.len() {
                break;
            }
            from = end + 1;
        }
        all
    }
}

/// The part of a line that is worth showing, and where the places are in it.
fn shown(line: u32, whole: &str, places: &[(usize, usize)]) -> SearchLine {
    let first = places[0].0;
    let mut from = whole.len() - whole.trim_start().len();
    from = from.min(first);
    let step = |at: usize, by: usize| whole[at..].char_indices().nth(by).map(|(i, _)| at + i);
    if step(from, WIDE).is_some() {
        let back = whole[from..first].char_indices().rev().nth(BEFORE - 1);
        from = back.map_or(from, |(i, _)| from + i);
    }
    let to = step(from, WIDE).unwrap_or(whole.len());
    let units = |a: usize, b: usize| whole[a..b].encode_utf16().count() as u32;
    // Spaces at the end aren't shown, also when somebody looks for them.
    let at = places
        .iter()
        .map(|(a, b)| (*a.min(&to), *b.min(&to)))
        .filter(|(a, b)| a < b)
        .map(|(a, b)| (units(from, a), units(from, b)))
        .collect();
    SearchLine {
        line,
        text: whole[from..to].into(),
        at,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn needle(text: &str, exact: bool, word: bool) -> Needle {
        let text = text.into();
        Needle::new(&Want { text, exact, word }).unwrap()
    }

    /// The lines, with the places marked in them.
    fn marked(n: &Needle, text: &str) -> Vec<String> {
        let one = |l: SearchLine| {
            let wide: Vec<u16> = l.text.encode_utf16().collect();
            let (mut out, mut done) = (format!("{}:", l.line), 0);
            for (a, b) in l.at {
                out += &String::from_utf16_lossy(&wide[done..a as usize]);
                out += &format!(
                    "[{}]",
                    String::from_utf16_lossy(&wide[a as usize..b as usize])
                );
                done = b as usize;
            }
            out + &String::from_utf16_lossy(&wide[done..])
        };
        n.lines(text).into_iter().map(one).collect()
    }

    #[test]
    fn text_is_found_on_its_line() {
        let text = "Cart cart\r\n  the cart\n\nscart cart_x (CART)\nno";
        assert_eq!(
            marked(&needle("cart", false, false), text),
            [
                "1:[Cart] [cart]",
                "2:the [cart]",
                "4:s[cart] [cart]_x ([CART])"
            ]
        );
        assert_eq!(
            marked(&needle("cart", true, true), text),
            ["1:Cart [cart]", "2:the [cart]"]
        );
        assert_eq!(marked(&needle("nothing", false, false), text), [""; 0]);
        assert_eq!(
            marked(&needle("aa", false, false), "aaaaa"),
            ["1:[aa][aa]a"]
        );
        // Other letters, signs of two places in JavaScript, and a capital that is longer.
        assert_eq!(
            marked(&needle("é", false, false), "😀 CAFÉ café"),
            ["1:😀 CAF[É] caf[é]"]
        );
        assert_eq!(marked(&needle("İx", false, true), "aİx İx"), ["1:aİx [İx]"]);
        assert_eq!(
            marked(&needle("Straße", true, false), "Straße"),
            ["1:[Straße]"]
        );
        assert_eq!(marked(&needle("  a", false, false), "    a"), ["1:[  a]"]);
        for no in ["", "  ", "a\nb", "a\0"] {
            let text = no.into();
            assert!(
                Needle::new(&Want {
                    text,
                    exact: false,
                    word: false
                })
                .is_none()
            );
        }
    }

    #[test]
    fn a_long_line_is_cut_around_the_place() {
        let long = format!("{}needle{}", "é".repeat(5000), "x".repeat(5000));
        let l = &needle("needle", false, false).lines(&long)[0];
        assert_eq!(
            (l.text.chars().count(), l.at.as_slice()),
            (WIDE, &[(40, 46)][..])
        );
        let many = "ab".repeat(10_000);
        assert_eq!(needle("ab", false, false).lines(&many)[0].at.len(), 50);
    }

    fn files(top: &Path, names: &[&str], text: &str) -> (Vec<String>, SearchEnd) {
        let names: Vec<String> = names.iter().map(|n| n.to_string()).collect();
        let got = Mutex::new(vec![]);
        let send = |f: Vec<SearchFile>| lock(&got).extend(f.into_iter().map(|f| f.path));
        let n = needle(text, false, false);
        let end = look(top, &names, &n, &AtomicBool::new(false), &send);
        (got.into_inner().unwrap(), end)
    }

    #[test]
    fn only_text_and_never_through_a_link() {
        let tmp = tempfile::tempdir().unwrap();
        let (top, away) = (tmp.path().join("top"), tmp.path().join("away"));
        for d in [&top, &away] {
            fs::create_dir(d).unwrap();
            fs::write(d.join("a.txt"), "secret").unwrap();
        }
        let wide: Vec<u8> = "\u{feff}secret"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        fs::write(top.join("wide.txt"), wide).unwrap();
        fs::write(top.join("old.txt"), b"caf\xe9 secret").unwrap();
        fs::write(top.join("picture.png"), b"\x89PNG\0secret").unwrap();
        fs::write(
            top.join("late.bin"),
            [vec![b'x'; 5000], b"secret\0".to_vec()].concat(),
        )
        .unwrap();
        fs::write(top.join("huge.txt"), "secret ".repeat(2_000_000)).unwrap();
        computer::link_folder(&top.join("out"), &away).unwrap();
        let names = [
            "a.txt",
            "gone.txt",
            "huge.txt",
            "late.bin",
            "old.txt",
            "out/a.txt",
            "picture.png",
            "wide.txt",
            "../away/a.txt",
            "out/../../away/a.txt",
        ];
        let (found, end) = files(&top, &names, "SECRET");
        assert_eq!(found, ["a.txt", "old.txt", "wide.txt"]);
        assert_eq!((end.looked, end.large, end.more), (3, 1, false));
    }

    #[test]
    fn it_ends_when_there_is_enough_and_when_it_is_stopped() {
        let tmp = tempfile::tempdir().unwrap();
        let names: Vec<String> = (0..60).map(|i| format!("{i:02}.txt")).collect();
        for n in &names {
            fs::write(tmp.path().join(n), "x\n".repeat(200)).unwrap();
        }
        let got = Mutex::new((0, vec![]));
        let send = |f: Vec<SearchFile>| {
            let mut g = lock(&got);
            g.0 += f.iter().map(|f| f.lines.len()).sum::<usize>();
            g.1.extend(f.into_iter().map(|f| f.path));
        };
        let n = needle("x", false, false);
        let end = look(tmp.path(), &names, &n, &AtomicBool::new(false), &send);
        let (lines, paths) = got.into_inner().unwrap();
        assert!(
            end.more && lines == MOST && paths == names[..25],
            "{lines} {paths:?}"
        );

        let send = |_: Vec<SearchFile>| panic!("it was stopped");
        look(tmp.path(), &names, &n, &AtomicBool::new(true), &send);
    }

    /// How fast it is on a real folder: `SAVRION_SEARCH=<folder> cargo test -p engine --release how_fast -- --ignored`.
    #[test]
    #[ignore = "only to measure"]
    fn how_fast() {
        let top = std::path::PathBuf::from(std::env::var("SAVRION_SEARCH").unwrap());
        let (mut names, mut to_read) = (vec![], vec![String::new()]);
        while let Some(d) = to_read.pop() {
            for e in fs::read_dir(top.join(&d)).into_iter().flatten().flatten() {
                let n = format!("{d}{}", e.file_name().to_string_lossy());
                match e.file_type() {
                    Ok(t) if t.is_dir() && !n.ends_with(".git") => to_read.push(n + "/"),
                    Ok(t) if t.is_file() => names.push(n),
                    _ => {}
                }
            }
        }
        names.sort_unstable();
        for text in ["zqxjkv nothing", "error"] {
            let (began, first) = (Instant::now(), Mutex::new(None));
            let send = |_: Vec<SearchFile>| {
                lock(&first).get_or_insert(began.elapsed());
            };
            let n = needle(text, false, false);
            let end = look(&top, &names, &n, &AtomicBool::new(false), &send);
            println!(
                "{text}: {} files, {end:?}, first {:?}, all {:?}",
                names.len(),
                lock(&first),
                began.elapsed()
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_pipe_is_passed_by() {
        let tmp = tempfile::tempdir().unwrap();
        let top = tmp.path().canonicalize().unwrap();
        crate::fifo::make(&top.join("pipe"));
        let got = crate::fifo::in_time(move || read(&top, "pipe", &mut vec![]));
        assert!(matches!(got, Got::Nothing));
    }
}
