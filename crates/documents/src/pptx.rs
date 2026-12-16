//! PowerPoint: the text of every slide, in the order of the file.

use crate::docx::{empty, push, trim};
use crate::package::{Node, Package, Rel, Xml};
use crate::{Block, Document, Room, Row, Run, Slide, TEXT, TableCell, broken};
use protocol::Problem;
use std::collections::HashMap;

/// `None` is a file without anything in it.
pub fn read(p: Option<&mut Package>) -> Result<Document, Problem> {
    let Some(p) = p else {
        return Ok(Document::Slides { slides: Vec::new() });
    };
    let main = p.main()?;
    let rels = p.rels(&main)?;
    let mut room = Room::new(TEXT);
    let mut parts = Vec::new();
    let mut x = p.xml(&main)?.ok_or_else(|| broken("no slides in it"))?;
    loop {
        match x.next()? {
            Node::Open(t) if t.name() == "sldId" => {
                room.take(500)?;
                let rel = t.rel().and_then(|id| rels.get(&id));
                parts.extend(rel.map(|r| r.target.clone()));
            }
            Node::End => break,
            _ => {}
        }
    }
    drop(x);
    let mut slides = Vec::new();
    for part in parts {
        let rels = p.rels(&part)?;
        let mut x = p.xml(&part)?.ok_or_else(|| broken(&part))?;
        let (blocks, hidden) = shapes(&mut x, &rels, &mut room, false)?;
        drop(x);
        let notes = rels.values().find(|r| r.kind == "notesSlide");
        let notes = match notes.map(|r| r.target.clone()) {
            Some(n) => {
                let rels = p.rels(&n)?;
                match p.xml(&n)? {
                    Some(mut x) => shapes(&mut x, &rels, &mut room, true)?.0,
                    None => Vec::new(),
                }
            }
            None => Vec::new(),
        };
        slides.push(Slide {
            hidden,
            blocks,
            notes,
        });
    }
    Ok(Document::Slides { slides })
}

/// The text of a slide. In `notes`, only the box with notes counts: the others repeat the slide and its number.
fn shapes(
    x: &mut Xml,
    rels: &HashMap<String, Rel>,
    room: &mut Room,
    notes: bool,
) -> Result<(Vec<Block>, bool), Problem> {
    let (mut all, mut hidden) = (Vec::new(), false);
    let mut holder = String::new();
    let mut title = Vec::new();
    loop {
        match x.next()? {
            Node::Open(t) => match t.name() {
                "sld" => hidden = t.get("show").is_some_and(|s| s == "0" || s == "false"),
                "sp" => holder.clear(),
                // What the box is for. Without a type it's the main text
                "ph" => holder = t.get("type").unwrap_or_else(|| "body".into()),
                "Fallback" => x.skip()?,
                "txBody" => {
                    let skip = matches!(holder.as_str(), "sldNum" | "dt" | "ftr" | "hdr")
                        || notes && holder != "body";
                    if skip {
                        x.skip()?;
                        continue;
                    }
                    let is_title = matches!(holder.as_str(), "title" | "ctrTitle");
                    // Dots come from the theme, so a box for text is a list unless it says otherwise
                    let list = !notes && holder == "body";
                    for (level, dot, runs) in paragraphs(x, rels, room)? {
                        if is_title {
                            let mark = None;
                            title.push(Block::Heading {
                                level: 1,
                                mark,
                                runs,
                            });
                        } else if dot.unwrap_or(list) {
                            let mark = None;
                            all.push(Block::Item { level, mark, runs });
                        } else {
                            all.push(Block::Paragraph { runs });
                        }
                    }
                }
                "tbl" => {
                    let table = table(x, rels, room)?;
                    all.push(table);
                }
                _ => {}
            },
            Node::End => break,
            _ => {}
        }
    }
    // The title isn't always first in the file
    title.append(&mut all);
    Ok((title, hidden))
}

/// Level, if it says that it has a dot or number, and text.
type Line = (u8, Option<bool>, Vec<Run>);

fn paragraphs(
    x: &mut Xml,
    rels: &HashMap<String, Rel>,
    room: &mut Room,
) -> Result<Vec<Line>, Problem> {
    let (d, mut all) = (x.depth(), Vec::new());
    let (mut level, mut dot, mut runs) = (0, None, Vec::new());
    let (mut run, mut text) = (Run::default(), false);
    loop {
        match x.next()? {
            Node::Open(t) => match t.name() {
                "p" => {
                    room.take(40)?;
                    (level, dot, runs) = (0, None, Vec::new());
                }
                "pPr" => {
                    let l = t.get("lvl").and_then(|l| l.parse().ok());
                    level = l.unwrap_or(0u8).min(8);
                }
                "buNone" => dot = Some(false),
                "buChar" | "buAutoNum" | "buBlip" => dot = Some(true),
                "r" | "fld" => run = Run::default(),
                "rPr" => {
                    let on = |k| t.get(k).is_some_and(|v| v == "1" || v == "true");
                    (run.bold, run.italic) = (on("b"), on("i"));
                }
                "hlinkClick" => {
                    let to = t.rel().and_then(|id| rels.get(&id));
                    run.link = to.map(|r| r.target.clone());
                }
                "br" => push(room, &mut runs, &run, "\n")?,
                "t" => text = true,
                // The look of all lists in this box
                "lstStyle" => x.skip()?,
                _ => {}
            },
            Node::Text(t) if text => push(room, &mut runs, &run, &t)?,
            Node::Close(at) => {
                text = false;
                if at == d && !empty(&runs) {
                    trim(&mut runs);
                    room.take(64)?;
                    all.push((level, dot, std::mem::take(&mut runs)));
                }
                if at < d {
                    return Ok(all);
                }
            }
            Node::End => return Ok(all),
            _ => {}
        }
    }
}

fn table(x: &mut Xml, rels: &HashMap<String, Rel>, room: &mut Room) -> Result<Block, Problem> {
    let (d, mut rows) = (x.depth(), Vec::<Row>::new());
    let mut wide = 1;
    loop {
        match x.next()? {
            Node::Open(t) => match t.name() {
                "tr" => {
                    room.take(64)?;
                    rows.push(Row::default());
                }
                "tc" => {
                    // Cells under a wide one are in the file too
                    wide = if t.get("hMerge").is_some() {
                        0
                    } else {
                        let w = t.get("gridSpan").and_then(|w| w.parse().ok());
                        w.unwrap_or(1u8).clamp(1, 63)
                    };
                }
                "txBody" => {
                    let lines = paragraphs(x, rels, room)?;
                    room.take(64)?;
                    let mut runs = Vec::new();
                    for (i, (_, _, line)) in lines.into_iter().enumerate() {
                        if i > 0 {
                            push(room, &mut runs, &Run::default(), "\n")?;
                        }
                        runs.extend(line);
                    }
                    if let Some(row) = rows.last_mut()
                        && wide > 0
                    {
                        row.cells.push(TableCell { runs, wide });
                    }
                }
                _ => {}
            },
            Node::Close(at) if at < d => break,
            Node::End => break,
            _ => {}
        }
    }
    Ok(Block::Table { rows })
}
