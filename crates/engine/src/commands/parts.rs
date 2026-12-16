//! Takes a command apart the way its shell does: lists, `if`, loops, subshells, text below the line. For `gone.rs`, that
//! looks for what is deleted. It's the opposite of `words.rs`: that one refuses whatever it doesn't know, because a rule
//! stands on it. This one reads on, and only marks the part that it can't know.

use super::Shell;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Join {
    /// `;`, a new line or the end.
    Then,
    And,
    Or,
    Pipe,
    /// `&`
    Back,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Part {
    /// Stands there as it is. The bool: between quotes, or behind a backslash.
    Text(String, bool),
    /// `$name`. The bool: between quotes.
    Var(String, bool),
    /// `$(…)`, and in PowerShell also `(…)` and `@(…)`.
    Run(String),
    /// `"$(…)"` of Bash: what comes out stays one word.
    Told(String),
    /// `{ … }` after a word of PowerShell, or what stands between the brackets of `$x.ForEach( … )`.
    Block(String),
    /// `@{ … }` of PowerShell.
    Hash(String),
    /// `${name:-other}`: the other one when there is nothing in it. The bool: between quotes.
    Or(String, bool, Vec<Part>),
    /// `name=( … )` of Bash.
    List(Vec<Vec<Part>>),
    /// At the end of a word of PowerShell: it stands behind a comma, so it belongs to the one before it.
    Next,
    /// Filled in while it runs, and nobody can know it now.
    Odd,
    /// `.Delete()` of something in PowerShell.
    Kill,
    /// And `.MoveTo()`.
    Moved,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Words {
    pub all: Vec<Vec<Part>>,
    /// The number of the text below the line that goes into it.
    pub below: Option<usize>,
    /// `<<< word`
    pub given: Option<Vec<Part>>,
    /// `< file`
    pub reads: bool,
}

impl Words {
    pub fn of(all: Vec<Vec<Part>>) -> Words {
        Words {
            all,
            ..Words::default()
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Node {
    One(Words),
    /// `$x = …` of PowerShell.
    Set(String, Vec<Vec<Part>>),
    /// `( … )`: the folder it goes to counts only in there.
    Own(List),
    /// `{ … }`
    Same(List),
    /// What is looked at, every way it can go on, and whether one of them always runs.
    If(List, Vec<List>, bool),
    /// None: the words aren't in the command.
    For(String, Option<Vec<Vec<Part>>>, List),
    While(List, List),
    Def(String, List),
    /// `& { … }` of PowerShell: what is set in there doesn't count after it.
    Scope(List),
    /// What is tried, every `catch`, and what comes after it whatever happens.
    Try(List, Vec<List>, List),
    /// `! command`
    Not(Box<Node>),
}

pub type List = Vec<(Node, Join)>;

/// It can't be read at all, such as with a quote that never ends.
#[derive(Debug, PartialEq)]
pub struct Broken;

type Got<T> = Result<T, Broken>;

/// Deeper than this nobody writes, and the reader calls itself.
const DEEP: usize = 60;

/// The list, and the texts below the lines.
pub fn parts(command: &str, shell: Shell) -> Got<(List, Vec<String>)> {
    let mut r = Reader::new(command);
    let list = match shell {
        Shell::Bash => r.list(&[])?,
        Shell::PowerShell => r.power_list()?,
    };
    r.blank();
    // A bracket or a word such as `fi` that closes nothing.
    if r.i < r.c.len() {
        return Err(Broken);
    }
    Ok((list, r.below))
}

struct Reader {
    c: Vec<char>,
    i: usize,
    deep: usize,
    /// Texts that begin after this line: their last line, whether tabs before it don't count, and their number.
    waits: Vec<(String, bool, usize)>,
    below: Vec<String>,
}

const ENDS: &str = " \t\r\n;|&<>()\0";

fn ident(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

impl Reader {
    fn new(text: &str) -> Reader {
        Reader {
            c: text.chars().collect(),
            i: 0,
            deep: 0,
            waits: vec![],
            below: vec![],
        }
    }

    fn at(&self, n: usize) -> char {
        self.c.get(self.i + n).copied().unwrap_or('\0')
    }

    fn over(&self) -> bool {
        self.i >= self.c.len()
    }

    fn down(&mut self) -> Got<()> {
        self.deep += 1;
        if self.deep > DEEP {
            Err(Broken)
        } else {
            Ok(())
        }
    }

    fn take(&mut self, c: char) -> Got<()> {
        if self.at(0) != c {
            return Err(Broken);
        }
        self.i += 1;
        Ok(())
    }

    /// Spaces, and a line that goes on below.
    fn space(&mut self) {
        loop {
            match (self.at(0), self.at(1), self.at(2)) {
                (' ' | '\t' | '\r', ..) => self.i += 1,
                ('\\', '\n', _) => self.i += 2,
                ('\\', '\r', '\n') => self.i += 3,
                _ => return,
            }
        }
    }

    fn comment(&mut self) {
        while !self.over() && self.at(0) != '\n' {
            self.i += 1;
        }
    }

    /// Spaces, empty lines and comments.
    fn blank(&mut self) {
        loop {
            self.space();
            match self.at(0) {
                '\n' => self.line(),
                '#' => self.comment(),
                _ => return,
            }
        }
    }

    /// Past the end of a line, and past the texts that follow it.
    fn line(&mut self) {
        self.i += 1;
        for (end, tabs, n) in std::mem::take(&mut self.waits) {
            let text = self.text_to(&end, tabs);
            self.below[n] = text;
        }
    }

    /// Until the line that is only `end`. Without one the text goes on to the end, as a shell takes it.
    fn text_to(&mut self, end: &str, tabs: bool) -> String {
        let mut all = String::new();
        while !self.over() {
            let rest = &self.c[self.i..];
            let stop = rest.iter().position(|c| *c == '\n').unwrap_or(rest.len());
            let line: String = rest[..stop].iter().collect();
            self.i = (self.i + stop + 1).min(self.c.len());
            let plain = line.trim_end_matches('\r');
            let plain = match tabs {
                true => plain.trim_start_matches('\t'),
                false => plain,
            };
            if plain == end {
                break;
            }
            all += &line;
            all.push('\n');
        }
        all
    }

    // ---------- Bash

    /// The word that stands here, when it's only letters and signs of the shell itself.
    fn word_here(&self) -> String {
        let rest = self.c[self.i.min(self.c.len())..].iter();
        rest.take(12).take_while(|c| !ENDS.contains(**c)).collect()
    }

    /// Takes the word when it's this one.
    fn key(&mut self, word: &str) -> Got<()> {
        self.blank();
        if self.word_here() != word {
            return Err(Broken);
        }
        self.i += word.chars().count();
        Ok(())
    }

    /// Up to one of these words, a closing bracket or the end. It doesn't take that.
    fn list(&mut self, stop: &[&str]) -> Got<List> {
        self.down()?;
        let mut all: List = vec![];
        loop {
            self.blank();
            let word = self.word_here();
            let ends = self.over()
                || self.at(0) == ')'
                || (self.at(0), self.at(1)) == (';', ';')
                || stop.contains(&word.as_str());
            if ends {
                break;
            }
            let from = self.i;
            let node = self.command()?;
            self.space();
            let (join, signs) = match (self.at(0), self.at(1)) {
                ('&', '&') => (Join::And, 2),
                ('|', '|') => (Join::Or, 2),
                ('|', '&') => (Join::Pipe, 2),
                ('|', _) => (Join::Pipe, 1),
                ('&', _) => (Join::Back, 1),
                (';', ';') => (Join::Then, 0),
                (';', _) => (Join::Then, 1),
                _ => (Join::Then, 0),
            };
            self.i += signs;
            if self.i == from {
                return Err(Broken);
            }
            all.push((node, join));
        }
        self.deep -= 1;
        Ok(all)
    }

    fn command(&mut self) -> Got<Node> {
        let mut not = false;
        loop {
            self.space();
            match self.word_here().as_str() {
                "!" => {
                    self.i += 1;
                    not = !not;
                }
                "time" => {
                    self.i += 4;
                    self.space();
                    if self.word_here() == "-p" {
                        self.i += 2;
                    }
                }
                _ => break,
            }
        }
        let node = self.one()?;
        Ok(if not { Node::Not(Box::new(node)) } else { node })
    }

    fn one(&mut self) -> Got<Node> {
        let node = match self.word_here().as_str() {
            "if" => self.condition()?,
            "for" | "select" => self.every()?,
            "while" | "until" => {
                self.i += 5;
                let looks = self.list(&["do"])?;
                self.key("do")?;
                let does = self.list(&["done"])?;
                self.key("done")?;
                Node::While(looks, does)
            }
            "case" => self.case()?,
            "function" => {
                self.i += 8;
                self.space();
                let name = self.word_here();
                self.i += name.chars().count();
                self.space();
                if self.at(0) == '(' {
                    self.i += 1;
                    self.space();
                    self.take(')')?;
                }
                self.blank();
                Node::Def(name, vec![(self.command()?, Join::Then)])
            }
            "{" => {
                self.i += 1;
                let all = self.list(&["}"])?;
                self.key("}")?;
                Node::Same(all)
            }
            "[[" => Node::One(Words::of(self.looks()?)),
            "" if self.at(0) == '(' && self.at(1) == '(' => {
                self.i += 1;
                self.inner('(', ')', false)?;
                self.take(')')?;
                Node::One(Words::default())
            }
            "" if self.at(0) == '(' => {
                self.i += 1;
                let all = self.list(&[])?;
                self.take(')')?;
                Node::Own(all)
            }
            _ => return self.simple(),
        };
        // `done < names.txt`, `} > log.txt`
        let mut rest = Words::default();
        loop {
            self.space();
            if self.at(0).is_ascii_digit() && matches!(self.at(1), '>' | '<') {
                self.i += 1;
            }
            let to = matches!(self.at(0), '>' | '<') || (self.at(0), self.at(1)) == ('&', '>');
            if !to {
                return Ok(node);
            }
            self.redirect(&mut rest)?;
        }
    }

    /// `[[ -f a ]]`. With signs that only count in there, only the first word is given.
    fn looks(&mut self) -> Got<Vec<Vec<Part>>> {
        let from = self.i;
        let mut all = vec![];
        loop {
            self.space();
            if self.word_here() == "]]" {
                self.i += 2;
                return Ok(all);
            }
            if ENDS.contains(self.at(0)) {
                break;
            }
            all.push(self.word()?);
        }
        self.i = from;
        while !self.over() && (self.at(0), self.at(1)) != (']', ']') {
            match self.at(0) {
                '\'' | '"' => drop(self.quoted(self.at(0))?),
                '\\' => self.i += 2,
                _ => self.i += 1,
            }
        }
        if self.over() {
            return Err(Broken);
        }
        self.i += 2;
        all.truncate(1);
        Ok(all)
    }

    fn condition(&mut self) -> Got<Node> {
        self.i += 2;
        let looks = self.list(&["then"])?;
        self.key("then")?;
        let (mut ways, mut other) = (vec![self.list(&["elif", "else", "fi"])?], false);
        loop {
            self.blank();
            match self.word_here().as_str() {
                "elif" => {
                    self.i += 4;
                    let mut way = self.list(&["then"])?;
                    self.key("then")?;
                    way.extend(self.list(&["elif", "else", "fi"])?);
                    ways.push(way);
                }
                "else" => {
                    self.i += 4;
                    ways.push(self.list(&["fi"])?);
                    other = true;
                }
                _ => {
                    self.key("fi")?;
                    return Ok(Node::If(looks, ways, other));
                }
            }
        }
    }

    fn every(&mut self) -> Got<Node> {
        self.i += self.word_here().chars().count();
        self.space();
        let (mut name, mut of) = (String::new(), None);
        if self.at(0) == '(' {
            self.inner('(', ')', false)?;
        } else {
            name = self.word_here();
            self.i += name.chars().count();
            self.blank();
            if self.word_here() == "in" {
                self.i += 2;
                let mut all = vec![];
                loop {
                    self.space();
                    if ";\n\0".contains(self.at(0)) {
                        break;
                    }
                    let from = self.i;
                    all.push(self.word()?);
                    if self.i == from {
                        return Err(Broken);
                    }
                }
                of = Some(all);
            }
        }
        self.blank();
        if self.at(0) == ';' {
            self.i += 1;
        }
        self.key("do")?;
        let does = self.list(&["done"])?;
        self.key("done")?;
        Ok(Node::For(name, of, does))
    }

    fn case(&mut self) -> Got<Node> {
        self.i += 4;
        self.space();
        self.word()?;
        self.key("in")?;
        let mut ways = vec![];
        loop {
            self.blank();
            if self.word_here() == "esac" {
                self.i += 4;
                return Ok(Node::If(vec![], ways, false));
            }
            if self.at(0) == '(' {
                self.i += 1;
            }
            while self.at(0) != ')' {
                match self.at(0) {
                    '\0' => return Err(Broken),
                    '\'' | '"' => drop(self.quoted(self.at(0))?),
                    '\\' => self.i += 2,
                    _ => self.i += 1,
                }
            }
            self.i += 1;
            ways.push(self.list(&["esac"])?);
            self.blank();
            while matches!(self.at(0), ';' | '&') {
                self.i += 1;
            }
        }
    }

    fn simple(&mut self) -> Got<Node> {
        let mut w = Words::default();
        loop {
            self.space();
            match (self.at(0), self.at(1)) {
                ('\0' | '\n' | ';' | '|' | ')', _) => break,
                ('&', '>') => self.redirect(&mut w)?,
                ('&', _) => break,
                ('<' | '>', '(') => {
                    self.i += 1;
                    let text = self.inner('(', ')', true)?;
                    w.all.push(vec![Part::Run(text)]);
                }
                ('<' | '>', _) => self.redirect(&mut w)?,
                ('#', _) => {
                    self.comment();
                    break;
                }
                ('(', _) => {
                    // `name() { … }`
                    self.i += 1;
                    self.space();
                    self.take(')')?;
                    let Some([Part::Text(name, false)]) = w.all.first().map(Vec::as_slice) else {
                        return Err(Broken);
                    };
                    let name = name.clone();
                    self.blank();
                    return Ok(Node::Def(name, vec![(self.command()?, Join::Then)]));
                }
                _ => {
                    let from = self.i;
                    let word = self.word()?;
                    // `2>` and `2>&1`
                    let number = matches!(word.as_slice(), [Part::Text(t, false)] if t.chars().all(|c| c.is_ascii_digit()));
                    if !(number && matches!(self.at(0), '>' | '<')) {
                        w.all.push(word);
                    }
                    if self.i == from {
                        return Err(Broken);
                    }
                }
            }
        }
        Ok(Node::One(w))
    }

    /// Where output goes to or input comes from. It deletes nothing.
    fn redirect(&mut self, w: &mut Words) -> Got<()> {
        if (self.at(0), self.at(1), self.at(2)) == ('<', '<', '<') {
            self.i += 3;
            self.space();
            w.given = Some(self.word()?);
            return Ok(());
        } else if (self.at(0), self.at(1)) == ('<', '<') {
            self.i += 2;
            return self.heredoc(w);
        } else {
            w.reads |= self.at(0) == '<';
            while matches!(self.at(0), '<' | '>' | '&' | '|') {
                self.i += 1;
            }
        }
        self.space();
        if self.at(0) == '(' {
            self.inner('(', ')', true)?;
            return Ok(());
        }
        self.word().map(drop)
    }

    fn heredoc(&mut self, w: &mut Words) -> Got<()> {
        let tabs = self.at(0) == '-';
        self.i += usize::from(tabs);
        self.space();
        let end = plain(&self.word()?).ok_or(Broken)?;
        w.below = Some(self.below.len());
        self.waits.push((end, tabs, self.below.len()));
        self.below.push(String::new());
        Ok(())
    }

    /// One word of Bash. It never goes past the end of the line without quotes.
    fn word(&mut self) -> Got<Vec<Part>> {
        let mut all: Vec<Part> = vec![];
        loop {
            let c = self.at(0);
            match c {
                '(' if matches!(all.last(), Some(Part::Text(t, false)) if t.ends_with(['=', '!', '@', '+', '?', '*'])) =>
                {
                    // A list in a variable, or a pattern such as `!(a|b)`.
                    let list = matches!(all.as_slice(), [Part::Text(t, _)] if t.ends_with('='));
                    let inner = self.inner('(', ')', true)?;
                    all.push(match list {
                        true => listed(&inner)?,
                        false => Part::Odd,
                    });
                }
                _ if ENDS.contains(c) => break,
                '\'' | '"' => all.extend(self.quoted(c)?),
                '\\' => match (self.at(1), self.at(2)) {
                    ('\n', _) => self.i += 2,
                    ('\r', '\n') => self.i += 3,
                    ('\0', _) => return Err(Broken),
                    (c, _) => {
                        text(&mut all, c, true);
                        self.i += 2;
                    }
                },
                '$' | '`' => {
                    let part = self.filled(false)?;
                    all.push(part);
                }
                c => {
                    text(&mut all, c, false);
                    self.i += 1;
                }
            }
        }
        Ok(all)
    }

    /// `'…'` or `"…"` of Bash. An empty one counts as a word.
    fn quoted(&mut self, quote: char) -> Got<Vec<Part>> {
        let mut all = vec![Part::Text(String::new(), true)];
        self.i += 1;
        loop {
            match (self.at(0), self.at(1)) {
                _ if self.over() => return Err(Broken),
                (c, _) if c == quote => {
                    self.i += 1;
                    return Ok(all);
                }
                ('\\', '\n') if quote == '"' => self.i += 2,
                ('\\', c @ ('$' | '`' | '"' | '\\')) if quote == '"' => {
                    text(&mut all, c, true);
                    self.i += 2;
                }
                ('$' | '`', _) if quote == '"' => {
                    let part = self.filled(true)?;
                    all.push(part);
                }
                (c, _) => {
                    text(&mut all, c, true);
                    self.i += 1;
                }
            }
        }
    }

    /// What begins with `$` or a backtick in Bash.
    fn filled(&mut self, quoted: bool) -> Got<Part> {
        if self.at(0) == '`' {
            let mut inner = String::new();
            self.i += 1;
            while self.at(0) != '`' {
                if self.over() {
                    return Err(Broken);
                }
                if self.at(0) == '\\' && matches!(self.at(1), '`' | '\\' | '$') {
                    self.i += 1;
                }
                inner.push(self.at(0));
                self.i += 1;
            }
            self.i += 1;
            return Ok(run(inner, quoted));
        }
        self.i += 1;
        match self.at(0) {
            '(' => {
                let sum = self.at(1) == '(';
                let inner = self.inner('(', ')', true)?;
                Ok(if sum { Part::Odd } else { run(inner, quoted) })
            }
            '{' => {
                let inner = self.inner('{', '}', true)?;
                let name: String = inner.chars().take_while(|c| ident(*c)).collect();
                let rest = &inner[name.len()..];
                if name.is_empty() {
                    return Ok(Part::Odd);
                }
                Ok(match rest {
                    "" => Part::Var(name, quoted),
                    // Every one of a list, each as its own word.
                    "[@]" => Part::Var(format!("{name}[@]"), quoted),
                    _ if rest.starts_with(":?") => Part::Var(name, quoted),
                    _ => match rest.strip_prefix(":-").or(rest.strip_prefix(":=")) {
                        Some(other) => Part::Or(name, quoted, or_else(other)),
                        None => Part::Odd,
                    },
                })
            }
            '\'' if !quoted => {
                let mut all = String::new();
                self.i += 1;
                while self.at(0) != '\'' {
                    let mut c = self.at(0);
                    if c == '\\' {
                        self.i += 1;
                        c = match self.at(0) {
                            'n' => '\n',
                            't' => '\t',
                            'r' => '\r',
                            c @ ('\\' | '\'' | '"' | '?') => c,
                            _ => return Err(Broken),
                        };
                    }
                    if self.over() {
                        return Err(Broken);
                    }
                    all.push(c);
                    self.i += 1;
                }
                self.i += 1;
                Ok(Part::Text(all, true))
            }
            '"' if !quoted => Ok(Part::Text(String::new(), true)),
            c @ ('?' | '$' | '!' | '#' | '@' | '*' | '-' | '0'..='9') => {
                self.i += 1;
                Ok(Part::Var(c.into(), quoted))
            }
            c if ident(c) => {
                let mut name = String::new();
                while ident(self.at(0)) {
                    name.push(self.at(0));
                    self.i += 1;
                }
                Ok(Part::Var(name, quoted))
            }
            _ => Ok(Part::Text("$".into(), true)),
        }
    }

    /// What is between two brackets, with those in it. Quotes and texts below a line can have brackets that don't count.
    /// `code`: quotes mean something there.
    fn inner(&mut self, open: char, close: char, code: bool) -> Got<String> {
        self.take(open)?;
        let (from, mut deep) = (self.i, 1);
        let mut below: Vec<(String, bool)> = vec![];
        loop {
            let c = self.at(0);
            match c {
                _ if self.over() => return Err(Broken),
                '\\' if code => self.i += 2,
                '\'' | '"' if code => self.jump(c)?,
                '#' if code && open == '(' && " \t\n;(".contains(self.c[self.i - 1]) => {
                    self.comment()
                }
                '<' if code && self.at(1) == '<' && self.at(2) != '<' => {
                    self.i += 2;
                    let tabs = self.at(0) == '-';
                    self.i += usize::from(tabs);
                    self.space();
                    if let Some(end) = plain(&self.word()?).filter(|e| !e.is_empty()) {
                        below.push((end, tabs));
                    }
                }
                '\n' => {
                    self.i += 1;
                    for (end, tabs) in below.drain(..) {
                        self.text_to(&end, tabs);
                    }
                }
                _ => {
                    self.i += 1;
                    deep += i32::from(c == open) - i32::from(c == close);
                    if deep == 0 {
                        return Ok(self.c[from..self.i - 1].iter().collect());
                    }
                }
            }
        }
    }

    /// Past a text between quotes, without reading it.
    fn jump(&mut self, quote: char) -> Got<()> {
        self.i += 1;
        loop {
            match (self.at(0), self.at(1)) {
                _ if self.over() => return Err(Broken),
                (c, _) if c == quote => {
                    self.i += 1;
                    return Ok(());
                }
                ('\\', _) if quote == '"' => self.i += 2,
                ('$', '(') if quote == '"' => {
                    self.down()?;
                    self.i += 1;
                    self.inner('(', ')', true)?;
                    self.deep -= 1;
                }
                _ => self.i += 1,
            }
        }
    }

    // ---------- PowerShell

    fn power_space(&mut self) {
        loop {
            match (self.at(0), self.at(1)) {
                (' ' | '\t' | '\r' | '\u{a0}', _) => self.i += 1,
                ('`', '\n') => self.i += 2,
                ('`', '\r') => self.i += 3,
                ('<', '#') => {
                    while !self.over() && (self.at(0), self.at(1)) != ('#', '>') {
                        self.i += 1;
                    }
                    self.i += 2;
                }
                _ => return,
            }
        }
    }

    fn power_blank(&mut self) {
        loop {
            self.power_space();
            match self.at(0) {
                '\n' | ';' => self.i += 1,
                '#' => self.comment(),
                _ => return,
            }
        }
    }

    fn power_key(&self) -> String {
        let rest = self.c[self.i.min(self.c.len())..].iter();
        let word: String = rest.take(12).take_while(|c| ident(**c)).collect();
        // `for-each` isn't `for`.
        match self.at(word.chars().count()) {
            '-' | '.' | '\\' | '/' | ':' => String::new(),
            _ => word.to_lowercase(),
        }
    }

    /// Up to a closing bracket or the end. It doesn't take that.
    fn power_list(&mut self) -> Got<List> {
        self.down()?;
        let mut all: List = vec![];
        loop {
            self.power_blank();
            if self.over() || matches!(self.at(0), ')' | '}') {
                break;
            }
            let from = self.i;
            let node = self.power_command()?;
            self.power_space();
            let (join, signs) = match (self.at(0), self.at(1)) {
                ('&', '&') => (Join::And, 2),
                ('|', '|') => (Join::Or, 2),
                ('|', _) => (Join::Pipe, 1),
                ('&', _) => (Join::Back, 1),
                (';', _) => (Join::Then, 1),
                _ => (Join::Then, 0),
            };
            self.i += signs;
            if self.i == from {
                return Err(Broken);
            }
            all.push((node, join));
        }
        self.deep -= 1;
        Ok(all)
    }

    /// `{ … }`
    fn power_block(&mut self) -> Got<List> {
        self.power_blank();
        self.take('{')?;
        let all = self.power_list()?;
        self.take('}')?;
        Ok(all)
    }

    /// `( … )` that something is decided by.
    fn power_looks(&mut self) -> Got<List> {
        self.power_blank();
        self.take('(')?;
        let all = self.power_list()?;
        self.take(')')?;
        Ok(all)
    }

    /// `$x = …`, `[string]$x = …`, `$a, $b = …` and `$a = $b = …`.
    fn power_set(&mut self) -> Got<Option<Node>> {
        let (mut names, mut odd) = (vec![], false);
        loop {
            while self.at(0) == '[' {
                let Ok(of) = self.inner('[', ']', true) else {
                    return Ok(None);
                };
                // With another type it isn't the same text anymore.
                let of = of.to_lowercase();
                odd |= !["string", "string[]", "array", "int", "object"].contains(&of.as_str());
                self.power_space();
            }
            // `[CmdletBinding()] param( … )`
            if names.is_empty() && self.power_key() == "param" {
                return self.power_command().map(Some);
            }
            if self.at(0) != '$' {
                return Ok(None);
            }
            let Part::Var(name, _) = self.power_filled(false)? else {
                return Ok(None);
            };
            names.push(name);
            self.power_space();
            if self.at(0) != ',' {
                break;
            }
            self.i += 1;
            self.power_blank();
        }
        if self.at(0) != '=' || self.at(1) == '=' {
            return Ok(None);
        }
        self.i += 1;
        self.power_blank();
        let was = self.i;
        let mut all: List = vec![];
        let mut words = vec![];
        let again = match self.at(0) {
            '$' | '[' => self.power_set()?,
            '&' | '.' if matches!(self.at(1), ' ' | '{' | '"' | '\'' | '$' | '(') => {
                Some(self.power_command()?)
            }
            _ => None,
        };
        match again {
            Some(node) => all.push((node, Join::Then)),
            None => {
                self.i = was;
                words = self.power_words()?;
                let mut more = false;
                while self.at(0) == '|' && self.at(1) != '|' {
                    self.i += 1;
                    self.power_blank();
                    self.power_words()?;
                    more = true;
                }
                if more {
                    let text = self.c[was..self.i.min(self.c.len())].iter().collect();
                    words = vec![vec![Part::Run(text)]];
                }
            }
        }
        if words.is_empty() || odd || names.len() > 1 {
            words.push(vec![Part::Odd]);
        }
        if let ([name], true) = (&names[..], all.is_empty()) {
            return Ok(Some(Node::Set(name.clone(), words)));
        }
        for name in names {
            let value = std::mem::replace(&mut words, vec![vec![Part::Odd]]);
            all.push((Node::Set(name, value), Join::Then));
        }
        Ok(Some(Node::Same(all)))
    }

    /// The names between the brackets of `param( … )`: what they get isn't followed.
    fn power_names(&mut self) -> Got<List> {
        let inner = self.inner_power('(', ')')?;
        let names = inner.split('$').skip(1).map(|n| {
            let name: String = n.chars().take_while(|c| ident(*c)).collect();
            let node = Node::Set(name.to_lowercase(), vec![vec![Part::Odd]]);
            (node, Join::Then)
        });
        Ok(names.collect())
    }

    /// `switch ($x) { 'a' { … } default { … } }`
    fn power_switch(&mut self) -> Got<Node> {
        while self.at(0) != '(' {
            if self.over() || self.at(0) == '{' {
                return Err(Broken);
            }
            self.i += 1;
        }
        self.inner_power('(', ')')?;
        self.power_blank();
        self.take('{')?;
        let mut ways = vec![];
        loop {
            self.power_blank();
            match self.at(0) {
                '}' => break,
                '{' => {
                    let mut way = vec![(Node::Set("_".into(), vec![vec![Part::Odd]]), Join::Then)];
                    way.extend(self.power_block()?);
                    ways.push(way);
                }
                _ if self.over() => return Err(Broken),
                _ => {
                    let was = self.i;
                    self.power_word()?;
                    self.i = self.i.max(was + 1);
                }
            }
        }
        self.take('}')?;
        Ok(Node::If(vec![], ways, false))
    }

    fn power_command(&mut self) -> Got<Node> {
        self.power_space();
        match self.at(0) {
            '(' => {
                let mut all = self.power_looks()?;
                // `(Get-Item a).Delete()`. Of `.FullName` it's still the same files.
                if let Some(part) = self.member()?
                    && !matches!(part, Part::Var(..))
                {
                    all.push((Node::One(Words::of(vec![vec![part]])), Join::Then));
                }
                return Ok(Node::Same(all));
            }
            '{' => return Ok(Node::Same(self.power_block()?)),
            '&' | '.' if matches!(self.at(1), ' ' | '{' | '"' | '\'' | '$' | '(') => {
                self.i += 1;
                self.power_space();
                if self.at(0) == '{' {
                    let all = self.power_block()?;
                    let rest = self.power_words()?;
                    // What is given to it isn't followed.
                    return Ok(match rest.is_empty() {
                        true => Node::Scope(all),
                        false => Node::Same(vec![
                            (Node::Scope(all), Join::Then),
                            (Node::Scope(vec![value(rest)]), Join::Then),
                        ]),
                    });
                }
                let mut all = vec![vec![Part::Text("&".into(), false)]];
                all.extend(self.power_words()?);
                return Ok(Node::One(Words::of(all)));
            }
            '$' | '[' => {
                let was = self.i;
                if let Some(node) = self.power_set()? {
                    return Ok(node);
                }
                self.i = was;
            }
            _ => {}
        }
        let key = self.power_key();
        let signs = key.chars().count();
        match key.as_str() {
            "if" => {
                self.i += signs;
                let looks = self.power_looks()?;
                let (mut ways, mut other) = (vec![self.power_block()?], false);
                loop {
                    let was = self.i;
                    self.power_blank();
                    match self.power_key().as_str() {
                        "elseif" => {
                            self.i += 6;
                            let mut way = self.power_looks()?;
                            way.extend(self.power_block()?);
                            ways.push(way);
                        }
                        "else" => {
                            self.i += 4;
                            ways.push(self.power_block()?);
                            other = true;
                        }
                        _ => {
                            self.i = was;
                            return Ok(Node::If(looks, ways, other));
                        }
                    }
                }
            }
            "foreach" if self.next_is('(', signs) => {
                self.i += signs;
                self.power_space();
                self.take('(')?;
                self.power_space();
                let Part::Var(name, _) = self.power_filled(false)? else {
                    return Err(Broken);
                };
                self.power_space();
                if self.power_key() != "in" {
                    return Err(Broken);
                }
                self.i += 2;
                let was = self.i;
                let mut of = self.power_words()?;
                self.power_space();
                if self.at(0) != ')' {
                    // With a `|` in it.
                    while !self.over() && self.at(0) != ')' {
                        self.i += 1;
                        self.power_words()?;
                    }
                    let text = self.c[was..self.i.min(self.c.len())].iter().collect();
                    of = vec![vec![Part::Run(text)]];
                }
                self.take(')')?;
                Ok(Node::For(name, Some(of), self.power_block()?))
            }
            "for" | "while" if self.next_is('(', signs) => {
                self.i += signs;
                let looks = self.power_looks()?;
                Ok(Node::While(looks, self.power_block()?))
            }
            "do" if self.next_is('{', signs) => {
                self.i += signs;
                let does = self.power_block()?;
                self.power_blank();
                self.i += self.power_key().chars().count();
                let looks = self.power_looks()?;
                Ok(Node::While(looks, does))
            }
            "try" if self.next_is('{', signs) => {
                self.i += signs;
                let all = self.power_block()?;
                let (mut catches, mut last) = (vec![], vec![]);
                loop {
                    let was = self.i;
                    self.power_blank();
                    match self.power_key().as_str() {
                        "catch" => {
                            while !self.over() && self.at(0) != '{' {
                                self.i += 1;
                            }
                            let mut way =
                                vec![(Node::Set("_".into(), vec![vec![Part::Odd]]), Join::Then)];
                            way.extend(self.power_block()?);
                            catches.push(way);
                        }
                        "finally" => {
                            self.i += 7;
                            last = self.power_block()?;
                        }
                        _ => {
                            self.i = was;
                            return Ok(Node::Try(all, catches, last));
                        }
                    }
                }
            }
            "function" | "filter" => {
                self.i += signs;
                self.power_space();
                let mut name = String::new();
                while ident(self.at(0)) || self.at(0) == '-' {
                    name.push(self.at(0));
                    self.i += 1;
                }
                self.power_blank();
                let mut all = vec![];
                if self.at(0) == '(' {
                    all = self.power_names()?;
                }
                all.extend(self.power_block()?);
                Ok(Node::Def(name.to_lowercase(), all))
            }
            "param" if self.next_is('(', signs) => {
                self.i += signs;
                self.power_blank();
                Ok(Node::Same(self.power_names()?))
            }
            "switch" => {
                self.i += signs;
                self.power_switch()
            }
            "return" | "throw" => {
                self.i += signs;
                let mut all: List = vec![];
                loop {
                    self.power_space();
                    if matches!(self.at(0), '\0' | '\n' | ';' | '}' | ')') {
                        break;
                    }
                    let node = self.power_command()?;
                    self.power_space();
                    let more = self.at(0) == '|';
                    self.i += usize::from(more);
                    all.push((node, if more { Join::Pipe } else { Join::Then }));
                    if !more {
                        break;
                    }
                }
                all.push(value(vec![vec![Part::Text(key, false)]]));
                Ok(Node::Same(all))
            }
            _ => Ok(Node::One(Words::of(self.power_words()?))),
        }
    }

    fn next_is(&self, c: char, after: usize) -> bool {
        let rest = self.c.get(self.i + after..).unwrap_or(&[]).iter();
        rest.copied().find(|c| !c.is_whitespace()) == Some(c)
    }

    /// Words until the end of this one command. A comma only stands between them.
    fn power_words(&mut self) -> Got<Vec<Vec<Part>>> {
        let (mut all, mut comma) = (vec![], false);
        loop {
            self.power_space();
            match (self.at(0), self.at(1)) {
                ('\0' | '\n' | ';' | '|' | '&' | ')' | '}', _) => return Ok(all),
                (',', _) => {
                    self.i += 1;
                    comma = true;
                    // A list goes on below.
                    while self.at(0).is_whitespace() {
                        self.i += 1;
                    }
                }
                ('#', _) => self.comment(),
                ('>' | '<', _) => self.power_redirect()?,
                _ => {
                    let from = self.i;
                    let mut word = self.power_word()?;
                    let stream = matches!(word.as_slice(), [Part::Text(t, false)] if t == "*" || t.parse::<u8>().is_ok());
                    if !(stream && self.at(0) == '>') {
                        if std::mem::take(&mut comma) {
                            word.push(Part::Next);
                        }
                        all.push(word);
                    }
                    if self.i == from {
                        return Err(Broken);
                    }
                }
            }
        }
    }

    fn power_redirect(&mut self) -> Got<()> {
        while matches!(self.at(0), '>' | '<') {
            self.i += 1;
        }
        if self.at(0) == '&' {
            self.i += 2;
            return Ok(());
        }
        self.power_space();
        self.power_word().map(drop)
    }

    fn power_word(&mut self) -> Got<Vec<Part>> {
        let mut all: Vec<Part> = vec![];
        loop {
            let c = self.at(0);
            // `'a'+'b'` and `$i++`: the sign stands on its own.
            let alone = matches!(
                all.first(),
                Some(Part::Var(..) | Part::Run(_) | Part::Text(_, true))
            );
            if alone && (c == '+' || (c, self.at(1)) == ('-', '-')) {
                break;
            }
            match c {
                '+' if all.is_empty() && "'\"$(".contains(self.at(1)) && self.at(1) != '\0' => {
                    self.i += 1;
                    return Ok(vec![Part::Text("+".into(), false)]);
                }
                '\u{2013}' | '\u{2014}' | '\u{2015}' if all.is_empty() => {
                    text(&mut all, '-', false);
                    self.i += 1;
                }
                '@' if all.is_empty() && matches!(self.at(1), '\'' | '"') => {
                    let quote = self.at(1);
                    let inner = self.here_string()?;
                    // Only what begins with `$` is filled in there.
                    all = match quote == '"' && inner.contains(['$', '`']) {
                        true => {
                            let text = format!("\"{}\"", inner.replace('"', "\"\""));
                            Reader::new(&text).power_quoted(true)?
                        }
                        false => vec![Part::Text(inner, true)],
                    };
                }
                // `Remove-Item @names`
                '@' if all.is_empty() && ident(self.at(1)) => {
                    self.i += 1;
                    let mut name = String::new();
                    while ident(self.at(0)) {
                        name.push(self.at(0));
                        self.i += 1;
                    }
                    all.push(Part::Var(name.to_lowercase(), false));
                }
                '@' if all.is_empty() && self.at(1) == '(' => {
                    self.i += 1;
                    all.push(Part::Run(self.inner_power('(', ')')?));
                }
                '@' if all.is_empty() && self.at(1) == '{' => {
                    self.i += 1;
                    all.push(Part::Hash(self.inner_power('{', '}')?));
                }
                '(' => all.push(Part::Run(self.inner_power('(', ')')?)),
                '{' if all.is_empty() => {
                    all.push(Part::Block(self.inner_power('{', '}')?));
                    break;
                }
                '\0' | ' ' | '\t' | '\r' | '\n' | ';' | '|' | '&' | ')' | '{' | '}' | ',' | '<'
                | '>' | '\u{a0}' => break,
                '\'' | '\u{2018}' | '\u{2019}' | '\u{201a}' | '\u{201b}' => {
                    let first = all.is_empty();
                    all.extend(self.power_quoted(false)?);
                    self.of_text(&mut all, first)?;
                }
                '"' | '\u{201c}' | '\u{201d}' | '\u{201e}' => {
                    let first = all.is_empty();
                    all.extend(self.power_quoted(true)?);
                    self.of_text(&mut all, first)?;
                }
                '`' => {
                    if self.at(1) == '\0' {
                        return Err(Broken);
                    }
                    text(&mut all, self.at(1), true);
                    self.i += 2;
                }
                '$' => {
                    // `raw\$name.mov` is filled in as a text.
                    let path =
                        |p: &Part| matches!(p, Part::Text(t, false) if !t.starts_with(['-', '[']));
                    let part = self.power_filled(all.first().is_some_and(path))?;
                    all.push(part);
                }
                c => {
                    text(&mut all, c, false);
                    self.i += 1;
                }
            }
            // `(Get-Item a).Delete()` further on in a command.
            if matches!(all.last(), Some(Part::Run(_)))
                && matches!(self.at(0), '.' | '[')
                && let Some(part) = self.member()?
                && !matches!(part, Part::Var(..))
            {
                // What is between the brackets still runs.
                let run = all.pop();
                if matches!(part, Part::Kill | Part::Moved) {
                    all.push(part);
                } else {
                    all.extend(run);
                    all.push(part);
                    all.push(Part::Odd);
                }
            }
        }
        Ok(all)
    }

    /// `'raw\a.mov'.Replace('a', 'b')`: not that text anymore.
    fn of_text(&mut self, all: &mut Vec<Part>, first: bool) -> Got<()> {
        if first
            && (matches!(self.at(0), '.') && ident(self.at(1)) || self.at(0) == '[')
            && let Some(part) = self.member()?
        {
            all.push(match part {
                Part::Var(..) => Part::Odd,
                part => part,
            });
        }
        Ok(())
    }

    /// `@'`, lines of text and `'@`.
    fn here_string(&mut self) -> Got<String> {
        let quote = self.at(1);
        self.i += 2;
        while matches!(self.at(0), ' ' | '\t' | '\r') {
            self.i += 1;
        }
        let from = self.i + 1;
        while !self.over() && (self.at(0), self.at(1), self.at(2)) != ('\n', quote, '@') {
            self.i += 1;
        }
        if self.over() {
            return Err(Broken);
        }
        let inner: String = self.c[from.min(self.i)..self.i].iter().collect();
        self.i += 3;
        Ok(inner.trim_end_matches('\r').into())
    }

    fn power_quoted(&mut self, double: bool) -> Got<Vec<Part>> {
        let ends = |c: char| match double {
            true => matches!(c, '"' | '\u{201c}' | '\u{201d}' | '\u{201e}'),
            false => matches!(c, '\'' | '\u{2018}' | '\u{2019}' | '\u{201a}' | '\u{201b}'),
        };
        let mut all = vec![Part::Text(String::new(), true)];
        self.i += 1;
        loop {
            let (c, next) = (self.at(0), self.at(1));
            if self.over() {
                return Err(Broken);
            }
            if ends(c) && ends(next) {
                text(&mut all, c, true);
                self.i += 2;
            } else if ends(c) {
                self.i += 1;
                return Ok(all);
            } else if double && c == '`' {
                text(&mut all, next, true);
                self.i += 2;
            } else if double && c == '$' {
                let part = self.power_filled(true)?;
                all.push(part);
            } else {
                text(&mut all, c, true);
                self.i += 1;
            }
        }
    }

    /// `$x`, `$env:X`, `$_.FullName`, `$( … )`
    fn power_filled(&mut self, quoted: bool) -> Got<Part> {
        self.take('$')?;
        if self.at(0) == '(' {
            return Ok(Part::Run(self.inner_power('(', ')')?));
        }
        let mut name = String::new();
        if self.at(0) == '{' {
            name = self.inner('{', '}', false)?;
        } else {
            let scope = |r: &Self| r.at(0) == ':' && ident(r.at(1)) && r.at(1) != ':';
            while ident(self.at(0)) || !name.contains(':') && !name.is_empty() && scope(self) {
                name.push(self.at(0));
                self.i += 1;
            }
        }
        if name.is_empty() {
            // `$?` and `$$`
            if matches!(self.at(0), '?' | '$' | '^') {
                self.i += 1;
                return Ok(Part::Odd);
            }
            return Ok(Part::Text("$".into(), true));
        }
        let name = name.to_lowercase();
        let name = ["script:", "global:", "local:", "private:", "variable:"]
            .iter()
            .find_map(|s| name.strip_prefix(s))
            .unwrap_or(&name)
            .to_string();
        let name = match name == "psitem" {
            true => "_".into(),
            false => name,
        };
        if quoted {
            return Ok(Part::Var(name, true));
        }
        Ok(match self.member()? {
            None => Part::Var(name, false),
            Some(Part::Var(..)) => Part::Var(name, false),
            Some(part) => part,
        })
    }

    /// `.Name`, `.Delete()` after something. A `Var`: it's still the same file.
    fn member(&mut self) -> Got<Option<Part>> {
        let mut got = None;
        loop {
            // One of them.
            if self.at(0) == '[' {
                self.inner('[', ']', true)?;
                got = Some(Part::Odd);
                continue;
            }
            if self.at(0) != '.' || !ident(self.at(1)) {
                return Ok(got);
            }
            let mut name = String::new();
            self.i += 1;
            while ident(self.at(0)) {
                name.push(self.at(0).to_ascii_lowercase());
                self.i += 1;
            }
            let given = match self.at(0) {
                '(' => Some(self.inner_power('(', ')')?),
                _ => None,
            };
            let Some(given) = given else {
                let same = ["fullname", "path", "pspath", "providerpath"].contains(&name.as_str());
                got = Some(match got {
                    Some(Part::Block(t)) => Part::Block(t),
                    None | Some(Part::Var(..)) if same => Part::Var(String::new(), false),
                    _ => Part::Odd,
                });
                continue;
            };
            // Also `DeleteFile` and `DeleteFolder`, and `ForEach('Delete')`.
            let each = name == "foreach" && given.to_lowercase().contains("delete");
            if name.starts_with("delete") || each {
                return Ok(Some(Part::Kill));
            }
            // It runs what is in a text.
            if ["invokescript", "addscript", "addcommand", "newscriptblock"]
                .contains(&name.as_str())
            {
                return Ok(Some(Part::Block(format!("iex ({given})"))));
            }
            if name == "moveto" {
                return Ok(Some(Part::Moved));
            }
            got = Some(Part::Block(given));
        }
    }

    /// As `inner`, with the quotes of PowerShell: a backslash means nothing there.
    fn inner_power(&mut self, open: char, close: char) -> Got<String> {
        self.take(open)?;
        self.down()?;
        let (from, mut deep) = (self.i, 1);
        loop {
            let c = self.at(0);
            match c {
                _ if self.over() => return Err(Broken),
                '`' => self.i += 2,
                '\'' | '\u{2018}' | '\u{2019}' => drop(self.power_quoted(false)?),
                '"' | '\u{201c}' | '\u{201d}' => drop(self.power_quoted(true)?),
                '@' if matches!(self.at(1), '\'' | '"')
                    && " \t\n;({=,@".contains(self.c[self.i - 1]) =>
                {
                    self.here_string()?;
                }
                '#' if " \t\n;({".contains(self.c[self.i - 1]) => self.comment(),
                _ => {
                    self.i += 1;
                    deep += i32::from(c == open) - i32::from(c == close);
                    if deep == 0 {
                        self.deep -= 1;
                        return Ok(self.c[from..self.i - 1].iter().collect());
                    }
                }
            }
        }
    }
}

/// One command, or a value that stands on its own.
fn value(words: Vec<Vec<Part>>) -> (Node, Join) {
    (Node::One(Words::of(words)), Join::Then)
}

fn run(inner: String, quoted: bool) -> Part {
    match quoted {
        true => Part::Told(inner),
        false => Part::Run(inner),
    }
}

/// The words of a list in a variable.
fn listed(inner: &str) -> Got<Part> {
    let mut r = Reader::new(inner);
    let mut all = vec![];
    loop {
        r.blank();
        if r.over() {
            return Ok(Part::List(all));
        }
        let from = r.i;
        all.push(r.word()?);
        if r.i == from {
            return Err(Broken);
        }
    }
}

/// What stands behind `:-`, as one word.
fn or_else(text: &str) -> Vec<Part> {
    let odd = text.contains(['"', '\\'])
        || text.contains('\'') && text.contains(|c: char| c.is_whitespace() || c == '$');
    let one = match odd {
        true => None,
        false if text.contains(['$', '`']) => Reader::new(&format!("\"{text}\"")).quoted('"').ok(),
        false => Some(vec![Part::Text(text.trim_matches('\'').into(), false)]),
    };
    one.unwrap_or(vec![Part::Odd])
}

fn text(all: &mut Vec<Part>, c: char, quoted: bool) {
    match all.last_mut() {
        Some(Part::Text(t, q)) if *q == quoted => t.push(c),
        _ => all.push(Part::Text(c.into(), quoted)),
    }
}

/// The word, when nothing in it is filled in.
pub fn plain(word: &[Part]) -> Option<String> {
    word.iter()
        .filter(|p| **p != Part::Next)
        .map(|p| match p {
            Part::Text(t, _) => Some(t.as_str()),
            _ => None,
        })
        .collect()
}
