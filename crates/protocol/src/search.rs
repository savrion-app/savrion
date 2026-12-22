//! Text in the files of a task.

use super::*;

types! {
/// One line with the text that was looked for.
#[derive(Eq)]
pub struct SearchLine {
    /// From 1, as an editor counts.
    pub line: u32,
    /// The line without the spaces in front of it, or the part around the first place when it's long.
    pub text: String,
    /// Where it stands in `text`: from and to, counted as JavaScript counts.
    pub at: Vec<(u32, u32)>,
}

#[derive(Eq)]
pub struct SearchFile {
    /// From the top of the folder, with `/`.
    pub path: String,
    pub lines: Vec<SearchLine>,
}

/// How a search ended by itself. A search that was stopped has no end.
#[derive(Default)]
pub struct SearchEnd {
    /// How many files were read.
    pub looked: u32,
    /// Files with text that are too large to open here, so they weren't read.
    pub large: u32,
    /// There is more than was sent.
    pub more: bool,
    pub problem: Option<Problem>,
}
}
