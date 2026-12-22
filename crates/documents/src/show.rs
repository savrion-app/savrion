//! A document for someone who looks at it beside the chat: the same blocks and cells, no more than a window can draw.

use crate::{Block, Document, Problem, Row, Run, careful, odd, open_file};
use serde::{Deserialize, Serialize};
use std::fs::File;

/// Letters of a text or a presentation, and its blocks. A book of 1,000 pages is about 2 MB.
const LETTERS: usize = 3 << 20;
const BLOCKS: usize = 12_000;
/// Cells of all sheets together, and what is in them.
const CELLS: usize = 60_000;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Shown {
    pub document: Document,
    /// The file goes on after what is here.
    pub more: bool,
}

/// Reads an open file. `end`: what its name ends with, such as `docx`. The caller has judged where the file is, so it's only
/// ever reached through what was opened.
pub fn show(file: File, end: &str) -> Result<Shown, Problem> {
    let end = end.to_ascii_lowercase();
    if let Some(why) = old(&end) {
        return Err(odd(why, end));
    }
    careful(|| {
        let mut document = open_file(file, &end, false)?.document;
        let more = cut(&mut document);
        Ok(Shown { document, more })
    })
}

/// Kinds that we know and don't read.
fn old(end: &str) -> Option<&'static str> {
    Some(match end {
        "doc" | "dot" => "Savrion can't show files from an old version of Word.",
        "xls" | "xlt" => "Savrion can't show files from an old version of Excel.",
        "xlsb" => "Savrion can't show this kind of Excel file.",
        "ppt" | "pps" | "pot" => "Savrion can't show files from an old version of PowerPoint.",
        "odt" | "ods" | "odp" => "Savrion can't show OpenDocument files yet.",
        _ => return None,
    })
}

struct Left {
    letters: usize,
    blocks: usize,
}

fn cut(document: &mut Document) -> bool {
    let mut left = Left {
        letters: LETTERS,
        blocks: BLOCKS,
    };
    match document {
        Document::Text { blocks } => left.blocks(blocks),
        Document::Slides { slides } => {
            let mut more = false;
            let mut fits = 0;
            for s in slides.iter_mut() {
                if more {
                    break;
                }
                more = left.blocks(&mut s.blocks) || left.blocks(&mut s.notes);
                fits += 1;
            }
            more |= fits < slides.len();
            slides.truncate(fits);
            more
        }
        Document::Sheets { sheets } => {
            let (mut cells, mut letters, mut more) = (CELLS, LETTERS, false);
            for s in sheets {
                let fits = s
                    .cells
                    .iter()
                    .take(cells)
                    .take_while(|c| {
                        let long = c.shown.len() + c.formula.as_ref().map_or(0, String::len);
                        let ok = long <= letters;
                        letters = letters.saturating_sub(long);
                        ok
                    })
                    .count();
                if fits < s.cells.len() {
                    // Whole rows, so that no row looks shorter than it is.
                    let row = s.cells[fits].row;
                    let first = s.cells.partition_point(|c| c.row < row);
                    s.cells.truncate(if first == 0 { fits } else { first });
                    s.rows = s.cells.last().map_or(0, |c| c.row);
                    more = true;
                }
                cells = cells.saturating_sub(s.cells.len());
            }
            more
        }
    }
}

impl Left {
    /// Whether something had to go.
    fn blocks(&mut self, blocks: &mut Vec<Block>) -> bool {
        let fits = blocks.iter().take_while(|b| self.takes(b)).count();
        let more = fits < blocks.len();
        blocks.truncate(fits);
        more
    }

    fn takes(&mut self, block: &Block) -> bool {
        let of = |runs: &[Run]| runs.iter().map(|r| r.text.len()).sum::<usize>();
        let (letters, parts) = match block {
            Block::Heading { runs, .. }
            | Block::Paragraph { runs }
            | Block::Item { runs, .. }
            | Block::Code { runs }
            | Block::Note { runs, .. } => (of(runs), 1),
            Block::Table { rows } => {
                let row = |r: &Row| r.cells.iter().map(|c| of(&c.runs)).sum::<usize>();
                let cells = rows.iter().map(|r| r.cells.len()).sum::<usize>();
                (rows.iter().map(row).sum(), cells.max(1))
            }
        };
        let ok = letters <= self.letters && parts <= self.blocks;
        if ok {
            self.letters -= letters;
            self.blocks -= parts;
        }
        ok
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn made(end: &str, bytes: &[u8]) -> Result<Shown, Problem> {
        let mut f = tempfile::tempfile().unwrap();
        f.write_all(bytes).unwrap();
        std::io::Seek::rewind(&mut f).unwrap();
        show(f, end)
    }

    #[test]
    fn a_window_gets_no_more_than_it_can_draw() {
        let rows = |n: usize| "a,b,c\n".repeat(n);
        let small = made("CSV", rows(10).as_bytes()).unwrap();
        assert!(!small.more);
        let Document::Sheets { sheets } = made("csv", rows(30_000).as_bytes())
            .map(|s| {
                assert!(s.more);
                s.document
            })
            .unwrap()
        else {
            panic!()
        };
        assert_eq!((sheets[0].rows, sheets[0].cells.len()), (20_000, CELLS));
        // One row that is wider than everything a window gets.
        assert!(made("csv", "x,".repeat(CELLS + 5).as_bytes()).unwrap().more);
        let long = made("md", "word\n\n".repeat(BLOCKS + 1).as_bytes()).unwrap();
        assert!(long.more);
        assert!(matches!(long.document, Document::Text { blocks } if blocks.len() == BLOCKS));
    }

    #[test]
    fn what_cant_be_shown_says_why() {
        let says = |end: &str, bytes: &[u8]| made(end, bytes).unwrap_err().text;
        assert!(says("doc", b"x").contains("old version of Word"));
        assert!(says("ods", b"x").contains("OpenDocument"));
        assert!(says("docx", b"not a zip at all").contains("damaged"));
        assert!(says("docx", b"\xD0\xCF\x11\xE0\xA1\xB1\x1A\xE1rest").contains("password"));
        assert!(says("exe", b"MZ").contains("this kind"));
        // An empty file is an empty document.
        assert_eq!(
            made("docx", b"").unwrap().document,
            Document::Text { blocks: vec![] }
        );
    }
}
