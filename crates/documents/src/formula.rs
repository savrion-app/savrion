//! Cuts formulas in words, and moves the cells they point at.

pub const MAX_ROW: u32 = 1 << 20;
pub const MAX_COL: u32 = 1 << 14;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Word<'a> {
    Number,
    /// With its quotes.
    Text,
    /// `sheet` as it's written, without `!`. None: the same sheet.
    Cell {
        sheet: Option<&'a str>,
        place: Place,
    },
    /// Its `(` is the next word.
    Function,
    Name,
    /// `<=`, `<>` and `>=` are one sign.
    Sign,
    Space,
}

/// Cells such as `$B7`, whole columns such as `B` in `B:D`, and whole rows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    pub row: Option<u32>,
    pub col: Option<u32>,
    pub row_fixed: bool,
    pub col_fixed: bool,
}

pub fn letters(mut col: u32) -> String {
    let mut s = Vec::new();
    while col > 0 {
        s.push(b'A' + ((col - 1) % 26) as u8);
        col = (col - 1) / 26;
    }
    s.iter().rev().copied().map(char::from).collect()
}

/// Such as "C7" or "$C$7". None if it isn't a cell that can exist.
pub fn place(s: &str) -> Option<Place> {
    let b = s.as_bytes();
    let dollar = b.first() == Some(&b'$');
    let mut at = usize::from(dollar);
    let from = at;
    let mut col = 0;
    while let Some(c) = b.get(at).filter(|c| c.is_ascii_alphabetic()) {
        col = col * 26 + u32::from(c.to_ascii_uppercase() - b'A') + 1;
        at += 1;
        if at - from > 3 {
            return None;
        }
    }
    let has_col = at > from;
    let second = has_col && b.get(at) == Some(&b'$');
    at += usize::from(second);
    let digits = &b[at..];
    let row = if digits.is_empty() {
        None
    } else if digits.len() <= 7 && digits.iter().all(u8::is_ascii_digit) {
        let add = |n: u32, d: &u8| n * 10 + u32::from(d - b'0');
        Some(digits.iter().fold(0, add))
    } else {
        return None;
    };
    let fits = match row {
        Some(r) => (1..=MAX_ROW).contains(&r),
        None => has_col && !second,
    };
    (fits && col <= MAX_COL).then_some(Place {
        row,
        col: has_col.then_some(col),
        row_fixed: if has_col { second } else { dollar },
        col_fixed: has_col && dollar,
    })
}

fn write(p: Place, s: &mut String) {
    if let Some(c) = p.col {
        s.push_str(if p.col_fixed { "$" } else { "" });
        s.push_str(&letters(c));
    }
    if let Some(r) = p.row {
        s.push_str(if p.row_fixed { "$" } else { "" });
        s.push_str(&r.to_string());
    }
}

/// All words with their text. Together the texts are the whole formula again.
pub fn words(f: &str) -> Vec<(Word<'_>, &str)> {
    let b = f.as_bytes();
    let mut all: Vec<(Word, &str)> = Vec::new();
    let mut at = 0;
    while at < b.len() {
        let from = at;
        let word = word(f, &mut at);
        all.push((word, &f[from..at]));
    }
    // A name with ! behind it is the sheet of the next cell, and of the second half of a range
    for i in 2..all.len() {
        let (before, now) = all.split_at_mut(i);
        let Word::Cell { sheet, .. } = &mut now[0].0 else {
            continue;
        };
        *sheet = match before {
            [.., (_, book), (Word::Name, _), (_, "!")] if book.ends_with(']') => Some("[]"),
            [.., (Word::Name, name), (_, "!")] => Some(*name),
            [.., (Word::Cell { sheet, .. }, _), (_, ":")] => *sheet,
            _ => None,
        };
    }
    all
}

/// The word at this place. Goes to its end.
fn word<'a>(f: &'a str, at: &mut usize) -> Word<'a> {
    let b = f.as_bytes();
    let from = *at;
    let go_on = |at: &mut usize, fits: &dyn Fn(u8) -> bool| {
        while b.get(*at).is_some_and(|&c| fits(c)) {
            *at += 1;
        }
    };
    match b[from] {
        q @ (b'"' | b'\'') => {
            *at += 1;
            // Two quotes are one quote inside the text
            while *at < b.len() {
                let quote = b[*at] == q;
                *at += 1;
                if quote {
                    if b.get(*at) != Some(&q) {
                        break;
                    }
                    *at += 1;
                }
            }
            if q == b'"' { Word::Text } else { Word::Name }
        }
        b'[' => {
            // Another file, or a column of a table. They can be inside each other
            let mut deep = 0;
            while *at < b.len() {
                deep += i32::from(b[*at] == b'[') - i32::from(b[*at] == b']');
                *at += 1;
                if deep == 0 {
                    break;
                }
            }
            Word::Name
        }
        b'#' => {
            // #REF! and the like
            *at += 1;
            go_on(at, &|c| c.is_ascii_alphanumeric() || b"/!?".contains(&c));
            Word::Name
        }
        c if c.is_ascii_whitespace() => {
            go_on(at, &|c| c.is_ascii_whitespace());
            Word::Space
        }
        c if c.is_ascii_digit() || c == b'.' => {
            go_on(at, &|c| c.is_ascii_digit() || c == b'.');
            // 1.5E+3
            if b.get(*at).is_some_and(|c| c | 32 == b'e') {
                let sign = usize::from(matches!(b.get(*at + 1), Some(b'+' | b'-')));
                if b.get(*at + 1 + sign).is_some_and(u8::is_ascii_digit) {
                    *at += 1 + sign;
                    go_on(at, &|c| c.is_ascii_digit());
                }
            }
            match place(&f[from..*at]) {
                Some(place) if beside_colon(b, from, *at) => Word::Cell { sheet: None, place },
                _ => Word::Number,
            }
        }
        c if in_name(c) => {
            go_on(at, &in_name);
            let next = b.get(*at);
            match place(&f[from..*at]) {
                _ if next == Some(&b'(') => Word::Function,
                _ if next == Some(&b'!') => Word::Name,
                Some(p) if p.row.is_some() && p.col.is_some() || beside_colon(b, from, *at) => {
                    Word::Cell {
                        sheet: None,
                        place: p,
                    }
                }
                _ => Word::Name,
            }
        }
        c => {
            *at += 1;
            let two = [Some(c), b.get(*at).copied()];
            *at += usize::from([*b"<=", *b">=", *b"<>"].contains(&two.map(|c| c.unwrap_or(0))));
            Word::Sign
        }
    }
}

fn in_name(c: u8) -> bool {
    c.is_ascii_alphanumeric() || b"_.$\\".contains(&c) || c >= 0x80
}

fn beside_colon(b: &[u8], from: usize, to: usize) -> bool {
    b.get(to) == Some(&b':') || from > 0 && b[from - 1] == b':'
}

/// The name of a sheet as it is in the workbook. None: it's in another file.
pub fn sheet_name(written: &str) -> Option<String> {
    if written.contains(['[', ']']) {
        return None;
    }
    let inside = written.strip_prefix('\'');
    let inside = inside.and_then(|w| w.strip_suffix('\''));
    Some(inside.map_or(written.to_string(), |w| w.replace("''", "'")))
}

/// The other way round. Excel puts quotes around names that could be something else.
pub fn written(name: &str) -> String {
    let plain = |b: u8| b.is_ascii_alphanumeric() || b == b'_' || b == b'.' || b >= 0x80;
    let digit = name.starts_with(|c: char| c.is_ascii_digit());
    if name.bytes().all(plain) && !digit && place(name).is_none() {
        name.to_string()
    } else {
        format!("'{}'", name.replace('\'', "''"))
    }
}

/// The same formula with other cells. When `to` gives None, the cell is gone.
pub fn map(f: &str, mut to: impl FnMut(Option<&str>, Place) -> Option<Place>) -> String {
    let mut s = String::with_capacity(f.len());
    for (word, text) in words(f) {
        match word {
            Word::Cell { sheet, place } => match to(sheet, place) {
                Some(p) if p == place => s.push_str(text),
                Some(p) => write(p, &mut s),
                None => s.push_str("#REF!"),
            },
            _ => s.push_str(text),
        }
    }
    s
}

/// What Excel does when you drag a formula: cells without `$` move along.
pub fn shift(f: &str, down: i64, right: i64) -> String {
    let go = |n: Option<u32>, fixed: bool, by: i64, max: u32| match n {
        Some(n) if !fixed => {
            let n = u32::try_from(i64::from(n) + by).ok();
            n.filter(|n| (1..=max).contains(n)).map(Some)
        }
        n => Some(n),
    };
    map(f, |_, p| {
        Some(Place {
            row: go(p.row, p.row_fixed, down, MAX_ROW)?,
            col: go(p.col, p.col_fixed, right, MAX_COL)?,
            ..p
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moves_cells_and_nothing_else() {
        for (f, want) in [
            ("B7*1.05", "C9*1.05"),
            ("$B7+B$7+$B$7", "$B9+C$7+$B$7"),
            ("SUM(B3:B9)-LOG10(A1)", "SUM(C5:C11)-LOG10(B3)"),
            ("\"A1\"&A1", "\"A1\"&B3"),
            ("'Year A1'!B2+Data!C3", "'Year A1'!C4+Data!D5"),
            ("SUM(A:A)+SUM(3:3)", "SUM(B:B)+SUM(5:5)"),
            ("Tax2027x*A1+Table1[A1]", "Tax2027x*B3+Table1[A1]"),
            ("1E3+1.5E-2", "1E3+1.5E-2"),
            ("IF(A1<>\"é\",#REF!,é1)", "IF(B3<>\"é\",#REF!,é1)"),
        ] {
            assert_eq!(shift(f, 2, 1), want, "{f}");
        }
        assert_eq!(shift("A1", -1, 0), "#REF!");
        assert_eq!(letters(1), "A");
        assert_eq!(letters(27), "AA");
        assert_eq!(letters(16384), "XFD");
        assert_eq!(place("XFE1"), None);
        assert_eq!(place("A0"), None);
    }

    #[test]
    fn knows_the_sheet_of_both_ends() {
        let cells: Vec<_> = words("SUM('My data'!A1:B2)+[1]Other!C3+D4")
            .into_iter()
            .filter_map(|w| match w.0 {
                Word::Cell { sheet, .. } => Some(sheet),
                _ => None,
            })
            .collect();
        let mine = Some("'My data'");
        assert_eq!(cells, [mine, mine, Some("[]"), None]);
        assert_eq!(sheet_name("'It''s'").as_deref(), Some("It's"));
        assert_eq!(sheet_name("'[1]x'"), None);
    }
}
