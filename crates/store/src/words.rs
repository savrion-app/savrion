//! Finds back what was said. `words.db` knows which words stand in which message, and not the messages themselves: those are
//! read from the chat files. Throw it away and it's made again.
//!
//! A message gets its number from its time, so the newest ones come first without sorting: that is what keeps it fast
//! with thousands of chats.

use anyhow::{Context, Result, bail};
use protocol::{Body, Event, Id, Time};
use rusqlite::{Connection, OptionalExtension, params};
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

const VERSION: i64 = 1;

/// A message with the words that were looked for.
#[derive(Debug, Clone, PartialEq)]
pub struct Said {
    pub chat: Id,
    pub seq: u64,
    pub at: Time,
    /// The user said it, and not the agent.
    pub mine: bool,
    /// The sentence with the most of those words.
    pub text: String,
}

pub struct Words {
    dir: PathBuf,
    db: Connection,
}

impl Words {
    pub fn open(dir: &Path) -> Result<Words> {
        let db = open(dir).or_else(|_| new(dir))?;
        Ok(Words { dir: dir.into(), db })
    }

    fn file(&self, chat: &Id) -> PathBuf {
        self.dir.join("chats").join(chat).join("events.jsonl")
    }

    /// Reads what was said since the last time. A file that became shorter is another one, and is read again.
    pub fn learn(&mut self, chat: &Id) -> Result<()> {
        match self.read_on(chat) {
            Err(_) => {
                self.db = Connection::open_in_memory()?;
                self.db = new(&self.dir)?;
                self.read_on(chat)
            }
            done => done,
        }
    }

    fn read_on(&mut self, chat: &Id) -> Result<()> {
        let path = self.file(chat);
        let known: Option<(i64, u64)> = self
            .db
            .prepare_cached("SELECT n, len FROM chats WHERE chat = ?")?
            .query_row([chat], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?;
        // Opening a file can take milliseconds on Windows, and this runs for every chat after each start. Its size
        // alone says that nothing is new.
        let size = |m: std::fs::Metadata| m.len();
        if known.is_some_and(|(_, len)| fs::metadata(&path).map(size).ok() == Some(len)) {
            return Ok(());
        }
        let Ok(mut file) = File::open(&path) else { return Ok(()) };
        let size = file.metadata()?.len();
        if known.is_some_and(|(_, len)| len == size) {
            return Ok(());
        }
        if known.is_some_and(|(_, len)| len > size) {
            self.forget(chat)?;
            return self.read_on(chat);
        }
        let tx = self.db.transaction()?;
        let (n, mut pos) = match known {
            Some(k) => k,
            None => {
                tx.execute("INSERT INTO chats(chat, len) VALUES(?, 0)", [chat])?;
                (tx.last_insert_rowid(), 0)
            }
        };
        file.seek(SeekFrom::Start(pos))?;
        let mut from = BufReader::with_capacity(1 << 17, file);
        let mut line = vec![];
        {
            let mut place = tx.prepare_cached("INSERT OR IGNORE INTO said(id, n, pos, end) VALUES(?, ?, ?, ?)")?;
            let mut add = tx.prepare_cached("INSERT INTO words(rowid, text) VALUES(?, ?)")?;
            loop {
                line.clear();
                from.read_until(b'\n', &mut line)?;
                if line.last() != Some(&b'\n') {
                    // Nothing more, or a line that is being written at this moment.
                    break;
                }
                let end = pos + line.len() as u64;
                if let Some((text, at)) = message(&line) {
                    let mut id = number(&at);
                    while place.execute(params![id, n, pos, end])? == 0 {
                        id += 1;
                    }
                    add.execute(params![id, text])?;
                }
                pos = end;
            }
        }
        tx.execute("UPDATE chats SET len = ? WHERE n = ?", params![pos, n])?;
        Ok(tx.commit()?)
    }

    pub fn forget(&mut self, chat: &Id) -> Result<()> {
        let tx = self.db.transaction()?;
        let n = "(SELECT n FROM chats WHERE chat = ?1)";
        tx.execute(&format!("DELETE FROM words WHERE rowid IN (SELECT id FROM said WHERE n = {n})"), [chat])?;
        tx.execute(&format!("DELETE FROM said WHERE n = {n}"), [chat])?;
        tx.execute("DELETE FROM chats WHERE chat = ?1", [chat])?;
        Ok(tx.commit()?)
    }

    /// The newest messages with every word of `text`, also as the beginning of a longer word. At most `limit`, and at most
    /// `each` of one chat.
    pub fn search(&self, text: &str, limit: usize, each: usize, wanted: impl Fn(&Id) -> bool) -> Result<Vec<Said>> {
        let apart = |c: char| c.is_whitespace() || c.is_control() || c == '"';
        let words: Vec<&str> = text.split(apart).filter(|w| has_word(w)).collect();
        // One letter stands in every message.
        if !words.iter().any(|w| w.chars().count() > 1) {
            return Ok(vec![]);
        }
        let query = words.iter().map(|w| format!("\"{w}\"*")).collect::<Vec<_>>().join(" ");
        let looks: Vec<String> = words
            .iter()
            .flat_map(|w| w.split(|c: char| !c.is_alphanumeric()))
            .filter(|w| !w.is_empty())
            .map(fold)
            .collect();
        let mut q = self.db.prepare_cached(
            "SELECT said.id, chats.chat, said.pos, said.end FROM words JOIN said ON said.id = words.rowid
             JOIN chats ON chats.n = said.n WHERE words MATCH ?1 AND words.rowid < ?2 ORDER BY words.rowid DESC LIMIT 200",
        )?;
        let mut found: Vec<Said> = vec![];
        let mut before = i64::MAX;
        while found.len() < limit {
            let rows = q.query_map(params![query, before], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?;
            let rows: Vec<(i64, Id, u64, u64)> = rows.collect::<rusqlite::Result<_>>()?;
            let Some(last) = rows.last() else { break };
            before = last.0;
            let more = rows.len() == 200;
            for (_, chat, pos, end) in rows {
                if found.len() == limit {
                    break;
                }
                if found.iter().filter(|s| s.chat == chat).count() < each
                    && wanted(&chat)
                    && let Ok(said) = self.said(&chat, pos, end, &looks)
                {
                    found.push(said);
                }
            }
            if !more {
                break;
            }
        }
        Ok(found)
    }

    fn said(&self, chat: &Id, pos: u64, end: u64, looks: &[String]) -> Result<Said> {
        let mut file = File::open(self.file(chat))?;
        let mut line = vec![0; usize::try_from(end.checked_sub(pos).context("no line")?)?];
        file.seek(SeekFrom::Start(pos))?;
        file.read_exact(&mut line)?;
        let e: Event = serde_json::from_slice(&line)?;
        let (text, mine) = match &e.body {
            Body::User { text, .. } => (text, true),
            Body::Agent { text, .. } => (text, false),
            _ => bail!("not a message"),
        };
        Ok(Said { chat: chat.clone(), seq: e.seq, at: e.at, mine, text: sentence(text, looks) })
    }
}

fn open(dir: &Path) -> Result<Connection> {
    let db = Connection::open(dir.join("words.db"))?;
    db.pragma_update(None, "journal_mode", "wal")?;
    db.pragma_update(None, "synchronous", "normal")?;
    match db.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))? {
        VERSION => Ok(db),
        0 => tables(db),
        v => bail!("words of version {v}"),
    }
}

fn tables(db: Connection) -> Result<Connection> {
    db.execute_batch(&format!(
        "BEGIN;
         CREATE TABLE chats(n INTEGER PRIMARY KEY, chat TEXT UNIQUE NOT NULL, len INTEGER NOT NULL);
         CREATE TABLE said(id INTEGER PRIMARY KEY, n INTEGER NOT NULL, pos INTEGER NOT NULL, end INTEGER NOT NULL);
         CREATE INDEX said_n ON said(n);
         CREATE VIRTUAL TABLE words USING fts5(text, content='', contentless_delete=1, prefix='2 3',
             tokenize=\"unicode61 remove_diacritics 2\");
         PRAGMA user_version = {VERSION};
         COMMIT;"
    ))?;
    Ok(db)
}

/// Throws it away. If even that fails it lives in memory, and is read again after the next start.
fn new(dir: &Path) -> Result<Connection> {
    for name in ["words.db", "words.db-wal", "words.db-shm"] {
        let _ = fs::remove_file(dir.join(name));
    }
    if !dir.join("words.db").exists()
        && let Ok(db) = open(dir)
    {
        return Ok(db);
    }
    tables(Connection::open_in_memory()?)
}

/// What the user or the agent itself said in this line. Most lines are steps, and are passed by without reading them.
fn message(line: &[u8]) -> Option<(String, Time)> {
    let top = &line[..line.len().min(600)];
    let is = |what: &[u8]| top.windows(what.len()).any(|w| w == what);
    if !is(b"\"message.user\"") && !is(b"\"message.agent\"") {
        return None;
    }
    let e: Event = serde_json::from_slice(line).ok()?;
    match e.body {
        Body::User { text, .. } | Body::Agent { text, .. } if e.helper.is_none() => Some((text, e.at)),
        _ => None,
    }
}

/// Larger for a later time: `2026-12-16T01:19:15.786Z` is 20261216011915786, with room for 64 of the same moment.
fn number(at: &str) -> i64 {
    let digits: String = at.chars().filter(char::is_ascii_digit).take(17).collect();
    format!("{digits:0<17}").parse::<i64>().unwrap_or(0).saturating_mul(64)
}

fn has_word(w: &str) -> bool {
    w.chars().any(char::is_alphanumeric)
}

/// As the words are compared: without case and without marks on letters.
fn fold(text: &str) -> String {
    const MARKED: [(char, &str); 16] = [
        ('a', "àáâãäåāăą"),
        ('c', "çćĉċč"),
        ('d', "ďđ"),
        ('e', "èéêëēĕėęě"),
        ('g', "ĝğġģ"),
        ('i', "ìíîïĩīĭį"),
        ('l', "ĺļľ"),
        ('n', "ñńņň"),
        ('o', "òóôõöōŏő"),
        ('r', "ŕŗř"),
        ('s', "śŝşš"),
        ('t', "ţť"),
        ('u', "ùúûüũūŭůűų"),
        ('w', "ŵ"),
        ('y', "ýÿŷ"),
        ('z', "źżž"),
    ];
    let plain = |c: char| MARKED.iter().find(|(_, m)| m.contains(c)).map_or(c, |(p, _)| *p);
    text.chars().flat_map(char::to_lowercase).map(plain).collect()
}

/// How many of the words begin a word of this text.
fn hits(text: &str, looks: &[String]) -> usize {
    let text = fold(text);
    let has = |l: &String| text.split(|c: char| !c.is_alphanumeric()).any(|w| w.starts_with(l.as_str()));
    looks.iter().filter(|l| has(l)).count()
}

/// The sentence with the most of the words, and around the first of them when it's long.
fn sentence(text: &str, looks: &[String]) -> String {
    const LONG: usize = 180;
    let mut best = (0, "");
    let lines = text.lines().flat_map(|l| l.split_inclusive(". ")).flat_map(|l| l.split_inclusive(['!', '?']));
    for s in lines.map(str::trim).filter(|s| has_word(s)) {
        let n = hits(s, looks);
        if n > best.0 || best.1.is_empty() {
            best = (n, s);
        }
        if best.0 == looks.len() {
            break;
        }
    }
    let words: Vec<&str> = best.1.trim_start_matches(['#', '>', '-', '*', ' ']).split_whitespace().collect();
    let all = words.join(" ");
    if all.chars().count() <= LONG {
        return all;
    }
    let at = words.iter().position(|w| hits(w, looks) > 0).unwrap_or(0);
    let mut from = at;
    let mut room = 50;
    while from > 0 && words[from - 1].chars().count() < room {
        from -= 1;
        room -= words[from].chars().count() + 1;
        if room == 0 {
            break;
        }
    }
    let rest = words[from..].join(" ");
    let cut: String = rest.chars().take(LONG).collect();
    let before = if from > 0 { "… " } else { "" };
    let after = if cut.len() < rest.len() { "…" } else { "" };
    format!("{before}{}{after}", cut.trim_end())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sentence_with_the_words_is_shown() {
        let looks = |w: &str| w.split(' ').map(fold).collect::<Vec<_>>();
        let text = "Hello there. The café opens at nine! Is that fine?\n- The *blue* button of the café";
        assert_eq!(sentence(text, &looks("cafe nine")), "The café opens at nine!");
        assert_eq!(sentence(text, &looks("but blue")), "The *blue* button of the café");
        assert_eq!(sentence(text, &looks("zzz")), "Hello there.");
        let long = format!("{} needle {}", "word ".repeat(100), "more ".repeat(100));
        let s = sentence(&long, &looks("needl"));
        assert!(s.starts_with("… word") && s.contains("needle") && s.ends_with('…') && s.chars().count() < 190, "{s}");
        assert!(sentence(&"é".repeat(500), &looks("x")).chars().count() < 190);
        assert_eq!(sentence("", &looks("x")), "");
    }

    #[test]
    fn later_is_larger() {
        assert!(number("2026-12-16T01:19:15.786Z") > number("2026-12-16T01:19:15.785Z") + 63);
        assert_eq!(number(""), 0);
        assert!(number("9999-12-31T23:59:59.999Z") > 0);
    }
}
