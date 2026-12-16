//! The outside of Word, Excel and PowerPoint files: a zip with XML parts. Files can come from strangers, so everything
//! here counts what it reads and stops in time. Our own small zip reader, because it has to refuse more than others do.

use crate::diff::hash;
use crate::{Room, Unseen, big, broken, closed, odd};
use flate2::{Crc, read::DeflateDecoder};
use protocol::Problem;
use quick_xml::XmlVersion;
use quick_xml::escape::resolve_predefined_entity;
use quick_xml::events::{BytesStart, Event};
use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap};
use std::fs::File;
use std::io::{self, BufRead, BufReader, ErrorKind, Read, Seek, SeekFrom};

/// All parts of one file together, unpacked. Nothing is ever unpacked as a whole: this limits time, not memory.
const MAX_UNPACKED: u64 = 256 << 20;
const MAX_PARTS: u64 = 20_000;
const MAX_LIST: u64 = 8 << 20;
/// One tag or one piece of text.
const MAX_PIECE: usize = 8 << 20;
/// Word itself stays far under this. It also limits how deep our own functions go.
const MAX_DEPTH: usize = 256;

pub struct Package {
    file: File,
    /// By name in small letters, because Office doesn't see a difference either.
    parts: BTreeMap<String, Part>,
    left: u64,
}

#[derive(Clone, Copy)]
struct Part {
    head: u64,
    packed: u64,
    size: u64,
    crc: u32,
    method: u16,
}

fn u16_at(b: &[u8], i: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(i..i + 2)?.try_into().ok()?))
}
fn u32_at(b: &[u8], i: usize) -> Option<u64> {
    let n = u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?);
    Some(n.into())
}
fn u64_at(b: &[u8], i: usize) -> Option<u64> {
    Some(u64::from_le_bytes(b.get(i..i + 8)?.try_into().ok()?))
}

impl Package {
    /// None: the file is empty. That's what Windows makes with "New" and "Word document" in a folder.
    pub fn open(mut file: File) -> Result<Option<Package>, Problem> {
        if file.metadata().map_err(closed)?.len() == 0 {
            return Ok(None);
        }
        let mut start = [0; 8];
        let long = file.read_exact(&mut start).is_ok();
        if long && start == *b"\xD0\xCF\x11\xE0\xA1\xB1\x1A\xE1" {
            return Err(odd(
                "This file has a password, or it was saved by a very old version of Office. Save it without a password in \
                 a new file to see it here.",
                "an OLE file, not a zip",
            ));
        }
        let list = list(&mut file)
            .map_err(broken)?
            .ok_or_else(|| broken("no list of parts"))?;
        let mut p = Package {
            file,
            parts: BTreeMap::new(),
            left: MAX_UNPACKED,
        };
        p.fill(&list)?;
        Ok(Some(p))
    }

    fn fill(&mut self, mut b: &[u8]) -> Result<(), Problem> {
        while !b.is_empty() {
            let entry = || -> Option<(String, Part, u16, usize)> {
                if u32_at(b, 0)? != 0x0201_4b50 {
                    return None;
                }
                let (name, extra, note) = (u16_at(b, 28)?, u16_at(b, 30)?, u16_at(b, 32)?);
                let name_end = 46 + usize::from(name);
                let extra_end = name_end + usize::from(extra);
                let mut part = Part {
                    method: u16_at(b, 10)?,
                    crc: u32_at(b, 16)? as u32,
                    packed: u32_at(b, 20)?,
                    size: u32_at(b, 24)?,
                    head: u32_at(b, 42)?,
                };
                // Sizes of 64 bits, which some banks and Java programs always write
                let mut x = b.get(name_end..extra_end)?;
                while x.len() >= 4 {
                    let end = 4 + usize::from(u16_at(x, 2)?);
                    if u16_at(x, 0)? == 1 {
                        let mut at = 4;
                        for n in [&mut part.size, &mut part.packed, &mut part.head] {
                            if *n == 0xffff_ffff {
                                *n = u64_at(x.get(..end)?, at)?;
                                at += 8;
                            }
                        }
                    }
                    x = x.get(end..)?;
                }
                let name = String::from_utf8_lossy(&b[46..name_end]);
                let name = name.replace('\\', "/").to_lowercase();
                Some((name, part, u16_at(b, 8)?, extra_end + usize::from(note)))
            };
            let (name, part, flags, end) = entry().ok_or_else(|| broken("the list of parts"))?;
            if flags & 1 != 0 {
                return Err(odd(
                    "This file has a password. Save it without one to see it here.",
                    "an encrypted part",
                ));
            }
            // With two parts of one name, Office could show another text than we do
            if !name.ends_with('/') && self.parts.insert(name.clone(), part).is_some() {
                return Err(broken(format!("{name} is in there twice")));
            }
            b = b.get(end..).ok_or_else(|| broken("the list of parts"))?;
        }
        Ok(())
    }

    /// None: there is no such part.
    pub fn xml(&mut self, name: &str) -> Result<Option<Xml<'_>>, Problem> {
        let Some(part) = self.parts.get(&name.to_lowercase()).copied() else {
            return Ok(None);
        };
        let mut head = [0; 30];
        self.file
            .seek(SeekFrom::Start(part.head))
            .and_then(|_| self.file.read_exact(&mut head))
            .map_err(broken)?;
        let skip = || {
            let sure = u32_at(&head, 0)? == 0x0403_4b50;
            sure.then_some(i64::from(u16_at(&head, 26)?) + i64::from(u16_at(&head, 28)?))
        };
        let skip = skip().ok_or_else(|| broken(format!("{name} isn't where it should be")))?;
        self.file.seek(SeekFrom::Current(skip)).map_err(broken)?;
        let packed = (&mut self.file).take(part.packed);
        let from: Box<dyn Read> = match part.method {
            0 => Box::new(packed),
            8 => Box::new(DeflateDecoder::new(packed)),
            m => {
                return Err(odd(
                    "This file is packed in a way we don't know. Open it in Office and save it again.",
                    format!("method {m}"),
                ));
            }
        };
        let mut r = quick_xml::Reader::from_reader(Fence {
            from: BufReader::new(Counted {
                from,
                crc: Crc::new(),
                want: part.crc,
                left: &mut self.left,
            }),
            piece: 0,
        });
        r.config_mut().expand_empty_elements = true;
        Ok(Some(Xml {
            r,
            buf: Vec::new(),
            depth: 0,
        }))
    }

    /// The links from one part to others, by their id.
    pub fn rels(&mut self, part: &str) -> Result<HashMap<String, Rel>, Problem> {
        let (dir, name) = part.rsplit_once('/').unwrap_or(("", part));
        let path = format!("{dir}/_rels/{name}.rels");
        let mut all = HashMap::new();
        let Some(mut x) = self.xml(path.trim_start_matches('/'))? else {
            return Ok(all);
        };
        let mut room = Room::new(8 << 20);
        loop {
            match x.next()? {
                Node::Open(t) if t.name() == "Relationship" => {
                    let (Some(id), Some(kind), Some(target)) =
                        (t.get("Id"), t.get("Type"), t.get("Target"))
                    else {
                        continue;
                    };
                    room.take(id.len() + target.len() + 200)?;
                    let outside = t.get("TargetMode").is_some_and(|m| m == "External");
                    let rel = Rel {
                        kind: kind.rsplit('/').next().unwrap_or("").to_string(),
                        target: if outside { target } else { join(dir, &target) },
                    };
                    all.insert(id, rel);
                }
                Node::End => return Ok(all),
                _ => {}
            }
        }
    }

    /// The part everything starts from, which can have any name.
    pub fn main(&mut self) -> Result<String, Problem> {
        let rels = self.rels("")?;
        let main = rels.into_values().find(|r| r.kind == "officeDocument");
        Ok(main.ok_or_else(|| broken("no main part"))?.target)
    }

    /// How many pages the program that saved it counted. Other programs often don't say.
    pub fn pages(&mut self) -> Option<u32> {
        let mut x = self.xml("docProps/app.xml").ok()??;
        let mut here = false;
        loop {
            match x.next().ok()? {
                Node::Open(t) => here = t.name() == "Pages",
                Node::Text(t) if here => return t.trim().parse().ok().filter(|n| *n > 0),
                Node::Close(_) => here = false,
                Node::End => return None,
                Node::Text(_) => {}
            }
        }
    }

    /// What we leave out when we make text of it, in words.
    pub fn left_out(&self) -> Vec<String> {
        let count = |part: &str| self.parts.keys().filter(|n| n.contains(part)).count();
        let mut all = Vec::new();
        for (n, one) in [
            (count("/media/"), "picture"),
            (count("/charts/chart"), "chart"),
            (count("/embeddings/"), "file inside it"),
        ] {
            match n {
                0 => {}
                1 => all.push(format!("1 {one}")),
                _ if one.ends_with("it") => all.push(format!("{n} files inside it")),
                _ => all.push(format!("{n} {one}s")),
            }
        }
        if count("comments") > 0 {
            all.push("comments".into());
        }
        if count("word/header") + count("word/footer") > 0 {
            all.push("headers and footers".into());
        }
        if count("vbaproject.bin") > 0 {
            all.push("macros".into());
        }
        all
    }

    /// A fingerprint of all we don't show, to say that it changed.
    pub fn unseen(&mut self) -> BTreeMap<Unseen, Vec<u64>> {
        let mut all: BTreeMap<Unseen, Vec<u64>> = BTreeMap::new();
        for (name, part) in self.parts.clone() {
            let file = name.rsplit('/').next().unwrap_or("");
            let (kind, has_text) = match () {
                () if name.contains("/media/") => (Unseen::Pictures, false),
                () if name.contains("/embeddings/") => (Unseen::Embedded, false),
                () if file == "vbaproject.bin" => (Unseen::Macros, false),
                () if name.contains("_rels/")
                    || name.starts_with("docprops/")
                    || name.starts_with("customxml/")
                    || ["[content_types].xml", "calcchain.xml"].contains(&file)
                    || ["commentsex", "commentsid", "commentauthors"]
                        .iter()
                        .any(|n| file.starts_with(n)) =>
                {
                    continue;
                }
                () if name.starts_with("word/header") || name.starts_with("word/footer") => {
                    (Unseen::HeaderOrFooter, true)
                }
                () if file.contains("comment") => (Unseen::Comments, true),
                () if file.starts_with("chart") || name.contains("/diagrams/data") => {
                    (Unseen::Charts, true)
                }
                () => (Unseen::Layout, false),
            };
            // Many programs write the same XML in another way, so there only the text counts
            let print = match has_text.then(|| self.text_hash(&name)) {
                Some(Ok(None)) => continue,
                Some(Ok(Some(hash))) => hash,
                _ => u64::from(part.crc) << 32 | part.size & 0xffff_ffff,
            };
            all.entry(kind).or_default().push(print);
        }
        all.values_mut().for_each(|v| v.sort_unstable());
        all
    }

    fn text_hash(&mut self, name: &str) -> Result<Option<u64>, Problem> {
        let Some(mut x) = self.xml(name)? else {
            return Ok(None);
        };
        let mut sum = 0;
        loop {
            match x.next()? {
                Node::Text(t) if !t.trim().is_empty() => sum = hash((sum, t)),
                Node::End => return Ok(Some(sum).filter(|s| *s != 0)),
                _ => {}
            }
        }
    }
}

/// The bytes of the list at the end of a zip.
fn list(file: &mut File) -> io::Result<Option<Vec<u8>>> {
    let size = file.seek(SeekFrom::End(0))?;
    let tail = size.min(22 + 0xffff + 20);
    file.seek(SeekFrom::Start(size - tail))?;
    let mut b = Vec::new();
    file.take(tail).read_to_end(&mut b)?;
    let found = (0..b.len().saturating_sub(21)).rev().find(|&i| {
        u32_at(&b, i) == Some(0x0605_4b50)
            && u16_at(&b, i + 20).is_some_and(|note| i + 22 + usize::from(note) == b.len())
    });
    let numbers = || -> Option<(u64, u64, u64, Option<u64>)> {
        let i = found?;
        // Says where the end in 64 bits is, if there is one
        let wide = i
            .checked_sub(20)
            .filter(|&j| u32_at(&b, j) == Some(0x0706_4b50));
        Some((
            u16_at(&b, i + 10)?.into(),
            u32_at(&b, i + 12)?,
            u32_at(&b, i + 16)?,
            wide.and_then(|j| u64_at(&b, j + 8)),
        ))
    };
    let Some((mut count, mut len, mut at, wide)) = numbers() else {
        return Ok(None);
    };
    if let Some(wide) = wide {
        let mut w = [0; 56];
        file.seek(SeekFrom::Start(wide))?;
        file.read_exact(&mut w)?;
        let n = || Some((u64_at(&w, 32)?, u64_at(&w, 40)?, u64_at(&w, 48)?));
        (count, len, at) = n().unwrap_or((count, len, at));
    }
    if count > MAX_PARTS || len > MAX_LIST {
        return Ok(None);
    }
    file.seek(SeekFrom::Start(at))?;
    let mut list = Vec::new();
    file.take(len).read_to_end(&mut list)?;
    Ok((list.len() as u64 == len).then_some(list))
}

pub struct Rel {
    /// The last word of its type, such as `styles`.
    pub kind: String,
    /// The name of a part, or an address outside the file.
    pub target: String,
}

fn join(dir: &str, target: &str) -> String {
    if let Some(whole) = target.strip_prefix('/') {
        return whole.to_string();
    }
    let mut path: Vec<&str> = dir.split('/').filter(|s| !s.is_empty()).collect();
    for step in target.split('/') {
        match step {
            "" | "." => {}
            ".." => {
                path.pop();
            }
            s => path.push(s),
        }
    }
    path.join("/")
}

/// Counts what comes out of all parts together, and checks at the end that nothing is damaged.
struct Counted<'a> {
    from: Box<dyn Read + 'a>,
    crc: Crc,
    want: u32,
    left: &'a mut u64,
}

impl Read for Counted<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.from.read(buf)?;
        if n == 0 && !buf.is_empty() && self.crc.sum() != self.want {
            return Err(io::Error::new(ErrorKind::InvalidData, "wrong checksum"));
        }
        self.crc.update(&buf[..n]);
        *self.left = (*self.left)
            .checked_sub(n as u64)
            .ok_or(ErrorKind::FileTooLarge)?;
        Ok(n)
    }
}

/// `quick_xml` keeps a whole tag or text in memory, so here is where that stops.
struct Fence<R> {
    from: R,
    piece: usize,
}

impl<R: BufRead> Read for Fence<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.from.read(buf)
    }
}

impl<R: BufRead> BufRead for Fence<R> {
    fn fill_buf(&mut self) -> io::Result<&[u8]> {
        if self.piece > MAX_PIECE {
            return Err(ErrorKind::FileTooLarge.into());
        }
        self.from.fill_buf()
    }
    fn consume(&mut self, n: usize) {
        self.piece += n;
        self.from.consume(n);
    }
}

pub struct Xml<'a> {
    r: quick_xml::Reader<Fence<BufReader<Counted<'a>>>>,
    buf: Vec<u8>,
    depth: usize,
}

pub enum Node<'b> {
    /// `<a/>` gives an `Open` and a `Close` too.
    Open(Tag<'b>),
    /// How deep we are after it. An element that was opened at `depth()` is closed when this is lower.
    Close(usize),
    /// One text can come in several pieces.
    Text(Cow<'b, str>),
    End,
}

pub struct Tag<'b>(BytesStart<'b>);

impl Tag<'_> {
    /// Without the prefix, which files can choose themselves.
    pub fn name(&self) -> &str {
        local(self.0.name().into_inner())
    }
    pub fn get(&self, key: &str) -> Option<String> {
        self.find(|k| local(k) == key)
    }
    /// The id of a link to another part. Next to it there can be an `id` without prefix that means something else.
    pub fn rel(&self) -> Option<String> {
        self.find(|k| k.contains(':') && local(k) == "id")
    }
    /// For things such as `<w:b/>` and `<w:b w:val="0"/>`.
    pub fn on(&self) -> bool {
        !matches!(
            self.get("val").as_deref(),
            Some("0" | "false" | "off" | "none")
        )
    }
    fn find(&self, right: impl Fn(&str) -> bool) -> Option<String> {
        let mut all = self.0.attributes();
        let a = all
            .with_checks(false)
            .flatten()
            .find(|a| right(a.key.into_inner()))?;
        let value = a.normalized_value(XmlVersion::Implicit1_0).ok()?;
        // Names, numbers and addresses. Nothing real is longer
        (value.len() <= 1 << 15).then(|| value.into_owned())
    }
}

fn local(name: &str) -> &str {
    name.rsplit(':').next().unwrap_or(name)
}

impl Xml<'_> {
    pub fn depth(&self) -> usize {
        self.depth
    }

    pub fn next(&mut self) -> Result<Node<'_>, Problem> {
        self.buf.clear();
        self.r.get_mut().piece = 0;
        let event = self
            .r
            .read_event_into(&mut self.buf)
            .map_err(|e| match &e {
                quick_xml::Error::Io(io) if io.kind() == ErrorKind::FileTooLarge => big(&e),
                _ => broken(&e),
            })?;
        Ok(match event {
            Event::Start(t) => {
                self.depth += 1;
                if self.depth > MAX_DEPTH {
                    return Err(broken("too many elements inside each other"));
                }
                Node::Open(Tag(t))
            }
            Event::End(_) => {
                self.depth = self.depth.saturating_sub(1);
                Node::Close(self.depth)
            }
            Event::Text(t) => Node::Text(t.xml10_content()),
            Event::CData(t) => Node::Text(t.xml10_content()),
            Event::GeneralRef(r) => match r.resolve_char_ref().map_err(broken)? {
                Some(c) => Node::Text(c.to_string().into()),
                None => Node::Text(
                    resolve_predefined_entity(&r)
                        .ok_or_else(|| broken(format!("&{};", &*r)))?
                        .into(),
                ),
            },
            // Office never writes one, and it's how small files grow to gigabytes
            Event::DocType(_) => return Err(broken("it has a DOCTYPE")),
            Event::Eof if self.depth > 0 => return Err(broken("it stops halfway")),
            Event::Eof => Node::End,
            _ => Node::Text("".into()),
        })
    }

    /// Goes to the end of the element that was just opened.
    pub fn skip(&mut self) -> Result<(), Problem> {
        let d = self.depth;
        loop {
            match self.next()? {
                Node::Close(at) if at < d => return Ok(()),
                Node::End => return Ok(()),
                _ => {}
            }
        }
    }
}
