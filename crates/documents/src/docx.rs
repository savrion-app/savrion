//! Word.

use crate::package::{Node, Package, Rel, Tag, Xml};
use crate::{Block, Document, Room, Row, Run, TEXT, TableCell, broken};
use protocol::Problem;
use std::collections::HashMap;

/// `None` is a file without anything in it.
pub fn read(p: Option<&mut Package>) -> Result<Document, Problem> {
    let Some(p) = p else {
        return Ok(Document::Text { blocks: Vec::new() });
    };
    let main = p.main()?;
    let mut w = Word {
        rels: p.rels(&main)?,
        room: Room::new(TEXT),
        styles: HashMap::new(),
        lists: Lists::default(),
    };
    let find = |w: &Word, kind: &str| {
        let found = w.rels.values().find(|r| r.kind == kind);
        found.map(|r| r.target.clone())
    };
    if let Some(part) = find(&w, "styles")
        && let Some(x) = p.xml(&part)?
    {
        w.styles(x)?;
    }
    if let Some(part) = find(&w, "numbering")
        && let Some(x) = p.xml(&part)?
    {
        w.numbering(x)?;
    }
    let notes = [find(&w, "footnotes"), find(&w, "endnotes")];
    let mut x = p.xml(&main)?.ok_or_else(|| broken("no text in it"))?;
    let mut blocks = w.blocks(&mut x)?;
    drop(x);
    for part in notes.into_iter().flatten() {
        w.rels = p.rels(&part)?;
        if let Some(x) = p.xml(&part)? {
            w.notes(x, &mut blocks)?;
        }
    }
    Ok(Document::Text { blocks })
}

#[derive(Default, Clone)]
struct Style {
    based: Option<String>,
    /// 1 to 9.
    heading: Option<u8>,
    bold: Option<bool>,
    italic: Option<bool>,
    list: Option<String>,
    depth: Option<u8>,
}

#[derive(Default)]
struct Lists {
    /// From the number in the text to the list, with other first numbers.
    nums: HashMap<String, (String, [Option<u32>; 9])>,
    levels: HashMap<String, [Level; 9]>,
    /// Where each list is now.
    at: HashMap<String, [u32; 9]>,
}

#[derive(Clone)]
struct Level {
    start: u32,
    format: String,
    /// Such as "%1.%2".
    text: String,
}

impl Default for Level {
    fn default() -> Level {
        Level {
            start: 1,
            format: "bullet".into(),
            text: String::new(),
        }
    }
}

struct Word {
    rels: HashMap<String, Rel>,
    room: Room,
    styles: HashMap<String, Style>,
    lists: Lists,
}

/// Changes of the layout that Word remembers, what was deleted while "Track changes" was on, and second versions of the
/// same thing for old programs.
const SKIP: [&str; 8] = [
    "Fallback",
    "del",
    "moveFrom",
    "pPrChange",
    "rPrChange",
    "tblPrChange",
    "trPrChange",
    "sectPr",
];

fn level(t: &Tag) -> Option<u8> {
    t.get("val")?.parse().ok().map(|l: u8| l.min(8))
}

impl Word {
    /// Everything until the element we're in closes, or until the end.
    fn blocks(&mut self, x: &mut Xml) -> Result<Vec<Block>, Problem> {
        let (d, mut all) = (x.depth(), Vec::new());
        loop {
            match x.next()? {
                Node::Open(t) => match t.name() {
                    "p" => self.paragraph(x, &mut all)?,
                    "tbl" => {
                        let table = self.table(x)?;
                        all.push(table);
                    }
                    n if SKIP.contains(&n) => x.skip()?,
                    _ => {}
                },
                Node::Close(at) if at < d => return Ok(all),
                Node::End => return Ok(all),
                _ => {}
            }
        }
    }

    fn paragraph(&mut self, x: &mut Xml, all: &mut Vec<Block>) -> Result<(), Problem> {
        let d = x.depth();
        self.room.take(40)?;
        let mut own = Style::default();
        let mut style = Style::default();
        let (mut runs, mut after) = (Vec::new(), Vec::new());
        let mut run = Run::default();
        let (mut text, mut link) = (false, None::<(usize, Option<String>)>);
        loop {
            let at = x.depth();
            match x.next()? {
                Node::Open(t) => match t.name() {
                    "pStyle" => style = self.style(&t.get("val").unwrap_or_default()),
                    "outlineLvl" => {
                        own.heading = t.get("val").and_then(|v| v.parse().ok()).map(|l: u8| {
                            // 9 means text
                            if l < 9 { l + 1 } else { 0 }
                        })
                    }
                    "numId" => own.list = t.get("val"),
                    "ilvl" => own.depth = level(&t),
                    "r" => {
                        run = Run {
                            bold: style.bold.unwrap_or(false),
                            italic: style.italic.unwrap_or(false),
                            link: link.as_ref().and_then(|l| l.1.clone()),
                            ..Run::default()
                        }
                    }
                    "rStyle" => {
                        let s = self.style(&t.get("val").unwrap_or_default());
                        run.bold = s.bold.unwrap_or(run.bold);
                        run.italic = s.italic.unwrap_or(run.italic);
                    }
                    "b" => run.bold = t.on(),
                    "i" => run.italic = t.on(),
                    "t" => text = true,
                    "tab" if at > d => self.push(&mut runs, &run, "\t")?,
                    "br" | "cr" => self.push(&mut runs, &run, "\n")?,
                    "noBreakHyphen" => self.push(&mut runs, &run, "-")?,
                    "hyperlink" => {
                        let to = t.rel().and_then(|id| self.rels.get(&id));
                        link = Some((at, to.map(|r| r.target.clone())));
                    }
                    // A box with text inside this paragraph
                    "txbxContent" => after.append(&mut self.blocks(x)?),
                    // The places of tabs, which have the same name as a tab in the text
                    "tabs" => x.skip()?,
                    n if SKIP.contains(&n) => x.skip()?,
                    _ => {}
                },
                Node::Text(t) if text => self.push(&mut runs, &run, &t)?,
                Node::Close(now) => {
                    text = false;
                    if link.as_ref().is_some_and(|l| now <= l.0) {
                        link = None;
                    }
                    if now < d {
                        break;
                    }
                }
                Node::End => break,
                _ => {}
            }
        }
        let heading = own.heading.or(style.heading).filter(|&h| h > 0);
        // "0" takes a paragraph out of the list its style puts it in
        let list = own.list.or(style.list).filter(|l| l != "0");
        let depth = own.depth.or(style.depth).unwrap_or(0);
        if !empty(&runs) {
            trim(&mut runs);
            let mark = match &list {
                Some(list) => self.lists.mark(list, depth),
                None => None,
            };
            self.room.take(64 + mark.as_ref().map_or(0, String::len))?;
            all.push(match (heading, list) {
                (Some(level), _) => Block::Heading {
                    level: level.min(9),
                    mark,
                    runs,
                },
                (None, Some(_)) => Block::Item {
                    level: depth,
                    mark,
                    runs,
                },
                (None, None) => Block::Paragraph { runs },
            });
        }
        all.append(&mut after);
        Ok(())
    }

    fn push(&mut self, runs: &mut Vec<Run>, like: &Run, text: &str) -> Result<(), Problem> {
        push(&mut self.room, runs, like, text)
    }

    fn table(&mut self, x: &mut Xml) -> Result<Block, Problem> {
        let d = x.depth();
        let mut rows: Vec<Row> = Vec::new();
        loop {
            match x.next()? {
                Node::Open(t) => match t.name() {
                    "tr" => {
                        self.room.take(64)?;
                        rows.push(Row::default());
                    }
                    "tc" => {
                        let blocks = self.blocks_of_cell(x)?;
                        if let Some(row) = rows.last_mut() {
                            row.cells.push(blocks);
                        }
                    }
                    n if SKIP.contains(&n) => x.skip()?,
                    _ => {}
                },
                Node::Close(at) if at < d => break,
                Node::End => break,
                _ => {}
            }
        }
        Ok(Block::Table { rows })
    }

    fn blocks_of_cell(&mut self, x: &mut Xml) -> Result<TableCell, Problem> {
        let (d, mut wide, mut all) = (x.depth(), 1, Vec::new());
        self.room.take(64)?;
        loop {
            match x.next()? {
                Node::Open(t) => match t.name() {
                    "gridSpan" => {
                        wide = t.get("val").and_then(|v| v.parse().ok()).unwrap_or(1);
                    }
                    "p" => self.paragraph(x, &mut all)?,
                    "tbl" => {
                        let table = self.table(x)?;
                        all.push(table);
                    }
                    n if SKIP.contains(&n) => x.skip()?,
                    _ => {}
                },
                Node::Close(at) if at < d => break,
                Node::End => break,
                _ => {}
            }
        }
        Ok(TableCell {
            runs: self.flat(all)?,
            // Word stops at 63
            wide: wide.clamp(1, 63),
        })
    }

    /// The blocks in a cell as one text. A list keeps its numbers, a table in a cell becomes lines.
    fn flat(&mut self, blocks: Vec<Block>) -> Result<Vec<Run>, Problem> {
        let mut all: Vec<Run> = Vec::new();
        let plain = Run::default();
        for b in blocks {
            if !all.is_empty() {
                self.push(&mut all, &plain, "\n")?;
            }
            match b {
                Block::Table { rows } => {
                    for (i, row) in rows.into_iter().enumerate() {
                        for (j, cell) in row.cells.into_iter().enumerate() {
                            let between = if j > 0 { "\t" } else { "\n" };
                            if i + j > 0 {
                                self.push(&mut all, &plain, between)?;
                            }
                            all.extend(cell.runs);
                        }
                    }
                }
                Block::Item { mark, runs, .. } => {
                    self.push(&mut all, &plain, mark.as_deref().unwrap_or("•"))?;
                    self.push(&mut all, &plain, " ")?;
                    all.extend(runs);
                }
                Block::Heading { runs, .. }
                | Block::Paragraph { runs }
                | Block::Code { runs }
                | Block::Note { runs, .. } => all.extend(runs),
            }
        }
        Ok(all)
    }

    fn notes(&mut self, mut x: Xml, all: &mut Vec<Block>) -> Result<(), Problem> {
        let mut number = 0;
        loop {
            match x.next()? {
                // The ones with a type are the lines above the notes
                Node::Open(t)
                    if matches!(t.name(), "footnote" | "endnote") && t.get("type").is_none() =>
                {
                    number += 1;
                    let blocks = self.blocks(&mut x)?;
                    let runs = self.flat(blocks)?;
                    if !empty(&runs) {
                        let mark = number.to_string();
                        all.push(Block::Note { mark, runs });
                    }
                }
                Node::End => return Ok(()),
                _ => {}
            }
        }
    }

    fn styles(&mut self, mut x: Xml) -> Result<(), Problem> {
        let mut id = None;
        let mut s = Style::default();
        loop {
            match x.next()? {
                Node::Open(t) => match t.name() {
                    "style" => {
                        self.room.take(200)?;
                        id = t.get("styleId");
                        s = Style::default();
                    }
                    "name" => {
                        // Names stay English in the file, in every language of Word
                        let name = t.get("val").unwrap_or_default().to_lowercase();
                        s.heading = match name.strip_prefix("heading ") {
                            Some(n) => n.parse().ok().filter(|n| (1..=9).contains(n)),
                            None => (name == "title").then_some(1),
                        }
                        .or(s.heading);
                    }
                    "basedOn" => s.based = t.get("val"),
                    "outlineLvl" => {
                        s.heading = s.heading.or(level(&t).filter(|&l| l < 8).map(|l| l + 1));
                    }
                    "numId" => s.list = t.get("val"),
                    "ilvl" => s.depth = level(&t),
                    "b" => s.bold = Some(t.on()),
                    "i" => s.italic = Some(t.on()),
                    // Looks of the first row of a table and so on
                    "tblStylePr" | "pPrChange" | "rPrChange" => x.skip()?,
                    _ => {}
                },
                Node::Close(1) => {
                    if let Some(id) = id.take() {
                        self.styles.insert(id, std::mem::take(&mut s));
                    }
                }
                Node::End => break,
                _ => {}
            }
        }
        Ok(())
    }

    /// With what it takes over from the styles below it.
    fn style(&self, id: &str) -> Style {
        let mut s = Style::default();
        let mut next = self.styles.get(id);
        // A circle of styles ends here too
        for _ in 0..12 {
            let Some(n) = next else { break };
            s.heading = s.heading.or(n.heading);
            s.bold = s.bold.or(n.bold);
            s.italic = s.italic.or(n.italic);
            s.list = s.list.or_else(|| n.list.clone());
            s.depth = s.depth.or(n.depth);
            next = n.based.as_ref().and_then(|b| self.styles.get(b));
        }
        if s.heading.is_some() {
            // The whole heading is bold already
            (s.bold, s.italic) = (None, None);
        }
        s
    }

    fn numbering(&mut self, mut x: Xml) -> Result<(), Problem> {
        let mut list = String::new();
        let (mut num, mut at) = (None, 0);
        loop {
            match x.next()? {
                Node::Open(t) => match t.name() {
                    "abstractNum" => {
                        self.room.take(1000)?;
                        num = None;
                        list = t.get("abstractNumId").unwrap_or_default();
                        self.lists.levels.entry(list.clone()).or_default();
                    }
                    "num" => {
                        self.room.take(200)?;
                        num = t.get("numId");
                    }
                    "abstractNumId" => {
                        if let Some(n) = &num {
                            let to = (t.get("val").unwrap_or_default(), [None; 9]);
                            self.lists.nums.insert(n.clone(), to);
                        }
                    }
                    "lvl" | "lvlOverride" => {
                        let l = t.get("ilvl").and_then(|v| v.parse().ok());
                        at = l.unwrap_or(0usize).min(8);
                    }
                    "startOverride" => {
                        let to = num.as_ref().and_then(|n| self.lists.nums.get_mut(n));
                        if let Some((_, first)) = to {
                            first[at] = t.get("val").and_then(|v| v.parse().ok());
                        }
                    }
                    name @ ("start" | "numFmt" | "lvlText") if num.is_none() => {
                        let value = t.get("val").unwrap_or_default();
                        if let Some(l) = self.lists.levels.get_mut(&list) {
                            match name {
                                "start" => l[at].start = value.parse().unwrap_or(1),
                                "numFmt" => l[at].format = value,
                                _ => l[at].text = value.chars().take(40).collect(),
                            }
                        }
                    }
                    _ => {}
                },
                Node::End => return Ok(()),
                _ => {}
            }
        }
    }
}

impl Lists {
    /// The number in front of the next line of this list.
    fn mark(&mut self, num: &str, depth: u8) -> Option<String> {
        let (list, first) = self.nums.get(num)?;
        let levels = self.levels.get(list)?;
        let depth = usize::from(depth).min(8);
        // With its own first number it counts alone, otherwise lists of the same kind go on
        let key = if first.iter().any(Option::is_some) {
            format!("{num} alone")
        } else {
            list.clone()
        };
        let at = self.at.entry(key).or_insert([0; 9]);
        let start = |l: usize| first[l].unwrap_or(levels[l].start);
        // 0 means "not begun", so we keep one more than the number
        let begin = start(depth).saturating_add(1);
        at[depth] = match at[depth] {
            0 => begin,
            n => n.saturating_add(1),
        };
        at[depth + 1..].fill(0);
        if matches!(levels[depth].format.as_str(), "bullet" | "none") {
            return None;
        }
        let mut mark = String::new();
        let mut text = levels[depth].text.chars();
        while let Some(c) = text.next() {
            let l = match c {
                '%' => text.next().and_then(|c| c.to_digit(10)).unwrap_or(0) as usize,
                _ => {
                    mark.push(c);
                    continue;
                }
            };
            if (1..=9).contains(&l) {
                let n = if at[l - 1] == 0 {
                    start(l - 1)
                } else {
                    at[l - 1] - 1
                };
                mark.push_str(&count(n, &levels[l - 1].format));
            }
        }
        Some(mark).filter(|m| !m.is_empty())
    }
}

/// A number as a letter or in Roman.
fn count(n: u32, format: &str) -> String {
    let small = match format {
        "lowerLetter" | "upperLetter" if (1..=780).contains(&n) => {
            let letter = char::from(b'a' + ((n - 1) % 26) as u8);
            // After z comes aa, then bb
            letter.to_string().repeat(((n - 1) / 26 + 1) as usize)
        }
        "lowerRoman" | "upperRoman" if (1..=3999).contains(&n) => {
            let (mut left, mut s) = (n, String::new());
            for (worth, sign) in [
                (1000, "m"),
                (900, "cm"),
                (500, "d"),
                (400, "cd"),
                (100, "c"),
                (90, "xc"),
                (50, "l"),
                (40, "xl"),
                (10, "x"),
                (9, "ix"),
                (5, "v"),
                (4, "iv"),
                (1, "i"),
            ] {
                while left >= worth {
                    s.push_str(sign);
                    left -= worth;
                }
            }
            s
        }
        "decimalZero" => format!("{n:02}"),
        _ => n.to_string(),
    };
    if format.starts_with("upper") {
        small.to_uppercase()
    } else {
        small
    }
}

/// Adds text, to the last run if that looks the same. Word cuts sentences in many pieces.
pub fn push(room: &mut Room, runs: &mut Vec<Run>, like: &Run, text: &str) -> Result<(), Problem> {
    if text.is_empty() {
        return Ok(());
    }
    room.take(text.len())?;
    match runs.last_mut() {
        Some(r) if (r.bold, r.italic, &r.link) == (like.bold, like.italic, &like.link) => {
            r.text.push_str(text);
        }
        _ => {
            room.take(80 + like.link.as_ref().map_or(0, String::len))?;
            runs.push(Run {
                text: text.to_string(),
                ..like.clone()
            });
        }
    }
    Ok(())
}

pub fn empty(runs: &[Run]) -> bool {
    runs.iter().all(|r| r.text.trim().is_empty())
}

/// White space at both ends of a paragraph is layout, not text.
pub fn trim(runs: &mut Vec<Run>) {
    while let Some(r) = runs.last_mut() {
        r.text.truncate(r.text.trim_end().len());
        if !r.text.is_empty() {
            break;
        }
        runs.pop();
    }
    let blank = runs.iter().take_while(|r| r.text.trim().is_empty()).count();
    runs.drain(..blank);
    if let Some(r) = runs.first_mut() {
        r.text = r.text.trim_start().to_string();
    }
}
