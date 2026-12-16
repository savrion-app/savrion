//! `cargo run -p documents --example compare old new` prints what changed. With one file it prints that file. Add
//! `--json` for what the window gets, and `--time` for only the time it took and the sizes.

use documents::*;
use std::path::Path;
use std::time::Instant;

fn main() {
    let mut files: Vec<String> = std::env::args().skip(1).collect();
    let mut has = |flag: &str| {
        let at = files.iter().position(|f| f == flag);
        at.map(|i| files.remove(i)).is_some()
    };
    let (json, time) = (has("--json"), has("--time"));
    let path = |i: usize| Path::new(&files[i]);
    let start = Instant::now();
    let text = match files.len() {
        1 => read(path(0)).map(|d| {
            if json || time {
                to_json(&d)
            } else {
                document(&d)
            }
        }),
        2 => compare(path(0), path(1)).map(|c| {
            if json || time {
                to_json(&c)
            } else {
                changes(&c)
            }
        }),
        _ => return eprintln!("Give one file to read, or an old and a new file to compare."),
    };
    match text {
        Ok(text) if time => println!("{:.0?}, {} bytes of JSON", start.elapsed(), text.len()),
        Ok(text) => println!("{}", text.trim_end()),
        Err(p) => {
            let detail = p.detail.unwrap_or_default();
            eprintln!("{} ({detail}) {:.0?}", p.text, start.elapsed());
            std::process::exit(1);
        }
    }
}

fn to_json(it: &impl serde::Serialize) -> String {
    serde_json::to_string(it).unwrap_or_default()
}

/// `[-old-]` and `{+new+}`, as Git does it for words.
fn runs(all: &[Run]) -> String {
    let show = |r: &Run| {
        let mut text = r.text.clone();
        if r.bold {
            text = format!("**{text}**");
        }
        if r.italic {
            text = format!("_{text}_");
        }
        if let Some(to) = &r.link {
            text = format!("{text} <{to}>");
        }
        match r.edit {
            None => text,
            Some(Edit::Removed) => format!("[-{text}-]"),
            Some(Edit::Added) => format!("{{+{text}+}}"),
        }
    };
    all.iter().map(show).collect()
}

fn block(b: &Block) -> String {
    match b {
        Block::Heading {
            level,
            mark,
            runs: r,
        } => {
            let mark = mark.as_ref().map(|m| format!("{m} ")).unwrap_or_default();
            format!("{} {mark}{}", "#".repeat((*level).into()), runs(r))
        }
        Block::Paragraph { runs: r } | Block::Code { runs: r } => runs(r),
        Block::Item {
            level,
            mark,
            runs: r,
        } => {
            let mark = mark.as_deref().unwrap_or("-");
            format!("{}{mark} {}", "  ".repeat((*level).into()), runs(r))
        }
        Block::Note { mark, runs: r } => format!("[{mark}] {}", runs(r)),
        Block::Table { rows } => {
            let row = |r: &Row| {
                let cells: Vec<_> = r.cells.iter().map(|c| runs(&c.runs)).collect();
                format!("| {} |", cells.join(" | ").replace('\n', " / "))
            };
            rows.iter().map(row).collect::<Vec<_>>().join("\n  ")
        }
    }
}

fn blocks(all: &[Block]) -> String {
    all.iter().map(|b| block(b) + "\n").collect()
}

fn document(d: &Document) -> String {
    let mut s = String::new();
    match d {
        Document::Text { blocks: b } => s += &blocks(b),
        Document::Slides { slides } => {
            for (i, x) in slides.iter().enumerate() {
                let hidden = if x.hidden { ", hidden" } else { "" };
                s += &format!("--- Slide {}{hidden}\n{}", i + 1, blocks(&x.blocks));
                x.notes
                    .iter()
                    .for_each(|b| s += &format!("  ({})\n", block(b)));
            }
        }
        Document::Sheets { sheets } => {
            for x in sheets {
                s += &format!("--- Sheet {:?}, {} x {}\n", x.name, x.rows, x.cols);
                x.cells
                    .iter()
                    .for_each(|c| s += &format!("  {}\n", cell(c)));
            }
        }
    }
    s
}

fn cell(c: &Cell) -> String {
    let formula = c.formula.as_ref().map(|f| format!("  ={f}"));
    let worth = match c.worth {
        Worth::File => "",
        Worth::Ours => "  (worked out by Savrion)",
        Worth::Unknown => "  (no value in the file)",
    };
    let formula = formula.unwrap_or_default();
    format!("{}: {}{formula}{worth}", name(c.row, c.col), c.shown)
}

fn changes(c: &Comparison) -> String {
    let mut s = format!("{} changes\n", c.count);
    if !c.unseen.is_empty() {
        s += &format!("Also changed, but not shown here: {:?}\n", c.unseen);
    }
    s.push('\n');
    match &c.changes {
        Changes::Text { blocks } => s += &block_changes(blocks),
        Changes::Slides { slides } => slides.iter().for_each(|x| s += &slide(x)),
        Changes::Sheets { sheets } => sheets.iter().for_each(|x| s += &sheet(x)),
    }
    s
}

fn block_changes(all: &[BlockChange]) -> String {
    let line = |b: &BlockChange| {
        let sign = match b.how {
            How::Same => ' ',
            How::Added => '+',
            How::Removed => '-',
            How::Changed => '~',
            How::Look => '*',
            How::Moved => '>',
            How::MovedAway => '<',
        };
        let moved = b.moved.map(|m| format!(" (move {m})"));
        format!("{sign} {}{}\n", block(&b.block), moved.unwrap_or_default())
    };
    all.iter().map(line).collect()
}

fn slide(x: &SlideChange) -> String {
    let place = |n: Option<u32>| n.map_or("nowhere".into(), |n| n.to_string());
    if x.how == How::MovedAway {
        return format!("--- Slide {} is now slide {}\n", place(x.old), place(x.new));
    }
    format!(
        "--- Slide {}: {:?}\n{}{}",
        place(x.new.or(x.old)),
        x.how,
        block_changes(&x.blocks),
        block_changes(&x.notes)
    )
}

fn sheet(x: &SheetChange) -> String {
    let mut s = format!("--- Sheet {:?}", x.name);
    if let Some(was) = &x.was {
        s += &format!(", was {was:?}");
    }
    if let Some(edit) = x.edit {
        s += &format!(", {edit:?}");
    }
    s.push('\n');
    for (what, lines) in [
        ("rows added", &x.rows_added),
        ("rows removed", &x.rows_removed),
        ("columns added", &x.cols_added),
        ("columns removed", &x.cols_removed),
    ] {
        if !lines.is_empty() {
            s += &format!("  {what}: {lines:?}\n");
        }
    }
    let side = |c: &Option<Cell>| c.as_ref().map_or("nothing".into(), cell);
    for c in &x.cells {
        s += &format!("  {} -> {}  [{:?}]\n", side(&c.old), side(&c.new), c.why);
    }
    if x.unknown > 0 {
        s += &format!(
            "  {} formulas have no value until Excel opens the file\n",
            x.unknown
        );
    }
    s
}
