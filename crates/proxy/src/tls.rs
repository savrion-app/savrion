//! Reads the first message of a TLS connection, which isn't encrypted, to see which name is asked for.

#[derive(Debug, PartialEq)]
pub(crate) enum Hello {
    /// More bytes are needed.
    More,
    /// Not a message we can read for sure.
    Broken,
    /// The name, if one is given.
    Name(Option<String>),
}

/// Real ones are 200 to 2,000 bytes.
const MAX: usize = 16 * 1024;

/// The message may be cut over several records. A filter that only looks at the first one is easy to fool.
#[derive(Default)]
pub(crate) struct Reader {
    message: Vec<u8>,
    /// So many bytes were read already. Reading all again for each new byte would be slow.
    used: usize,
}

impl Reader {
    /// `bytes`: everything since the start of the connection.
    pub fn read(&mut self, bytes: &[u8]) -> Hello {
        loop {
            match &self.message[..] {
                [1, a, b, c, body @ ..] => {
                    let len = u32::from_be_bytes([0, *a, *b, *c]) as usize;
                    if len > MAX || body.len() > len {
                        return Hello::Broken;
                    }
                    if body.len() == len {
                        return name(body).map_or(Hello::Broken, Hello::Name);
                    }
                }
                [] | [1, ..] => {}
                _ => return Hello::Broken,
            }
            let rest = &bytes[self.used..];
            if rest.iter().zip([22, 3]).any(|(have, want)| *have != want) {
                return Hello::Broken;
            }
            let [_, _, _, a, b, after @ ..] = rest else {
                return Hello::More;
            };
            let len = usize::from(u16::from_be_bytes([*a, *b]));
            if len == 0 || len > MAX {
                return Hello::Broken;
            }
            let Some(part) = after.get(..len) else {
                return Hello::More;
            };
            self.message.extend_from_slice(part);
            self.used += 5 + len;
        }
    }
}

/// None: broken. Some(None): no name in it.
fn name(mut body: &[u8]) -> Option<Option<String>> {
    take(&mut body, 2 + 32)?; // version, random
    short(&mut body)?; // session
    long(&mut body)?; // ciphers
    short(&mut body)?; // compression
    if body.is_empty() {
        return Some(None);
    }
    let mut extensions = long(&mut body)?;
    let mut found = None;
    while !extensions.is_empty() {
        let kind = take(&mut extensions, 2)?;
        let mut data = long(&mut extensions)?;
        if kind != [0, 0] {
            continue;
        }
        let mut list = long(&mut data)?;
        let kind = take(&mut list, 1)?;
        let name = long(&mut list)?;
        // Exactly one name. With two, the server could choose the other one.
        if kind != [0] || !list.is_empty() || !data.is_empty() || found.is_some() {
            return None;
        }
        found = Some(String::from_utf8(name.to_vec()).ok()?);
    }
    body.is_empty().then_some(found)
}

fn take<'a>(from: &mut &'a [u8], len: usize) -> Option<&'a [u8]> {
    let (part, rest) = from.split_at_checked(len)?;
    *from = rest;
    Some(part)
}

fn short<'a>(from: &mut &'a [u8]) -> Option<&'a [u8]> {
    let len = take(from, 1)?[0];
    take(from, len.into())
}

fn long<'a>(from: &mut &'a [u8]) -> Option<&'a [u8]> {
    let len = take(from, 2)?;
    take(from, u16::from_be_bytes([len[0], len[1]]).into())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    fn hello(bytes: &[u8]) -> Hello {
        Reader::default().read(bytes)
    }

    fn sized(bytes: &[u8]) -> Vec<u8> {
        [&(bytes.len() as u16).to_be_bytes(), bytes].concat()
    }

    /// The first message of a real client, cut into records of `cut` bytes.
    pub fn client_hello(names: &[&str], cut: usize) -> Vec<u8> {
        let mut extensions = [&[0, 43][..], &sized(&[2, 3, 4])].concat();
        for name in names {
            let entry = sized(&[&[0][..], &sized(name.as_bytes())].concat());
            extensions.extend([&[0, 0][..], &sized(&entry)].concat());
        }
        let body = [
            &[3, 3][..],
            &[7; 32],
            &[0],
            &sized(&[0x13, 1]),
            &[1, 0],
            &sized(&extensions),
        ]
        .concat();
        let message = [&[1, 0][..], &sized(&body)].concat();
        let record = |part: &[u8]| [&[22, 3, 1][..], &sized(part)].concat();
        message.chunks(cut).flat_map(record).collect()
    }

    #[test]
    fn finds_the_name_also_in_pieces() {
        let found = Hello::Name(Some("example.com".into()));
        for cut in [1, 3, 4, 5, 50, 9999] {
            let bytes = client_hello(&["example.com"], cut);
            assert_eq!(hello(&bytes), found, "cut at {cut}");
            let mut reader = Reader::default();
            for end in 0..bytes.len() {
                let now = reader.read(&bytes[..end]);
                assert_eq!(now, Hello::More, "cut {cut}, {end} bytes");
            }
            assert_eq!(reader.read(&bytes), found, "cut at {cut}");
        }
        assert_eq!(hello(&client_hello(&[], 9999)), Hello::Name(None));
    }

    #[test]
    fn crumbs_cost_little() {
        let mut bytes = [1, 0, 0x3f, 0xff].map(|b| [22, 3, 1, 0, 1, b]).concat();
        bytes.extend([22, 3, 1, 0, 1, 0].repeat(16_000));
        let (mut reader, begin) = (Reader::default(), std::time::Instant::now());
        for end in 0..bytes.len() {
            assert_eq!(reader.read(&bytes[..end]), Hello::More);
        }
        assert!(begin.elapsed().as_millis() < 500, "{:?}", begin.elapsed());
    }

    #[test]
    fn unclear_ones_are_broken() {
        assert_eq!(hello(&client_hello(&["a.nl", "b.nl"], 9999)), Hello::Broken);
        assert_eq!(hello(b"GET / HTTP/1.1"), Hello::Broken);
        assert_eq!(hello(&[22, 3, 1, 0, 0]), Hello::Broken);
        assert_eq!(hello(&[22, 3, 1, 0, 4, 2, 0, 0, 0]), Hello::Broken);
        assert_eq!(hello(&[22, 3, 1, 0, 4, 1, 255, 0, 0]), Hello::Broken);
        // Every single changed byte gives an answer, never a crash.
        let good = client_hello(&["example.com"], 9999);
        for i in 0..good.len() {
            for v in [0, 1, 127, 255] {
                let mut bytes = good.clone();
                bytes[i] = v;
                hello(&bytes);
            }
        }
    }
}
