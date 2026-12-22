//! What both readers need: lines of a file, times, and words that a program put in a message.

use crate::{Chat, Keep, Later, Line, PICTURE};
use protocol::{Body, Lines, Problem, Step, StepKind};
use serde_json::Value;
use std::fs::File;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::Path;

pub fn str<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key].as_str().unwrap_or_default()
}

/// Calls `each` with the place and the bytes of every line, until it says no.
pub fn lines(file: &Path, mut each: impl FnMut(u64, &[u8]) -> bool) -> std::io::Result<()> {
    let mut from = BufReader::with_capacity(1 << 17, File::open(file)?);
    let (mut line, mut pos) = (vec![], 0);
    while from.read_until(b'\n', &mut line)? > 0 {
        if !each(pos, &line) {
            break;
        }
        pos += line.len() as u64;
        line.clear();
    }
    Ok(())
}

/// JSON also when it has letters that aren't UTF-8. None: nobody can read this line.
pub fn json(line: &[u8]) -> Option<Value> {
    serde_json::from_slice(line).or_else(|_| serde_json::from_str(&String::from_utf8_lossy(line))).ok()
}

pub fn blank(line: &[u8]) -> bool {
    line.iter().all(u8::is_ascii_whitespace)
}

/// The whole lines in the last part of a file, the newest first.
pub fn tail(file: &Path, size: u64) -> Vec<Value> {
    const PART: u64 = 64 * 1024;
    let from = size.saturating_sub(PART);
    let read = || -> std::io::Result<Vec<u8>> {
        let mut f = File::open(file)?;
        f.seek(SeekFrom::Start(from))?;
        let mut bytes = vec![];
        f.take(PART).read_to_end(&mut bytes)?;
        Ok(bytes)
    };
    let bytes = read().unwrap_or_default();
    let cut = usize::from(from > 0);
    let mut all: Vec<Value> = bytes.split(|b| *b == b'\n').skip(cut).filter_map(json).collect();
    all.reverse();
    all
}

/// Whether these letters are anywhere in the file.
pub fn has(file: &Path, what: &str) -> bool {
    let mut found = false;
    let _ = lines(file, |_, line| {
        found = has_word(line, what);
        !found
    });
    found
}

pub fn has_word(line: &[u8], what: &str) -> bool {
    line.windows(what.len()).any(|w| w == what.as_bytes())
}

/// Only what can be the name of a chat, and never a path or an option of a command.
pub fn is_session(s: &str) -> bool {
    (8..=64).contains(&s.len())
        && s.starts_with(|c: char| c.is_ascii_alphanumeric())
        && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

/// `2026-12-16T01:19:15.786Z` in milliseconds since 1970.
pub fn millis(time: &str) -> Option<u64> {
    let n = |a: usize, b: usize| time.get(a..b)?.parse::<u64>().ok();
    let (year, month, day) = (n(0, 4)?, n(5, 7)?, n(8, 10)?);
    if !(1970..=9999).contains(&year) || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let year = year - u64::from(month <= 2);
    let yoe = year % 400;
    let doy = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let days = (year / 400 * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy).checked_sub(719_468)?;
    let seconds = days * 86_400 + n(11, 13)? * 3600 + n(14, 16)? * 60 + n(17, 19)?;
    Some(seconds * 1000 + n(20, 23).unwrap_or(0))
}

/// The first words of a message, for a title.
pub fn title(text: &str) -> String {
    let line = text.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or_default();
    let line = line.trim_start_matches(['#', '*', '>', '-', ' ']);
    let line = line.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() <= 80 {
        return line;
    }
    let cut: String = line.chars().take(80).collect();
    let end = cut.rfind(' ').filter(|i| *i > 40).unwrap_or(cut.len());
    format!("{}…", cut[..end].trim_end())
}

/// Takes `<name>…</name>` out, also when it never ends.
pub fn without(text: &str, name: &str) -> String {
    let (open, close) = (format!("<{name}>"), format!("</{name}>"));
    let (mut out, mut rest) = (String::new(), text);
    while let Some(i) = rest.find(&open) {
        out += &rest[..i];
        rest = rest[i..].find(&close).map_or("", |e| &rest[i + e + close.len()..]);
    }
    out + rest
}

/// What is between `<name>` and `</name>`.
pub fn inside<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    let from = text.find(&format!("<{name}>"))? + name.len() + 2;
    let len = text[from..].find(&format!("</{name}>"))?;
    Some(&text[from..from + len])
}

/// A path from the top of the folder, when it's in there.
pub fn short(cwd: &str, path: &str) -> String {
    let same = |s: &str| s.replace('\\', "/");
    let (top, whole) = (same(cwd), same(path));
    let top = top.trim_end_matches('/');
    let inside = !top.is_empty()
        && whole.len() > top.len() + 1
        && whole.get(..top.len()).is_some_and(|s| s.eq_ignore_ascii_case(top))
        && whole.as_bytes()[top.len()] == b'/';
    if inside { whole[top.len() + 1..].into() } else { path.into() }
}

/// A diff as Git writes it.
pub fn unified(file: &str, before: &str, after: &str) -> String {
    let plain = |t: &str| t.replace("\r\n", "\n");
    let from = if before.is_empty() { "/dev/null".into() } else { format!("a/{file}") };
    similar::TextDiff::from_lines(&plain(before), &plain(after))
        .unified_diff()
        .header(&from, &format!("b/{file}"))
        .to_string()
}

pub fn step(id: &str, kind: StepKind, title: impl Into<String>) -> Step {
    Step { id: id.into(), kind, title: title.into(), why: None, file: None, diff: None, more: vec![] }
}

pub fn edit(id: &str, file: String, diff: String) -> Step {
    Step { file: Some(file.clone()), diff: Some(diff).filter(|d| !d.is_empty()), ..step(id, StepKind::Edit, file) }
}

/// Puts what happened in the order and the turns that Savrion knows.
pub struct Teller<'a> {
    pub chat: Chat,
    keep: Keep<'a>,
    turn: u32,
    /// When the turn that goes on began.
    began: Option<u64>,
    /// The last moment that was told, so that time never goes back.
    at: u64,
    ids: u32,
    /// Goes in front of every number, so that a piece of a chat fits behind lines that are there already.
    pub name: String,
    /// Where the part begins that was asked for. What comes before it only tells how that goes on.
    pub from: Option<usize>,
    /// Where the line of the file that is read now begins and ends.
    pub line: (u64, u64),
    /// Up to here every turn is over, as far as the file says: how many lines were told, and the place in the file.
    sure: (usize, u64),
}

impl<'a> Teller<'a> {
    pub fn new(keep: Keep<'a>) -> Teller<'a> {
        Teller {
            chat: Chat::default(),
            keep,
            turn: 0,
            began: None,
            at: 0,
            ids: 0,
            name: "old".into(),
            from: Some(0),
            line: (0, 0),
            sure: (0, 0),
        }
    }

    pub fn time(&mut self, time: &str) {
        self.at = self.at.max(millis(time).unwrap_or(0));
    }

    pub fn now(&self) -> u64 {
        self.at
    }

    /// Ours, so two programs that count from 1 never mix.
    pub fn id(&mut self) -> String {
        self.ids += 1;
        format!("{}{}", self.name, self.ids)
    }

    pub fn add(&mut self, body: Body) {
        self.chat.lines.push(Line { at: self.at, turn: self.turn.max(1), body });
    }

    pub fn user(&mut self, text: String, files: Vec<String>) {
        if text.trim().is_empty() && files.is_empty() {
            return;
        }
        let id = self.id();
        self.end(None);
        self.sure = (self.chat.lines.len(), self.line.0);
        self.turn += 1;
        self.add(Body::User { id, text: text.trim().into(), files });
        self.begin();
    }

    fn begin(&mut self) {
        self.began = Some(self.at);
        self.add(Body::TurnStarted {});
    }

    pub fn agent(&mut self, text: &str) {
        if !text.trim().is_empty() {
            let id = self.id();
            self.working();
            self.add(Body::Agent { id, text: text.trim().into() });
        }
    }

    pub fn thinking(&mut self, text: &str) {
        if !text.trim().is_empty() {
            let id = self.id();
            self.working();
            self.add(Body::Thinking { id, text: text.trim().into(), ms: 0 });
        }
    }

    pub fn working(&mut self) {
        if self.began.is_none() {
            self.turn += 1;
            self.begin();
        }
    }

    /// The moment before the next message is the end of a turn that never told it. `ms`: how long it says it took.
    pub fn end(&mut self, ms: Option<u64>) {
        if let Some(began) = self.began.take() {
            let last = self.chat.lines.last().map_or(began, |l| l.at);
            let ms = ms.unwrap_or(last.saturating_sub(began));
            let at = if ms > 0 { last.max(began.saturating_add(ms)).min(self.at.max(last)) } else { last };
            let body = Body::TurnDone { ms, lines: Lines::default() };
            self.chat.lines.push(Line { at, turn: self.turn.max(1), body });
        }
    }

    pub fn failed(&mut self, problem: Problem) {
        self.working();
        self.began = None;
        self.add(Body::TurnFailed { problem });
        self.sure = (self.chat.lines.len(), self.line.1);
    }

    pub fn stopped(&mut self) {
        if let Some(began) = self.began.take() {
            self.add(Body::TurnStopped { ms: self.at.saturating_sub(began), text: None });
            self.sure = (self.chat.lines.len(), self.line.1);
        }
    }

    /// Saves a picture from a `data:` address.
    pub fn data_url(&mut self, url: &str) -> Option<String> {
        let (kind, data) = url.strip_prefix("data:")?.split_once(";base64,")?;
        self.picture(kind, data)
    }

    /// The part that was asked for begins here.
    pub fn begins(&mut self) {
        if self.from.is_none() {
            self.end(None);
            self.from = Some(self.chat.lines.len());
            self.sure = (self.chat.lines.len(), self.line.0);
        }
    }

    /// Everything from the line `at` on was taken back. True: also from before the part that was asked for.
    pub fn goes_back(&mut self, at: usize) -> bool {
        self.sure = (at, self.line.1);
        let before = self.from.is_some_and(|f| f > at);
        if before {
            self.from = Some(at);
        }
        before
    }

    /// The program itself said that this turn is over.
    pub fn over(&mut self, ms: Option<u64>) {
        self.end(ms);
        self.sure = (self.chat.lines.len(), self.line.1);
    }

    /// Only the part that was asked for. `end`: where the last whole line of the file ends.
    pub fn later(mut self, whole: bool, end: u64, back: bool) -> Later {
        let Some(from) = self.from else {
            // Nothing was written since.
            return Later { chat: Chat { lines: vec![], ..self.chat }, upto: end, back };
        };
        self.end(None);
        let mut lines = self.chat.lines.split_off(from);
        let mut upto = end;
        if !whole {
            lines.truncate(self.sure.0.saturating_sub(from));
            upto = self.sure.1;
        }
        Later { chat: Chat { lines, ..self.chat }, upto, back }
    }

    pub fn picture(&mut self, kind: &str, data: &str) -> Option<String> {
        // Saved already, when that part was read.
        if self.from.is_none() {
            return None;
        }
        let end = match kind {
            "image/png" => "png",
            "image/jpeg" | "image/jpg" => "jpg",
            "image/gif" => "gif",
            "image/webp" => "webp",
            _ => "",
        };
        let saved = (!end.is_empty() && data.len() / 4 * 3 <= PICTURE)
            .then(|| (self.keep)(&format!("picture.{end}"), data))
            .flatten();
        self.chat.pictures += u32::from(saved.is_none());
        saved
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_helpers() {
        assert_eq!(millis("2026-12-14T13:19:08.120Z"), Some(1_797_254_348_120));
        assert_eq!(millis("1970-01-01T00:00:00Z"), Some(0));
        for wrong in ["", "soon", "2026-13-01T00:00:00Z", "0001-01-01T00:00:00Z", "ééééééééééééééé"] {
            assert_eq!(millis(wrong), None, "{wrong}");
        }
        assert_eq!(without("a<x>b</x>c<x>d", "x"), "ac");
        assert_eq!(short(r"C:\My App", r"c:\my app\src\a.ts"), "src/a.ts");
        assert_eq!(short(r"C:\My App", r"C:\My Apple\a.ts"), r"C:\My Apple\a.ts");
        assert_eq!(short("/home/x", "/home/x/a/b"), "a/b");
        assert_eq!(title("\n## Fix   the thing\nmore"), "Fix the thing");
        assert!(title(&"é".repeat(300)).chars().count() <= 81);
        assert!(is_session("01a27c6e-a48f-7222-bc76-0ddbedcdf818"));
        for wrong in ["--resume-me", "../../../etc/passwd", "", "short", "a b c d e f g h"] {
            assert!(!is_session(wrong), "{wrong}");
        }
    }
}
