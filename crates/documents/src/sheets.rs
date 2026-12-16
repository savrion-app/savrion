//! Compares sheets. First it finds which rows and columns belong together, so that one new row at the top doesn't make
//! every cell below it a change.

use crate::diff::{align, gaps, hash, pair};
use crate::formula::{self, Place};
use crate::words::Bag;
use crate::{Cell, CellChange, Edit, Sheet, SheetChange, Why, Worth};
use std::collections::{BTreeMap, HashMap, HashSet};

/// By the old name of a sheet: its new name, and where its rows and columns are now.
type Sheets = HashMap<String, (String, Moves)>;

pub fn compare(old: &[Sheet], new: &[Sheet]) -> Vec<SheetChange> {
    let mut left: Vec<usize> = (0..old.len()).collect();
    let mut from: Vec<Option<usize>> = Vec::new();
    for n in new {
        let at = left.iter().position(|&i| old[i].name == n.name);
        from.push(at.map(|at| left.remove(at)));
    }
    // With another name but mostly the same cells, it's the same sheet
    let bag = |s: &Sheet| Bag::new(s.cells.iter().map(|c| (hash(&c.shown), 1)));
    let mut bags: Vec<Bag> = left.iter().map(|&i| bag(&old[i])).collect();
    for (f, n) in from.iter_mut().zip(new).filter(|(f, _)| f.is_none()) {
        let new = bag(n);
        let score = bags.iter().map(|b| b.alike(&new)).enumerate();
        let best = score.max_by(|x, y| x.1.total_cmp(&y.1));
        if let Some((at, _)) = best.filter(|b| b.1 > 0.0) {
            bags.remove(at);
            *f = Some(left.remove(at));
        }
    }
    let mut moves = Sheets::new();
    for (f, n) in from.iter().zip(new) {
        if let Some(i) = *f {
            let now = (n.name.clone(), Moves::find(&old[i], n));
            moves.insert(old[i].name.clone(), now);
        }
    }
    let mut all = Vec::new();
    for (f, n) in from.iter().zip(new) {
        let change = match f {
            Some(i) => one(&old[*i], n, &moves),
            None => whole(n, Some(Edit::Added)),
        };
        if count(&change) > 0 || change.unknown > 0 {
            all.push(change);
        }
    }
    let gone = |&i: &usize| whole(&old[i], Some(Edit::Removed));
    all.extend(left.iter().map(gone));
    all
}

/// Every cell counts. Of new and removed rows and columns only the empty ones do, because others have cells.
pub fn count(s: &SheetChange) -> u32 {
    let empty = |all: &[u32], used: HashSet<u32>| all.iter().filter(|n| !used.contains(n)).count();
    let old = || s.cells.iter().filter_map(|c| c.old.as_ref());
    let new = || s.cells.iter().filter_map(|c| c.new.as_ref());
    let lines = empty(&s.rows_added, new().map(|c| c.row).collect())
        + empty(&s.rows_removed, old().map(|c| c.row).collect())
        + empty(&s.cols_added, new().map(|c| c.col).collect())
        + empty(&s.cols_removed, old().map(|c| c.col).collect());
    let itself = [s.was.is_some(), s.edit.is_some(), s.hidden_changed];
    let itself = itself.into_iter().filter(|b| *b).count();
    (s.cells.len() + lines + itself) as u32
}

fn whole(s: &Sheet, edit: Option<Edit>) -> SheetChange {
    SheetChange {
        name: s.name.clone(),
        was: None,
        edit,
        hidden_changed: false,
        rows_added: Vec::new(),
        rows_removed: Vec::new(),
        cols_added: Vec::new(),
        cols_removed: Vec::new(),
        cells: Vec::new(),
        unknown: 0,
    }
}

/// Where the rows or columns of the old sheet are now.
#[derive(Default)]
struct Line {
    /// Old and new numbers, both going up.
    pairs: Vec<(u32, u32)>,
    added: Vec<u32>,
    removed: Vec<u32>,
}

struct Moves {
    rows: Line,
    cols: Line,
}

/// A row or a column that has cells.
struct Part {
    at: u32,
    key: u64,
    bag: Bag,
    /// What it's about, or 0.
    name: u64,
}

impl Part {
    fn new(at: u32, words: Vec<u64>, name: u64) -> Part {
        Part {
            at,
            key: hash(&words),
            bag: Bag::new(words.into_iter().map(|w| (w, 1))),
            name,
        }
    }
}

impl Line {
    /// None: it's gone.
    fn now(&self, at: u32) -> Option<u32> {
        let i = self.pairs.partition_point(|p| p.0 <= at);
        match i.checked_sub(1).map(|i| self.pairs[i]) {
            Some((old, new)) if old == at => Some(new),
            _ if self.removed.binary_search(&at).is_ok() => None,
            // An empty one moves along with the one before it
            Some((old, new)) => Some(at - old + new),
            None => Some(at),
        }
    }

    fn still(&self) -> bool {
        self.pairs.iter().all(|p| p.0 == p.1)
    }

    fn find(old: &[Part], new: &[Part]) -> Line {
        let keys = |all: &[Part]| all.iter().map(|p| p.key).collect::<Vec<u64>>();
        let mut pairs = align(&keys(old), &keys(new));
        for (x, y) in gaps(&pairs.clone(), old.len(), new.len()) {
            let (a, b) = (&old[x.clone()], &new[y.clone()]);
            let mut found = pair(a.len(), b.len(), |i, j| {
                let name = a[i].name == b[j].name && a[i].name != 0;
                a[i].bag.alike(&b[j].bag) + if name { 1.0 } else { 0.0 }
            });
            // With nothing in common they're still the same row, with other values
            for (p, q) in gaps(&found.clone(), a.len(), b.len()) {
                found.extend(p.zip(q));
            }
            pairs.extend(found.iter().map(|p| (x.start + p.0, y.start + p.1)));
        }
        pairs.sort_unstable();
        let mut line = Line::default();
        for (x, y) in gaps(&pairs, old.len(), new.len()) {
            line.removed.extend(old[x].iter().map(|p| p.at));
            line.added.extend(new[y].iter().map(|p| p.at));
        }
        line.pairs = pairs.iter().map(|p| (old[p.0].at, new[p.1].at)).collect();
        line.empty_ones();
        line
    }

    /// Two rows that are further apart than they were, without new rows with cells between them, have new empty rows
    /// between them.
    fn empty_ones(&mut self) {
        let between = |all: &[u32], from: u32, to: u32| {
            let start = all.partition_point(|&a| a <= from);
            all.partition_point(|&a| a < to) as i64 - start as i64
        };
        let (mut added, mut removed) = (Vec::new(), Vec::new());
        let mut before = (0, 0);
        for &now in &self.pairs {
            let far = |from: u32, to: u32| i64::from(to) - i64::from(from);
            let more = (far(before.1, now.1) - between(&self.added, before.1, now.1))
                - (far(before.0, now.0) - between(&self.removed, before.0, now.0));
            let (used, to, from) = if more > 0 {
                (&self.added, &mut added, before.1)
            } else {
                (&self.removed, &mut removed, before.0)
            };
            let free = (from + 1..).filter(|n| used.binary_search(n).is_err());
            to.extend(free.take(more.unsigned_abs() as usize));
            before = now;
        }
        self.added.append(&mut added);
        self.added.sort_unstable();
        self.removed.append(&mut removed);
        self.removed.sort_unstable();
    }
}

/// What a cell says itself. Values that were calculated change by themselves, so there only the formula counts, without
/// the cells it points at.
fn says(c: &Cell) -> u64 {
    match &c.formula {
        Some(f) => hash(("=", formula::map(f, |_, _| None))),
        None => hash(&c.shown),
    }
}

impl Moves {
    fn find(old: &Sheet, new: &Sheet) -> Moves {
        let says = |s: &Sheet| s.cells.iter().map(says).collect::<Vec<u64>>();
        let (a, b) = (says(old), says(new));
        let cols = |s: &Sheet, says: &[u64]| -> Vec<Part> {
            let mut cols: BTreeMap<u32, Vec<u64>> = BTreeMap::new();
            for (c, w) in s.cells.iter().zip(says) {
                cols.entry(c.col).or_default().push(*w);
            }
            let part = |(at, words)| Part::new(at, words, 0);
            cols.into_iter().map(part).collect()
        };
        let cols = Line::find(&cols(old, &a), &cols(new, &b));
        let rows = |s: &Sheet, says: &[u64], col: &dyn Fn(u32) -> Option<u32>| -> Vec<Part> {
            let (mut at, mut all) = (0, Vec::new());
            for row in s.cells.chunk_by(|a, b| a.row == b.row) {
                let says = &says[at..at + row.len()];
                at += row.len();
                // Cells of a column that's new or gone don't make it another row
                let words = row.iter().zip(says);
                let words = words.filter_map(|(c, w)| Some(hash((col(c.col)?, w))));
                let text = row[0].number.is_none() && row[0].formula.is_none();
                let name = if text { says[0] } else { 0 };
                all.push(Part::new(row[0].row, words.collect(), name));
            }
            all
        };
        let stays = |c: u32| cols.added.binary_search(&c).is_err().then_some(c);
        Moves {
            rows: Line::find(&rows(old, &a, &|c| cols.now(c)), &rows(new, &b, &stays)),
            cols,
        }
    }
}

fn one(old: &Sheet, new: &Sheet, moves: &Sheets) -> SheetChange {
    let mut change = whole(new, None);
    change.was = (old.name != new.name).then(|| old.name.clone());
    change.hidden_changed = old.hidden != new.hidden;
    let Some((_, here)) = moves.get(&old.name) else {
        return change;
    };
    // Almost always nothing moved anywhere. Then formulas don't have to be cut in words
    let still = |(was, (name, m)): (&String, &(String, Moves))| {
        was == name && m.rows.still() && m.cols.still()
    };
    let still = moves.iter().all(still);
    let same_formula = |a: &str, b: &str| a == b || !still && moved(a, &old.name, moves) == b;

    let mut before: HashMap<(u32, u32), &Cell> = HashMap::new();
    let mut all: Vec<((u32, u32, bool), CellChange)> = Vec::new();
    let gone = |c: &Cell| CellChange {
        why: Why::Edited,
        old: Some(c.clone()),
        new: None,
    };
    for c in &old.cells {
        let (row, col) = (here.rows.now(c.row), here.cols.now(c.col));
        if let (Some(row), Some(col)) = (row, col) {
            before.insert((row, col), c);
        } else {
            let place = (row.unwrap_or(c.row), col.unwrap_or(c.col), false);
            all.push((place, gone(c)));
        }
    }
    for c in &new.cells {
        let is_new = here.rows.added.binary_search(&c.row).is_ok()
            || here.cols.added.binary_search(&c.col).is_ok();
        let old = match is_new {
            true => None,
            false => before.remove(&(c.row, c.col)),
        };
        let why = match old {
            None => Some(Why::Edited),
            Some(o) => why(o, c, same_formula, &mut change.unknown),
        };
        if let Some(why) = why {
            let change = CellChange {
                why,
                old: old.cloned(),
                new: Some(c.clone()),
            };
            all.push(((c.row, c.col, true), change));
        }
    }
    let rest = before.into_iter();
    all.extend(rest.map(|((row, col), c)| ((row, col, false), gone(c))));
    all.sort_by_key(|c| c.0);
    change.cells = all.into_iter().map(|c| c.1).collect();
    change.rows_added = here.rows.added.clone();
    change.rows_removed = here.rows.removed.clone();
    change.cols_added = here.cols.added.clone();
    change.cols_removed = here.cols.removed.clone();
    change
}

/// What a formula of the old sheet `own` would be now, if Excel had moved the rows and renamed the sheets.
fn moved(f: &str, own: &str, moves: &Sheets) -> String {
    let f = formula::map(f, |sheet, p| {
        let name = match sheet {
            None => Some(own.to_string()),
            Some(w) => formula::sheet_name(w),
        };
        let Some((_, m)) = name.and_then(|n| moves.get(&n)) else {
            return Some(p);
        };
        let now = |line: &Line, at: Option<u32>| match at {
            Some(at) => line.now(at).map(Some),
            None => Some(None),
        };
        Some(Place {
            row: now(&m.rows, p.row)?,
            col: now(&m.cols, p.col)?,
            ..p
        })
    });
    if !f.contains('!') {
        return f;
    }
    let words = formula::words(&f);
    let mut s = String::new();
    for (i, (_, text)) in words.iter().enumerate() {
        let is_sheet = words.get(i + 1).is_some_and(|w| w.1 == "!");
        let name = formula::sheet_name(text).filter(|_| is_sheet);
        match name.and_then(|n| Some((moves.get(&n)?, n))) {
            Some(((now, _), was)) if *now != was => s.push_str(&formula::written(now)),
            _ => s.push_str(text),
        }
    }
    s
}

/// None: nothing changed here.
fn why(
    old: &Cell,
    new: &Cell,
    same_formula: impl Fn(&str, &str) -> bool,
    unknown: &mut u32,
) -> Option<Why> {
    let ours = old.worth != Worth::File || new.worth != Worth::File;
    let same_value = match (old.number, new.number) {
        // Our own sums can differ from Excel's in the last digits
        (Some(a), Some(b)) if ours => (a - b).abs() <= a.abs().max(b.abs()) * 1e-9,
        (Some(a), Some(b)) => a == b,
        (None, None) => old.shown == new.shown,
        _ => false,
    };
    let edited = match (&old.formula, &new.formula) {
        (None, None) => !same_value,
        (Some(a), Some(b)) => !same_formula(a, b),
        _ => true,
    };
    if edited {
        return Some(Why::Edited);
    }
    if old.worth == Worth::Unknown {
        return None;
    }
    if new.worth == Worth::Unknown {
        *unknown += 1;
        return None;
    }
    if !same_value {
        return Some(Why::Calculated);
    }
    (old.shown != new.shown).then_some(Why::Look)
}
