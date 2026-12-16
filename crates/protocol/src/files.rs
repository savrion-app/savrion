//! A file that the user wants to add to a message: what it is, and what of it the agent gets.

use super::*;

types! {
#[derive(Copy, Eq)] #[serde(rename_all = "snake_case")]
pub enum FileKind { Word, Sheets, Slides, Pdf, /** CSV. */ Table, /** An iPhone photo (HEIC), which became a JPEG. */ Photo, Other }

#[derive(Copy, Eq)] #[serde(rename_all = "snake_case")]
pub enum LookState {
    Ready,
    /// It asks for a password: `file.look` again, with one.
    Locked,
    /// The same, and the last one wasn't right.
    WrongPassword,
    /// The agent can't use it, and `line` says why. It still gets the name and the place.
    Unread,
}

pub struct FileLook {
    pub kind: FileKind,
    pub state: LookState,
    /// As the user knows it, also when the agent gets something that we made of it.
    pub name: String,
    /// In bytes.
    #[ts(type = "number | null")] pub size: Option<u64>,
    /// Pages of Word and PDF, sheets, slides, or rows of a CSV. None: the file doesn't say.
    pub count: Option<u32>,
    /// What goes in `files` of a message: the file itself, or what Savrion made of it in its own folder.
    pub give: String,
    /// The user's own file.
    pub from: String,
    /// One plain line, in our words: why it can't be read, or what isn't in it.
    pub line: Option<String>,
}
}

/// Only on its way from the window to the one who opens the file. Never printed, and never saved.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Password(pub String);

impl std::fmt::Debug for Password {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Password(...)")
    }
}
