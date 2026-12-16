//! Files that are broken or made to attack. Each must end in a clear error or a document, quickly and with little memory.

mod make;

use documents::*;
use make::*;
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::time::{Duration, Instant};

struct Counting;
static NOW: AtomicUsize = AtomicUsize::new(0);
static MOST: AtomicUsize = AtomicUsize::new(0);

// SAFETY: passes everything on to the system and only counts
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        let now = NOW.fetch_add(l.size(), Relaxed) + l.size();
        MOST.fetch_max(now, Relaxed);
        unsafe { System.alloc(l) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        NOW.fetch_sub(l.size(), Relaxed);
        unsafe { System.dealloc(p, l) }
    }
}

/// The memory is counted for the whole program, so one test at a time.
static ONE: Mutex<()> = Mutex::new(());

#[global_allocator]
static COUNTING: Counting = Counting;

/// "ok", or the text of the problem. Fails when it takes too long, too much memory, or one of our own mistakes.
fn attack(what: &str, name: &str, data: &[u8]) -> String {
    let what = &what[..what.floor_char_boundary(300)];
    let f = Folder::new();
    let path = f.file(name, data);
    let (before, start) = (NOW.load(Relaxed), Instant::now());
    MOST.store(before, Relaxed);
    let said = match read(&path) {
        Ok(_) => "ok".to_string(),
        Err(p) => {
            let detail = p.detail.unwrap_or_default();
            assert_ne!(detail, "a panic", "{what}");
            format!("{} {detail}", p.text)
        }
    };
    if start.elapsed() > Duration::from_secs(1) {
        println!("{what}: {:.1?}", start.elapsed());
    }
    let (used, took) = (MOST.load(Relaxed) - before, start.elapsed());
    assert!(used < 200 << 20, "{what} took {} MB", used >> 20);
    assert!(took < Duration::from_secs(40), "{what} took {took:?}");
    said
}

fn change(mut parts: Vec<(String, String)>, name: &str, data: &str) -> Vec<u8> {
    parts.retain(|p| p.0 != name);
    parts.push((name.into(), data.into()));
    zip(&parts
        .iter()
        .map(|p| (&p.0[..], &p.1[..]))
        .collect::<Vec<_>>())
}

#[test]
fn files_from_strangers() {
    let _one = ONE.lock();
    let body = |data: &str| change(docx_parts(""), "word/document.xml", data);
    let sheet = |data: &str| xlsx(&[("S", data)]);

    // ---------- small files that become huge
    let said = attack(
        "one long text",
        "a.docx",
        &body(&format!("<d><t>{}</t></d>", "a".repeat(60 << 20))),
    );
    assert!(said.contains("too big"), "{said}");
    let said = attack(
        "a long name",
        "a.docx",
        &body(&format!("<d {}", "a".repeat(60 << 20))),
    );
    assert!(said.contains("too big"), "{said}");
    let said = attack(
        "many paragraphs",
        "a.docx",
        &docx(&"<w:p/>".repeat(2_000_000)),
    );
    assert!(said.contains("too big"), "{said}");
    let said = attack(
        "many rows",
        "a.docx",
        &docx(&format!("<w:tbl>{}</w:tbl>", "<w:tr/>".repeat(2_000_000))),
    );
    assert!(said.contains("too big"), "{said}");
    let shared = |text: &str, cell: &str, times: usize| {
        let text = format!("<sst><si><t>{text}</t></si></sst>");
        let cells: String = (1..=times)
            .map(|r| cell.replace('@', &r.to_string()))
            .collect();
        let parts = xlsx_parts(&[("S", &cells)]);
        change(parts, "xl/sharedStrings.xml", &text)
    };
    let cell = r#"<row><c r="A@" t="s"><v>0</v></c></row>"#;
    let said = attack(
        "one text in many cells",
        "a.xlsx",
        &shared(&"a".repeat(1 << 20), cell, 50_000),
    );
    assert!(said.contains("too big"), "{said}");
    let long = format!(
        "<row><c r=\"A1\"><f>{}1</f></c></row>",
        "A1+".repeat(20_000)
    );
    let said = attack("a long formula", "a.xlsx", &sheet(&long));
    assert!(said.contains("too long"), "{said}");
    // Every total needs all cells above it
    let sums: String = (2..20_000)
        .map(|r| format!(r#"<row><c r="A{r}"><f>SUM(A$1:A{})</f></c></row>"#, r - 1))
        .collect();
    assert_eq!(attack("sums of sums", "a.xlsx", &sheet(&sums)), "ok");
    let said = attack("a big csv", "a.csv", ",1".repeat(5 << 20).as_bytes());
    assert!(said.contains("too big"), "{said}");
    for sign in ["*", "_", "[", "`", "**a", "|", "> ", "# ", "- ", "\\", "!["] {
        attack("the same sign", "a.md", sign.repeat(200_000).as_bytes());
        attack(
            "the same line",
            "a.md",
            format!("{sign}\n").repeat(200_000).as_bytes(),
        );
    }

    // ---------- XML tricks
    let bomb = r#"<!DOCTYPE d [<!ENTITY a "aaaaaaaaaa"><!ENTITY b "&a;&a;&a;&a;&a;&a;">]><d><p><r><t>&b;</t></r></p></d>"#;
    let said = attack("entities", "a.docx", &body(bomb));
    assert!(said.contains("DOCTYPE"), "{said}");
    let said = attack(
        "an unknown entity",
        "a.docx",
        &body("<d><p><r><t>&x;</t></r></p></d>"),
    );
    assert!(said.contains("&x;"), "{said}");
    for (open, name) in [
        ("<a>", "a.docx"),
        ("<w:tbl><w:tr><w:tc>", "a.docx"),
        ("<a>", "a.pptx"),
    ] {
        let said = match name {
            "a.docx" => attack("deep", name, &docx(&open.repeat(100_000))),
            _ => attack("deep", name, &pptx(&[(&open.repeat(100_000), "")])),
        };
        assert!(said.contains("inside each other"), "{said}");
    }
    assert!(attack("stops halfway", "a.docx", &body("<d><p>")).contains("halfway"));
    attack(
        "other letters",
        "a.docx",
        &body("\u{feff}<d>\u{0}\u{ffff}</d>"),
    );
    attack("wrong ends", "a.docx", &body("<d><p></d></p>"));

    // ---------- strange zips
    assert!(
        attack(
            "a password",
            "a.docx",
            b"\xD0\xCF\x11\xE0\xA1\xB1\x1A\xE1 and more"
        )
        .contains("password")
    );
    assert_eq!(attack("a new file of Windows", "a.docx", b""), "ok");
    assert!(attack("not a zip", "a.xlsx", b"hello").contains("damaged"));
    assert!(
        attack("a zip of something else", "a.docx", &zip(&[("a.txt", "x")]))
            .contains("no main part")
    );
    let parts = || -> Vec<Part> {
        let all = docx_parts(&p("", "Hello"));
        all.iter().map(|p| part(&p.0, p.1.as_bytes())).collect()
    };
    let mut twice = parts();
    twice.push(part("WORD/document.xml", b"<a/>"));
    assert!(attack("two of one name", "a.docx", &pack(&twice)).contains("twice"));
    let with = |f: fn(&mut Part)| {
        let mut all = parts();
        all.iter_mut().for_each(f);
        pack(&all)
    };
    assert!(attack("encrypted", "a.docx", &with(|p| p.flags = 1)).contains("password"));
    assert!(attack("unknown packing", "a.docx", &with(|p| p.method = 99)).contains("don't know"));
    assert!(attack("wrong checksum", "a.docx", &with(|p| p.crc ^= 1)).contains("checksum"));
    assert_eq!(
        attack("a lie about the size", "a.docx", &with(|p| p.size = 1)),
        "ok"
    );
    let circle = rels(&[("r1", "officeDocument", "../../../_rels/.rels")]);
    attack(
        "itself",
        "a.docx",
        &change(docx_parts(""), "_rels/.rels", &circle),
    );

    // ---------- strange content
    for data in [
        r#"<c r="A1" t="s"><v>99</v></c>"#,
        r#"<c r="A1" t="s"><v>-1</v></c>"#,
        r#"<c r="B1"><v>1</v></c><c r="A1"><v>1</v></c>"#,
        r#"<c r="A1"><v>1</v></c><c r="A1"><v>2</v></c>"#,
    ] {
        let said = attack(data, "a.xlsx", &sheet(&format!("<row>{data}</row>")));
        assert!(said.contains("damaged"), "{data}: {said}");
    }
    for data in [
        r#"<c r="A1" s="4000000000"><v>1e999</v></c>"#,
        r#"<c r="ZZZ99999999"><v>1</v></c>"#,
        r#"<c r="A1" s="3"><v>-1e300</v></c>"#,
        r#"<c r="A1"><f t="shared" si="7"/></c>"#,
        r#"<c r="A1"><f>A1+A1</f></c>"#,
        "<v>1</v><f>2</f>",
    ] {
        attack(data, "a.xlsx", &sheet(&format!("<row>{data}</row>")));
    }
    assert_eq!(
        attack(
            "a wide cell",
            "a.docx",
            &docx(
                "<w:tbl><w:tr><w:tc><w:tcPr><w:gridSpan w:val=\"4000000000\"/></w:tcPr></w:tc></w:tr></w:tbl>"
            )
        ),
        "ok"
    );
    assert!(attack("not text", "a.txt", b"MZ\0\0\x01").contains("isn't text"));
    assert!(attack("unknown", "a.exe", b"MZ").contains("can't show"));
    let f = Folder::new();
    assert!(read(f.0.path()).is_err());
    assert!(read(&f.0.path().join("a.docx")).is_err());
    #[cfg(windows)]
    assert!(read(std::path::Path::new(r"\\.\NUL.txt")).is_err());

    broken_at_random(20, 150);
}

/// The same for a few minutes: `cargo test -p documents --test strangers -- --ignored`
#[test]
#[ignore = "takes minutes"]
fn files_from_strangers_for_longer() {
    let _one = ONE.lock();
    let sheet = |data: &str| xlsx(&[("S", data)]);
    let long = "A1+".repeat(10_000);
    let many: String = (2..20_000)
        .map(|r| format!(r#"<row><c r="A{r}"><f t="shared" si="0"/></c></row>"#))
        .collect();
    let first = format!(r#"<row><c r="A1"><f t="shared" si="0">{long}1</f></c></row>"#);
    let said = attack(
        "one formula in many cells",
        "a.xlsx",
        &sheet(&(first + &many)),
    );
    assert!(said.contains("too big"), "{said}");
    let many: String = (1..=1_000_000)
        .map(|r| format!(r#"<row><c r="A{r}"><v>1</v></c></row>"#))
        .collect();
    let said = attack("a million cells", "a.xlsx", &sheet(&many));
    assert!(said.contains("too big"), "{said}");
    broken_at_random(300, 1500);
}

/// Good files with a few bytes changed, in the zip itself and in the XML inside it.
fn broken_at_random(zips: usize, texts: usize) {
    let mut seed = 11u64;
    let mut random = move |n: usize| {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (seed >> 33) as usize % n.max(1)
    };
    let text = p("Kop1", "Title") + &p("Lijst", "One") + &table(&[&["a", "b"], &["c", "d"]]);
    let shapes = shape("type=\"title\"", &["One"]) + &shape("idx=\"1\"", &["Two"]);
    let data =
        cells("Name|1|=SUM(B1:B2)\nb|2|=C1*2+A1&\"x\"->5\nc|1.5|=IF(B1>1,ROUND(B2,1),\"no\")");
    let files = [
        (
            "a.docx",
            docx_parts(&(text + "<w:p><w:r><w:footnoteReference/></w:r></w:p>")),
        ),
        ("a.xlsx", xlsx_parts(&[("S", &data)])),
        ("a.pptx", pptx_parts(&[(&shapes, "Say it"), (&shapes, "")])),
    ];
    // Pieces that break things more often than one byte does
    let pieces = [
        "<",
        ">",
        "/>",
        "\"",
        "&#x10FFFF;",
        "&#0;",
        "9999999999",
        "-1",
        "=",
        "%",
        "\u{e9}",
        "<t>",
        "",
        "</w:p>",
        "0",
    ];
    for (name, parts) in files {
        let whole = change(parts.clone(), "x", "");
        let f = Folder::new();
        let good = f.file(&format!("good.{name}"), &whole);
        let against = |data: &[u8]| {
            let bad = f.file(name, data);
            for (old, new) in [(&good, &bad), (&bad, &good)] {
                if let Err(p) = compare(old, new) {
                    assert_ne!(p.detail.as_deref(), Some("a panic"), "{name}");
                }
            }
        };
        for _ in 0..zips {
            let mut data = whole.clone();
            for _ in 0..1 + random(4) {
                let at = random(data.len());
                data[at] = random(256) as u8;
            }
            data.truncate(data.len() - random(2) * random(100));
            attack("a changed zip", name, &data);
            against(&data);
        }
        for _ in 0..texts {
            let (path, mut xml) = parts[random(parts.len())].clone();
            for _ in 0..1 + random(3) {
                let mut at = random(xml.len());
                while !xml.is_char_boundary(at) {
                    at -= 1;
                }
                let mut to = (at + random(12)).min(xml.len());
                while !xml.is_char_boundary(to) {
                    to += 1;
                }
                xml.replace_range(at..to, pieces[random(pieces.len())]);
            }
            let data = change(parts.clone(), &path, &xml);
            attack(&xml, name, &data);
            against(&data);
        }
    }
}
