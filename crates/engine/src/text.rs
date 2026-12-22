//! Text as it lies in a file: its code, its mark and its line ends. What is read here and saved again without a change gives
//! the same bytes, or it isn't given to anyone to change.

use protocol::{LineEnds, TextCode, TextForm};
use std::collections::HashMap;

/// What Windows-1252 has at 0x80 to 0x9F. Five of them mean nothing and stay what they are.
const WESTERN: [u16; 32] = [
    0x20AC, 0x81, 0x201A, 0x0192, 0x201E, 0x2026, 0x2020, 0x2021, 0x02C6, 0x2030, 0x0160, 0x2039,
    0x0152, 0x8D, 0x017D, 0x8F, 0x90, 0x2018, 0x2019, 0x201C, 0x201D, 0x2022, 0x2013, 0x2014,
    0x02DC, 0x2122, 0x0161, 0x203A, 0x0153, 0x9D, 0x017E, 0x0178,
];

fn western(b: u8) -> char {
    let c = match b {
        0x80..=0x9F => WESTERN[b as usize - 0x80],
        _ => b.into(),
    };
    char::from_u32(c.into()).unwrap_or('\u{fffd}')
}

fn to_western(c: char) -> Option<u8> {
    let c = c as u32;
    if let Some(i) = WESTERN.iter().position(|w| u32::from(*w) == c) {
        return Some(0x80 + i as u8);
    }
    u8::try_from(c).ok().filter(|b| !(0x80..=0x9F).contains(b))
}

/// None: this isn't text, or a save couldn't give back every byte of it.
pub fn read(bytes: &[u8]) -> Option<(String, TextForm)> {
    let (text, code, mark) = match bytes {
        [0xFF, 0xFE, rest @ ..] => (wide(rest, u16::from_le_bytes)?, TextCode::Utf16Le, true),
        [0xFE, 0xFF, rest @ ..] => (wide(rest, u16::from_be_bytes)?, TextCode::Utf16Be, true),
        [a, 0, b, 0, ..] if *a != 0 && *b != 0 => {
            (wide(bytes, u16::from_le_bytes)?, TextCode::Utf16Le, false)
        }
        [0, a, 0, b, ..] if *a != 0 && *b != 0 => {
            (wide(bytes, u16::from_be_bytes)?, TextCode::Utf16Be, false)
        }
        _ => {
            let rest = bytes.strip_prefix(b"\xEF\xBB\xBF");
            match std::str::from_utf8(rest.unwrap_or(bytes)) {
                Ok(s) => (s.into(), TextCode::Utf8, rest.is_some()),
                Err(_) => (
                    bytes.iter().copied().map(western).collect(),
                    TextCode::Western,
                    false,
                ),
            }
        }
    };
    let ends = ends(&text);
    let form = TextForm { code, mark, ends };
    // The last word has the way back: whatever is odd here comes out as other bytes.
    let same = !text.contains('\0') && bytes_of(&text, form).is_ok_and(|b| b == bytes);
    same.then_some((text, form))
}

fn wide(bytes: &[u8], of: fn([u8; 2]) -> u16) -> Option<String> {
    let units: Vec<u16> = bytes.chunks_exact(2).map(|b| of([b[0], b[1]])).collect();
    String::from_utf16(&units).ok()
}

/// The bytes of a file with this text. The error is a sign that this code doesn't have.
pub fn bytes_of(text: &str, form: TextForm) -> Result<Vec<u8>, char> {
    let mark = if form.mark { "\u{feff}" } else { "" };
    let units = |of: fn(u16) -> [u8; 2]| {
        let all = mark.encode_utf16().chain(text.encode_utf16());
        all.flat_map(of).collect()
    };
    Ok(match form.code {
        TextCode::Utf8 => [mark.as_bytes(), text.as_bytes()].concat(),
        TextCode::Utf16Le => units(u16::to_le_bytes),
        TextCode::Utf16Be => units(u16::to_be_bytes),
        TextCode::Western => text
            .chars()
            .map(|c| to_western(c).ok_or(c))
            .collect::<Result<_, _>>()?,
    })
}

/// Lines and how each of them ends. The last one has no end.
fn lines(text: &str) -> Vec<(&str, &'static str)> {
    let (mut all, mut rest) = (vec![], text);
    while let Some(i) = rest.find(['\n', '\r']) {
        let end = match &rest.as_bytes()[i..] {
            [b'\r', b'\n', ..] => "\r\n",
            [b'\r', ..] => "\r",
            _ => "\n",
        };
        all.push((&rest[..i], end));
        rest = &rest[i + end.len()..];
    }
    all.push((rest, ""));
    all
}

const fn sign(ends: LineEnds) -> &'static str {
    match ends {
        LineEnds::Lf => "\n",
        LineEnds::Crlf => "\r\n",
        LineEnds::Cr => "\r",
    }
}

/// How most lines end.
fn ends(text: &str) -> LineEnds {
    let (mut lf, mut crlf, mut cr) = (0, 0, 0);
    for (_, end) in lines(text) {
        match end {
            "\n" => lf += 1,
            "\r\n" => crlf += 1,
            "\r" => cr += 1,
            _ => {}
        }
    }
    if crlf > lf && crlf >= cr {
        LineEnds::Crlf
    } else if cr > lf {
        LineEnds::Cr
    } else {
        LineEnds::Lf
    }
}

/// Every line ends with `\n`, as an editor has it.
pub fn plain(text: &str) -> String {
    if !text.contains('\r') {
        return text.into();
    }
    text.replace("\r\n", "\n").replace('\r', "\n")
}

/// Text from an editor, with the line ends of the file. When `old` has more than one kind, each line that was there keeps
/// its own: the ones before and after what changed for sure, and in between those with the same words, in their order.
pub fn with_ends(new: &str, old: &str, ends: LineEnds) -> String {
    let (new, usual) = (plain(new), sign(ends));
    let was = lines(old);
    let mixed = was.iter().any(|(_, e)| !e.is_empty() && *e != usual);
    if !mixed {
        return if usual == "\n" {
            new
        } else {
            new.replace('\n', usual)
        };
    }
    let now: Vec<&str> = new.split('\n').collect();
    let mut its = vec![usual; now.len()];
    let most = was.len().min(now.len());
    let front = (0..most).take_while(|i| was[*i].0 == now[*i]).count();
    let same = |i: &usize| was[was.len() - 1 - i].0 == now[now.len() - 1 - i];
    let back = (0..most - front).take_while(same).count();
    let keep = |e: &'static str| if e.is_empty() { usual } else { e };
    for i in 0..front {
        its[i] = keep(was[i].1);
    }
    for i in 0..back {
        its[now.len() - 1 - i] = keep(was[was.len() - 1 - i].1);
    }
    let mut places: HashMap<&str, Vec<usize>> = HashMap::new();
    for (i, (l, _)) in was.iter().enumerate().take(was.len() - back).skip(front) {
        places.entry(l).or_default().push(i);
    }
    let mut from = front;
    for i in front..now.len() - back {
        let next = places
            .get(now[i])
            .and_then(|p| p.get(p.partition_point(|x| *x < from)));
        if let Some(at) = next {
            (its[i], from) = (keep(was[*at].1), at + 1);
        }
    }
    let mut out = String::with_capacity(new.len() + now.len());
    for (i, line) in now.iter().enumerate() {
        out += line;
        if i + 1 < now.len() {
            out += its[i];
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn there_and_back(bytes: &[u8], code: TextCode, mark: bool, ends: LineEnds) {
        let (text, form) = read(bytes).unwrap();
        assert_eq!(form, TextForm { code, mark, ends }, "{bytes:?}");
        // As an editor gives it back: only `\n`.
        let again = with_ends(&plain(&text), &text, form.ends);
        assert_eq!(bytes_of(&again, form).unwrap(), bytes, "{text:?}");
    }

    #[test]
    fn every_code_and_line_end_stays() {
        use LineEnds::*;
        use TextCode::*;
        for (t, ends) in [
            ("a\nb\n", Lf),
            ("a\r\nb\r\n", Crlf),
            ("a\rb\r", Cr),
            ("a", Lf),
            ("", Lf),
            ("a\r\nb\nc\r\n", Crlf),
            ("a\nb\r\nc\rd\n", Lf),
            ("\r\n\r\n\n", Crlf),
            ("a\n\rb", Lf),
            ("é 日本 😀\r\nx", Crlf),
        ] {
            there_and_back(t.as_bytes(), Utf8, false, ends);
            there_and_back(format!("\u{feff}{t}").as_bytes(), Utf8, true, ends);
            let wide = |of: fn(u16) -> [u8; 2]| {
                format!("\u{feff}{t}")
                    .encode_utf16()
                    .flat_map(of)
                    .collect::<Vec<_>>()
            };
            there_and_back(&wide(u16::to_le_bytes), Utf16Le, true, ends);
            there_and_back(&wide(u16::to_be_bytes), Utf16Be, true, ends);
        }
        there_and_back(b"a\0b\0\r\0\n\0", Utf16Le, false, Crlf);
        let all: Vec<u8> = (1..=255).filter(|b| !b"\r\n".contains(b)).collect();
        there_and_back(&all, Western, false, Lf);
        assert_eq!(read(b"caf\xe9 \x80").unwrap().0, "café €");
    }

    #[test]
    fn what_a_save_would_change_is_not_given() {
        for bytes in [
            &b"a\0b"[..],
            b"\xff\xfea\0b",
            b"\xff\xfe\x00\xd8",
            b"\xff\xfe\0\0",
            b"\x89PNG\r\n\x1a\n\0\0",
        ] {
            assert_eq!(read(bytes), None, "{bytes:?}");
        }
        let form = TextForm {
            code: TextCode::Western,
            mark: false,
            ends: LineEnds::Lf,
        };
        assert_eq!(bytes_of("a€b", form).unwrap(), b"a\x80b");
        assert_eq!(bytes_of("a😀", form), Err('😀'));
        assert_eq!(bytes_of("\u{81}\u{80}", form), Err('\u{80}'));
    }

    #[test]
    fn mixed_line_ends_stay_with_their_lines() {
        let old = "one\r\ntwo\nthree\r\nfour\nfive\r\nsix\r\n";
        let save = |new: &str| with_ends(new, old, LineEnds::Crlf);
        assert_eq!(save("one\ntwo\nthree\nfour\nfive\nsix\n"), old);
        assert_eq!(
            save("one\nnew\ntwo\nthree\nfour\nfive\nsix\n"),
            format!("one\r\nnew\r\n{}", &old[5..])
        );
        // Two places changed: what is in between keeps its own.
        assert_eq!(
            save("1\ntwo\nthree\nfour\n5\nsix\n"),
            "1\r\ntwo\nthree\r\nfour\n5\r\nsix\r\n"
        );
        assert_eq!(save("two\n"), "two\n");
        assert_eq!(save(""), "");
        assert_eq!(with_ends("a\r\nb", "", LineEnds::Lf), "a\nb");
        assert_eq!(
            with_ends("a\nb", "x\ny\n", LineEnds::Crlf),
            "a\r\nb",
            "the form counts"
        );
    }
}
