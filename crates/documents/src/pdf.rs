//! PDF: the text of every page, and pictures of the pages that have none, such as a scan.

use crate::hand::{DAMAGED, LONG, Made, Order, Out, State, TEXT, late, write};
use crate::pages::Pages;
use pdf_extract::{Document, LoadOptions, PlainTextOutput, output_doc_page};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::time::Instant;

/// Pages that become a picture. An agent pays for each one it looks at.
const PICTURES: usize = 20;
/// With fewer letters than this, what can be read is mostly a page number on top of a scan.
const FEW: usize = 12;

pub fn make(o: &Order, bytes: &[u8]) -> Result<Made, String> {
    let begin = Instant::now();
    let start = &bytes[..bytes.len().min(1024)];
    if !start.windows(5).any(|w| w == b"%PDF-") {
        return Err("Can’t be read: this isn’t a PDF, whatever its name says.".into());
    }
    let password = o.password.as_deref();
    let options = || match password {
        Some(p) => LoadOptions::with_password(p),
        None => LoadOptions::default(),
    };
    // Broken files can trip it. Windows gets a try then.
    let read = catch_unwind(AssertUnwindSafe(|| {
        Document::load_mem_with_options(bytes, options())
    }));
    let doc = match read {
        Ok(Ok(d)) if !d.trailer.has(b"Encrypt") || d.was_encrypted() => Some(d),
        _ => None,
    };
    let (texts, all) = doc.as_ref().map(|d| texts(d, begin)).unwrap_or_default();
    drop(doc);

    // What Windows makes of it, for pages without text. It also knows locks and damage that we don't.
    let mut pages = None;
    let mut all = all;
    if all == 0 {
        let p = match Pages::open(bytes, password) {
            Ok(p) => p,
            Err(_) if locked(bytes) => {
                return Ok(Made {
                    state: match password {
                        Some(_) => State::Wrong,
                        None => State::Locked,
                    },
                    ..Made::default()
                });
            }
            Err(_) => return Err(DAMAGED.into()),
        };
        all = p.count();
        pages = Some(p);
    }
    if all == 0 {
        return Err(DAMAGED.into());
    }
    let letters = |i: usize| {
        let text = texts.get(i).map_or("", |t| t.as_str());
        text.chars().filter(|c| !c.is_whitespace()).count()
    };
    let none: Vec<usize> = (0..all).filter(|i| letters(*i) < FEW).collect();
    let mut shown: Vec<usize> = vec![];
    if !none.is_empty() {
        pages = pages.or_else(|| Pages::open(bytes, password).ok());
        for &i in none.iter().take(PICTURES) {
            let saves = |p: &Pages| p.save(i, &o.into.join(picture(i))).is_ok();
            if late(begin) || !pages.as_ref().is_some_and(saves) {
                break;
            }
            shown.push(i);
        }
    }

    let (mut out, mut read) = (Out::default(), 0);
    for i in 0..all {
        let seen = shown.contains(&i);
        if !out.head(&format!("Page {}", i + 1)) {
            break;
        }
        // Keep the page numbers in a mixed PDF even when this computer can't draw scans.
        // A placeholder doesn't count as having read the page.
        if letters(i) == 0 && !seen {
            if !out.line("This page is only in the original PDF.") {
                break;
            }
            continue;
        }
        if seen {
            let at = o.into.join(picture(i));
            out.line(&format!("This page as a picture: {}\n", at.display()));
        }
        if letters(i) > 0 && !out.line(texts.get(i).map_or("", |t| t.trim())) {
            break;
        }
        read += 1;
    }
    if read == 0 {
        return Ok(Made {
            state: State::Unread,
            count: Some(all as u32),
            line: Some("There is no text in it that Savrion can read.".into()),
            made: None,
        });
    }
    let mut about = format!("Pages: {all}.");
    match shown.len() {
        0 => {}
        1 => {
            about += " 1 page has no text in the file and is here as a picture. Look at it when you need it."
        }
        n => {
            about += &format!(
                " {n} pages have no text in the file and are here as pictures. Look at those you need."
            );
        }
    }
    let mut line = None;
    if read < all && !out.full {
        // Some of them can really be empty.
        about += &format!(
            " {} pages are missing here: there is no text in them, or there were too many. They're only in the original.",
            all - read
        );
        line = Some(format!(
            "The agent gets {read} of the {all} pages, and knows that."
        ));
    }
    if password.is_some() {
        about += " The original has a password that only the user knows.";
    }
    if out.full {
        line = Some(LONG.into());
    }
    Ok(Made {
        state: State::Ready,
        made: Some(write(o, "a PDF", &about, &out)?),
        count: Some(all as u32),
        line,
    })
}

fn picture(page: usize) -> String {
    format!("page {}.jpg", page + 1)
}

/// The word that a file with a lock has near its end, and that a broken one mostly doesn't.
fn locked(bytes: &[u8]) -> bool {
    bytes.windows(8).any(|w| w == b"/Encrypt")
}

/// The text of the pages until the time is over, and how many pages there are.
fn texts(doc: &Document, begin: Instant) -> (Vec<String>, usize) {
    let all = catch_unwind(AssertUnwindSafe(|| doc.get_pages().len())).unwrap_or(0);
    let (mut texts, mut room) = (Vec::new(), TEXT);
    for n in 1..=all {
        if late(begin) || room == 0 {
            break;
        }
        let mut text = String::new();
        // Some fonts make it give up halfway. What it has of that page still counts.
        let _ = catch_unwind(AssertUnwindSafe(|| {
            output_doc_page(doc, &mut PlainTextOutput::new(&mut text), n as u32)
        }));
        room = room.saturating_sub(text.len());
        texts.push(text);
    }
    (texts, all)
}
