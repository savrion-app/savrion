//! What the user does with the files of a task by hand.

use super::*;

types! {
#[derive(Copy, Eq)] #[serde(rename_all = "snake_case")]
pub enum TextCode { Utf8, Utf16Le, Utf16Be, /** Windows-1252, of older programs. It knows some 220 signs. */ Western }

#[derive(Copy, Eq)] #[serde(rename_all = "snake_case")]
pub enum LineEnds { Lf, Crlf, Cr }

/// How the text lies in the file. A save keeps it.
#[derive(Copy, Eq)]
pub struct TextForm {
    pub code: TextCode,
    /// The file begins with the mark of its code.
    pub mark: bool,
    /// How most lines end. A line that ends in another way keeps that.
    pub ends: LineEnds,
}

/// A file to change. Every line ends with `\n` here, whatever the file has.
#[derive(Eq)]
pub struct TextFile {
    pub text: String,
    /// Names exactly what is in the file now. Give it to `task.write`.
    pub state: String,
    pub form: TextForm,
}

/// Something in the Recycle Bin, or gone for good.
#[derive(Eq)]
pub struct Binned {
    pub path: String,
    /// For `task.remove.undo`, as long as the engine runs. None: it can't come back with it.
    pub back: Option<Id>,
}
}
