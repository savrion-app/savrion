//! What an agent gets of a file that the user adds.

mod make;

use documents::{Made, Order, State, hand};
use make::*;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const FILES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/files");

struct Given {
    made: Made,
    /// What was made, as text.
    text: String,
    into: PathBuf,
    _tmp: Folder,
}

fn give(file: &Path, password: Option<&str>) -> Given {
    let tmp = Folder::new();
    let into = tmp.0.path().join("into");
    std::fs::create_dir(&into).unwrap();
    let made = hand(&Order {
        file: file.into(),
        into: into.clone(),
        name: file.file_name().unwrap().to_string_lossy().into_owned(),
        password: password.map(Into::into),
    });
    let text = made
        .made
        .as_ref()
        .map(|n| String::from_utf8_lossy(&std::fs::read(into.join(n)).unwrap()).into_owned());
    Given {
        made,
        text: text.unwrap_or_default(),
        into,
        _tmp: tmp,
    }
}
fn of(name: &str, data: impl AsRef<[u8]>) -> Given {
    let f = Folder::new();
    give(&f.file(name, data), None)
}
fn has(text: &str, all: &[&str]) {
    for a in all {
        assert!(
            text.contains(a),
            "no {a:?} in:\n{}",
            &text[..text.len().min(3000)]
        );
    }
}

#[test]
fn word_keeps_its_headings_lists_and_tables() {
    let body = p("Kop1", "Offer")
        + &p("", "What it costs.")
        + &p("Lijst", "First")
        + &p("Lijst", "Second")
        + &table(&[&["What", "Price"], &["Fence | gate", "€900"]]);
    let mut parts = docx_parts(&body);
    parts.push((
        "docProps/app.xml".into(),
        "<Properties><Pages>12</Pages></Properties>".into(),
    ));
    parts.push(("word/media/image1.png".into(), "x".into()));
    parts.push(("word/comments.xml".into(), "<a/>".into()));
    let parts: Vec<_> = parts.iter().map(|p| (&p.0[..], &p.1[..])).collect();
    let g = of("Offer.docx", zip(&parts));
    assert_eq!(
        (g.made.state, g.made.count, &g.made.line),
        (State::Ready, Some(12), &None)
    );
    assert_eq!(g.made.made.as_deref(), Some("Offer.docx.md"));
    has(
        &g.text,
        &[
            "from a Word file",
            "Original: ",
            "Offer.docx\n",
            "Pages: 12.",
            "Not in this text: 1 picture, comments.",
            "\n# Offer\n",
            "\n1. First\n2. Second\n",
            "| What | Price |\n| --- | --- |\n| Fence \\| gate | €900 |",
        ],
    );
    let g = of("a.docx", docx(""));
    assert_eq!((g.made.state, g.made.made), (State::Unread, None));
    assert_eq!(g.made.line.unwrap(), "There is no text in it.");
}

#[test]
fn excel_keeps_its_places_and_says_what_is_missing() {
    let g = of(
        "b.xlsx",
        xlsx(&[
            ("Budget", &cells("Name|1|=SUM(B1:B2)->3\nb|2")),
            ("Hidden x", ""),
        ]),
    );
    assert_eq!(g.made.count, Some(2));
    has(
        &g.text,
        &[
            "Sheets: 2.",
            "## Sheet: Budget",
            "|  | A | B | C |",
            "| 1 | Name | 1 | 3 |",
            "| 2 | b | 2 |  |",
            "- C1 = SUM(B1:B2)",
            "## Sheet: Hidden x (hidden)\n\nEmpty.",
        ],
    );
    assert!(!g.text.contains("Not everything"));

    // A million rows: the first part, quickly, and the agent is told.
    let many: String = (1..=1_000_000)
        .map(|r| format!(r#"<row><c r="A{r}"><v>{r}</v></c></row>"#))
        .collect();
    let file = xlsx(&[("Long", &many), ("After", &cells("here|too"))]);
    let begin = Instant::now();
    let g = of("long.xlsx", file);
    assert!(
        begin.elapsed() < Duration::from_secs(15),
        "{:?}",
        begin.elapsed()
    );
    has(
        &g.text,
        &[
            "Not everything is here",
            "| 5000 | 5000 |",
            "[Stopped at row 5000",
            "## Sheet: After",
            "| 1 | here | too |",
        ],
    );
    assert!(!g.text.contains("| 5001 |") && g.made.line.is_some());

    // A total that the file doesn't have isn't worked out from a part of the rows.
    let sum = r#"<row><c r="A1"><f>SUM(A2:A9000)</f></c></row>"#.to_string();
    let rows: String = (2..9000)
        .map(|r| format!(r#"<row><c r="A{r}"><v>1</v></c></row>"#))
        .collect();
    let g = of("sum.xlsx", xlsx(&[("S", &(sum + &rows))]));
    has(
        &g.text,
        &[
            "| 1 |  |",
            "- A1 = SUM(A2:A9000) (its result isn't in the file)",
        ],
    );

    let sheets: Vec<(String, String)> =
        (0..3000).map(|i| (format!("S{i}"), cells("a|b"))).collect();
    let sheets: Vec<_> = sheets.iter().map(|s| (&s.0[..], &s.1[..])).collect();
    let begin = Instant::now();
    let g = of("sheets.xlsx", xlsx(&sheets));
    assert_eq!(g.made.count, Some(3000));
    has(&g.text, &["## Sheet: S2999"]);
    assert!(
        begin.elapsed() < Duration::from_secs(25),
        "{:?}",
        begin.elapsed()
    );
}

#[test]
fn powerpoint_by_slide() {
    let one = shape("type=\"title\"", &["Plans"]) + &shape("idx=\"1\"", &["Grow"]);
    let g = of(
        "a.pptx",
        pptx(&[(&one, "Say it slowly"), (&shape("idx=\"1\"", &["Two"]), "")]),
    );
    assert_eq!(g.made.count, Some(2));
    has(
        &g.text,
        &[
            "Slides: 2.",
            "## Slide 1",
            "### Plans",
            "Grow",
            "Notes of the speaker:",
            "Say it slowly",
            "## Slide 2",
        ],
    );
}

#[test]
fn csv_is_the_file_itself_unless_its_letters_are_old() {
    let g = of("a.csv", "name,says\nZoë,\"two\nlines\"\n\nJan,no");
    assert_eq!((g.made.made, g.made.count), (None, Some(3)));
    let g = of("a.csv", b"name\nZo\xeb\n");
    assert_eq!(
        (g.made.made.as_deref(), g.made.count, &g.text[..]),
        (Some("a.csv"), Some(2), "name\nZoë\n")
    );
    let wide: Vec<u8> = [0xff, 0xfe]
        .into_iter()
        .chain("a;b\r\n1;2".encode_utf16().flat_map(u16::to_le_bytes))
        .collect();
    let g = of("a.csv", wide);
    assert_eq!((g.made.count, &g.text[..]), (Some(2), "a;b\r\n1;2"));
    assert_eq!(of("a.csv", b"MZ\0\0").made.state, State::Unread);
}

/// Pages with these drawings on them.
fn pdf(pages: &[&str]) -> Vec<u8> {
    let kids: String = (0..pages.len())
        .map(|i| format!("{} 0 R ", 4 + i * 2))
        .collect();
    let mut parts = vec![
        "<</Type/Catalog/Pages 2 0 R>>".to_string(),
        format!("<</Type/Pages/Count {}/Kids[{kids}]>>", pages.len()),
        "<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>".into(),
    ];
    for (i, page) in pages.iter().enumerate() {
        parts.push(format!(
            "<</Type/Page/Parent 2 0 R/MediaBox[0 0 400 600]/Resources<</Font<</F 3 0 R>>>>/Contents {} 0 R>>",
            5 + i * 2
        ));
        parts.push(format!(
            "<</Length {}>>stream\n{page}\nendstream",
            page.len()
        ));
    }
    let (mut out, mut at) = (String::from("%PDF-1.4\n"), vec![]);
    for (i, p) in parts.iter().enumerate() {
        at.push(out.len());
        out += &format!("{} 0 obj{p}endobj\n", i + 1);
    }
    let list = out.len();
    out += &format!("xref\n0 {}\n0000000000 65535 f \n", parts.len() + 1);
    at.iter()
        .for_each(|a| out += &format!("{a:010} 00000 n \n"));
    out += &format!(
        "trailer<</Size {}/Root 1 0 R>>\nstartxref\n{list}\n%%EOF",
        parts.len() + 1
    );
    out.into_bytes()
}
const DRAWN: &str = "1 0 0 rg 50 50 300 500 re f";

#[test]
fn pdf_with_text_and_with_a_password() {
    let offer = Path::new(FILES).join("offer.pdf");
    let g = give(&offer, None);
    assert_eq!(
        (g.made.state, g.made.count, &g.made.line),
        (State::Ready, Some(2), &None)
    );
    let words = [
        "## Page 1",
        "Offer for the garden",
        "Zoë",
        "€1.250,00",
        "## Page 2",
        "after your yes",
    ];
    has(&g.text, &words);
    has(&g.text, &["Fence", "€900"]);

    for name in ["locked.pdf", "locked_mid.pdf", "locked_old.pdf"] {
        let file = Path::new(FILES).join(name);
        let state = |p| {
            let g = give(&file, p);
            assert_eq!(
                (g.made.made, std::fs::read_dir(&g.into).unwrap().count()),
                (None, 0)
            );
            g.made.state
        };
        assert_eq!(state(None), State::Locked, "{name}");
        assert_eq!(state(Some("")), State::Wrong, "{name}");
        assert_eq!(state(Some("Geheim 12")), State::Wrong, "{name}");
        let g = give(&file, Some("geheim 12"));
        assert_eq!(
            (g.made.state, g.made.count),
            (State::Ready, Some(2)),
            "{name}"
        );
        has(&g.text, &words);
        has(&g.text, &["The original has a password"]);
        assert!(!g.text.contains("geheim"));
    }
    // Printing is forbidden, reading isn't: nobody has to give a password for that.
    has(
        &give(&Path::new(FILES).join("only_printing.pdf"), None).text,
        &words,
    );
}

#[test]
fn a_scan_becomes_pictures() {
    let text = "BT /F 12 Tf 50 500 Td (Only this page has words in it) Tj ET";
    let g = of("scan.pdf", pdf(&[text, DRAWN, DRAWN]));
    assert_eq!((g.made.state, g.made.count), (State::Ready, Some(3)));
    has(&g.text, &["Only this page has words", "## Page 2"]);
    if cfg!(windows) {
        has(
            &g.text,
            &["page 2.jpg", "page 3.jpg", "2 pages have no text"],
        );
        let jpeg = std::fs::read(g.into.join("page 2.jpg")).unwrap();
        assert!(jpeg.starts_with(&[0xff, 0xd8, 0xff]) && jpeg.len() > 1000);
        let g = of("long scan.pdf", pdf(&[DRAWN; 30]));
        assert_eq!(std::fs::read_dir(&g.into).unwrap().count(), 21);
        assert_eq!(
            g.made.line.unwrap(),
            "The agent gets 20 of the 30 pages, and knows that."
        );
        has(&g.text, &["10 pages are missing here"]);
    } else {
        has(
            &g.text,
            &[
                "## Page 3",
                "2 pages are missing here",
                "only in the original PDF",
            ],
        );
        assert_eq!(
            g.made.line.as_deref(),
            Some("The agent gets 1 of the 3 pages, and knows that.")
        );
        assert_eq!(std::fs::read_dir(&g.into).unwrap().count(), 1);
        let scan = of("only pictures.pdf", pdf(&[DRAWN; 3]));
        assert_eq!((scan.made.state, scan.made.count), (State::Unread, Some(3)));
        assert!(scan.made.made.is_none());
        assert_eq!(std::fs::read_dir(scan.into).unwrap().count(), 0);
    }
}

/// macOS opens it by itself. The picture is turned upright, and where it was taken stays out of the JPEG.
#[cfg(target_os = "macos")]
#[test]
fn a_mac_makes_a_jpeg_of_an_iphone_photo() {
    let file = Path::new(FILES).join("lying.heic");
    let photo = std::fs::read(&file).unwrap();
    let says_where = |b: &[u8]| b.windows(4).any(|w| w == b"HOME");
    assert!(says_where(&photo));
    let g = give(&file, None);
    assert_eq!((g.made.state, g.made.line.as_deref()), (State::Ready, None));
    let jpeg = std::fs::read(g.into.join(g.made.made.unwrap())).unwrap();
    assert!(jpeg.starts_with(&[0xff, 0xd8, 0xff]) && jpeg.len() > 500);
    assert!(!says_where(&jpeg));
    assert!(!jpeg.windows(4).any(|w| w == b"GPS\0"));
}

/// macOS gives nothing for these. That is said, and doesn't end the program.
#[cfg(target_os = "macos")]
#[test]
fn a_mac_says_that_a_broken_iphone_photo_cannot_be_read() {
    let photo = std::fs::read(Path::new(FILES).join("lying.heic")).unwrap();
    let f = Folder::new();
    let half = &photo[..photo.len() / 2];
    for (name, bytes) in [
        ("other.heic", b"not a photo at all".as_slice()),
        ("empty.heic", b""),
        ("start.heic", &photo[..64]),
    ] {
        let g = give(&f.file(name, bytes), None);
        assert_eq!(g.made.state, State::Unread, "{name}");
        assert!(g.made.made.is_none() && g.made.line.is_some(), "{name}");
    }
    // Of half a photo macOS may still show something. Either way there is an answer.
    let g = give(&f.file("half.heic", half), None);
    assert_eq!(g.made.made.is_some(), g.made.state == State::Ready);
}

#[cfg(not(any(target_os = "macos", all(windows, feature = "heic"))))]
#[test]
fn disabled_iphone_photos_offer_jpeg_without_reading_the_photo() {
    let f = Folder::new();
    for name in ["phone.HEIC", "phone.heif", "phone.hif"] {
        let file = f.file(name, b"photo");
        // Even above the decoder's input limit, the beta should give the same guidance.
        std::fs::File::create(&file)
            .unwrap()
            .set_len(101 << 20)
            .unwrap();
        let g = give(&file, None);
        assert_eq!(g.made.state, State::Unread);
        assert!(g.made.line.unwrap().contains("JPEG"));
        assert_eq!(std::fs::read_dir(g.into).unwrap().count(), 0);
    }
}

/// Width, height and the colour at a place between 0 and 1, as Windows sees the JPEG.
#[cfg(all(windows, feature = "heic"))]
fn seen(jpeg: &[u8], places: &[(f32, f32)]) -> (u32, u32, Vec<[u8; 3]>) {
    use windows::Graphics::Imaging::*;
    use windows::Storage::Streams::{DataWriter, InMemoryRandomAccessStream};
    let s = InMemoryRandomAccessStream::new().unwrap();
    let w = DataWriter::CreateDataWriter(&s).unwrap();
    w.WriteBytes(jpeg).unwrap();
    w.StoreAsync().unwrap().join().unwrap();
    w.DetachStream().unwrap();
    s.Seek(0).unwrap();
    let d = BitmapDecoder::CreateAsync(&s).unwrap().join().unwrap();
    let data = d
        .GetPixelDataTransformedAsync(
            BitmapPixelFormat::Rgba8,
            BitmapAlphaMode::Ignore,
            &BitmapTransform::new().unwrap(),
            ExifOrientationMode::RespectExifOrientation,
            ColorManagementMode::DoNotColorManage,
        )
        .unwrap()
        .join()
        .unwrap()
        .DetachPixelData()
        .unwrap();
    let (w, h) = (
        d.OrientedPixelWidth().unwrap(),
        d.OrientedPixelHeight().unwrap(),
    );
    let at = |(x, y): &(f32, f32)| {
        let i = ((*y * h as f32) as usize * w as usize + (*x * w as f32) as usize) * 4;
        [data[i], data[i + 1], data[i + 2]]
    };
    (w, h, places.iter().map(at).collect())
}

#[cfg(all(windows, feature = "heic"))]
#[test]
fn an_iphone_photo_stands_upright_and_says_no_place() {
    let file = Path::new(FILES).join("lying.heic");
    let bytes = std::fs::read(&file).unwrap();
    assert!(
        bytes.windows(4).any(|w| w == b"HOME"),
        "the place is in the photo"
    );
    let g = give(&file, None);
    assert_eq!(g.made.made.as_deref(), Some("lying.jpg"));
    let jpeg = std::fs::read(g.into.join("lying.jpg")).unwrap();
    for word in [&b"HOME"[..], b"Apple", b"Exif", b"GPS"] {
        assert!(!jpeg.windows(word.len()).any(|w| w == word));
    }
    let (w, h, c) = seen(
        &jpeg,
        &[(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)],
    );
    assert_eq!((w, h), (64, 96));
    let main = |c: &[u8; 3]| c.map(|v| v > 110);
    let want = [
        [true, false, false],
        [false, true, false],
        [false, false, true],
        [true; 3],
    ];
    assert_eq!(c.iter().map(main).collect::<Vec<_>>(), want, "{c:?}");
}

#[test]
fn what_cannot_be_read_is_said_in_one_line() {
    let line = |name: &str, data: &[u8]| {
        let g = of(name, data);
        assert_eq!(
            (g.made.state, &g.made.made),
            (State::Unread, &None),
            "{name}"
        );
        assert_eq!(std::fs::read_dir(&g.into).unwrap().count(), 0, "{name}");
        let line = g.made.line.unwrap();
        assert!(line.len() < 120 && !line.contains('\n'), "{line}");
        line
    };
    let office = b"\xD0\xCF\x11\xE0\xA1\xB1\x1A\xE1 and more";
    assert!(line("a.docx", office).contains("has a password"));
    for name in ["a.docx", "a.xlsx", "a.pptx", "a.pdf", "a.heic"] {
        assert!(line(name, b"").contains("empty"));
        line(name, b"hello, this is nothing like it");
        line(name, &[0u8; 5000]);
    }
    assert!(line("a.pdf", b"%PDF-1.7 and then nothing").contains("damaged"));
    let bomb = r#"<!DOCTYPE d [<!ENTITY a "aaaaaaaaaa">]><d><p><r><t>&a;</t></r></p></d>"#;
    let mut parts = docx_parts("");
    parts.retain(|p| p.0 != "word/document.xml");
    parts.push(("word/document.xml".into(), bomb.into()));
    let parts: Vec<_> = parts.iter().map(|p| (&p.0[..], &p.1[..])).collect();
    assert!(line("a.docx", &zip(&parts)).contains("damaged"));
    assert!(
        documents::cannot("Old.DOC")
            .unwrap()
            .contains("old version of Word")
    );
    for name in ["a.zip", "a.png", "a", "a.rs"] {
        assert!(documents::cannot(name).is_none() && documents::sort(name).is_none());
    }
}

/// Good files with bytes changed. Whatever is in them, there is an answer in time, and nothing but our own files in the folder.
#[test]
fn broken_files_always_get_an_answer() {
    let mut seed = 5u64;
    let mut random = move |n: usize| {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (seed >> 33) as usize % n.max(1)
    };
    let files = [
        ("offer.pdf", None),
        ("locked.pdf", Some("geheim 12")),
        ("lying.heic", None),
    ];
    for (name, password) in files {
        let whole = std::fs::read(Path::new(FILES).join(name)).unwrap();
        for _ in 0..25 {
            let mut data = whole.clone();
            for _ in 0..1 + random(12) {
                let at = random(data.len());
                data[at] = random(256) as u8;
            }
            data.truncate(data.len() - random(2) * random(data.len()));
            let (f, begin) = (Folder::new(), Instant::now());
            let g = give(&f.file(name, &data), password);
            assert!(
                begin.elapsed() < Duration::from_secs(30),
                "{name} {:?}",
                begin.elapsed()
            );
            assert!(g.made.state != State::Ready || g.made.made.is_some());
        }
    }
}
