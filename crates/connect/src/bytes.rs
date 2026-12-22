//! What a file from a service really is, by its first bytes. What the service calls it doesn't count.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Png,
    Jpeg,
    Webp,
    Mp3,
}

/// The window shows no larger picture, and a few minutes of speech stay far below it.
pub const MOST: usize = 25 << 20;
/// More dots than this and only looking at it takes more memory than a laptop has to spare.
const DOTS: u64 = 80_000_000;
const EDGE: u32 = 16_384;

impl Kind {
    pub fn ending(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpg",
            Self::Webp => "webp",
            Self::Mp3 => "mp3",
        }
    }

    pub fn mime(self) -> &'static str {
        match self {
            Self::Png => "image/png",
            Self::Jpeg => "image/jpeg",
            Self::Webp => "image/webp",
            Self::Mp3 => "audio/mpeg",
        }
    }

    pub fn is_picture(self) -> bool {
        self != Self::Mp3
    }
}

/// None: something else, too large, or a picture that says it is larger than a picture can be.
pub fn look(b: &[u8]) -> Option<Kind> {
    measure(b).map(|m| m.0)
}

/// With the width and height of a picture. A sound has none.
pub fn measure(b: &[u8]) -> Option<(Kind, [u32; 2])> {
    if b.len() > MOST {
        return None;
    }
    let big = |at: usize, n: usize| {
        let part = b.get(at..at + n)?;
        Some(part.iter().fold(0u32, |v, x| v << 8 | *x as u32))
    };
    let small = |at: usize, n: usize| {
        let part = b.get(at..at + n)?;
        Some(part.iter().rev().fold(0u32, |v, x| v << 8 | *x as u32))
    };
    let fits = |w: u32, h: u32| {
        let fine =
            (1..=EDGE).contains(&w) && (1..=EDGE).contains(&h) && w as u64 * h as u64 <= DOTS;
        fine.then_some([w, h])
    };
    if b.starts_with(b"\x89PNG\r\n\x1a\n") {
        let first = b.get(12..16)? == b"IHDR";
        let size = fits(big(16, 4)?, big(20, 4)?)?;
        return first.then_some((Kind::Png, size));
    }
    if b.starts_with(b"\xff\xd8\xff") {
        let mut at = 2;
        loop {
            // Any number of these can stand before a mark.
            while *b.get(at)? == 0xff && *b.get(at + 1)? == 0xff {
                at += 1;
            }
            let (mark, long) = (big(at, 2)?, big(at + 2, 2)? as usize);
            match mark {
                0xffc0..=0xffcf if !matches!(mark, 0xffc4 | 0xffc8 | 0xffcc) => {
                    return Some((Kind::Jpeg, fits(big(at + 7, 2)?, big(at + 5, 2)?)?));
                }
                0xff01..=0xfffe if long >= 2 && mark != 0xffda => at += 2 + long,
                _ => return None,
            }
        }
    }
    if b.starts_with(b"RIFF") && b.get(8..12)? == b"WEBP" {
        let (w, h) = match b.get(12..16)? {
            b"VP8 " => (small(26, 2)? & 0x3fff, small(28, 2)? & 0x3fff),
            b"VP8L" => {
                let v = small(21, 4)?;
                ((v & 0x3fff) + 1, (v >> 14 & 0x3fff) + 1)
            }
            b"VP8X" => (small(24, 3)? + 1, small(27, 3)? + 1),
            _ => return None,
        };
        return Some((Kind::Webp, fits(w, h)?));
    }
    // MPEG-1, 2 or 2.5, layer 3, with a rate that exists.
    let frame = |at: usize| {
        big(at, 4).is_some_and(|f| {
            f >> 21 == 0x7ff
                && f >> 19 & 3 != 1
                && f >> 17 & 3 == 1
                && !matches!(f >> 12 & 15, 0 | 15)
                && f >> 10 & 3 != 3
        })
    };
    if b.starts_with(b"ID3") {
        let size = b
            .get(6..10)?
            .iter()
            .fold(0usize, |v, x| v << 7 | (*x & 0x7f) as usize);
        return frame(10 + size).then_some((Kind::Mp3, [0, 0]));
    }
    frame(0).then_some((Kind::Mp3, [0, 0]))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub fn png(w: u32, h: u32) -> Vec<u8> {
        let mut b = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        b.extend(w.to_be_bytes());
        b.extend(h.to_be_bytes());
        b.extend([8, 2, 0, 0, 0]);
        b
    }

    pub fn mp3() -> Vec<u8> {
        let mut b = vec![0xff, 0xfb, 0x90, 0x00];
        b.resize(417, 0);
        b
    }

    #[test]
    fn only_the_first_bytes_count() {
        assert_eq!(measure(&png(1024, 768)), Some((Kind::Png, [1024, 768])));
        assert_eq!(look(&mp3()), Some(Kind::Mp3));
        let mut tagged = b"ID3\x04\0\0\0\0\0\x05.....".to_vec();
        tagged.extend(mp3());
        assert_eq!(look(&tagged), Some(Kind::Mp3));
        let jpeg =
            b"\xff\xd8\xff\xe0\x00\x04ab\xff\xff\xc0\x00\x11\x08\x03\x00\x04\x00\x03\x01\x22\x00";
        assert_eq!(measure(jpeg), Some((Kind::Jpeg, [1024, 768])));
        let mut webp = b"RIFF\0\0\0\0WEBPVP8X\x0a\0\0\0\0\0\0\0".to_vec();
        webp.extend([0xff, 3, 0, 0xff, 2, 0]);
        assert_eq!(measure(&webp), Some((Kind::Webp, [1024, 768])));
        webp[12..16].copy_from_slice(b"VP9 ");
        assert_eq!(look(&webp), None);
    }

    #[test]
    fn what_can_hold_a_program_or_fill_the_memory_is_refused() {
        for bad in [
            &b"<svg xmlns='http://www.w3.org/2000/svg'><script>x</script></svg>"[..],
            b"<!doctype html><script>x</script>",
            b"GIF89a\x01\0\x01\0",
            b"MZ\x90\0",
            b"%PDF-1.7",
            b"",
            b"\x89PNG\r\n\x1a\n",
            b"\xff\xd8\xff",
            b"\xff\xd8\xff\xe0\x00\x00\xff\xd8",
            b"RIFF\0\0\0\0WEBP",
            b"ID3",
            b"\xff\xfb",
        ] {
            assert_eq!(look(bad), None, "{:?}", String::from_utf8_lossy(bad));
        }
        assert_eq!(look(&png(60_000, 60_000)), None);
        assert_eq!(look(&png(0, 10)), None);
        assert_eq!(look(&png(16_000, 16_000)), None);
        let mut long = png(10, 10);
        long.resize(MOST + 1, 0);
        assert_eq!(look(&long), None);
    }
}
