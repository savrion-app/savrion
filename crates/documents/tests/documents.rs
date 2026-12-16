//! Reading and comparing normal documents.

mod make;

use documents::*;
use make::*;
use std::path::Path;

/// Text with what's bold, italic, linked, added and removed.
fn text(runs: &[Run]) -> String {
    let one = |r: &Run| {
        let mut s = r.text.clone();
        if r.bold {
            s = format!("**{s}**");
        }
        if r.italic {
            s = format!("_{s}_");
        }
        if let Some(to) = &r.link {
            s = format!("{s}<{to}>");
        }
        match r.edit {
            None => s,
            Some(Edit::Removed) => format!("[-{s}-]"),
            Some(Edit::Added) => format!("{{+{s}+}}"),
        }
    };
    runs.iter().map(one).collect()
}

fn line(b: &Block) -> String {
    match b {
        Block::Heading { level, mark, runs } => {
            format!("h{level} {}|{}", mark.as_deref().unwrap_or(""), text(runs))
        }
        Block::Paragraph { runs } => format!("p {}", text(runs)),
        Block::Item { level, mark, runs } => {
            format!("i{level} {}|{}", mark.as_deref().unwrap_or("•"), text(runs))
        }
        Block::Code { runs } => format!("c {}", text(runs)),
        Block::Note { mark, runs } => format!("n {mark}|{}", text(runs)),
        Block::Table { rows } => {
            let cell = |c: &TableCell| match c.wide {
                1 => text(&c.runs),
                w => format!("{}({w})", text(&c.runs)),
            };
            let row = |r: &Row| r.cells.iter().map(cell).collect::<Vec<_>>().join("|");
            format!("t {}", rows.iter().map(row).collect::<Vec<_>>().join(" / "))
        }
    }
}

fn read_ok(path: &Path) -> Document {
    let d = read(path).unwrap();
    // What the window gets can be read back
    let json = serde_json::to_string(&d).unwrap();
    assert_eq!(serde_json::from_str::<Document>(&json).unwrap(), d);
    d
}

fn read_text(name: &str, data: impl AsRef<[u8]>) -> Vec<String> {
    let f = Folder::new();
    match read_ok(&f.file(name, data)) {
        Document::Text { blocks } => blocks.iter().map(line).collect(),
        d => panic!("{d:?}"),
    }
}

fn compare_ok(old: &Path, new: &Path) -> Comparison {
    let c = compare(old, new).unwrap();
    let json = serde_json::to_string(&c).unwrap();
    assert_eq!(serde_json::from_str::<Comparison>(&json).unwrap(), c);
    c
}

fn compare_text(name: &str, old: impl AsRef<[u8]>, new: impl AsRef<[u8]>) -> (u32, Vec<String>) {
    let f = Folder::new();
    let c = compare_ok(
        &f.file(&format!("old.{name}"), old),
        &f.file(&format!("new.{name}"), new),
    );
    let Changes::Text { blocks } = c.changes else {
        panic!()
    };
    (c.count, blocks.iter().map(change).collect())
}

fn change(b: &BlockChange) -> String {
    let moved = b.moved.map(|m| format!(" {m}")).unwrap_or_default();
    format!("{:?}{moved}: {}", b.how, line(&b.block))
}

#[test]
fn word() {
    let run = |look: &str, text: &str| {
        format!(r#"<w:r><w:rPr>{look}</w:rPr><w:t xml:space="preserve">{text}</w:t></w:r>"#)
    };
    let list = |num: u8, level: u8, text: &str| {
        format!(
            r#"<w:p><w:pPr><w:numPr><w:ilvl w:val="{level}"/><w:numId w:val="{num}"/></w:numPr></w:pPr>{}</w:p>"#,
            run("", text)
        )
    };
    let body = [
        p("Kop1", "Annual &amp; report"),
        p("Mine", "Based on it"),
        p("", "   "),
        // Word cuts text in pieces
        format!(
            "<w:p>{}{}{}{}{}</w:p>",
            run("<w:b/>", "Bold"),
            run("<w:b w:val=\"1\"/>", "er"),
            run("<w:b w:val=\"0\"/>", " plain "),
            run("<w:i/>", "slanted"),
            run("<w:rStyle w:val=\"Strong\"/>", " strong")
        ),
        p("Lijst", "One"),
        list(1, 1, "Deeper"),
        list(1, 1, "Deeper too"),
        p("Lijst", "Two"),
        list(2, 0, "Dot"),
        list(4, 0, "From five"),
        list(3, 0, "Contract"),
        list(3, 1, "Part"),
        list(0, 0, "No list"),
        format!(
            "<w:p><w:r><w:t>See </w:t></w:r><w:hyperlink r:id=\"r9\">{}</w:hyperlink><w:r><w:t>.</w:t><w:tab/><w:t>tab</w:t><w:br/><w:t>line</w:t></w:r></w:p>",
            run("", "this page")
        ),
        // Track changes: what was deleted is gone, what was added is there
        format!(
            "<w:p>{}<w:del><w:r><w:delText>no</w:delText></w:r></w:del><w:ins>{}</w:ins><w:moveFrom>{}</w:moveFrom></w:p>",
            run("", "We say "),
            run("", "yes"),
            run("", "twice")
        ),
        // A box with text is there twice, for new and for old programs
        format!(
            "<w:p>{}<w:r><mc:AlternateContent><mc:Choice><wps:txbx><w:txbxContent>{}</w:txbxContent></wps:txbx></mc:Choice><mc:Fallback><w:txbxContent>{}</w:txbxContent></mc:Fallback></mc:AlternateContent></w:r></w:p>",
            run("", "Around it"),
            p("", "In the box"),
            p("", "In the box")
        ),
        format!(
            "<w:tbl><w:tr><w:tc><w:tcPr><w:gridSpan w:val=\"2\"/></w:tcPr>{}</w:tc></w:tr><w:tr><w:tc>{}{}</w:tc><w:tc>{}</w:tc></w:tr></w:tbl>",
            p("", "Wide"),
            p("", "a"),
            p("", "b"),
            table(&[&["x", "y"], &["z", ""]])
        ),
        format!(
            "<w:p>{}<w:r><w:footnoteReference w:id=\"1\"/></w:r></w:p>",
            run("", "Noted")
        ),
        // A circle of styles
        p("A", "End"),
    ];
    assert_eq!(
        read_text("a.docx", docx(&body.concat())),
        [
            "h1 |Annual & report",
            "h1 |Based on it",
            "p **Bolder** plain _slanted_** strong**",
            "i0 1.|One",
            "i1 a)|Deeper",
            "i1 b)|Deeper too",
            "i0 2.|Two",
            "i0 •|Dot",
            "i0 5.|From five",
            "i0 Article I|Contract",
            "i1 I.1|Part",
            "p No list",
            "p See this page<https://savrion.example/a?b=1&c=2>.\ttab\nline",
            "p We say yes",
            "p Around it",
            "p In the box",
            "t Wide(2) / a\nb|x\ty\nz\t",
            "p Noted",
            "p End",
            "n 1|See page 4.",
        ]
    );
}

fn read_sheets(name: &str, data: impl AsRef<[u8]>) -> Vec<Sheet> {
    let f = Folder::new();
    match read_ok(&f.file(name, data)) {
        Document::Sheets { sheets } => sheets,
        d => panic!("{d:?}"),
    }
}

fn show(c: &Cell) -> String {
    let formula = c.formula.as_ref().map(|f| format!(" ={f}"));
    let bold = if c.bold { " bold" } else { "" };
    let worth = match c.worth {
        Worth::File => "",
        Worth::Ours => " ours",
        Worth::Unknown => " unknown",
    };
    let place = name(c.row, c.col);
    format!(
        "{place} {}{}{bold}{worth}",
        c.shown,
        formula.unwrap_or_default()
    )
}

#[test]
fn excel() {
    let data = r#"
        <row r="1"><c r="A1" t="s" s="4"><v>0</v></c><c r="B1" t="s"><v>1</v></c><c r="C1" s="1"/></row>
        <row r="2">
            <c r="A2" s="1"><v>1250</v></c><c r="B2" s="2"><v>0.05</v></c><c r="C2" s="3"><v>46370</v></c>
            <c r="D2" t="b"><v>1</v></c><c r="E2" t="e"><v>#DIV/0!</v></c><c r="F2" t="str"><f>"a"&amp;"b"</f><v>ab</v></c>
            <c r="G2" t="inlineStr"><is><r><t>in</t></r><r><t>side</t></r></is></c><c r="H2"><v>0.30000000000000004</v></c>
        </row>
        <row r="4"><c><v>1</v></c><c><v>2</v></c></row>
        <row r="5"><c r="A5" s="5"><f t="shared" ref="A5:B6" si="0">A4*$A$2</f><v>1250</v></c>
            <c r="B5"><f t="shared" si="0"/><v>2500</v></c></row>
        <row r="6"><c r="A6" s="5"><f t="shared" si="0"/><v/></c></row>
        <row r="7"><c r="A7"><f>VLOOKUP(1,A1:B2,2)</f></c></row>"#;
    let sheets = read_sheets("a.xlsx", xlsx(&[("Season", data), ("Hidden one", "")]));
    assert_eq!(
        sheets[0].cells.iter().map(show).collect::<Vec<_>>(),
        [
            "A1 Pool hire bold",
            "B1 Money in",
            "A2 €1,250.00",
            "B2 5%",
            "C2 14 Dec 2026",
            "D2 TRUE",
            "E2 #DIV/0!",
            "F2 ab =\"a\"&\"b\"",
            "G2 inside",
            "H2 0.3",
            "A4 1",
            "B4 2",
            "A5 1,250 =A4*$A$2",
            "B5 2500 =B4*$A$2",
            "A6 1,562,500 =A5*$A$2 ours",
            "A7  =VLOOKUP(1,A1:B2,2) unknown",
        ]
    );
    assert_eq!((sheets[0].rows, sheets[0].cols), (7, 8));
    assert_eq!(sheets[0].cells[4].number, Some(46370.0));
    assert!(sheets[1].hidden && !sheets[0].hidden);
}

#[test]
fn powerpoint() {
    let one = shape("idx=\"1\"", &["First dot", "Second dot"])
        + &shape("type=\"title\"", &["The title"])
        + &shape("type=\"sldNum\"", &["1"]);
    let two = format!(
        "{}<!-- hidden --><p:graphicFrame><a:tbl><a:tr><a:tc gridSpan=\"2\"><a:txBody><a:p><a:r><a:rPr b=\"1\"/><a:t>Wide</a:t></a:r></a:p></a:txBody></a:tc><a:tc hMerge=\"1\"><a:txBody><a:p/></a:txBody></a:tc></a:tr></a:tbl></p:graphicFrame>",
        shape("type=\"ctrTitle\"", &["Two"])
    );
    let f = Folder::new();
    let data = pptx(&[(&one, "Say hello"), (&two, "")]);
    let Document::Slides { slides } = read_ok(&f.file("a.pptx", data)) else {
        panic!()
    };
    let lines = |b: &[Block]| b.iter().map(line).collect::<Vec<_>>();
    assert_eq!(
        lines(&slides[0].blocks),
        ["h1 |The title", "i0 •|First dot", "i0 •|Second dot"]
    );
    assert_eq!(lines(&slides[0].notes), ["p Say hello"]);
    assert_eq!(lines(&slides[1].blocks), ["h1 |Two", "t **Wide**(2)"]);
    assert!(slides[1].hidden && !slides[0].hidden);
}

#[test]
fn markdown_and_text() {
    let md = "---\ntitle: x\n---\n# Top #\n\nSome **bold** and _slanted_ text,\non two lines with `a * b` and 2 * 3 * 4 and snake_case_name.\n\
        \nUnder\n=====\n\n- one\n  - deeper\n- [link](https://x.example) ![pic](a.png)\n\n1. first\n2) second\n\n```rust\nlet a = 1;\n\nlet b = 2;\n```\n\
        | A | B |\n|---|--:|\n| 1 \\| 2 | **3** |\n\n> quoted\n\n---\n\\*not\\* \u{e9}*\u{e9}*";
    assert_eq!(
        read_text("a.md", md),
        [
            "c title: x",
            "h1 |Top",
            "p Some **bold** and _slanted_ text, on two lines with a * b and 2 * 3 * 4 and snake_case_name.",
            "h1 |Under",
            "i0 •|one",
            "i1 •|deeper",
            "i0 •|link<https://x.example> pic<a.png>",
            "i0 1.|first",
            "i0 2)|second",
            "c let a = 1;\n\nlet b = 2;",
            "t A|B / 1 | 2|**3**",
            "p quoted",
            "p ---",
            "p *not* é_é_",
        ]
    );
    let long = "This line was cut by hand at around seventy letters, as in old e-mails";
    let txt = format!("Dear Karin,\r\n{long}\r\nand goes on here.\r\n\r\nshort\r\nshort too\r\n");
    let want = [
        "p Dear Karin,".to_string(),
        format!("p {long}\nand goes on here."),
        "p short".into(),
        "p short too".into(),
    ];
    assert_eq!(read_text("a.TXT", txt), want);
    // Notepad's other ways to save
    assert_eq!(read_text("a.txt", b"caf\xe9 \x80 5"), ["p café € 5"]);
    let wide: Vec<u8> = "\u{feff}é"
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    assert_eq!(read_text("a.txt", wide), ["p é"]);
    assert!(read_text("a.md", "").is_empty());
}

#[test]
fn csv() {
    let all = |name: &str, data: &str| -> Vec<String> {
        read_sheets(name, data)[0].cells.iter().map(show).collect()
    };
    assert_eq!(
        all(
            "a.csv",
            "\u{feff}Name,Note\r\n\"Smith, J\",\"says \"\"hi\"\"\nthere\"\r\n\r\n007,-1.5\r\n"
        ),
        [
            "A1 Name",
            "B1 Note",
            "A2 Smith, J",
            "B2 says \"hi\"\nthere",
            "A4 007",
            "B4 -1.5"
        ]
    );
    assert_eq!(
        all("a.csv", "a;b\n1,5;2"),
        ["A1 a", "B1 b", "A2 1,5", "B2 2"]
    );
    assert_eq!(all("a.tsv", "a,b\tc"), ["A1 a,b", "B1 c"]);
    let cells = read_sheets("a.csv", "007,-1.5,x,\"open").remove(0).cells;
    let numbers: Vec<_> = cells.iter().map(|c| c.number).collect();
    assert_eq!(numbers, [None, Some(-1.5), None, None]);
}

/// The report of the design, where the last change is number 17.
#[test]
fn the_report_of_the_design() {
    let money = |rows: &[[&str; 2]]| table(&rows.iter().map(|r| &r[..]).collect::<Vec<_>>());
    let old = [
        p("Kop1", "Annual report 2025"),
        p("Kop1", "Members"),
        p(
            "",
            "On 31 August the club had 412 members, 9 more than a year before. 44 people joined and 35 left.",
        ),
        p("Kop1", "From the chair"),
        p(
            "",
            "Thank you to everyone who stood at the side of the pool this year, also on the cold Saturdays.",
        ),
        p("Kop1", "Money"),
        p("", "At the end of the season €2,150 was left over."),
        p("", "Sponsors are a growing part of our income."),
        money(&[
            ["Membership fees", "74,160"],
            ["Swimming lessons", "36,150"],
            ["Sponsors and gifts", "10,200"],
            ["Money in", "120,510"],
            ["Pool hire", "61,200"],
            ["Coaches", "43,900"],
            ["Everything else", "13,260"],
            ["Money out", "118,360"],
            ["Left over", "2,150"],
        ]),
    ];
    let new = [
        p("Kop1", "Annual report 2026"),
        p("Kop1", "Members"),
        p(
            "",
            "On 31 August the club had 435 members, 23 more than a year before. 61 people joined and 38 left.",
        ),
        p("Kop1", "From the chair"),
        p(
            "",
            "Thank you to everyone who stood at the side of the pool this year, also on the cold Saturdays.",
        ),
        p("Kop1", "Money"),
        p("", "At the end of the season €4,800 was left over."),
        p("", "Sponsors gave €800 less than last season."),
        p("", "We hired an extra lane on Saturdays. That cost €3,600."),
        money(&[
            ["Membership fees", "78,300"],
            ["Swimming lessons", "41,250"],
            ["Sponsors and gifts", "9,400"],
            ["Money in", "128,950"],
            ["Pool hire", "64,800"],
            ["Coaches", "46,200"],
            ["Everything else", "13,150"],
            ["Money out", "124,150"],
            ["Left over", "4,800"],
        ]),
    ];
    let (count, lines) = compare_text("docx", docx(&old.concat()), docx(&new.concat()));
    assert_eq!(
        lines,
        [
            "Changed: h1 |Annual report [-2025-]{+2026+}",
            "Same: h1 |Members",
            "Changed: p On 31 August the club had [-412-]{+435+} members, [-9-]{+23+} more than a year before. [-44-]{+61+} people joined and [-35-]{+38+} left.",
            "Same: h1 |From the chair",
            "Same: p Thank you to everyone who stood at the side of the pool this year, also on the cold Saturdays.",
            "Same: h1 |Money",
            "Changed: p At the end of the season €[-2,150-]{+4,800+} was left over.",
            "Changed: p [-Sponsors are a growing part of our income.-]{+Sponsors gave €800 less than last season.+}",
            "Added: p {+We hired an extra lane on Saturdays. That cost €3,600.+}",
            "Changed: t Membership fees|[-74,160-]{+78,300+} / Swimming lessons|[-36,150-]{+41,250+} / Sponsors and gifts|[-10,200-]{+9,400+} / Money in|[-120,510-]{+128,950+} / Pool hire|[-61,200-]{+64,800+} / Coaches|[-43,900-]{+46,200+} / Everything else|[-13,260-]{+13,150+} / Money out|[-118,360-]{+124,150+} / Left over|[-2,150-]{+4,800+}",
        ]
    );
    assert_eq!(count, 17);
}

#[test]
fn moved_replaced_and_restyled() {
    let md = |lines: &[&str]| lines.join("\n\n");
    // The agenda of the design: one change
    let (count, lines) = compare_text(
        "md",
        "1. Welcome\n2. Annual report 2026, 10 minutes\n3. Budget 2027, 15 minutes\n4. Pool contract, 5 minutes\n5. Questions",
        "1. Welcome\n2. Pool contract, 20 minutes\n3. Annual report 2026, 10 minutes\n4. Budget 2027, 15 minutes\n5. Questions",
    );
    assert_eq!(count, 1);
    assert_eq!(
        lines,
        [
            "Same: i0 1.|Welcome",
            "Moved 1: i0 2.|Pool contract, [-5-]{+20+} minutes",
            "Same: i0 3.|Annual report 2026, 10 minutes",
            "Same: i0 4.|Budget 2027, 15 minutes",
            "MovedAway 1: i0 4.|[-Pool contract, 5 minutes-]",
            "Same: i0 5.|Questions",
        ]
    );
    // The board report of the design: 3 changes
    let (count, lines) = compare_text(
        "md",
        md(&[
            "# Pool hire",
            "The pool has not sent a new price yet.",
            "The board decides in February.",
        ]),
        md(&[
            "# Pool hire",
            "From 1 January the pool asks €47.25 an hour. That's 5% more than the €45.00 we pay now, and costs €2,160 extra this season.",
            "With a contract for 3 years it's €46.00 an hour. That makes a whole season €1,800 cheaper.",
            "The board decides on 20 January, because the offer ends on 31 January.",
        ]),
    );
    assert_eq!(count, 3);
    assert_eq!(
        lines[3],
        "Changed: p The board decides [-in February-]{+on 20 January, because the offer ends on 31 January+}."
    );
    assert!(lines[1].starts_with("Changed: p [-The pool has not sent a new price yet.-]{+From 1"));
    assert!(lines[2].starts_with("Added: p {+With a contract"));

    let (count, lines) = compare_text(
        "md",
        md(&[
            "A **plain** line",
            "Become a title",
            "Read [this](https://good.example)",
        ]),
        md(&[
            "A plain line",
            "## Become a title",
            "Read [this](https://bad.example)",
        ]),
    );
    assert_eq!(count, 3);
    assert_eq!(
        lines,
        [
            "Look: p A plain line",
            "Look: h2 |Become a title",
            "Changed: p Read [-this<https://good.example>-]{+this<https://bad.example>+}",
        ]
    );
}

#[test]
fn tables_get_rows_and_columns() {
    let old = table(&[
        &["Name", "Paid"],
        &["Karin", "10"],
        &["Peter", "20"],
        &["Anna", "30"],
    ]);
    let new = table(&[
        &["Name", "Since", "Paid"],
        &["Karin", "2019", "10"],
        &["Willem", "2020", "15"],
        &["Anna", "2021", "35"],
    ]);
    let (count, lines) = compare_text("docx", docx(&old), docx(&new));
    // The column, Peter who became Willem, and 35
    assert_eq!(count, 4);
    assert_eq!(
        lines,
        [
            "Changed: t Name|{+Since+}|Paid / Karin|{+2019+}|10 / [-Peter-]{+Willem+}|{+2020+}|[-20-]{+15+} / Anna|{+2021+}|[-30-]{+35+}"
        ]
    );
    let more = table(&[
        &["Name", "Paid"],
        &["Karin", "10"],
        &["New one", "1"],
        &["Peter", "20"],
        &["Anna", "30"],
    ]);
    let (count, lines) = compare_text("docx", docx(&old), docx(&more));
    assert_eq!(count, 1);
    assert_eq!(
        lines,
        ["Changed: t Name|Paid / Karin|10 / {+New one+}|{+1+} / Peter|20 / Anna|30"]
    );
}

fn compare_sheets(old: &[(&str, &str)], new: &[(&str, &str)]) -> (u32, Vec<SheetChange>) {
    let make = |all: &[(&str, &str)]| {
        let data: Vec<_> = all.iter().map(|s| (s.0, cells(s.1))).collect();
        xlsx(&data.iter().map(|s| (s.0, &s.1[..])).collect::<Vec<_>>())
    };
    let f = Folder::new();
    let c = compare_ok(
        &f.file("old.xlsx", make(old)),
        &f.file("new.xlsx", make(new)),
    );
    let Changes::Sheets { sheets } = c.changes else {
        panic!()
    };
    (c.count, sheets)
}

fn cell_changes(s: &SheetChange) -> Vec<String> {
    let side = |c: &Option<Cell>| c.as_ref().map_or("-".into(), show);
    let one = |c: &CellChange| format!("{:?}: {} > {}", c.why, side(&c.old), side(&c.new));
    s.cells.iter().map(one).collect()
}

/// The sheet of the design. Both files come from openpyxl, so we had to work out all totals.
#[test]
fn the_budget_of_the_design() {
    let files = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/files");
    let c = compare_ok(
        &files.join("budget_old.xlsx"),
        &files.join("budget_new.xlsx"),
    );
    assert_eq!(c.count, 9);
    assert!(c.unseen.is_empty());
    let Changes::Sheets { sheets } = c.changes else {
        panic!()
    };
    assert_eq!(
        cell_changes(&sheets[0]),
        [
            "Edited: C7 21,600 > C7 22,680 =B7*1.05 ours",
            "Edited: D7 21,600 > D7 22,680 =B7*1.05 ours",
            "Calculated: E7 64,800 =SUM(B7:D7) ours > E7 66,960 =SUM(B7:D7) ours",
            "Calculated: C10 41,900 =SUM(C7:C9) bold ours > C10 42,980 =SUM(C7:C9) bold ours",
            "Calculated: D10 41,300 =SUM(D7:D9) bold ours > D10 42,380 =SUM(D7:D9) bold ours",
            "Calculated: E10 125,700 =SUM(B10:D10) bold ours > E10 127,860 =SUM(B10:D10) bold ours",
            "Calculated: C11 2,700 =C6-C10 bold ours > C11 1,620 =C6-C10 bold ours",
            "Calculated: D11 200 =D6-D10 bold ours > D11 -880 =D6-D10 bold ours",
            "Calculated: E11 6,000 =E6-E10 bold ours > E11 3,840 =E6-E10 bold ours",
        ]
    );
    let Document::Sheets { sheets } = read_ok(&files.join("budget_new.xlsx")) else {
        panic!()
    };
    let members: Vec<_> = sheets[1].cells.iter().skip(4).map(show).collect();
    assert_eq!(
        members,
        ["A2 Karin", "B2 2019-09-01", "C2 €180.50", "D2 12.5%"]
    );
}

#[test]
fn rows_and_columns_that_move() {
    let old = "Name|Jan|Feb|Total
        Pool|10|20|=SUM(B2:C2)->30
        Coach|5|5|=SUM(B3:C3)->10
        Rent|7|8|=SUM(B4:C4)->15
        All|||=SUM(D2:D4)->55";
    // A new row in the middle. Formulas below it moved along, as Excel does it
    let row = "Name|Jan|Feb|Total
        Pool|10|20|=SUM(B2:C2)->30
        Towels|1|2|=SUM(B3:C3)->3
        Coach|5|5|=SUM(B4:C4)->10
        Rent|7|8|=SUM(B5:C5)->15
        All|||=SUM(D2:D5)->58";
    let (count, sheets) = compare_sheets(&[("S", old)], &[("S", row)]);
    assert_eq!(sheets[0].rows_added, [3]);
    assert_eq!(
        cell_changes(&sheets[0]),
        [
            "Edited: - > A3 Towels",
            "Edited: - > B3 1",
            "Edited: - > C3 2",
            "Edited: - > D3 3 =SUM(B3:C3)",
            "Calculated: D5 55 =SUM(D2:D4) > D6 58 =SUM(D2:D5)",
        ]
    );
    assert_eq!(count, 5);

    let column = "Name|Feb|Total
        Pool|20|=SUM(B2:B2)->20
        Coach|5|=SUM(B3:B3)->5
        Rent|8|=SUM(B4:B4)->8
        All||=SUM(C2:C4)->33";
    let (_, sheets) = compare_sheets(&[("S", old)], &[("S", column)]);
    assert_eq!(
        (&sheets[0].cols_removed[..], &sheets[0].cols_added[..]),
        (&[2][..], &[][..])
    );
    let all = cell_changes(&sheets[0]);
    assert!(all.contains(&"Edited: B2 10 > -".into()), "{all:?}");
    assert!(
        all.contains(&"Calculated: D5 55 =SUM(D2:D4) > C5 33 =SUM(C2:C4)".into()),
        "{all:?}"
    );
    assert!(!all.iter().any(|c| c.contains("C2 20 >")), "{all:?}");

    // Only an empty row
    let (count, sheets) = compare_sheets(&[("S", "a|1\nb|2")], &[("S", "a|1\n|\nb|2")]);
    assert_eq!(
        (count, &sheets[0].rows_added[..], sheets[0].cells.len()),
        (1, &[2][..], 0)
    );
    let (count, sheets) = compare_sheets(&[("S", "a|1\n|\nb|2")], &[("S", "a|1\nb|2")]);
    assert_eq!((count, &sheets[0].rows_removed[..]), (1, &[2][..]));

    // All values new, in the same places
    let (count, sheets) = compare_sheets(&[("S", "1|2\n3|4")], &[("S", "5|6\n7|8")]);
    assert_eq!((count, sheets[0].rows_added.len()), (4, 0));
}

#[test]
fn sheets_that_come_go_and_get_a_name() {
    let data = "a|1\nb|2\nc|3";
    let (count, sheets) = compare_sheets(
        &[("First", data), ("Use", "=First!B1+1->2"), ("Old", "x|y|z")],
        &[
            ("The first", data),
            ("Use", "='The first'!B1+1->2"),
            ("Fresh", "7|8"),
        ],
    );
    let short: Vec<_> = sheets
        .iter()
        .map(|s| (&s.name[..], s.was.as_deref(), s.edit, s.cells.len()))
        .collect();
    assert_eq!(
        short,
        [
            ("The first", Some("First"), None, 0),
            ("Fresh", None, Some(Edit::Added), 0),
            ("Old", None, Some(Edit::Removed), 0),
        ]
    );
    assert_eq!(count, 3);
    let (count, sheets) = compare_sheets(&[("S", data)], &[("S", data)]);
    assert_eq!((count, sheets.len()), (0, 0));
    // A formula that became a fixed value
    let (_, sheets) = compare_sheets(&[("S", "1|=A1*2->2")], &[("S", "1|2")]);
    assert_eq!(cell_changes(&sheets[0]), ["Edited: B1 2 =A1*2 > B1 2"]);
    // A value that got lost
    let lost = "1|=FOO(A1)->2";
    let (count, sheets) = compare_sheets(&[("S", lost)], &[("S", "1|=FOO(A1)")]);
    assert_eq!((count, sheets[0].unknown), (0, 1));
}

#[test]
fn slides_change_and_move() {
    let slide =
        |title: &str, text: &str| shape("type=\"title\"", &[title]) + &shape("idx=\"1\"", &[text]);
    let (a, b, c) = (
        slide("Members", "We have 412 members in the club"),
        slide("Money", "There is money left over this year"),
        slide("Plans", "An extra lane on every Saturday"),
    );
    let a2 = slide("Members", "We have 435 members in the club");
    let d = slide("Thanks", "To everyone at the side of the pool");
    let f = Folder::new();
    let old = f.file("old.pptx", pptx(&[(&a, "Smile"), (&b, ""), (&c, "")]));
    let new = f.file(
        "new.pptx",
        pptx(&[(&c, ""), (&a2, "Smile more"), (&b, ""), (&d, "")]),
    );
    let result = compare_ok(&old, &new);
    let Changes::Slides { slides } = result.changes else {
        panic!()
    };
    let short: Vec<_> = slides
        .iter()
        .map(|s| (s.how, s.old, s.new, s.count))
        .collect();
    assert_eq!(
        short,
        [
            (How::Moved, Some(3), Some(1), 1),
            (How::Changed, Some(1), Some(2), 2),
            (How::Same, Some(2), Some(3), 0),
            (How::MovedAway, Some(3), Some(1), 0),
            (How::Added, None, Some(4), 1),
        ]
    );
    assert_eq!(result.count, 4);
    assert_eq!(
        change(&slides[1].blocks[1]),
        "Changed: i0 •|We have [-412-]{+435+} members in the club"
    );
    assert_eq!(change(&slides[1].notes[0]), "Changed: p Smile {+more+}");
}

#[test]
fn says_what_it_cannot_show() {
    let with = |extra: &[(&str, &str)]| {
        let mut all = docx_parts(&p("", "Hello"));
        all.extend(extra.iter().map(|e| (e.0.into(), e.1.into())));
        zip(&all.iter().map(|p| (&p.0[..], &p.1[..])).collect::<Vec<_>>())
    };
    let f = Folder::new();
    let unseen = |old: &[(&str, &str)], new: &[(&str, &str)]| {
        let c = compare_ok(&f.file("a.docx", with(old)), &f.file("b.docx", with(new)));
        assert_eq!(c.count, 0);
        c.unseen
    };
    assert_eq!(unseen(&[], &[]), []);
    assert_eq!(unseen(&[], &[("docProps/app.xml", "<a/>")]), []);
    assert_eq!(
        unseen(
            &[("word/media/i.png", "1")],
            &[("word/media/i.png", "2"), ("word/vbaProject.bin", "x")]
        ),
        [Unseen::Pictures, Unseen::Macros]
    );
    // The same text, written in another way
    assert_eq!(
        unseen(
            &[("word/header1.xml", "<a><t>x</t></a>")],
            &[("word/header1.xml", "<a ><t>x</t ></a>")]
        ),
        []
    );
    assert_eq!(
        unseen(
            &[("word/header1.xml", "<a>2025</a>")],
            &[("word/header1.xml", "<a>2026</a>")]
        ),
        [Unseen::HeaderOrFooter]
    );
    assert_eq!(unseen(&[], &[("word/fonts.xml", "<a/>")]), [Unseen::Layout]);
}

#[test]
fn code_or_documents() {
    use Kind::*;
    for (names, want) in [
        (&["src/main.rs", "Cargo.toml", "README.md"][..], Code),
        (
            &[
                "Report.docx",
                "Members.xlsx",
                "Accounts 2026.pdf",
                "notes.txt",
            ],
            Documents,
        ),
        (&["notes.md", "todo.txt"], Documents),
        (&["a.py", "b.py", "Report.docx", "Budget.XLSX"], Both),
        (&["photo.jpg", "~$Report.docx", "LICENSE"], Unknown),
        (&[], Unknown),
        // What programs made doesn't count
        (
            &["node_modules\\a\\b.js", ".git/x.sql", "Letter.docx"],
            Documents,
        ),
        (&["package.json", "docs/a.md", "docs/b.md"], Code),
        (
            &[
                "\u{e9}.\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}",
                ".",
                "a.",
                "/",
                "\\x.rs",
            ],
            Code,
        ),
    ] {
        assert_eq!(kind(names), want, "{names:?}");
    }
    let f = Folder::new();
    assert_eq!(kind_of_folder(f.0.path()), Unknown);
    f.file("Letter.docx", "");
    std::fs::create_dir_all(f.0.path().join("target/x")).unwrap();
    std::fs::write(f.0.path().join("target/x/a.rs"), "").unwrap();
    assert_eq!(kind_of_folder(f.0.path()), Documents);
    assert_eq!(kind_of_folder(&f.0.path().join("nowhere")), Unknown);
}
