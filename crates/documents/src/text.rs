//! Files without a package around them: text, Markdown and CSV.

use crate::docx::{empty, push, trim};
use crate::{Block, CELLS, Cell, Document, Room, Row, Run, Sheet, TEXT, TableCell, closed, odd};
use protocol::Problem;
use std::fs::File;
use std::io::Read;

/// The text of a file in whichever letters it was saved.
pub fn load(mut file: File) -> Result<String, Problem> {
    let mut b = Vec::new();
    // The size was checked, but the file can grow meanwhile
    (&mut file)
        .take(crate::MAX_PLAIN)
        .read_to_end(&mut b)
        .map_err(closed)?;
    let wide = |b: &[u8], join: fn([u8; 2]) -> u16| {
        let units = b.chunks_exact(2).map(|c| join([c[0], c[1]]));
        char::decode_utf16(units)
            .map(|c| c.unwrap_or('\u{fffd}'))
            .collect()
    };
    let text: String = match &b[..] {
        [0xff, 0xfe, rest @ ..] => wide(rest, u16::from_le_bytes),
        [0xfe, 0xff, rest @ ..] => wide(rest, u16::from_be_bytes),
        [0xef, 0xbb, 0xbf, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        _ => match String::from_utf8(b) {
            Ok(t) => t,
            // Old Windows programs, and Excel when it saves a normal CSV
            Err(e) => e.as_bytes().iter().map(|&b| western(b)).collect(),
        },
    };
    if text.bytes().take(8000).any(|b| b == 0) {
        return Err(odd(
            "This file isn't text, whatever its name says.",
            "it has zero bytes",
        ));
    }
    Ok(text)
}

/// Windows-1252.
fn western(b: u8) -> char {
    const ODD: &str = "€\u{81}‚ƒ„…†‡ˆ‰Š‹Œ\u{8d}Ž\u{8f}\u{90}‘’“”•–—˜™š›œ\u{9d}žŸ";
    match b {
        0x80..=0x9f => ODD.chars().nth(usize::from(b - 0x80)).unwrap_or('\u{fffd}'),
        _ => char::from(b),
    }
}

pub fn plain(text: &str) -> Result<Document, Problem> {
    let mut room = Room::new(TEXT);
    let (mut blocks, mut lines, mut last) = (Vec::new(), Vec::new(), 0);
    for line in text.lines() {
        let line = line.trim_end();
        let long = line.chars().count();
        // Every line stands alone, unless someone cut a paragraph in lines of around 70 letters
        if line.is_empty() || !(55..=100).contains(&last) || lines.len() > 40 {
            end(&mut room, &mut blocks, &mut lines, "\n")?;
        }
        if !line.is_empty() {
            lines.push(line);
        }
        last = long;
    }
    end(&mut room, &mut blocks, &mut lines, "\n")?;
    Ok(Document::Text { blocks })
}

fn end(
    room: &mut Room,
    blocks: &mut Vec<Block>,
    lines: &mut Vec<&str>,
    between: &str,
) -> Result<(), Problem> {
    if !lines.is_empty() {
        let text = lines.join(between);
        lines.clear();
        room.take(text.len() + 150)?;
        let mut runs = vec![Run {
            text,
            ..Run::default()
        }];
        trim(&mut runs);
        blocks.push(Block::Paragraph { runs });
    }
    Ok(())
}

/// The parts of Markdown people use in notes and reports. Anything else stays as it's written, so nothing is hidden.
pub fn markdown(text: &str) -> Result<Document, Problem> {
    let mut room = Room::new(TEXT);
    let (mut blocks, mut open) = (Vec::new(), Vec::<&str>::new());
    let mut lines = text.lines().peekable();
    // Closes the paragraph or the list item that is busy
    fn close(
        room: &mut Room,
        blocks: &mut Vec<Block>,
        open: &mut Vec<&str>,
    ) -> Result<(), Problem> {
        if open.is_empty() {
            return Ok(());
        }
        let text = open.join(" ");
        open.clear();
        let runs = inline(room, &text)?;
        match blocks.last_mut() {
            // An item begins empty
            Some(Block::Item { runs: r, .. }) if r.is_empty() => *r = runs,
            _ => blocks.push(Block::Paragraph { runs }),
        }
        Ok(())
    }
    while let Some(whole) = lines.next() {
        room.take(8)?;
        let deep = whole.len() - whole.trim_start().len();
        let mut line = whole.trim();
        while let Some(rest) = line.strip_prefix('>') {
            line = rest.trim_start();
        }
        if line.is_empty() {
            close(&mut room, &mut blocks, &mut open)?;
            // What follows isn't part of an item without text
            blocks.pop_if(|b| matches!(b, Block::Item { runs, .. } if empty(runs)));
            continue;
        }
        // Settings above the text, between two lines of ---
        let settings = whole == "---" && blocks.is_empty() && open.is_empty();
        if settings || line.starts_with("```") || line.starts_with("~~~") {
            close(&mut room, &mut blocks, &mut open)?;
            let mark = &line[..3];
            let mut code = Vec::new();
            for l in lines.by_ref().take_while(|l| !l.trim().starts_with(mark)) {
                code.push(l);
            }
            let text = code.join("\n");
            room.take(text.len() + 150)?;
            let runs = vec![Run {
                text,
                ..Run::default()
            }];
            blocks.push(Block::Code { runs });
            continue;
        }
        let level = line.bytes().take_while(|&b| b == b'#').count();
        if (1..=6).contains(&level) && line[level..].starts_with([' ', '\t']) {
            close(&mut room, &mut blocks, &mut open)?;
            let runs = inline(
                &mut room,
                line[level..].trim().trim_end_matches('#').trim_end(),
            )?;
            blocks.push(Block::Heading {
                level: level as u8,
                mark: None,
                runs,
            });
            continue;
        }
        // A line of text with a line of = or - under it
        let under = line.len() >= 2 && (all(line, '=') || all(line, '-'));
        if under && line.len() >= 3 && open.is_empty() {
            let runs = inline(&mut room, line)?;
            blocks.push(Block::Paragraph { runs });
            continue;
        }
        let busy_item = matches!(blocks.last(), Some(Block::Item { runs, .. }) if runs.is_empty());
        if under && !open.is_empty() && !busy_item {
            let runs = inline(&mut room, &open.join(" "))?;
            open.clear();
            blocks.push(Block::Heading {
                level: if line.starts_with('=') { 1 } else { 2 },
                mark: None,
                runs,
            });
            continue;
        }
        if line.contains('|') && lines.peek().is_some_and(|next| is_rule(next)) {
            close(&mut room, &mut blocks, &mut open)?;
            lines.next();
            let mut rows = vec![row(&mut room, line)?];
            while let Some(l) = lines.next_if(|l| l.contains('|')) {
                rows.push(row(&mut room, l)?);
            }
            blocks.push(Block::Table { rows });
            continue;
        }
        if let Some((mark, rest)) = item(line) {
            close(&mut room, &mut blocks, &mut open)?;
            room.take(150)?;
            blocks.push(Block::Item {
                level: (deep / 2).min(8) as u8,
                mark,
                runs: Vec::new(),
            });
            open.push(rest);
            continue;
        }
        open.push(line);
    }
    close(&mut room, &mut blocks, &mut open)?;
    blocks.retain(|b| !matches!(b, Block::Item { runs, .. } if empty(runs)));
    Ok(Document::Text { blocks })
}

fn all(line: &str, c: char) -> bool {
    line.chars().all(|l| l == c)
}

/// The line under the head of a table, such as `| --- | ---: |`.
fn is_rule(line: &str) -> bool {
    line.contains('-') && line.contains('|') && line.chars().all(|c| " \t|:-".contains(c))
}

fn item(line: &str) -> Option<(Option<String>, &str)> {
    if let Some(rest) = line.strip_prefix(['-', '*', '+']) {
        let rest = rest.strip_prefix([' ', '\t'])?;
        return Some((None, rest.trim_start()));
    }
    let digits = line.bytes().take_while(u8::is_ascii_digit).count();
    let rest = line[digits..].strip_prefix(['.', ')'])?;
    let rest = rest.strip_prefix([' ', '\t'])?;
    (1..=9)
        .contains(&digits)
        .then(|| (Some(line[..=digits].to_string()), rest.trim_start()))
}

fn row(room: &mut Room, line: &str) -> Result<Row, Problem> {
    let line = line.trim();
    let line = line.strip_prefix('|').unwrap_or(line);
    let line = match line.strip_suffix('|') {
        Some(l) if !l.ends_with('\\') => l,
        _ => line,
    };
    let (mut row, mut from) = (Row::default(), 0);
    let bytes = line.as_bytes();
    for at in 0..=line.len() {
        let here = at == line.len() || bytes[at] == b'|' && (at == 0 || bytes[at - 1] != b'\\');
        if here {
            room.take(64)?;
            let text = line[from..at].trim().replace("\\|", "|");
            row.cells.push(TableCell {
                runs: inline(room, &text)?,
                wide: 1,
            });
            from = at + 1;
        }
    }
    Ok(row)
}

/// Bold, italic, links and code inside a line.
fn inline(room: &mut Room, text: &str) -> Result<Vec<Run>, Problem> {
    let mut runs = Vec::new();
    let mut like = Run::default();
    let (mut from, mut at) = (0, 0);
    let b = text.as_bytes();
    // Where we know that no end comes anymore, so a line full of stars isn't searched again and again
    let mut dead = [usize::MAX; 4];
    while at < b.len() {
        if !text.is_char_boundary(at) {
            at += 1;
            continue;
        }
        let rest = &text[at..];
        let before = text[..at].chars().next_back();
        match b[at] {
            b'\\' if b.get(at + 1).is_some_and(u8::is_ascii_punctuation) => {
                push(room, &mut runs, &like, &text[from..at])?;
                from = at + 1;
                at += 2;
            }
            b'`' => {
                let long = rest.bytes().take_while(|&b| b == b'`').count();
                let end = (at < dead[0] && long < 4)
                    .then(|| rest[long..].find(&rest[..long]))
                    .flatten();
                let Some(end) = end else {
                    dead[0] = dead[0].min(if long < 4 { at } else { usize::MAX });
                    at += long;
                    continue;
                };
                push(room, &mut runs, &like, &text[from..at])?;
                push(room, &mut runs, &like, &rest[long..long + end])?;
                at += 2 * long + end;
                from = at;
            }
            b'*' | b'_' => {
                let sign = &rest[..1];
                let two = rest[1..].starts_with(sign);
                let long = if two { 2 } else { 1 };
                let next = rest[long..].chars().next();
                let on = if two { like.bold } else { like.italic };
                let word = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
                let space = |c: Option<char>| c.is_none_or(char::is_whitespace);
                let slot = usize::from(two) + 2 * usize::from(sign == "_");
                let fits = if on {
                    !space(before) && !(sign == "_" && word(next))
                } else {
                    let opens = !space(next) && !(sign == "_" && word(before)) && at < dead[slot];
                    // It only opens if it also closes
                    let closes = opens && rest[long..].contains(&rest[..long]);
                    if opens && !closes {
                        dead[slot] = at;
                    }
                    closes
                };
                if fits {
                    push(room, &mut runs, &like, &text[from..at])?;
                    from = at + long;
                    if two {
                        like.bold = !on;
                    } else {
                        like.italic = !on;
                    }
                }
                at += long;
            }
            b'[' => {
                let Some((name, to)) = link(rest) else {
                    at += 1;
                    continue;
                };
                // A picture is a link with ! in front
                let start = if text[from..at].ends_with('!') {
                    at - 1
                } else {
                    at
                };
                push(room, &mut runs, &like, &text[from..start])?;
                let named = Run {
                    link: Some(to.to_string()),
                    ..like.clone()
                };
                push(
                    room,
                    &mut runs,
                    &named,
                    if name.is_empty() { to } else { name },
                )?;
                at += name.len() + to.len() + 4;
                from = at;
            }
            _ => at += 1,
        }
    }
    push(room, &mut runs, &like, &text[from..])?;
    trim(&mut runs);
    Ok(runs)
}

/// `[name](address)` at the start of a text.
fn link(text: &str) -> Option<(&str, &str)> {
    // Far enough for any real link, and it keeps a line of only [ fast
    let text = &text[..text.floor_char_boundary(2000)];
    let close = text.find(']')?;
    let to = text[close + 1..].strip_prefix('(')?;
    let to = &to[..to.find(')')?];
    Some((&text[1..close], to))
}

pub fn csv(text: &str, tabs: bool) -> Result<Document, Problem> {
    let mut room = Room::new(CELLS);
    let sep = if tabs { b'\t' } else { separator(text) };
    let mut sheet = Sheet::default();
    let b = text.as_bytes();
    let (mut at, mut row, mut col) = (0, 1, 1);
    while at < b.len() {
        let mut shown = String::new();
        let quoted = b[at] == b'"';
        if quoted {
            at += 1;
            // Two quotes are one quote. An open end goes on until the end of the file
            while at < b.len() {
                let end = text[at..].find('"').map_or(b.len(), |i| at + i);
                shown.push_str(&text[at..end]);
                at = end + 1;
                if b.get(at) != Some(&b'"') {
                    break;
                }
                shown.push('"');
                at += 1;
            }
            at = at.min(b.len());
        }
        let end = b[at..]
            .iter()
            .position(|&c| c == sep || c == b'\n' || c == b'\r')
            .map_or(b.len(), |i| at + i);
        shown.push_str(&text[at..end]);
        at = end;
        if !shown.trim().is_empty() {
            room.take(size_of::<Cell>() + shown.len() + 16)?;
            let clean = shown.trim();
            // "007" and "1e5" are names, not numbers
            let is_number = clean.starts_with(|c: char| c.is_ascii_digit() || c == '-')
                && !clean.contains(['e', 'E', 'i', 'n'])
                && !(clean.starts_with('0') && clean.len() > 1 && !clean.starts_with("0."));
            let number = clean.parse().ok().filter(|_| is_number);
            sheet.cells.push(Cell {
                row,
                col,
                number,
                shown: clean.to_string(),
                ..Cell::default()
            });
            (sheet.rows, sheet.cols) = (row, sheet.cols.max(col));
        }
        match b.get(at) {
            Some(&c) if c == sep => col += 1,
            Some(b'\r') if b.get(at + 1) == Some(&b'\n') => {
                at += 1;
                (row, col) = (row + 1, 1);
            }
            Some(_) => (row, col) = (row + 1, 1),
            None => {}
        }
        at += 1;
    }
    Ok(Document::Sheets {
        sheets: vec![sheet],
    })
}

/// Dutch, German and French programs write `;`. The sign that is most in the first line outside quotes wins.
fn separator(text: &str) -> u8 {
    let first = text.lines().find(|l| !l.trim().is_empty()).unwrap_or("");
    let mut counts = [(b',', 0), (b';', 0), (b'\t', 0)];
    let mut quoted = false;
    for c in first.bytes() {
        quoted ^= c == b'"';
        if let Some(n) = counts.iter_mut().find(|n| n.0 == c && !quoted) {
            n.1 += 1;
        }
    }
    // `max_by_key` takes the last of equals, and a comma should win
    counts
        .iter()
        .rev()
        .max_by_key(|n| n.1)
        .map_or(b',', |n| n.0)
}
