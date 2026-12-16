//! Excel.

use crate::format::Format;
use crate::package::{Node, Package, Xml};
use crate::{CELLS, Cell, Document, Room, Sheet, Worth, broken, calc, format, formula};
use protocol::Problem;
use std::collections::HashMap;

/// `None` is a file without anything in it.
pub fn read(p: Option<&mut Package>) -> Result<Document, Problem> {
    let all = Most {
        rows: u32::MAX,
        cells: usize::MAX,
    };
    let sheets = first(p, all)?.0;
    Ok(Document::Sheets { sheets })
}

/// Where reading stops.
#[derive(Clone, Copy)]
pub struct Most {
    /// Of each sheet.
    pub rows: u32,
    /// Of all sheets together.
    pub cells: usize,
}

/// The first part of every sheet, so that a file with a million rows can be read too. `rows` of a sheet is then still how
/// many there are, as far as the file says. The second one: for every sheet whether there is more than its cells here.
pub fn first(p: Option<&mut Package>, most: Most) -> Result<(Vec<Sheet>, Vec<bool>), Problem> {
    let Some(p) = p else {
        return Ok(Default::default());
    };
    let main = p.main()?;
    let rels = p.rels(&main)?;
    let mut room = Room::new(CELLS);
    let (mut list, mut from_1904) = (Vec::new(), false);
    let mut x = p.xml(&main)?.ok_or_else(|| broken("no workbook"))?;
    loop {
        match x.next()? {
            Node::Open(t) if t.name() == "workbookPr" => {
                from_1904 = t.get("date1904").is_some_and(|d| d == "1" || d == "true");
            }
            Node::Open(t) if t.name() == "sheet" => {
                room.take(1000)?;
                let sheet = Sheet {
                    name: t.get("name").unwrap_or_default(),
                    hidden: t.get("state").is_some_and(|s| s != "visible"),
                    ..Sheet::default()
                };
                let rel = t.rel().and_then(|id| rels.get(&id));
                // Others are charts that fill a whole sheet
                if let Some(rel) = rel.filter(|r| r.kind == "worksheet") {
                    list.push((sheet, rel.target.clone()));
                }
            }
            Node::End => break,
            _ => {}
        }
    }
    drop(x);
    let part = |kind: &str| {
        let found = rels.values().find(|r| r.kind == kind);
        found.map_or(String::new(), |r| r.target.clone())
    };
    let looks = match p.xml(&part("styles"))? {
        Some(x) => looks(x, &mut room)?,
        None => Looks {
            formats: vec![Format::new("")],
            cells: Vec::new(),
        },
    };
    let texts = match p.xml(&part("sharedStrings"))? {
        Some(x) => texts(x, &mut room)?,
        None => Vec::new(),
    };
    let (mut sheets, mut styles, mut cut) = (Vec::new(), Vec::new(), Vec::new());
    let mut left = most.cells;
    for (mut sheet, part) in list {
        if left == 0 {
            sheets.push(sheet);
            styles.push(Vec::new());
            cut.push(true);
            continue;
        }
        let x = p.xml(&part)?.ok_or_else(|| broken(&part))?;
        let mut reader = Reader {
            texts: &texts,
            looks: &looks,
            from_1904,
            room: &mut room,
            styles: Vec::new(),
            most: Most {
                cells: left,
                ..most
            },
            stopped: false,
        };
        reader.sheet(x, &mut sheet)?;
        cut.push(reader.stopped);
        left = left.saturating_sub(sheet.cells.len());
        styles.push(reader.styles);
        sheets.push(sheet);
    }
    // A sum over rows that weren't read would be wrong
    if !cut.contains(&true) {
        calc::fill(&mut sheets, |s, c, n| {
            looks.of(styles[s][c]).0.number(n, from_1904)
        });
    }
    Ok((sheets, cut))
}

/// Texts that cells share, by number.
fn texts(mut x: Xml, room: &mut Room) -> Result<Vec<String>, Problem> {
    let (mut all, mut text) = (Vec::new(), false);
    loop {
        match x.next()? {
            Node::Open(t) => match t.name() {
                "si" => {
                    room.take(24)?;
                    all.push(String::new());
                }
                "t" => text = true,
                // How to say it in Japanese
                "rPh" => x.skip()?,
                _ => {}
            },
            Node::Text(t) if text => {
                room.take(t.len())?;
                if let Some(last) = all.last_mut() {
                    last.push_str(&t);
                }
            }
            Node::Close(_) => text = false,
            Node::End => return Ok(all),
            _ => {}
        }
    }
}

/// How cells look: the format of their number, and if they're bold.
struct Looks {
    /// The first one is for cells without a look.
    formats: Vec<Format>,
    /// Place in `formats`, and bold.
    cells: Vec<(usize, bool)>,
}

impl Looks {
    fn of(&self, style: u32) -> (&Format, bool) {
        let cell = self.cells.get(style as usize).copied();
        let (format, bold) = cell.unwrap_or_default();
        (&self.formats[format], bold)
    }
}

fn looks(mut x: Xml, room: &mut Room) -> Result<Looks, Problem> {
    let mut codes = HashMap::new();
    let mut xfs: Vec<(u32, bool)> = Vec::new();
    let (mut fonts, mut place) = (Vec::new(), "");
    loop {
        match x.next()? {
            Node::Open(t) => {
                let id = |key: &str| t.get(key).and_then(|v| v.parse::<u32>().ok());
                match t.name() {
                    "fonts" => place = "fonts",
                    "cellXfs" => place = "cells",
                    "numFmts" => place = "formats",
                    "cellStyleXfs" | "dxfs" | "cellStyles" => place = "",
                    // The same numbers come back in "dxfs", for looks that depend on a value
                    "numFmt" if place == "formats" => {
                        let code = t.get("formatCode").unwrap_or_default();
                        room.take(100 + code.len())?;
                        codes.insert(id("numFmtId").unwrap_or(0), code);
                    }
                    "font" if place == "fonts" => {
                        room.take(1)?;
                        fonts.push(false);
                    }
                    "b" if place == "fonts" => {
                        if let Some(f) = fonts.last_mut() {
                            *f = t.on();
                        }
                    }
                    "xf" if place == "cells" => {
                        room.take(8)?;
                        let font = id("fontId").and_then(|f| fonts.get(f as usize));
                        let bold = font.copied().unwrap_or(false);
                        xfs.push((id("numFmtId").unwrap_or(0), bold));
                    }
                    _ => {}
                }
            }
            Node::End => break,
            _ => {}
        }
    }
    // Every format that is used, read once
    let mut formats = vec![Format::new("")];
    let mut places = HashMap::from([(0, 0)]);
    let mut cells = Vec::new();
    for (id, bold) in xfs {
        let place = match places.get(&id) {
            Some(p) => *p,
            None => {
                room.take(5000)?;
                let code = codes.get(&id).map_or(format::built_in(id), |c| c);
                formats.push(Format::new(code));
                places.insert(id, formats.len() - 1);
                formats.len() - 1
            }
        };
        cells.push((place, bold));
    }
    Ok(Looks { formats, cells })
}

struct Reader<'a> {
    texts: &'a [String],
    looks: &'a Looks,
    from_1904: bool,
    room: &'a mut Room,
    /// The look of every cell we keep, in the same order.
    styles: Vec<u32>,
    most: Most,
    /// There is more in the sheet than was read.
    stopped: bool,
}

/// A cell as it's in the file.
#[derive(Default)]
struct Raw {
    row: u32,
    col: u32,
    kind: String,
    style: u32,
    value: Option<String>,
    formula: Option<String>,
    /// Cells under each other mostly share one formula: the first has the text, the others only this number.
    shared: Option<String>,
}

impl Reader<'_> {
    fn sheet(&mut self, mut x: Xml, sheet: &mut Sheet) -> Result<(), Problem> {
        let mut shared: HashMap<String, (String, u32, u32)> = HashMap::new();
        let (mut row, mut col) = (0u32, 0u32);
        let mut raw = Raw::default();
        let mut into = ' ';
        // What the file itself says about its size. Only used when we stop before the end
        let mut said = (0, 0);
        loop {
            match x.next()? {
                Node::Open(t) => match t.name() {
                    "dimension" => {
                        let end = t.get("ref");
                        let end = end.as_deref().and_then(|r| r.rsplit(':').next());
                        let end = end.and_then(formula::place);
                        said = end.and_then(|p| p.row.zip(p.col)).unwrap_or_default();
                    }
                    "row" => {
                        let r = t.get("r").and_then(|r| r.parse().ok());
                        row = r.unwrap_or(row.saturating_add(1));
                        col = 0;
                    }
                    "c" => {
                        // Most files say the place of every cell, but they don't have to
                        let place = t.get("r").and_then(|r| formula::place(&r));
                        let place = place.and_then(|p| p.row.zip(p.col));
                        (row, col) = place.unwrap_or((row, col.saturating_add(1)));
                        if !(1..=formula::MAX_ROW).contains(&row) || col > formula::MAX_COL {
                            return Err(broken("a cell outside the sheet"));
                        }
                        if row > self.most.rows || sheet.cells.len() >= self.most.cells {
                            self.stopped = true;
                            break;
                        }
                        raw = Raw {
                            row,
                            col,
                            kind: t.get("t").unwrap_or_default(),
                            style: t.get("s").and_then(|s| s.parse().ok()).unwrap_or(0),
                            ..Raw::default()
                        };
                    }
                    "v" => {
                        into = 'v';
                        raw.value.get_or_insert_default();
                    }
                    "t" if raw.kind == "inlineStr" => {
                        into = 'v';
                        raw.value.get_or_insert_default();
                    }
                    "f" => {
                        into = 'f';
                        raw.formula = Some(String::new());
                        raw.shared = t
                            .get("t")
                            .filter(|t| t == "shared")
                            .and_then(|_| t.get("si"));
                    }
                    "rPh" => x.skip()?,
                    // Rules for colours and lists have formulas too
                    "sheetData" | "worksheet" | "is" | "r" => {}
                    _ => into = ' ',
                },
                Node::Text(t) => {
                    let to = match into {
                        'v' => &mut raw.value,
                        'f' => &mut raw.formula,
                        _ => continue,
                    };
                    // What we keep is paid for later. This is for one cell with endless text
                    let to = to.get_or_insert_default();
                    if to.len() + t.len() > 1 << 20 {
                        return Err(broken("a cell with more text than Excel allows"));
                    }
                    to.push_str(&t);
                }
                // worksheet, sheetData, row: we're now behind a cell
                Node::Close(3) if raw.row > 0 => {
                    let raw = std::mem::take(&mut raw);
                    self.cell(raw, &mut shared, sheet)?;
                    into = ' ';
                }
                Node::Close(_) => into = ' ',
                Node::End => break,
            }
        }
        // Nearly always sorted already
        let sorted = sheet
            .cells
            .is_sorted_by(|a, b| (a.row, a.col) < (b.row, b.col));
        if !sorted {
            // With two cells in one place, Excel could show another one than we do
            return Err(broken("cells in a strange order"));
        }
        sheet.rows = sheet.cells.last().map_or(0, |c| c.row);
        sheet.cols = sheet.cells.iter().map(|c| c.col).max().unwrap_or(0);
        if self.stopped {
            sheet.rows = sheet.rows.max(said.0).min(formula::MAX_ROW);
            sheet.cols = sheet.cols.max(said.1).min(formula::MAX_COL);
        }
        Ok(())
    }

    fn cell(
        &mut self,
        raw: Raw,
        shared: &mut HashMap<String, (String, u32, u32)>,
        sheet: &mut Sheet,
    ) -> Result<(), Problem> {
        // Excel stops at 8,192 letters
        if raw.formula.as_ref().is_some_and(|f| f.len() > 1 << 15) {
            return Err(broken("a formula that is too long"));
        }
        let formula = match (raw.formula, raw.shared) {
            (Some(f), Some(si)) if !f.is_empty() => {
                self.room.take(f.len() + si.len() + 100)?;
                shared.insert(si, (f.clone(), raw.row, raw.col));
                Some(f)
            }
            (Some(_), Some(si)) => match shared.get(&si) {
                Some((f, row, col)) => {
                    // This costs time too, so a long one can't be in there too often
                    self.room.take(3 * f.len())?;
                    let down = i64::from(raw.row) - i64::from(*row);
                    let right = i64::from(raw.col) - i64::from(*col);
                    Some(formula::shift(f, down, right))
                }
                None => None,
            },
            (f, _) => f.filter(|f| !f.is_empty()),
        };
        let (format, bold) = self.looks.of(raw.style);
        let value = raw.value.unwrap_or_default();
        let (mut number, mut worth) = (None, Worth::File);
        let shown = match raw.kind.as_str() {
            "s" => {
                let text = value
                    .trim()
                    .parse()
                    .ok()
                    .and_then(|i: usize| self.texts.get(i));
                let text = text.ok_or_else(|| broken("a cell without its text"))?;
                self.room.take(text.len())?;
                format.text(text)
            }
            "str" | "inlineStr" => format.text(&value),
            "b" => if value.trim() == "1" { "TRUE" } else { "FALSE" }.into(),
            "e" | "d" => value,
            _ => {
                let n = value.trim().parse().ok().filter(|n: &f64| n.is_finite());
                number = n;
                match n {
                    Some(n) => format.number(n, self.from_1904),
                    None => {
                        if value.trim().is_empty() && formula.is_some() {
                            worth = Worth::Unknown;
                        }
                        value.trim().to_string()
                    }
                }
            }
        };
        if shown.is_empty() && number.is_none() && formula.is_none() {
            return Ok(());
        }
        self.room
            .take(size_of::<Cell>() + 20 + shown.len() + formula.as_ref().map_or(0, String::len))?;
        self.styles.push(raw.style);
        sheet.cells.push(Cell {
            row: raw.row,
            col: raw.col,
            shown,
            number,
            formula,
            bold,
            worth,
        });
        Ok(())
    }
}
