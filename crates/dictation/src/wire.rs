//! What the window and the program that listens say to each other. `apps/desktop` uses this file too.
//!
//! The window writes parts to its standard input: a kind, a length, and then so many bytes. The program answers with one line
//! of JSON for each thing it has to say. When its input closes it ends, whatever it was doing.
// Each side uses its own half.
#![allow(dead_code)]

use serde::{Deserialize, Serialize};
use std::io::{self, Read, Write};

/// Samples in a second. One channel, each sample two bytes, the low one first.
pub const RATE: usize = 16_000;
/// A part of the sound.
pub const SOUND: u8 = 1;
/// That was all: write down what is left.
pub const END: u8 = 2;
/// Ten seconds in one part is far more than the page sends. More is a mistake.
const MOST: usize = RATE * 2 * 10;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "is", rename_all = "snake_case")]
pub enum Heard {
    /// The model is in memory.
    Ready,
    /// The next words. They come while you still speak, after a pause.
    Words {
        text: String,
    },
    /// Everything is written down.
    Done,
    Failed {
        why: Why,
    },
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Why {
    /// The file of the model can't be read.
    Model,
    /// Not enough memory is free.
    Memory,
    /// It stopped, and it doesn't know why.
    Broken,
    /// The user began to speak in another window. Only the window says this one and the next, not the program.
    Elsewhere,
    /// The model was removed.
    Removed,
}

pub fn write(to: &mut impl Write, kind: u8, body: &[u8]) -> io::Result<()> {
    let mut head = [kind, 0, 0, 0, 0];
    head[1..].copy_from_slice(&(body.len() as u32).to_le_bytes());
    to.write_all(&head)?;
    to.write_all(body)?;
    to.flush()
}

/// None: the other side is gone.
pub fn read(from: &mut impl Read) -> io::Result<Option<(u8, Vec<u8>)>> {
    let mut head = [0; 5];
    match from.read_exact(&mut head) {
        Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
        r => r?,
    }
    let size = u32::from_le_bytes([head[1], head[2], head[3], head[4]]) as usize;
    if size > MOST {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut body = vec![0; size];
    from.read_exact(&mut body)?;
    Ok(Some((head[0], body)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts_come_through_whole_and_the_end_is_seen() {
        let mut pipe = vec![];
        write(&mut pipe, SOUND, &[1, 2, 3, 4]).unwrap();
        write(&mut pipe, END, &[]).unwrap();
        let mut from = pipe.as_slice();
        assert_eq!(read(&mut from).unwrap(), Some((SOUND, vec![1, 2, 3, 4])));
        assert_eq!(read(&mut from).unwrap(), Some((END, vec![])));
        assert_eq!(read(&mut from).unwrap(), None);
    }

    #[test]
    fn a_part_that_says_it_is_huge_is_refused() {
        let mut from = [SOUND, 255, 255, 255, 255].as_slice();
        assert!(read(&mut from).is_err());
    }

    #[test]
    fn the_page_knows_these_words() {
        let line = |h: &Heard| serde_json::to_string(h).unwrap();
        assert_eq!(line(&Heard::Ready), r#"{"is":"ready"}"#);
        let words = Heard::Words { text: "hi".into() };
        assert_eq!(line(&words), r#"{"is":"words","text":"hi"}"#);
        let failed = Heard::Failed { why: Why::Memory };
        assert_eq!(line(&failed), r#"{"is":"failed","why":"memory"}"#);
    }
}
