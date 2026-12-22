//! Reads Word, Excel, PowerPoint, CSV, Markdown and text files, and says what changed between two of them. Uses no model
//! and no internet. Only `hand` writes files, in the folder it's given.
//!
//! Files can come from strangers. Every file has a limit for what it may take in memory ([`Room`]) and for what may come
//! out of a zip, and nothing calls itself deeper than a file may be nested.

mod calc;
mod compare;
mod diff;
mod docx;
mod format;
mod formula;
mod hand;
mod kind;
mod package;
mod pages;
mod pdf;
mod photo;
mod pptx;
mod sheets;
mod show;
mod text;
mod types;
mod words;
mod xlsx;

pub use hand::{Made, Order, Sort, State, cannot, hand, sort};
pub use kind::{kind, kind_of_folder};
pub use show::{Shown, show};
pub use types::*;

/// Whether this build can turn HEIC photos into JPEGs.
pub const HEIC: bool = cfg!(any(target_os = "macos", all(windows, feature = "heic")));

use package::Package;
use protocol::{Problem, ProblemKind};
use std::collections::BTreeMap;
use std::fs::File;
use std::panic::catch_unwind;
use std::path::Path;

/// What we keep of a text or a presentation. 100 pages need about 1 MB.
const TEXT: usize = 24 << 20;
/// The same for sheets. Enough for about 500,000 cells.
const CELLS: usize = 80 << 20;
/// Files that aren't a zip are read as a whole.
const MAX_PLAIN: u64 = 48 << 20;

/// Reads one file. The end of its name says what it is: docx, xlsx, pptx, their templates and versions with macros, csv,
/// tsv, md, markdown and txt.
pub fn read(path: &Path) -> Result<Document, Problem> {
    careful(|| Ok(open(path, false)?.document))
}

/// What changed from `old` to `new`. Both must be the same sort of document: text, sheets or slides.
pub fn compare(old: &Path, new: &Path) -> Result<Comparison, Problem> {
    careful(|| {
        let (a, b) = (open(old, true)?, open(new, true)?);
        let changes = compare::changes(&a.document, &b.document)?;
        let count = compare::count(&changes);
        let mut unseen: Vec<_> = [&a.unseen, &b.unseen]
            .into_iter()
            .flat_map(BTreeMap::keys)
            .copied()
            .filter(|k| a.unseen.get(k) != b.unseen.get(k))
            .collect();
        unseen.sort_unstable();
        unseen.dedup();
        if count > 0 || unseen.len() > 1 {
            unseen.retain(|u| *u != Unseen::Layout);
        }
        Ok(Comparison {
            count,
            changes,
            unseen,
        })
    })
}

/// The name of a cell, such as "C7". Both numbers count from 1.
pub fn name(row: u32, col: u32) -> String {
    format!("{}{row}", formula::letters(col))
}

struct Opened {
    document: Document,
    unseen: BTreeMap<Unseen, Vec<u64>>,
}

fn open(path: &Path, unseen: bool) -> Result<Opened, Problem> {
    let end = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    let end = end.to_ascii_lowercase();
    let meta = path.metadata().map_err(closed)?;
    // Also keeps out pipes and devices, which never end
    if !meta.is_file() {
        return Err(odd("This isn't a file.", path.display()));
    }
    open_file(File::open(path).map_err(closed)?, &end, unseen)
}

/// `end`: what its name ends with, in small letters.
fn open_file(file: File, end: &str, unseen: bool) -> Result<Opened, Problem> {
    let meta = file.metadata().map_err(closed)?;
    let read = match end {
        "docx" | "docm" | "dotx" | "dotm" => docx::read,
        "xlsx" | "xlsm" | "xltx" | "xltm" => xlsx::read,
        "pptx" | "pptm" | "potx" | "potm" | "ppsx" | "ppsm" => pptx::read,
        "csv" | "tsv" | "md" | "markdown" | "txt" => {
            if meta.len() > MAX_PLAIN {
                return Err(big(format!("{} bytes", meta.len())));
            }
            let text = text::load(file)?;
            let hash = diff::hash(&text);
            return Ok(Opened {
                document: match end {
                    "csv" | "tsv" => text::csv(&text, end == "tsv")?,
                    "txt" => text::plain(&text)?,
                    _ => text::markdown(&text)?,
                },
                unseen: BTreeMap::from([(Unseen::Layout, vec![hash])]),
            });
        }
        _ => {
            return Err(odd("Savrion can't show this kind of file.", end));
        }
    };
    let mut package = Package::open(file)?;
    let document = read(package.as_mut())?;
    let unseen = match package {
        Some(mut p) if unseen => p.unseen(),
        _ => BTreeMap::new(),
    };
    Ok(Opened { document, unseen })
}

/// Our own mistakes may not take the engine down: one file can't be shown then.
fn careful<T>(f: impl FnOnce() -> Result<T, Problem>) -> Result<T, Problem> {
    catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_or_else(|_| Err(broken("a panic")))
}

/// How much of a document we still want to keep. Every part of a file that keeps something pays here first, so a small
/// file that repeats one text a million times stops too.
struct Room(usize);

impl Room {
    fn new(bytes: usize) -> Room {
        Room(bytes)
    }
    fn take(&mut self, bytes: usize) -> Result<(), Problem> {
        self.0 = self
            .0
            .checked_sub(bytes)
            .ok_or_else(|| big("what we keep of it is too much"))?;
        Ok(())
    }
}

fn odd(text: &str, detail: impl ToString) -> Problem {
    Problem {
        kind: ProblemKind::Other,
        text: text.to_string(),
        detail: Some(detail.to_string()),
    }
}
fn broken(detail: impl ToString) -> Problem {
    odd("This file is damaged, so Savrion can't show it.", detail)
}
fn big(detail: impl ToString) -> Problem {
    odd(
        "This file is too big to show here. Open it in its own program.",
        detail,
    )
}
fn closed(e: std::io::Error) -> Problem {
    odd("Savrion can't open this file.", e)
}
