//! Pictures that nobody here made: from a tool, a tool server or an agent. They are saved like what the user pasted, in
//! `files/<id>/`, and go with their task. The chat only has where they are.
//!
//! What a picture is said to be doesn't count, only its first bytes. The window shows them with an `<img>` and a type of
//! ours, so nothing in one can ever run. An address is never followed.

use crate::files;
use agents::Picture;
use base64::Engine as _;
use base64::alphabet::STANDARD;
use base64::engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig};
use protocol::Id;
use std::path::Path;

/// The window shows no larger file.
const LARGEST: usize = 25 << 20;
/// More dots than this and only looking at it takes more memory than a laptop has to spare: each takes 4 bytes. A screen
/// of 8K has 33 million.
const DOTS: u64 = 40_000_000;
const EDGE: u32 = 16_384;
/// In one answer of a tool.
const MOST: usize = 20;

/// Some programs leave out the end, or put it in lines.
const BASE64: GeneralPurpose = GeneralPurpose::new(
    &STANDARD,
    GeneralPurposeConfig::new().with_decode_padding_mode(DecodePaddingMode::Indifferent),
);

/// Why one isn't shown, after "1 picture isn't shown: ".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum No {
    Kind,
    Large,
    Address,
    Many,
    Disk,
}

impl No {
    fn words(self) -> &'static str {
        match self {
            No::Kind => "not a whole PNG, JPEG, GIF or WebP",
            No::Large => "too large",
            No::Address => "only its address came, and Savrion doesn't open that",
            No::Many => "more than 20 came at once",
            No::Disk => "it couldn't be saved",
        }
    }
}

/// Saves the bytes of a picture for this task. Gives the whole path, for `Body::Pictures`. This is the way in for every
/// picture that Savrion shows and didn't get from the user.
pub fn keep(data: &Path, task: &Id, bytes: &[u8]) -> Result<String, No> {
    let name = format!("picture.{}", look(bytes)?);
    files::keep_shown(data, task, &name, bytes).map_err(|_| No::Disk)
}

/// The pictures of one step or answer: where they are now, and in our words why some aren't there.
pub fn keep_all(data: &Path, task: &Id, all: &[Picture]) -> (Vec<String>, Option<String>) {
    let (mut files, mut not) = (vec![], vec![]);
    for (i, p) in all.iter().enumerate() {
        let kept = match p {
            _ if i >= MOST => Err(No::Many),
            Picture::Address => Err(No::Address),
            Picture::Data(text) => decode(text).and_then(|b| keep(data, task, &b)),
        };
        match kept {
            Ok(file) => files.push(file),
            Err(no) => not.push(no),
        }
    }
    let n = not.len();
    let mut whys: Vec<&str> = vec![];
    for no in not {
        if !whys.contains(&no.words()) {
            whys.push(no.words());
        }
    }
    let why = match n {
        0 => None,
        1 => Some(format!("1 picture isn't shown: {}.", whys[0])),
        n => Some(format!("{n} pictures aren't shown: {}.", whys.join("; "))),
    };
    (files, why)
}

fn decode(text: &str) -> Result<Vec<u8>, No> {
    // Also when the whole `data:` address stands there.
    let text = match text.strip_prefix("data:") {
        Some(rest) => rest.split_once(";base64,").ok_or(No::Kind)?.1,
        None => text,
    };
    // Before anything is made of it.
    if text.len() / 4 * 3 > LARGEST + LARGEST / 20 {
        return Err(No::Large);
    }
    let read = if text.bytes().any(|b| b.is_ascii_whitespace()) {
        let plain: Vec<u8> = text.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
        BASE64.decode(plain)
    } else {
        BASE64.decode(text)
    };
    read.map_err(|_| No::Kind)
}

/// What it really is, as the end of a name. Only the start is read: how large it says it is has to be known before a
/// window makes room for it.
fn look(b: &[u8]) -> Result<&'static str, No> {
    if b.len() > LARGEST {
        return Err(No::Large);
    }
    let (kind, w, h) = size(b).ok_or(No::Kind)?;
    if w == 0 || h == 0 {
        return Err(No::Kind);
    }
    if w > EDGE || h > EDGE || w as u64 * h as u64 > DOTS {
        return Err(No::Large);
    }
    Ok(kind)
}

fn size(b: &[u8]) -> Option<(&'static str, u32, u32)> {
    let add = |v: u32, x: &u8| v << 8 | *x as u32;
    let big = |at: usize, n: usize| Some(b.get(at..at + n)?.iter().fold(0, add));
    let small = |at: usize, n: usize| Some(b.get(at..at + n)?.iter().rev().fold(0, add));
    if b.starts_with(b"\x89PNG\r\n\x1a\n") && b.get(12..16)? == b"IHDR" {
        return Some(("png", big(16, 4)?, big(20, 4)?));
    }
    if b.starts_with(b"GIF87a") || b.starts_with(b"GIF89a") {
        return Some(("gif", small(6, 2)?, small(8, 2)?));
    }
    if b.starts_with(b"RIFF") && b.get(8..12)? == b"WEBP" {
        let (w, h) = match b.get(12..16)? {
            b"VP8 " if b.get(23..26)? == b"\x9d\x01\x2a" => {
                (small(26, 2)? & 0x3fff, small(28, 2)? & 0x3fff)
            }
            b"VP8L" if *b.get(20)? == 0x2f => {
                let v = small(21, 4)?;
                ((v & 0x3fff) + 1, (v >> 14 & 0x3fff) + 1)
            }
            b"VP8X" => (small(24, 3)? + 1, small(27, 3)? + 1),
            _ => return None,
        };
        return Some(("webp", w, h));
    }
    if !b.starts_with(b"\xff\xd8\xff") {
        return None;
    }
    // The size stands behind any number of other parts, each with its own length.
    let mut at = 2;
    loop {
        // Any number of these can stand before a mark.
        while *b.get(at)? == 0xff && *b.get(at + 1)? == 0xff {
            at += 1;
        }
        let (mark, long) = (big(at, 2)?, big(at + 2, 2)? as usize);
        match mark {
            0xffc0..=0xffcf if !matches!(mark, 0xffc4 | 0xffc8 | 0xffcc) => {
                return Some(("jpg", big(at + 7, 2)?, big(at + 5, 2)?));
            }
            0xff01..=0xfffe if long >= 2 && mark != 0xffda => at += 2 + long,
            _ => return None,
        }
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use base64::engine::general_purpose::STANDARD as PLAIN;

    /// The start of one of this size.
    pub fn png(w: u32, h: u32) -> Vec<u8> {
        let mut b = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        b.extend(w.to_be_bytes());
        b.extend(h.to_be_bytes());
        b.extend([8, 2, 0, 0, 0]);
        b
    }

    pub fn sent(bytes: &[u8]) -> Picture {
        Picture::Data(PLAIN.encode(bytes))
    }

    #[test]
    fn a_picture_is_what_its_bytes_say() {
        let jpeg =
            b"\xff\xd8\xff\xe0\x00\x04ab\xff\xff\xc0\x00\x11\x08\x03\x00\x04\x00\x03\x01\x22\x00";
        let mut wide = b"RIFF\0\0\0\0WEBPVP8X\x0a\0\0\0\0\0\0\0".to_vec();
        wide.extend([0xff, 3, 0, 0xff, 2, 0]);
        let lossy = b"RIFF\0\0\0\0WEBPVP8 \0\0\0\0\0\0\0\x9d\x01\x2a\x00\x04\x00\x03";
        let lossless = b"RIFF\0\0\0\0WEBPVP8L\0\0\0\0\x2f\xff\xc3\xbf\x00";
        for (bytes, is) in [
            (&png(1024, 768)[..], ("png", 1024, 768)),
            (jpeg, ("jpg", 1024, 768)),
            (b"GIF89a\x00\x04\x00\x03", ("gif", 1024, 768)),
            (&wide, ("webp", 1024, 768)),
            (lossy, ("webp", 1024, 768)),
            (lossless, ("webp", 1024, 768)),
        ] {
            assert_eq!(size(bytes), Some(is));
        }
    }

    #[test]
    fn what_can_hold_a_program_or_fill_the_memory_is_refused() {
        for bad in [
            &b"<svg xmlns='http://www.w3.org/2000/svg'><script>x</script></svg>"[..],
            b"<!doctype html><script>x</script>",
            b"MZ\x90\0",
            b"%PDF-1.7",
            b"BM\0\0\0\0",
            b"",
            b"\x89PNG\r\n\x1a\n",
            b"\x89PNG....",
            b"\xff\xd8\xff",
            b"\xff\xd8\xff\xe0\x00\x00\xff\xd8",
            b"\xff\xd8\xff\xe0\xff\xff",
            b"RIFF\0\0\0\0WEBP",
            b"RIFF\0\0\0\0WEBPVP9 \0\0\0\0\0\0\0\0\0\0",
            b"GIF89a",
            &png(0, 10),
        ] {
            assert_eq!(
                look(bad),
                Err(No::Kind),
                "{:?}",
                String::from_utf8_lossy(bad)
            );
        }
        assert_eq!(look(&png(60_000, 10)), Err(No::Large));
        assert_eq!(look(&png(16_000, 16_000)), Err(No::Large));
        assert_eq!(look(&png(u32::MAX, u32::MAX)), Err(No::Large));
        assert_eq!(look(b"GIF89a\xff\xff\xff\xff"), Err(No::Large));
        assert_eq!(look(&png(7680, 4320)), Ok("png"));
        let mut long = png(10, 10);
        long.resize(LARGEST + 1, 0);
        assert_eq!(look(&long), Err(No::Large));
        assert_eq!(decode(&"A".repeat(LARGEST * 2)), Err(No::Large));
    }

    #[test]
    fn pictures_are_kept_with_their_task_and_the_rest_is_said() {
        let tmp = tempfile::tempdir().unwrap();
        let (data, task) = (tmp.path(), "T1".to_string());
        let whole = png(10, 10);
        let line = PLAIN.encode(&whole);
        let Picture::Data(svg) = sent(b"<svg onload=x>") else {
            unreachable!()
        };
        let all = [
            sent(&whole),
            // The wrong type, in lines and without its end.
            Picture::Data(format!("data:image/svg+xml;base64,{line}")),
            Picture::Data(format!(
                "{}\r\n{}",
                &line[..20],
                line[20..].trim_end_matches('=')
            )),
            Picture::Data(format!("data:image/png;base64,{svg}")),
            Picture::Data("no base64!".into()),
            Picture::Address,
            sent(&png(50_000, 50_000)),
        ];
        let (files, why) = keep_all(data, &task, &all);
        assert_eq!(files.len(), 3);
        for f in &files {
            assert!(f.ends_with("picture.png") && Path::new(f).starts_with(data.join("files")));
            assert_eq!(std::fs::read(f).unwrap(), whole);
            assert!(files::is_given(data, &task, f));
        }
        let why = why.unwrap();
        assert_eq!(
            why,
            "4 pictures aren't shown: not a whole PNG, JPEG, GIF or WebP; only its address came, and Savrion doesn't open that; too large."
        );
        assert_eq!(keep_all(data, &task, &all[..3]).1, None);

        let many = vec![sent(&whole); 25];
        let (files, why) = keep_all(data, &task, &many);
        assert_eq!(files.len(), 20);
        assert!(
            why.unwrap()
                .starts_with("5 pictures aren't shown: more than 20")
        );
    }
}
