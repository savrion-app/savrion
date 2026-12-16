//! What a document looks like for the window. Reading and comparing use the same blocks, so the window draws both the
//! same way.

use serde::{Deserialize, Serialize};

/// What a folder or a list of changed files mostly holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Code,
    Documents,
    Both,
    /// Nothing that says it, such as an empty folder or only pictures.
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "is", rename_all = "snake_case")]
pub enum Document {
    Text { blocks: Vec<Block> },
    Sheets { sheets: Vec<Sheet> },
    Slides { slides: Vec<Slide> },
}

/// Empty paragraphs are left out.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "is", rename_all = "snake_case")]
pub enum Block {
    /// `level` is 1 to 9.
    Heading {
        level: u8,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        mark: Option<String>,
        runs: Vec<Run>,
    },
    Paragraph {
        runs: Vec<Run>,
    },
    /// One line of a list. `level` starts at 0. `mark` is the number as it's shown, such as "2." or "b)". None: a dot.
    Item {
        level: u8,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        mark: Option<String>,
        runs: Vec<Run>,
    },
    /// A part of Markdown with fixed letters. Has line breaks.
    Code {
        runs: Vec<Run>,
    },
    /// A note at the foot of a page or at the end. They come after all other blocks.
    Note {
        mark: String,
        runs: Vec<Run>,
    },
    Table {
        rows: Vec<Row>,
    },
}

/// Text that looks the same from begin to end. Can have line breaks and tabs.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Run {
    pub text: String,
    #[serde(default, skip_serializing_if = "is_false")]
    pub bold: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub italic: bool,
    /// Where a link goes. Text from a stranger: show it, and only open http, https and mailto.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
    /// Only after comparing. All runs without `Removed` together are the new text, letter by letter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edit: Option<Edit>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Edit {
    Added,
    Removed,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Row {
    pub cells: Vec<TableCell>,
    /// Only after comparing: the whole row is new or gone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edit: Option<Edit>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TableCell {
    pub runs: Vec<Run>,
    /// How many columns it's wide.
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub wide: u8,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Slide {
    #[serde(default, skip_serializing_if = "is_false")]
    pub hidden: bool,
    /// The title is a heading of level 1.
    pub blocks: Vec<Block>,
    /// What the speaker sees.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<Block>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Sheet {
    /// Empty for CSV.
    pub name: String,
    #[serde(default, skip_serializing_if = "is_false")]
    pub hidden: bool,
    /// The last row and column with something in it.
    pub rows: u32,
    pub cols: u32,
    /// Only cells with something in it, row by row.
    pub cells: Vec<Cell>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Cell {
    /// Both count from 1. `documents::name` makes "C7" of it.
    pub row: u32,
    pub col: u32,
    /// What you see in the cell, such as "€1,250.00", "12%" or "14 Dec 2026".
    pub shown: String,
    /// The bare number behind it, also for dates. Such cells stand on the right.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub number: Option<f64>,
    /// Without the `=`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub formula: Option<String>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub bold: bool,
    #[serde(default, skip_serializing_if = "Worth::is_file")]
    pub worth: Worth,
}

/// Where the shown value of a formula comes from. Programs that aren't Excel often save formulas without a value.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Worth {
    /// It's in the file.
    #[default]
    File,
    /// We worked it out ourselves.
    Ours,
    /// Nobody knows until Excel opens the file. `shown` is empty.
    Unknown,
}

/// The difference between two documents.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Comparison {
    /// For "Change 7 of 17". For text every spot counts, for sheets every cell.
    pub count: u32,
    pub changes: Changes,
    /// What also differs but isn't in `changes`, because we don't show it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unseen: Vec<Unseen>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "is", rename_all = "snake_case")]
pub enum Changes {
    /// The whole new text in order, with what was removed in between.
    Text { blocks: Vec<BlockChange> },
    /// Only the sheets and cells that changed.
    Sheets { sheets: Vec<SheetChange> },
    /// All slides in the new order, with what was removed in between.
    Slides { slides: Vec<SlideChange> },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BlockChange {
    pub how: How,
    /// How many changes of `Comparison::count` are in here.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub count: u32,
    /// A moved block is there twice, at its old and its new place, with the same number here.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub moved: Option<u32>,
    /// With `Run::edit` filled in.
    pub block: Block,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum How {
    Same,
    Added,
    Removed,
    Changed,
    /// The same words, but bold, italic, a level or the kind of block is different.
    Look,
    /// Here it is now. Words can have changed too.
    Moved,
    /// Here it was. Not counted.
    MovedAway,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SlideChange {
    pub how: How,
    /// Place in the old and the new file, from 1.
    pub old: Option<u32>,
    pub new: Option<u32>,
    pub hidden: bool,
    pub count: u32,
    pub blocks: Vec<BlockChange>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<BlockChange>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SheetChange {
    pub name: String,
    /// The old name, if it has a new one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub was: Option<String>,
    /// The whole sheet is new or gone. Then `cells` is empty: use `read`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edit: Option<Edit>,
    /// It was hidden and no longer is, or the other way round.
    #[serde(default, skip_serializing_if = "is_false")]
    pub hidden_changed: bool,
    /// Whole rows and columns. Cells that only moved along with them don't count as changed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rows_added: Vec<u32>,
    /// By their old number, as for `cols_removed`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rows_removed: Vec<u32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cols_added: Vec<u32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cols_removed: Vec<u32>,
    pub cells: Vec<CellChange>,
    /// Formulas that stayed the same and had a value, but nobody knows it now until Excel opens the file.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub unknown: u32,
}

/// At least one of the two is there. Both know their own place.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CellChange {
    pub why: Why,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub old: Option<Cell>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub new: Option<Cell>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Why {
    /// Someone put in another value or formula.
    Edited,
    /// The same formula, but the cells it uses changed.
    Calculated,
    /// The same value, shown in another way, such as 0.5 and 50%.
    Look,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Unseen {
    Pictures,
    HeaderOrFooter,
    Comments,
    Charts,
    /// Programs inside the document.
    Macros,
    /// Another file inside the document.
    Embedded,
    /// Only said when nothing else changed: fonts, colours, spacing or other settings.
    Layout,
}

impl Worth {
    fn is_file(&self) -> bool {
        *self == Worth::File
    }
}
fn is_false(b: &bool) -> bool {
    !b
}
fn is_zero(n: &u32) -> bool {
    *n == 0
}
fn is_one(n: &u8) -> bool {
    *n == 1
}
fn one() -> u8 {
    1
}
