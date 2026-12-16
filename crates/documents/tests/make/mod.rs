//! Makes the files for the tests.
#![allow(dead_code)]

use flate2::{Compression, Crc, write::DeflateEncoder};
use std::io::Write;
use std::path::PathBuf;

pub struct Part {
    pub name: String,
    pub method: u16,
    pub flags: u16,
    pub crc: u32,
    pub size: u32,
    pub packed: Vec<u8>,
}

pub fn part(name: &str, data: &[u8]) -> Part {
    let mut crc = Crc::new();
    crc.update(data);
    let mut e = DeflateEncoder::new(Vec::new(), Compression::fast());
    e.write_all(data).unwrap();
    Part {
        name: name.into(),
        method: 8,
        flags: 0,
        crc: crc.sum(),
        size: data.len() as u32,
        packed: e.finish().unwrap(),
    }
}

pub fn pack(parts: &[Part]) -> Vec<u8> {
    let (mut out, mut list) = (Vec::new(), Vec::new());
    let put = |to: &mut Vec<u8>, short: &[u16], long: &[u32], rest: &[u16]| {
        short
            .iter()
            .for_each(|n| to.extend_from_slice(&n.to_le_bytes()));
        long.iter()
            .for_each(|n| to.extend_from_slice(&n.to_le_bytes()));
        rest.iter()
            .for_each(|n| to.extend_from_slice(&n.to_le_bytes()));
    };
    for p in parts {
        let at = out.len() as u32;
        let sizes = [p.crc, p.packed.len() as u32, p.size];
        let name = p.name.len() as u16;
        out.extend_from_slice(b"PK\x03\x04");
        put(
            &mut out,
            &[20, p.flags, p.method, 0, 0x21],
            &sizes,
            &[name, 0],
        );
        out.extend_from_slice(p.name.as_bytes());
        out.extend_from_slice(&p.packed);
        list.extend_from_slice(b"PK\x01\x02");
        put(
            &mut list,
            &[20, 20, p.flags, p.method, 0, 0x21],
            &sizes,
            &[name, 0, 0, 0, 0],
        );
        put(&mut list, &[], &[0, at], &[]);
        list.extend_from_slice(p.name.as_bytes());
    }
    let (at, n) = (out.len() as u32, parts.len() as u16);
    out.extend_from_slice(&list);
    out.extend_from_slice(b"PK\x05\x06");
    put(&mut out, &[0, 0, n, n], &[list.len() as u32, at], &[0]);
    out
}

pub fn zip(parts: &[(&str, &str)]) -> Vec<u8> {
    let all: Vec<_> = parts.iter().map(|p| part(p.0, p.1.as_bytes())).collect();
    pack(&all)
}

pub struct Folder(pub tempfile::TempDir);

impl Folder {
    pub fn new() -> Folder {
        Folder(tempfile::tempdir().unwrap())
    }
    pub fn file(&self, name: &str, data: impl AsRef<[u8]>) -> PathBuf {
        let path = self.0.path().join(name);
        std::fs::write(&path, data).unwrap();
        path
    }
}

pub const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

pub fn rels(all: &[(&str, &str, &str)]) -> String {
    let one = |(id, kind, to): &(&str, &str, &str)| {
        let mode = if to.contains("://") {
            " TargetMode=\"External\""
        } else {
            ""
        };
        format!(r#"<Relationship Id="{id}" Type="{REL}/{kind}" Target="{to}"{mode}/>"#)
    };
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{}</Relationships>"#,
        all.iter().map(one).collect::<String>()
    )
}

/// Word with headings ("Kop1" as in Dutch Word), a numbered list (1), a list with dots (2) and contract numbers (3).
pub fn docx_parts(body: &str) -> Vec<(String, String)> {
    let w = format!(
        r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="{REL}" xmlns:mc="m" xmlns:wps="s""#
    );
    let lvl = |i: u8, format: &str, text: &str| {
        format!(
            r#"<w:lvl w:ilvl="{i}"><w:start w:val="1"/><w:numFmt w:val="{format}"/><w:lvlText w:val="{text}"/></w:lvl>"#
        )
    };
    let numbering = format!(
        r#"<w:numbering {w}><w:abstractNum w:abstractNumId="10">{}{}</w:abstractNum><w:abstractNum w:abstractNumId="11">{}</w:abstractNum><w:abstractNum w:abstractNumId="12">{}{}</w:abstractNum><w:num w:numId="1"><w:abstractNumId w:val="10"/></w:num><w:num w:numId="2"><w:abstractNumId w:val="11"/></w:num><w:num w:numId="3"><w:abstractNumId w:val="12"/></w:num><w:num w:numId="4"><w:abstractNumId w:val="10"/><w:lvlOverride w:ilvl="0"><w:startOverride w:val="5"/></w:lvlOverride></w:num></w:numbering>"#,
        lvl(0, "decimal", "%1."),
        lvl(1, "lowerLetter", "%2)"),
        lvl(0, "bullet", "o"),
        lvl(0, "upperRoman", "Article %1"),
        lvl(1, "decimal", "%1.%2"),
    );
    let styles = format!(
        r#"<w:styles {w}><w:style w:type="paragraph" w:styleId="Kop1"><w:name w:val="heading 1"/><w:rPr><w:b/></w:rPr></w:style><w:style w:type="paragraph" w:styleId="Mine"><w:name w:val="My head"/><w:basedOn w:val="Kop1"/></w:style><w:style w:type="paragraph" w:styleId="Lijst"><w:name w:val="List Number"/><w:pPr><w:numPr><w:numId w:val="1"/></w:numPr></w:pPr></w:style><w:style w:type="character" w:styleId="Strong"><w:name w:val="Strong"/><w:rPr><w:b/></w:rPr></w:style><w:style w:styleId="A"><w:basedOn w:val="B"/></w:style><w:style w:styleId="B"><w:basedOn w:val="A"/></w:style></w:styles>"#
    );
    let notes = format!(
        r#"<w:footnotes {w}><w:footnote w:type="separator" w:id="-1"><w:p><w:r><w:separator/></w:r></w:p></w:footnote><w:footnote w:id="1"><w:p><w:r><w:footnoteRef/><w:t> See page 4.</w:t></w:r></w:p></w:footnote></w:footnotes>"#
    );
    let document = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document {w}><w:body>{body}<w:sectPr><w:pgSz w:w="1"/></w:sectPr></w:body></w:document>"#
    );
    [
        ("[Content_Types].xml", "<Types/>".into()),
        (
            "_rels/.rels",
            rels(&[("r1", "officeDocument", "/word/document.xml")]),
        ),
        ("word/document.xml", document),
        (
            "word/_rels/document.xml.rels",
            rels(&[
                ("r1", "styles", "styles.xml"),
                ("r2", "numbering", "numbering.xml"),
                ("r3", "footnotes", "footnotes.xml"),
                ("r9", "hyperlink", "https://savrion.example/a?b=1&amp;c=2"),
            ]),
        ),
        ("word/styles.xml", styles),
        ("word/numbering.xml", numbering),
        ("word/footnotes.xml", notes),
    ]
    .map(|(n, d)| (n.to_string(), d))
    .to_vec()
}

pub fn docx(body: &str) -> Vec<u8> {
    let parts = docx_parts(body);
    let parts: Vec<_> = parts.iter().map(|p| (&p.0[..], &p.1[..])).collect();
    // Without the footnote, to keep most tests short
    let keep = |p: &&(&str, &str)| body.contains("footnoteReference") || !p.0.contains("footnotes");
    zip(&parts.iter().filter(keep).copied().collect::<Vec<_>>())
}

/// One paragraph. `style` can be empty.
pub fn p(style: &str, text: &str) -> String {
    format!(
        r#"<w:p><w:pPr><w:pStyle w:val="{style}"/></w:pPr><w:r><w:t xml:space="preserve">{text}</w:t></w:r></w:p>"#
    )
}

pub fn table(rows: &[&[&str]]) -> String {
    let cell = |c: &&str| format!("<w:tc><w:tcPr/>{}</w:tc>", p("", c));
    let row = |r: &&[&str]| format!("<w:tr>{}</w:tr>", r.iter().map(cell).collect::<String>());
    let rows: String = rows.iter().map(row).collect();
    format!("<w:tbl><w:tblPr/><w:tblGrid/>{rows}</w:tbl>")
}

pub fn xlsx_parts(sheets: &[(&str, &str)]) -> Vec<(String, String)> {
    let x = format!(
        r#"xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="{REL}""#
    );
    let mut list = String::new();
    let mut links = vec![
        ("s1".to_string(), "styles", "styles.xml".to_string()),
        ("s2".into(), "sharedStrings", "sharedStrings.xml".into()),
    ];
    let mut parts = Vec::new();
    for (i, (name, data)) in sheets.iter().enumerate() {
        let state = if name.starts_with("Hidden") {
            " state=\"hidden\""
        } else {
            ""
        };
        list += &format!(
            r#"<sheet name="{name}" sheetId="{}"{state} r:id="r{i}"/>"#,
            i + 1
        );
        links.push((format!("r{i}"), "worksheet", format!("worksheets/s{i}.xml")));
        parts.push((
            format!("xl/worksheets/s{i}.xml"),
            format!("<worksheet {x}><sheetData>{data}</sheetData></worksheet>"),
        ));
    }
    let links: Vec<_> = links.iter().map(|l| (&l.0[..], l.1, &l.2[..])).collect();
    // Looks: 0 nothing, 1 money, 2 percent, 3 date, 4 bold with thousands, 5 thousands
    let styles = format!(
        r#"<styleSheet {x}><numFmts><numFmt numFmtId="164" formatCode="&quot;€&quot;#,##0.00"/><numFmt numFmtId="165" formatCode="d mmm yyyy"/></numFmts><fonts><font><sz val="11"/></font><font><b/></font></fonts><cellStyleXfs><xf numFmtId="9"/></cellStyleXfs><cellXfs><xf numFmtId="0" fontId="0"/><xf numFmtId="164" fontId="0"/><xf numFmtId="9" fontId="0"/><xf numFmtId="165" fontId="0"/><xf numFmtId="3" fontId="1"/><xf numFmtId="3" fontId="0"/></cellXfs><dxfs><dxf><font><b/></font><numFmt numFmtId="164" formatCode="0"/></dxf></dxfs></styleSheet>"#
    );
    let strings = format!(
        r#"<sst {x}><si><t>Pool hire</t></si><si><r><t xml:space="preserve">Money </t></r><r><rPr><b/></rPr><t>in</t></r><rPh sb="0" eb="1"><t>no</t></rPh></si></sst>"#
    );
    parts.extend([
        (
            "_rels/.rels".to_string(),
            rels(&[("r1", "officeDocument", "xl/workbook.xml")]),
        ),
        (
            "xl/workbook.xml".into(),
            format!("<workbook {x}><sheets>{list}</sheets></workbook>"),
        ),
        ("xl/_rels/workbook.xml.rels".into(), rels(&links)),
        ("xl/styles.xml".into(), styles),
        ("xl/sharedStrings.xml".into(), strings),
    ]);
    parts
}

pub fn xlsx(sheets: &[(&str, &str)]) -> Vec<u8> {
    let parts = xlsx_parts(sheets);
    zip(&parts
        .iter()
        .map(|p| (&p.0[..], &p.1[..]))
        .collect::<Vec<_>>())
}

/// A sheet from text: cells between `|`, formulas begin with `=` and can have their value behind `->`.
pub fn cells(text: &str) -> String {
    let mut out = String::new();
    for (r, line) in text.trim().lines().enumerate() {
        out += "<row>";
        for (c, cell) in line.split('|').map(str::trim).enumerate() {
            let place = documents::name(r as u32 + 1, c as u32 + 1);
            out += &match cell {
                "" => continue,
                f if f.starts_with('=') => {
                    let (f, v) = f[1..].split_once("->").unwrap_or((&f[1..], ""));
                    format!(
                        r#"<c r="{place}"><f>{}</f><v>{}</v></c>"#,
                        f.trim(),
                        v.trim()
                    )
                }
                n if n.parse::<f64>().is_ok() => format!(r#"<c r="{place}"><v>{n}</v></c>"#),
                t => format!(r#"<c r="{place}" t="inlineStr"><is><t>{t}</t></is></c>"#),
            };
        }
        out += "</row>";
    }
    out
}

/// Slides as (the inside of the slide, the notes).
pub fn pptx_parts(slides: &[(&str, &str)]) -> Vec<(String, String)> {
    let x = format!(
        r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:r="{REL}""#
    );
    let (mut list, mut links, mut parts) = (String::new(), Vec::new(), Vec::new());
    for (i, (shapes, notes)) in slides.iter().enumerate() {
        list += &format!(r#"<p:sldId id="{}" r:id="r{i}"/>"#, 256 + i);
        // The number of the file isn't the place in the show
        let file = slides.len() - i;
        links.push((format!("r{i}"), format!("slides/slide{file}.xml")));
        let show = if shapes.contains("hidden") {
            " show=\"0\""
        } else {
            ""
        };
        parts.push((
            format!("ppt/slides/slide{file}.xml"),
            format!("<p:sld {x}{show}><p:cSld><p:spTree>{shapes}</p:spTree></p:cSld></p:sld>"),
        ));
        if !notes.is_empty() {
            parts.push((
                format!("ppt/slides/_rels/slide{file}.xml.rels"),
                rels(&[("r1", "notesSlide", &format!("../notesSlides/n{file}.xml"))]),
            ));
            parts.push((
                format!("ppt/notesSlides/n{file}.xml"),
                format!(
                    "<p:notes {x}>{}{}</p:notes>",
                    shape(r#"type="sldNum""#, &["3"]),
                    shape(r#"type="body" idx="1""#, &[notes])
                ),
            ));
        }
    }
    let links: Vec<_> = links
        .iter()
        .map(|l| (&l.0[..], "slide", &l.1[..]))
        .collect();
    parts.extend([
        (
            "_rels/.rels".to_string(),
            rels(&[("r1", "officeDocument", "ppt/presentation.xml")]),
        ),
        (
            "ppt/presentation.xml".into(),
            format!("<p:presentation {x}><p:sldIdLst>{list}</p:sldIdLst></p:presentation>"),
        ),
        ("ppt/_rels/presentation.xml.rels".into(), rels(&links)),
    ]);
    parts
}

pub fn pptx(slides: &[(&str, &str)]) -> Vec<u8> {
    let parts = pptx_parts(slides);
    zip(&parts
        .iter()
        .map(|p| (&p.0[..], &p.1[..]))
        .collect::<Vec<_>>())
}

/// A box on a slide. `holder` says what it's for.
pub fn shape(holder: &str, lines: &[&str]) -> String {
    let line = |l: &&str| format!("<a:p><a:r><a:rPr/><a:t>{l}</a:t></a:r></a:p>");
    let lines: String = lines.iter().map(line).collect();
    format!(
        "<p:sp><p:nvSpPr><p:nvPr><p:ph {holder}/></p:nvPr></p:nvSpPr><p:txBody><a:bodyPr/>{lines}</p:txBody></p:sp>"
    )
}
