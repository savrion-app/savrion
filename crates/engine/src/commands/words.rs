//! Cuts a command in words, the way its shell does. Whatever can mean something else than it seems is an error, so the rest
//! of the reader only sees words that are exactly what the program gets.

use super::{Shell, Why};

pub const UNREAD: Why = "Savrion can’t fully read this command.";
pub const FILLED: Why = "Part of it is only filled in while it runs.";
pub const LOOKS: Why = "It has letters that can look like others.";
const BACKGROUND: Why = "Part of it goes on in the background.";

#[derive(Debug, Default, Clone)]
pub struct Word {
    pub text: String,
    pub quoted: bool,
    /// `*`, `?` or `[` that the shell fills in.
    pub glob: bool,
    /// In PowerShell: comes after a comma, so it belongs to the word before it.
    pub listed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Join {
    Then,
    Pipe,
}

#[derive(Debug)]
pub struct Piece {
    pub words: Vec<Word>,
    /// The files that its output goes to.
    pub into: Vec<Word>,
    /// What comes after it.
    pub join: Join,
}

/// PowerShell takes each of these for a quote.
const QUOTES: &str = "\u{2018}\u{2019}\u{201a}\u{201b}\u{201c}\u{201d}\u{201e}";

/// The bool: it's one line of plain signs, without wildcards and files that output goes to.
pub fn pieces(command: &str, shell: Shell) -> Result<(Vec<Piece>, bool), Why> {
    let mut l = Lexer {
        c: command.chars().collect(),
        i: 0,
        ps: shell == Shell::PowerShell,
        plain: true,
        all: vec![],
        words: vec![],
        into: vec![],
        cur: None,
        target: false,
        listed: false,
        below: vec![],
    };
    while l.i < l.c.len() {
        l.step()?;
    }
    if !l.below.is_empty() {
        return Err(UNREAD);
    }
    l.cut(Join::Then)?;
    match l.all.last() {
        Some(p) if p.join != Join::Pipe => Ok((l.all, l.plain)),
        _ => Err(UNREAD),
    }
}

/// A text that follows below the line, as in `cat <<'EOF'`.
struct Below {
    end: String,
    /// Nothing in it is filled in.
    literal: bool,
    tabs: bool,
}

struct Lexer {
    c: Vec<char>,
    i: usize,
    ps: bool,
    plain: bool,
    all: Vec<Piece>,
    words: Vec<Word>,
    into: Vec<Word>,
    cur: Option<Word>,
    /// The next word is a file that output goes to.
    target: bool,
    listed: bool,
    below: Vec<Below>,
}

impl Lexer {
    fn at(&self, n: usize) -> char {
        self.c.get(self.i + n).copied().unwrap_or('\0')
    }

    /// A word ends here.
    fn flush(&mut self) {
        if let Some(mut w) = self.cur.take() {
            w.listed = std::mem::take(&mut self.listed);
            if std::mem::take(&mut self.target) {
                self.into.push(w);
            } else {
                self.words.push(w);
            }
        }
    }

    /// A program with its words ends here. False: there was none.
    fn cut(&mut self, join: Join) -> Result<bool, Why> {
        self.flush();
        if self.target || self.words.is_empty() && !self.into.is_empty() {
            return Err(UNREAD);
        }
        if self.words.is_empty() {
            return Ok(false);
        }
        self.all.push(Piece {
            words: std::mem::take(&mut self.words),
            into: std::mem::take(&mut self.into),
            join,
        });
        Ok(true)
    }

    fn must_cut(&mut self, join: Join, signs: usize) -> Result<(), Why> {
        self.i += signs;
        if self.cut(join)? { Ok(()) } else { Err(UNREAD) }
    }

    fn push(&mut self, ch: char) -> Result<(), Why> {
        let w = self.cur.get_or_insert_default();
        if w.quoted {
            return Err(UNREAD);
        }
        w.text.push(ch);
        self.i += 1;
        Ok(())
    }

    fn step(&mut self) -> Result<(), Why> {
        let (ch, next) = (self.at(0), self.at(1));
        let word = self.cur.is_some();
        match ch {
            ' ' | '\t' => {
                self.flush();
                self.i += 1;
            }
            '\r' if next == '\n' || next == '\0' => self.i += 1,
            '\n' => {
                // A line can go on after `|` and `&&`, so an empty one is fine.
                self.cut(Join::Then)?;
                self.i += 1;
                self.plain &= self.i >= self.c.len();
                for b in std::mem::take(&mut self.below) {
                    self.skip(&b)?;
                }
            }
            '#' if !word => {
                self.plain = false;
                while self.i < self.c.len() && self.at(0) != '\n' {
                    self.i += 1;
                }
            }
            '@' if !word && self.ps && matches!(next, '\'' | '"') => self.here_string(next)?,
            '\'' | '"' => self.quoted(ch)?,
            ',' if self.ps => {
                self.flush();
                (self.listed, self.plain) = (true, false);
                self.i += 1;
            }
            ',' if word && next.is_ascii_alphanumeric() => {
                self.plain = false;
                self.push(ch)?;
            }
            ';' => self.must_cut(Join::Then, 1)?,
            '|' if next == '&' => return Err(UNREAD),
            '|' if next == '|' => self.must_cut(Join::Then, 2)?,
            '|' => self.must_cut(Join::Pipe, 1)?,
            '&' if next == '&' => self.must_cut(Join::Then, 2)?,
            '&' if next == '>' && !self.ps => {
                self.flush();
                self.i += 1;
            }
            '&' => return Err(BACKGROUND),
            '>' => self.redirect()?,
            '<' if !self.ps && next == '<' && self.at(2) != '<' => self.heredoc()?,
            '$' if self.target && self.ps && !word => {
                // Output that goes nowhere.
                let name: String = self.c[self.i..].iter().take(5).collect();
                if name.to_lowercase() != "$null" || !" \t\r\n|;\0".contains(self.at(5)) {
                    return Err(FILLED);
                }
                self.i += 5;
                self.target = false;
            }
            '$' | '`' => return Err(FILLED),
            '\\' if self.ps => self.push(ch)?,
            '*' | '?' | '[' | ']' => {
                self.plain = false;
                self.push(ch)?;
                if let Some(w) = &mut self.cur {
                    w.glob = true;
                }
            }
            // `--%` is something of PowerShell.
            '%' if self.cur.as_ref().is_some_and(|w| w.text != "--") => {
                self.plain = false;
                self.push(ch)?;
            }
            '@' if word => self.push(ch)?,
            _ if ch.is_ascii_alphanumeric() || "_-./:=+~".contains(ch) => self.push(ch)?,
            _ if ch.is_ascii() => return Err(UNREAD),
            _ => return Err(LOOKS),
        }
        Ok(())
    }

    fn quoted(&mut self, quote: char) -> Result<(), Why> {
        // Only a whole word, or the value of `--name=`. Shells differ about the rest.
        if self
            .cur
            .as_ref()
            .is_some_and(|w| w.quoted || !w.text.ends_with('='))
        {
            return Err(UNREAD);
        }
        let mut text = String::new();
        self.i += 1;
        loop {
            let q = *self.c.get(self.i).ok_or(UNREAD)?;
            self.i += 1;
            if q == quote {
                // PowerShell writes a quote in a text as two.
                if !self.ps || self.at(0) != quote {
                    break;
                }
                self.plain = false;
                self.i += 1;
                text.push(quote);
                continue;
            }
            // Signs that nobody sees, or that turn the direction of a text around.
            let hidden = matches!(q, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}');
            if QUOTES.contains(q) || hidden {
                return Err(LOOKS);
            }
            if quote == '"' && (q == '$' || q == '`') {
                return Err(FILLED);
            }
            // `\"` ends the text in one shell and not in the other.
            if quote == '"' && q == '\\' && matches!(self.at(0), '"' | '\\' | '\n') {
                return Err(UNREAD);
            }
            if q.is_control() && !"\n\r\t".contains(q) {
                return Err(UNREAD);
            }
            self.plain &= (' '..='~').contains(&q);
            text.push(q);
        }
        if !" \t\r\n|;,&>\0".contains(self.at(0)) {
            return Err(UNREAD);
        }
        let w = self.cur.get_or_insert_default();
        w.text.push_str(&text);
        w.quoted = true;
        Ok(())
    }

    /// PowerShell's text over several lines. It ends at the first line that begins with the quote.
    fn here_string(&mut self, quote: char) -> Result<(), Why> {
        self.plain = false;
        self.i += 2;
        while matches!(self.at(0), ' ' | '\t' | '\r') {
            self.i += 1;
        }
        if self.at(0) != '\n' {
            return Err(UNREAD);
        }
        let from = self.i + 1;
        let end = loop {
            let begins = self.at(1);
            if self.at(0) == '\n'
                && self.at(2) == '@'
                && (matches!(begins, '\'' | '"') || QUOTES.contains(begins))
            {
                // The other quote doesn't end it. One of the curly ones could.
                if begins == quote {
                    break self.i;
                }
                if QUOTES.contains(begins) {
                    return Err(LOOKS);
                }
            }
            self.i += 1;
            if self.i >= self.c.len() {
                return Err(UNREAD);
            }
        };
        let text: String = self.c.get(from..end).unwrap_or(&[]).iter().collect();
        if quote == '"' && text.contains(['$', '`']) {
            return Err(FILLED);
        }
        self.i = end + 3;
        if !" \t\r\n|;,\0".contains(self.at(0)) {
            return Err(UNREAD);
        }
        self.cur = Some(Word {
            text,
            quoted: true,
            ..Word::default()
        });
        Ok(())
    }

    fn redirect(&mut self) -> Result<(), Why> {
        // `2>` and `1>`
        if self
            .cur
            .as_ref()
            .is_some_and(|w| !w.quoted && ["1", "2"].contains(&w.text.as_str()))
        {
            self.cur = None;
        }
        self.flush();
        if self.target {
            return Err(UNREAD);
        }
        self.i += 1;
        // `2>&1`
        if self.at(0) == '&'
            && matches!(self.at(1), '1' | '2')
            && " \t\r\n|;&\0".contains(self.at(2))
        {
            self.i += 2;
            return Ok(());
        }
        if self.at(0) == '>' {
            self.i += 1;
        }
        if matches!(self.at(0), '&' | '|' | '>' | '(') {
            return Err(UNREAD);
        }
        (self.target, self.plain) = (true, false);
        Ok(())
    }

    fn heredoc(&mut self) -> Result<(), Why> {
        self.flush();
        self.plain = false;
        self.i += 2;
        let tabs = self.at(0) == '-';
        self.i += usize::from(tabs);
        while self.at(0) == ' ' {
            self.i += 1;
        }
        let quote = Some(self.at(0)).filter(|q| matches!(q, '\'' | '"'));
        self.i += usize::from(quote.is_some());
        let from = self.i;
        while self.at(0).is_ascii_alphanumeric() || self.at(0) == '_' {
            self.i += 1;
        }
        let end: String = self.c[from..self.i].iter().collect();
        if end.is_empty() || quote.is_some_and(|q| self.at(0) != q) {
            return Err(UNREAD);
        }
        self.i += usize::from(quote.is_some());
        if !" \t\r\n|;&>".contains(self.at(0)) {
            return Err(UNREAD);
        }
        self.below.push(Below {
            end,
            literal: quote.is_some(),
            tabs,
        });
        Ok(())
    }

    /// Past the text below the line.
    fn skip(&mut self, b: &Below) -> Result<(), Why> {
        loop {
            if self.i >= self.c.len() {
                return Err(UNREAD);
            }
            let rest = &self.c[self.i..];
            let stop = rest.iter().position(|c| *c == '\n').unwrap_or(rest.len());
            let line: String = rest[..stop].iter().collect();
            self.i += stop + 1;
            let line = if b.tabs {
                line.trim_start_matches('\t')
            } else {
                &line
            };
            if line == b.end {
                return Ok(());
            }
            if !b.literal && line.contains(['$', '`', '\\']) {
                return Err(FILLED);
            }
        }
    }
}
