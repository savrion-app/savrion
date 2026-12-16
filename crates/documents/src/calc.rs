//! Works out formulas that the file has no value for. Agents mostly change sheets with programs that can't calculate, and
//! then every total in the file is empty until Excel opens it. We only know the most used functions. Anything else stays
//! unknown: no value is better than a wrong one.

use crate::format;
use crate::formula::{self, Place, Word};
use crate::{Cell, Sheet, Worth};
use std::collections::HashMap;

/// Cells that we look at in one file. Far more than a normal file needs.
const MAX_WORK: usize = 20_000_000;
/// Cells that wait for others at the same time.
const MAX_WAIT: usize = 2_000_000;
/// Brackets inside each other.
const MAX_DEPTH: usize = 40;

#[derive(Debug, Clone, PartialEq)]
enum Value {
    Number(f64),
    Text(String),
    Yes(bool),
    Empty,
    /// Such as `#DIV/0!`.
    Error(String),
}

/// We can't know the value.
struct Unknown;

/// Sheet, first row and column, last row and column.
type Area = (usize, u32, u32, u32, u32);

struct Book<'a> {
    sheets: &'a mut [Sheet],
    /// Names in small letters.
    names: HashMap<String, usize>,
    work: usize,
}

/// `show` makes the text of a cell from its sheet, its place in the list and its new number.
pub fn fill(sheets: &mut [Sheet], show: impl Fn(usize, usize, f64) -> String) {
    let names = sheets.iter().enumerate();
    let names = names.map(|(i, s)| (s.name.to_lowercase(), i)).collect();
    // Cells we've begun with. One that's met again while it waits for itself goes round in a circle
    let mut begun: Vec<Vec<bool>> = sheets.iter().map(|s| vec![false; s.cells.len()]).collect();
    let mut book = Book {
        sheets,
        names,
        work: 0,
    };
    let mut stack = Vec::new();
    for s in 0..book.sheets.len() {
        for c in 0..book.sheets[s].cells.len() {
            stack.push((s, c));
            // Not a function that calls itself: a column can be a million cells that each need the one above
            while let Some(&(s, c)) = stack.last() {
                let cell = &book.sheets[s].cells[c];
                let Some(f) = cell
                    .formula
                    .clone()
                    .filter(|_| cell.worth == Worth::Unknown)
                else {
                    stack.pop();
                    continue;
                };
                if !begun[s][c] {
                    begun[s][c] = true;
                    let needs = book.needs(s, &f);
                    stack.extend(needs.into_iter().filter(|n| !begun[n.0][n.1]));
                    if stack.len() > MAX_WAIT {
                        return;
                    }
                    continue;
                }
                stack.pop();
                let Ok(value) = book.work_out(s, &f) else {
                    continue;
                };
                let cell = &mut book.sheets[s].cells[c];
                cell.worth = Worth::Ours;
                cell.shown = match value {
                    Value::Number(n) if !n.is_finite() => "#NUM!".into(),
                    Value::Number(_) | Value::Empty => {
                        let n = if let Value::Number(n) = value { n } else { 0.0 };
                        cell.number = Some(n);
                        show(s, c, n)
                    }
                    v => to_text(v),
                };
            }
        }
    }
}

impl Book<'_> {
    /// How many cells are in this area, as a part of the list. Between them are cells of other columns.
    fn rows(&mut self, a: Area) -> Result<std::ops::Range<usize>, Unknown> {
        let cells = &self.sheets[a.0].cells;
        let from = cells.partition_point(|c| (c.row, c.col) < (a.1, a.2));
        let to = cells.partition_point(|c| (c.row, c.col) <= (a.3, a.4));
        self.work += to - from + 1;
        if self.work > MAX_WORK {
            return Err(Unknown);
        }
        Ok(from..to)
    }

    /// Cells without a value yet that this formula uses.
    fn needs(&mut self, own: usize, f: &str) -> Vec<(usize, usize)> {
        let words = formula::words(f);
        let (mut all, mut i) = (Vec::new(), 0);
        while i < words.len() {
            let Some((area, used)) = self.area(own, &words[i..]) else {
                i += 1;
                continue;
            };
            i += used;
            for c in self.rows(area).unwrap_or_default() {
                let cell = &self.sheets[area.0].cells[c];
                if cell.worth == Worth::Unknown && (area.2..=area.4).contains(&cell.col) {
                    all.push((area.0, c));
                }
            }
        }
        all
    }

    /// One cell or a range at the start of these words, and how many words it has.
    fn area(&self, own: usize, words: &[(Word, &str)]) -> Option<(Area, usize)> {
        // In front of a cell can be the name of its sheet, which the cell knows too
        let named = words.first()?.0 == Word::Name && words.get(1)?.1 == "!";
        let front = if named { 2 } else { 0 };
        let words = &words[front..];
        let Word::Cell { sheet, place: a } = words.first()?.0 else {
            return None;
        };
        let sheet = match sheet {
            None => own,
            Some(w) => *self.names.get(&formula::sheet_name(w)?.to_lowercase())?,
        };
        let (b, used) = match words.get(1..3) {
            Some([(_, ":"), (Word::Cell { place, .. }, _)]) => (*place, front + 3),
            _ => (a, front + 1),
        };
        let ends = |pick: fn(&Place) -> Option<u32>, max| match (pick(&a), pick(&b)) {
            (Some(a), Some(b)) => (a.min(b), a.max(b)),
            _ => (1, max),
        };
        let (r1, r2) = ends(|p| p.row, formula::MAX_ROW);
        let (c1, c2) = ends(|p| p.col, formula::MAX_COL);
        Some(((sheet, r1, c1, r2, c2), used))
    }

    fn values(&mut self, area: Area) -> Result<Vec<Value>, Unknown> {
        let rows = self.rows(area)?;
        self.sheets[area.0].cells[rows]
            .iter()
            .filter(|c| (area.2..=area.4).contains(&c.col))
            .map(value)
            .collect()
    }

    fn work_out(&mut self, own: usize, f: &str) -> Result<Value, Unknown> {
        let words = formula::words(f);
        let mut line = Line {
            book: self,
            own,
            // For Excel a space between two areas has a meaning. Without it they're two values, and that's no formula
            words: words.into_iter().filter(|w| w.0 != Word::Space).collect(),
            at: 0,
            depth: 0,
        };
        let v = line.compare()?;
        if line.at == line.words.len() {
            Ok(v)
        } else {
            Err(Unknown)
        }
    }
}

fn value(c: &Cell) -> Result<Value, Unknown> {
    if c.worth == Worth::Unknown {
        return Err(Unknown);
    }
    Ok(match (c.number, c.shown.as_str()) {
        (Some(n), _) => Value::Number(n),
        (_, "TRUE") => Value::Yes(true),
        (_, "FALSE") => Value::Yes(false),
        (_, e) if ERRORS.contains(&e) => Value::Error(e.into()),
        (_, t) => Value::Text(t.into()),
    })
}

const ERRORS: [&str; 7] = [
    "#DIV/0!", "#N/A", "#NAME?", "#NULL!", "#NUM!", "#REF!", "#VALUE!",
];

fn error(e: &str) -> Value {
    Value::Error(e.into())
}

fn to_number(v: Value) -> Result<f64, Value> {
    match v {
        Value::Number(n) => Ok(n),
        Value::Yes(b) => Ok(f64::from(u8::from(b))),
        Value::Empty => Ok(0.0),
        Value::Text(t) => t.trim().parse().map_err(|_| error("#VALUE!")),
        e => Err(e),
    }
}

fn to_text(v: Value) -> String {
    match v {
        Value::Number(n) => format::general(n),
        Value::Yes(true) => "TRUE".into(),
        Value::Yes(false) => "FALSE".into(),
        Value::Empty => String::new(),
        Value::Text(t) | Value::Error(t) => t,
    }
}

/// Goes on with a number, or stops with the error that is there instead.
macro_rules! number {
    ($v:expr) => {
        match to_number($v) {
            Ok(n) => n,
            Err(e) => return Ok(e),
        }
    };
}

/// One formula while we read it, from left to right.
struct Line<'a, 'b, 'w> {
    book: &'a mut Book<'b>,
    own: usize,
    words: Vec<(Word<'w>, &'w str)>,
    at: usize,
    depth: usize,
}

impl Line<'_, '_, '_> {
    fn next_is(&mut self, sign: &str) -> bool {
        let yes = self.words.get(self.at).is_some_and(|w| w.1 == sign);
        self.at += usize::from(yes);
        yes
    }

    fn one_of(&mut self, signs: &[&'static str]) -> Option<&'static str> {
        signs.iter().copied().find(|s| self.next_is(s))
    }

    fn compare(&mut self) -> Result<Value, Unknown> {
        let mut a = self.join()?;
        while let Some(sign) = self.one_of(&["=", "<>", "<=", ">=", "<", ">"]) {
            let b = self.join()?;
            let order = match (&a, &b) {
                (Value::Error(_), _) => return Ok(a),
                (_, Value::Error(_)) => return Ok(b),
                (Value::Text(x), Value::Text(y)) => x.to_lowercase().cmp(&y.to_lowercase()),
                // Excel has rules for text next to numbers. Rare enough to leave alone
                (Value::Text(_), _) | (_, Value::Text(_)) => return Err(Unknown),
                _ => number!(a).partial_cmp(&number!(b)).ok_or(Unknown)?,
            };
            a = Value::Yes(match sign {
                "=" => order.is_eq(),
                "<>" => order.is_ne(),
                "<=" => order.is_le(),
                ">=" => order.is_ge(),
                "<" => order.is_lt(),
                _ => order.is_gt(),
            });
        }
        Ok(a)
    }

    fn join(&mut self) -> Result<Value, Unknown> {
        let mut a = self.sum()?;
        while self.next_is("&") {
            let b = self.sum()?;
            for v in [&a, &b] {
                if matches!(v, Value::Error(_)) {
                    return Ok(v.clone());
                }
            }
            let text = to_text(a) + &to_text(b);
            // More than a cell can hold
            if text.len() > 32_767 {
                return Err(Unknown);
            }
            a = Value::Text(text);
        }
        Ok(a)
    }

    fn sum(&mut self) -> Result<Value, Unknown> {
        let mut a = self.product()?;
        while let Some(sign) = self.one_of(&["+", "-"]) {
            let b = self.product()?;
            let (x, y) = (number!(a), number!(b));
            let n = if sign == "+" { x + y } else { x - y };
            // 0.3 - 0.2 - 0.1 is 0 in Excel
            let nothing = n.abs() < x.abs().max(y.abs()) * 1e-15;
            a = Value::Number(if nothing { 0.0 } else { n });
        }
        Ok(a)
    }

    fn product(&mut self) -> Result<Value, Unknown> {
        let mut a = self.power()?;
        while let Some(sign) = self.one_of(&["*", "/"]) {
            let b = self.power()?;
            let (x, y) = (number!(a), number!(b));
            a = match sign {
                "*" => Value::Number(x * y),
                _ if y == 0.0 => error("#DIV/0!"),
                _ => Value::Number(x / y),
            };
        }
        Ok(a)
    }

    fn power(&mut self) -> Result<Value, Unknown> {
        let mut a = self.single()?;
        while self.next_is("^") {
            let b = self.single()?;
            a = Value::Number(number!(a).powf(number!(b)));
        }
        Ok(a)
    }

    /// With the signs in front of it and % behind it. In Excel -2^2 is 4.
    fn single(&mut self) -> Result<Value, Unknown> {
        let (mut minus, mut any) = (false, false);
        while let Some(sign) = self.one_of(&["-", "+"]) {
            minus ^= sign == "-";
            any |= sign == "-";
        }
        let mut v = self.atom()?;
        while self.next_is("%") {
            v = Value::Number(number!(v) / 100.0);
        }
        if any {
            let n = number!(v);
            v = Value::Number(if minus { -n } else { n });
        }
        Ok(v)
    }

    fn atom(&mut self) -> Result<Value, Unknown> {
        if let Some((area, used)) = self.book.area(self.own, &self.words[self.at..]) {
            // What a range gives where one value is asked depends on where the formula stands
            if (area.1, area.2) != (area.3, area.4) {
                return Err(Unknown);
            }
            self.at += used;
            return Ok(self.book.values(area)?.pop().unwrap_or(Value::Empty));
        }
        let &(word, text) = self.words.get(self.at).ok_or(Unknown)?;
        self.at += 1;
        match word {
            Word::Number => text.parse().map(Value::Number).map_err(|_| Unknown),
            Word::Text => {
                let inside = text.strip_prefix('"').and_then(|t| t.strip_suffix('"'));
                Ok(Value::Text(inside.ok_or(Unknown)?.replace("\"\"", "\"")))
            }
            Word::Name if text.eq_ignore_ascii_case("true") => Ok(Value::Yes(true)),
            Word::Name if text.eq_ignore_ascii_case("false") => Ok(Value::Yes(false)),
            Word::Name if ERRORS.contains(&text) => Ok(error(text)),
            Word::Sign if text == "(" => {
                self.deeper()?;
                let v = self.compare()?;
                self.depth -= 1;
                if self.next_is(")") {
                    Ok(v)
                } else {
                    Err(Unknown)
                }
            }
            Word::Function => {
                self.deeper()?;
                self.at += 1;
                let given = self.given()?;
                self.depth -= 1;
                function(&text.to_ascii_uppercase(), &given)
            }
            _ => Err(Unknown),
        }
    }

    fn deeper(&mut self) -> Result<(), Unknown> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err(Unknown);
        }
        Ok(())
    }

    /// What's between the brackets of a function.
    fn given(&mut self) -> Result<Vec<Given>, Unknown> {
        let mut all = Vec::new();
        while !self.next_is(")") {
            if !all.is_empty() && !self.next_is(",") {
                return Err(Unknown);
            }
            let ends = |words: &[(Word, &str)]| words.first().is_some_and(|w| ",)".contains(w.1));
            let rest = &self.words[self.at..];
            let area = self.book.area(self.own, rest);
            all.push(match area.filter(|a| ends(&rest[a.1..])) {
                Some((area, used)) => {
                    self.at += used;
                    Given {
                        values: self.book.values(area)?,
                        bare: false,
                    }
                }
                None => Given {
                    values: vec![if ends(rest) {
                        Value::Empty
                    } else {
                        self.compare()?
                    }],
                    bare: true,
                },
            });
        }
        Ok(all)
    }
}

struct Given {
    values: Vec<Value>,
    /// Written in the formula itself, not in a cell.
    bare: bool,
}

fn function(name: &str, given: &[Given]) -> Result<Value, Unknown> {
    // For functions that want one value here
    let one = |i: usize| match given.get(i).map(|g| &g.values[..]) {
        Some([v]) => Ok(v.clone()),
        Some([]) => Ok(Value::Empty),
        _ => Err(Unknown),
    };
    match (name, given.len()) {
        ("IF", 2 | 3) => {
            let test = match one(0)? {
                Value::Text(_) => return Err(Unknown),
                v => number!(v),
            };
            return match given.len() {
                _ if test != 0.0 => one(1),
                3 => one(2),
                _ => Ok(Value::Yes(false)),
            };
        }
        ("IFERROR", 2) => {
            return match one(0)? {
                Value::Error(_) => one(1),
                v => Ok(v),
            };
        }
        ("COUNT" | "COUNTA", _) => {
            let all = name == "COUNTA";
            let counts = |v: &Value, bare: bool| match v {
                Value::Number(_) => true,
                Value::Empty => false,
                Value::Yes(_) => bare || all,
                _ => all,
            };
            let count = |g: &Given| g.values.iter().filter(|v| counts(v, g.bare)).count();
            return Ok(Value::Number(given.iter().map(count).sum::<usize>() as f64));
        }
        _ => {}
    }
    // Others can do something else with an error, so they may not get past here
    const KNOWN: [&str; 13] = [
        "SUM",
        "PRODUCT",
        "MIN",
        "MAX",
        "AVERAGE",
        "AND",
        "OR",
        "NOT",
        "ABS",
        "INT",
        "ROUND",
        "ROUNDUP",
        "ROUNDDOWN",
    ];
    if !KNOWN.contains(&name) {
        return Err(Unknown);
    }
    let mut values = given.iter().flat_map(|g| &g.values);
    if let Some(e) = values.find(|v| matches!(v, Value::Error(_))) {
        return Ok(e.clone());
    }
    if let ("ABS" | "INT" | "NOT", 1) = (name, given.len()) {
        let n = number!(one(0)?);
        return Ok(match name {
            "ABS" => Value::Number(n.abs()),
            "INT" => Value::Number(n.floor()),
            _ => Value::Yes(n == 0.0),
        });
    }
    if let ("ROUND" | "ROUNDUP" | "ROUNDDOWN", 2) = (name, given.len()) {
        let (x, places) = (number!(one(0)?), number!(one(1)?).trunc());
        if places.abs() > 15.0 {
            return Err(Unknown);
        }
        let by = 10f64.powi(places as i32);
        // 1.005 is a little less in the computer. 15 digits is what Excel knows
        let big = format!("{:.14e}", x.abs() * by);
        let big: f64 = big.parse().map_err(|_| Unknown)?;
        let big = match name {
            "ROUND" => big.round(),
            "ROUNDUP" => big.ceil(),
            _ => big.floor(),
        };
        return Ok(Value::Number((big / by).copysign(x)));
    }
    let logic = matches!(name, "AND" | "OR");
    let mut numbers = Vec::new();
    for g in given {
        for v in &g.values {
            match v {
                Value::Number(n) => numbers.push(*n),
                // In a cell, text and TRUE don't count in a sum
                v if g.bare => numbers.push(number!(v.clone())),
                Value::Yes(b) if logic => numbers.push(f64::from(u8::from(*b))),
                _ => {}
            }
        }
    }
    let all = numbers.iter().copied();
    Ok(match name {
        "SUM" => Value::Number(all.sum()),
        "PRODUCT" => Value::Number(all.reduce(|a, b| a * b).unwrap_or(0.0)),
        "MIN" => Value::Number(all.reduce(f64::min).unwrap_or(0.0)),
        "MAX" => Value::Number(all.reduce(f64::max).unwrap_or(0.0)),
        "AVERAGE" if numbers.is_empty() => error("#DIV/0!"),
        "AVERAGE" => Value::Number(all.sum::<f64>() / numbers.len() as f64),
        "AND" | "OR" if numbers.is_empty() => error("#VALUE!"),
        "AND" => Value::Yes(numbers.iter().all(|n| *n != 0.0)),
        "OR" => Value::Yes(numbers.iter().any(|n| *n != 0.0)),
        _ => return Err(Unknown),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cell(row: u32, col: u32, number: Option<f64>, shown: &str) -> Cell {
        Cell {
            row,
            col,
            number,
            shown: shown.into(),
            ..Cell::default()
        }
    }

    fn formula(row: u32, f: String) -> Cell {
        Cell {
            formula: Some(f),
            worth: Worth::Unknown,
            ..cell(row, 1, None, "")
        }
    }

    fn sheet(name: &str, cells: Vec<Cell>) -> Sheet {
        Sheet {
            name: name.into(),
            cells,
            ..Sheet::default()
        }
    }

    fn out(f: &str) -> String {
        let one = vec![
            cell(1, 1, Some(10.0), "10"),
            cell(1, 2, Some(2.5), "2.5"),
            cell(2, 1, None, "word"),
            cell(2, 2, None, "#N/A"),
            cell(3, 1, None, "TRUE"),
            formula(9, f.into()),
        ];
        let mut sheets = [
            sheet("One", one),
            sheet("My data", vec![cell(1, 1, Some(7.0), "7")]),
        ];
        fill(&mut sheets, |_, _, n| format::general(n));
        let c = &sheets[0].cells[5];
        match c.worth {
            Worth::Unknown => "?".into(),
            _ => c.shown.clone(),
        }
    }

    #[test]
    fn works_out_what_budgets_use() {
        for (f, want) in [
            ("A1*1.05", "10.5"),
            ("1+2*3", "7"),
            ("-2^2", "4"),
            ("2^3^2", "64"),
            ("(1+2)*3-4/2", "7"),
            ("10%*A1", "1"),
            ("SUM(A1:B1)", "12.5"),
            ("SUM(A1:A3)", "10"),
            ("SUM(A1:B2)", "#N/A"),
            ("SUM(A1,B1,5)", "17.5"),
            ("SUM(1:1)", "12.5"),
            ("AVERAGE(A1:B1)", "6.25"),
            ("MAX(A1:B1)-MIN(A1:B1)", "7.5"),
            ("COUNT(A1:A3)", "1"),
            ("COUNTA(A1:A3)", "3"),
            ("IF(A1>5,\"high\",\"low\")", "high"),
            ("IF(A1>50,1)", "FALSE"),
            ("IFERROR(1/0,\"none\")", "none"),
            ("1/0", "#DIV/0!"),
            ("A2+1", "#VALUE!"),
            ("A2&\" \"&A1", "word 10"),
            ("ROUND(1.005,2)", "1.01"),
            ("ROUND(-2.5,0)", "-3"),
            ("ROUNDUP(1.2,0)", "2"),
            ("ROUNDDOWN(-1.29,1)", "-1.2"),
            ("AND(A1>1,B1>1)", "TRUE"),
            ("NOT(TRUE)", "FALSE"),
            ("'My data'!A1*2", "14"),
            ("0.3-0.2-0.1", "0"),
            ("C5", "0"),
            // Never a guess
            ("VLOOKUP(A1,A1:B3,2)", "?"),
            ("TODAY()", "?"),
            ("ISERROR(1/0)", "?"),
            ("A9+1", "?"),
            ("SUM(A1:A9)", "?"),
            ("Elsewhere!A1", "?"),
            ("[1]One!A1", "?"),
            ("Rate*2", "?"),
            ("1+", "?"),
            ("(((", "?"),
            ("SUM(", "?"),
            ("A1 A2", "?"),
        ] {
            assert_eq!(out(f), want, "{f}");
        }
        assert_eq!(out(&"(".repeat(100_000)), "?");
        assert_eq!(out(&"-".repeat(100_000)), "?");
        assert_eq!(out(&"SUM(".repeat(100_000)), "?");
    }

    #[test]
    fn a_long_chain_and_a_circle() {
        // Each needs the one below it, so the first asks for all of them
        let mut cells: Vec<_> = (1..100_000)
            .map(|r| formula(r, format!("A{}+1", r + 1)))
            .collect();
        cells.push(cell(100_000, 1, Some(1.0), "1"));
        let mut sheets = [sheet("", cells)];
        fill(&mut sheets, |_, _, n| n.to_string());
        assert_eq!(sheets[0].cells[0].shown, "100000");

        let mut sheets = [sheet(
            "",
            vec![formula(1, "A2".into()), formula(2, "A1".into())],
        )];
        fill(&mut sheets, |_, _, n| n.to_string());
        assert_eq!(sheets[0].cells[0].worth, Worth::Unknown);
    }
}
