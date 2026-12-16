//! The marks that Git puts between two versions of the same lines. While they are in a file, nobody chose yet, so that file
//! never goes into a commit. See `solve.rs`.

use crate::merge::blobs;
use crate::solve::{Solving, entries};
use crate::tree::{Entry, Tree};
use protocol::Problem;
use std::io::{BufRead, BufReader, Read};

/// How often each mark is at the beginning of a line.
#[derive(Default, Clone, Copy)]
pub struct Marks {
    begin: usize,
    middle: usize,
    end: usize,
    /// One with a number of ours behind it.
    ours: bool,
    /// All three, in their order.
    whole: bool,
}

fn marks_in(blob: &mut dyn Read, numbers: &[String]) -> std::io::Result<Marks> {
    let (mut m, mut lines, mut line, mut step) = (Marks::default(), BufReader::new(blob), Vec::new(), 0);
    loop {
        line.clear();
        if lines.read_until(b'\n', &mut line)? == 0 {
            return Ok(m);
        }
        if line.len() < 7 || !matches!(line[0], b'<' | b'>' | b'=' | b'|') {
            continue;
        }
        let text = String::from_utf8_lossy(&line);
        let text = text.trim_end();
        let word = |mark: &str| text.strip_prefix(mark).filter(|r| r.is_empty() || r.starts_with(' ')).map(str::trim);
        let (begin, middle) = (word("<<<<<<<"), word("=======") == Some(""));
        let (end, old) = (word(">>>>>>>"), word("|||||||"));
        m.ours |= [begin, end, old].into_iter().flatten().any(|w| numbers.iter().any(|n| n == w));
        m.begin += usize::from(begin.is_some());
        m.middle += usize::from(middle);
        m.end += usize::from(end.is_some());
        if begin.is_some() {
            step = 1;
        } else if middle && step == 1 {
            step = 2;
        } else if end.is_some() && step == 2 {
            (m.whole, step) = (true, 0);
        }
    }
}

pub fn marks_of(tree: &Tree, ids: &[&str], numbers: &[String]) -> Result<Vec<Marks>, Problem> {
    let mut all = vec![Marks::default(); ids.len()];
    blobs(tree.run(), ids.iter().copied(), |n, blob| {
        if let Some(b) = blob {
            all[n] = marks_in(b, numbers)?;
        }
        Ok(())
    })?;
    Ok(all)
}

fn is_file(e: &Entry) -> bool {
    e.state != 'D' && e.new_mode.starts_with("100")
}

/// What still has both versions in it, with why.
pub fn unsolved(tree: &Tree, s: &Solving, now: &str) -> Result<Vec<(String, String)>, Problem> {
    let changed = tree.between(&s.tip_tree, now)?;
    let mut left = vec![];
    let made_up = |p: &str| s.numbers.iter().any(|m| p.contains(&format!("~{m}")));
    for e in changed.iter().filter(|e| e.state != 'D' && made_up(&e.path)) {
        let name = s.numbers.iter().fold(e.path.clone(), |p, m| p.replace(&format!("~{m}"), ""));
        left.push((name, "There are still two of it, one with a name that only stands in for the real one.".into()));
    }
    let texts: Vec<&Entry> = changed.iter().filter(|e| is_file(e) && !made_up(&e.path)).collect();
    let ids: Vec<&str> = texts.iter().map(|e| e.new.as_str()).collect();
    let marks = marks_of(tree, &ids, &s.numbers)?;
    let mut sides = None;
    for (e, m) in texts.iter().zip(marks) {
        let clashed = s.files.iter().any(|f| f.path == e.path);
        if !m.ours && !m.whole && !(clashed && m.begin + m.middle + m.end > 0) {
            continue;
        }
        // Some files have lines like these of their own. Those were there on one of both sides.
        if sides.is_none() {
            sides = Some([entries(tree, &s.tip_tree, None)?, entries(tree, &s.task_tree, None)?]);
        }
        let before: Vec<&str> = sides.iter().flatten().filter_map(|side| Some(side.get(&e.path)?.1.as_str())).collect();
        let had = marks_of(tree, &before, &s.numbers)?;
        let sum = |of: fn(&Marks) -> usize| had.iter().map(of).sum::<usize>();
        if m.ours || m.begin > sum(|m| m.begin) || m.end > sum(|m| m.end) || m.middle > sum(|m| m.middle) {
            left.push((e.path.clone(), "Both versions are still in it, with marks between them.".into()));
        }
    }
    left.sort();
    left.dedup_by(|a, b| a.0 == b.0);
    Ok(left)
}

/// Files that got the whole set of marks: a merge that the agent began by itself and never finished. A text about Git may
/// show them.
pub fn unfinished(tree: &Tree, before: &str, now: &str) -> Result<Vec<String>, Problem> {
    let text = |p: &str| {
        let p = p.to_lowercase();
        [".md", ".mdx", ".rst", ".txt", ".adoc", ".html"].iter().any(|e| p.ends_with(e))
    };
    let changed = tree.between(before, now)?;
    let files: Vec<&Entry> = changed.iter().filter(|e| is_file(e) && !text(&e.path)).collect();
    let ids: Vec<&str> = files.iter().map(|e| e.new.as_str()).collect();
    let mut found = vec![];
    for (e, m) in files.iter().zip(marks_of(tree, &ids, &[])?) {
        if m.whole && (e.state == 'A' || !marks_of(tree, &[&e.old], &[])?[0].whole) {
            found.push(e.path.clone());
        }
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_are_found_and_headings_are_not() {
        let m = |t: &str| marks_in(&mut t.as_bytes(), &["abc".into()]).unwrap();
        assert!(m("a\n<<<<<<< HEAD\nb\n=======\nc\n>>>>>>> x\n").whole);
        assert!(m("a\r\n<<<<<<< HEAD\r\nb\r\n=======\r\nc\r\n>>>>>>> x\r\n").whole);
        assert!(m("||||||| abc\n").ours && !m("||||||| abd\n").ours);
        let title = m("Title\n=======\n\n>>>>>>>> not one\n  <<<<<<< nor this\n");
        assert!(!title.whole && title.middle == 1 && title.begin + title.end == 0);
    }
}
