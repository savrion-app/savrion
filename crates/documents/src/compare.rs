//! Compares two documents that were read.

use crate::diff::{align, gaps, hash, pair};
use crate::words::{self, Bag};
use crate::{
    Block, BlockChange, Changes, Document, Edit, How, Row, Run, Slide, SlideChange, TableCell, odd,
    sheets,
};
use protocol::Problem;
use std::collections::{HashMap, HashSet};
use std::mem::discriminant;

pub fn changes(old: &Document, new: &Document) -> Result<Changes, Problem> {
    use Document::*;
    Ok(match (old, new) {
        (Text { blocks: a }, Text { blocks: b }) => Changes::Text {
            blocks: blocks(a, b),
        },
        (Sheets { sheets: a }, Sheets { sheets: b }) => Changes::Sheets {
            sheets: sheets::compare(a, b),
        },
        (Slides { slides: a }, Slides { slides: b }) => Changes::Slides {
            slides: slides(a, b),
        },
        _ => {
            return Err(odd(
                "These files are of two different kinds, so they can't be compared.",
                "text, sheets or slides",
            ));
        }
    })
}

pub fn count(changes: &Changes) -> u32 {
    match changes {
        Changes::Text { blocks } => blocks.iter().map(|b| b.count).sum(),
        Changes::Sheets { sheets } => sheets.iter().map(sheets::count).sum(),
        Changes::Slides { slides } => slides.iter().map(|s| s.count).sum(),
    }
}

/// What belongs together in two lists.
struct Match {
    /// In the same order in both.
    pairs: Vec<(usize, usize)>,
    /// From the old place to the number of the move and the new place.
    away: HashMap<usize, (u32, usize)>,
    /// From the new place to the number of the move and the old place.
    here: HashMap<usize, (u32, usize)>,
}

/// Finds the same things, then things that look alike, then things that moved. What's left over and stands in the same
/// place is something that was replaced.
fn match_up<T>(
    old: &[T],
    new: &[T],
    key: impl Fn(&T) -> u64,
    bag: impl Fn(&T) -> Bag,
    same_kind: impl Fn(&T, &T) -> bool,
) -> Match {
    let keys = |all: &[T]| all.iter().map(&key).collect::<Vec<u64>>();
    let (a, b) = (keys(old), keys(new));
    // The same at both ends is never in doubt
    let both = a.len().min(b.len());
    let head = (0..both).take_while(|&i| a[i] == b[i]).count();
    let tail = |i: &usize| a[a.len() - 1 - i] == b[b.len() - 1 - i];
    let tail = (0..both - head).take_while(tail).count();
    let mut pairs: Vec<_> = (0..head).map(|i| (i, i)).collect();
    pairs.extend((1..=tail).rev().map(|i| (a.len() - i, b.len() - i)));
    // In a long document we hold on to what's exactly the same. In a short one we can weigh everything at once, which is
    // better when things changed places
    if a.len().max(b.len()) - head - tail > 200 {
        pairs = align(&a, &b);
    }
    // What is left over, with its words
    let (mut gone, mut came) = (Vec::new(), Vec::new());
    for (x, y) in gaps(&pairs.clone(), a.len(), b.len()) {
        let ba: Vec<_> = old[x.clone()].iter().map(&bag).collect();
        let bb: Vec<_> = new[y.clone()].iter().map(&bag).collect();
        let found = pair(ba.len(), bb.len(), |i, j| {
            let (p, q) = (x.start + i, y.start + j);
            if a[p] == b[q] {
                1.0
            } else if same_kind(&old[p], &new[q]) {
                ba[i].alike(&bb[j])
            } else {
                0.0
            }
        });
        let found: Vec<_> = found
            .iter()
            .map(|p| (x.start + p.0, y.start + p.1))
            .collect();
        let (is, js): (HashSet<_>, HashSet<_>) = found.iter().copied().unzip();
        gone.extend(x.zip(ba).filter(|g| !is.contains(&g.0)));
        came.extend(y.zip(bb).filter(|c| !js.contains(&c.0)));
        pairs.extend(found);
    }
    pairs.sort_unstable();
    let moved = moved(&gone, &came, &a, &b);
    let numbers = || 1u32..;
    let away: HashMap<_, _> = moved
        .iter()
        .zip(numbers())
        .map(|(m, n)| (m.0, (n, m.1)))
        .collect();
    let here: HashMap<_, _> = moved
        .iter()
        .zip(numbers())
        .map(|(m, n)| (m.1, (n, m.0)))
        .collect();
    for (x, y) in gaps(&pairs.clone(), a.len(), b.len()) {
        let x = x.filter(|i| !away.contains_key(i));
        let y = y.filter(|j| !here.contains_key(j));
        pairs.extend(x.zip(y).filter(|&(i, j)| same_kind(&old[i], &new[j])));
    }
    pairs.sort_unstable();
    Match { pairs, away, here }
}

/// The same thing in another place, also when a few words in it changed.
fn moved(
    gone: &[(usize, Bag)],
    came: &[(usize, Bag)],
    a: &[u64],
    b: &[u64],
) -> Vec<(usize, usize)> {
    // Words such as "Yes" are in many places by chance
    let says_something = |g: &&(usize, Bag)| g.1.weight >= 6;
    let mut by_key: HashMap<u64, Vec<usize>> = HashMap::new();
    for (i, _) in gone.iter().filter(says_something).rev() {
        by_key.entry(a[*i]).or_default().push(*i);
    }
    let (mut all, mut rest) = (Vec::new(), Vec::new());
    for c in came.iter().filter(says_something) {
        match by_key.get_mut(&b[c.0]).and_then(Vec::pop) {
            Some(i) => all.push((i, c.0)),
            None => rest.push(c),
        }
    }
    let done: HashSet<usize> = all.iter().map(|m| m.0).collect();
    let left = gone.iter().filter(says_something);
    let mut left: Vec<_> = left.filter(|g| !done.contains(&g.0)).collect();
    // Looking at everything next to everything is only for normal changes
    if left.len() * rest.len() <= 250_000 {
        for (j, bag) in rest {
            let score = left.iter().map(|g| g.1.alike(bag)).enumerate();
            let best = score.max_by(|x, y| x.1.total_cmp(&y.1));
            if let Some((at, _)) = best.filter(|b| b.1 >= 0.7) {
                all.push((left.swap_remove(at).0, *j));
            }
        }
    }
    all
}

/// Both lists as one: pairs, and between them first what's gone and then what's new.
fn lines(pairs: &[(usize, usize)], n: usize, m: usize) -> Vec<(Option<usize>, Option<usize>)> {
    let (mut all, mut at) = (Vec::new(), (0, 0));
    for &(i, j) in pairs.iter().chain(&[(n, m)]) {
        all.extend((at.0..i).map(|i| (Some(i), None)));
        all.extend((at.1..j).map(|j| (None, Some(j))));
        if i < n {
            all.push((Some(i), Some(j)));
        }
        at = (i + 1, j + 1);
    }
    all
}

fn blocks(old: &[Block], new: &[Block]) -> Vec<BlockChange> {
    let is_table = |b: &Block| matches!(b, Block::Table { .. });
    let m = match_up(old, new, block_key, block_bag, |a, b| {
        is_table(a) == is_table(b)
    });
    let one = |how, count, moved, block| BlockChange {
        how,
        count,
        moved,
        block,
    };
    let show = |line| match line {
        (Some(i), Some(j)) => block(&old[i], &new[j]),
        (Some(i), None) => {
            let gone = marked(&old[i], Edit::Removed);
            match m.away.get(&i) {
                Some(&(n, _)) => one(How::MovedAway, 0, Some(n), gone),
                None => one(How::Removed, 1, None, gone),
            }
        }
        (None, Some(j)) => match m.here.get(&j) {
            Some(&(n, i)) => one(How::Moved, 1, Some(n), block(&old[i], &new[j]).block),
            None => one(How::Added, 1, None, marked(&new[j], Edit::Added)),
        },
        (None, None) => one(How::Same, 0, None, Block::Paragraph { runs: Vec::new() }),
    };
    let lines = lines(&m.pairs, old.len(), new.len());
    lines.into_iter().map(show).collect()
}

/// One block next to the block it was.
fn block(old: &Block, new: &Block) -> BlockChange {
    let mut block = new.clone();
    let mut count = 0;
    if let (Block::Table { rows: a }, Block::Table { rows: b }) = (old, &mut block) {
        (*b, count) = table(a, b);
    } else if let (Some(a), Some(b)) = (runs(old), runs_mut(&mut block))
        && words::key(a) != words::key(b)
    {
        (*b, count) = words::compare(a, b);
    }
    let (how, count) = match count {
        0 if same_look(old, new) => (How::Same, 0),
        0 => (How::Look, 1),
        n => (How::Changed, n),
    };
    BlockChange {
        how,
        count,
        moved: None,
        block,
    }
}

fn runs(b: &Block) -> Option<&Vec<Run>> {
    match b {
        Block::Heading { runs, .. }
        | Block::Paragraph { runs }
        | Block::Item { runs, .. }
        | Block::Code { runs }
        | Block::Note { runs, .. } => Some(runs),
        Block::Table { .. } => None,
    }
}

fn runs_mut(b: &mut Block) -> Option<&mut Vec<Run>> {
    match b {
        Block::Heading { runs, .. }
        | Block::Paragraph { runs }
        | Block::Item { runs, .. }
        | Block::Code { runs }
        | Block::Note { runs, .. } => Some(runs),
        Block::Table { .. } => None,
    }
}

/// Numbers in front of a line don't count: they change by themselves when a line above is new.
fn same_look(a: &Block, b: &Block) -> bool {
    let level = |b: &Block| match b {
        Block::Heading { level, .. } | Block::Item { level, .. } => *level,
        _ => 0,
    };
    match a {
        Block::Table { .. } => a == b,
        _ => discriminant(a) == discriminant(b) && level(a) == level(b) && runs(a) == runs(b),
    }
}

fn marked(b: &Block, edit: Edit) -> Block {
    let mut b = b.clone();
    if let Block::Table { rows } = &mut b {
        rows.iter_mut().for_each(|r| mark_row(r, edit));
    } else if let Some(runs) = runs_mut(&mut b) {
        runs.iter_mut().for_each(|r| r.edit = Some(edit));
    }
    b
}

fn mark_row(row: &mut Row, edit: Edit) {
    row.edit = Some(edit);
    let runs = row.cells.iter_mut().flat_map(|c| &mut c.runs);
    runs.for_each(|r| r.edit = Some(edit));
}

fn row_key(r: &Row) -> u64 {
    let cells = r.cells.iter();
    cells.fold(1, |k, c| hash((k, words::key(&c.runs))))
}

fn block_key(b: &Block) -> u64 {
    match b {
        Block::Table { rows } => rows.iter().fold(2, |k, r| hash((k, row_key(r)))),
        b => words::key(runs(b).map_or(&[], |r| r)),
    }
}

/// All texts in a block.
fn texts(b: &Block) -> Vec<&[Run]> {
    match b {
        Block::Table { rows } => {
            let cells = rows.iter().flat_map(|r| &r.cells);
            cells.map(|c| &c.runs[..]).collect()
        }
        b => runs(b).map(|r| &r[..]).into_iter().collect(),
    }
}

fn block_bag(b: &Block) -> Bag {
    Bag::of(texts(b))
}

/// Both tables in one, and how many changes are in it.
fn table(old: &[Row], new: &[Row]) -> (Vec<Row>, u32) {
    let cols = columns(old, new);
    let mut pairs = align(
        &old.iter().map(row_key).collect::<Vec<_>>(),
        &new.iter().map(row_key).collect::<Vec<_>>(),
    );
    for (x, y) in gaps(&pairs.clone(), old.len(), new.len()) {
        let side = |rows: &[Row]| -> Vec<(Bag, u64)> {
            let first = |r: &Row| r.cells.first().map_or(0, |c| words::key(&c.runs));
            let bag = |r: &Row| Bag::of(r.cells.iter().map(|c| &c.runs[..]));
            rows.iter().map(|r| (bag(r), first(r))).collect()
        };
        let (a, b) = (side(&old[x.clone()]), side(&new[y.clone()]));
        let mut found = pair(a.len(), b.len(), |i, j| {
            // The first cell mostly says what a row is about
            let name = a[i].1 == b[j].1 && a[i].1 != 0;
            a[i].0.alike(&b[j].0) + if name { 1.0 } else { 0.0 }
        });
        for (p, q) in gaps(&found.clone(), a.len(), b.len()) {
            if p.len() == q.len() {
                found.extend(p.zip(q));
            }
        }
        pairs.extend(found.iter().map(|p| (x.start + p.0, y.start + p.1)));
    }
    pairs.sort_unstable();
    // A new column is one change, not one per row
    let alone = |c: &&(Option<usize>, Option<usize>)| c.0.is_none() || c.1.is_none();
    let mut count = cols.iter().filter(alone).count() as u32;
    let mut rows = Vec::new();
    for (i, j) in lines(&pairs, old.len(), new.len()) {
        let (a, b) = (i.map(|i| &old[i]), j.map(|j| &new[j]));
        let (Some(a), Some(b)) = (a, b) else {
            let edit = if a.is_some() {
                Edit::Removed
            } else {
                Edit::Added
            };
            let mut row = a.or(b).cloned().unwrap_or_default();
            mark_row(&mut row, edit);
            count += 1;
            rows.push(row);
            continue;
        };
        let mut row = Row::default();
        for &(p, q) in &cols {
            let a = p.and_then(|p| a.cells.get(p));
            let b = q.and_then(|q| b.cells.get(q));
            let Some(either) = b.or(a) else { continue };
            let text = |c: Option<&TableCell>| c.map_or(Vec::new(), |c| c.runs.clone());
            let (runs, n) = words::compare(&text(a), &text(b));
            if p.is_some() && q.is_some() {
                count += n;
            }
            let wide = either.wide;
            row.cells.push(TableCell { runs, wide });
        }
        rows.push(row);
    }
    (rows, count)
}

/// Which columns belong together. Only in tables without wide cells can we say which ones are new.
fn columns(old: &[Row], new: &[Row]) -> Vec<(Option<usize>, Option<usize>)> {
    let even = |rows: &[Row]| {
        let n = rows.first().map_or(0, |r| r.cells.len());
        let fits = |r: &Row| r.cells.len() == n && r.cells.iter().all(|c| c.wide == 1);
        rows.iter().all(fits).then_some(n)
    };
    if let (Some(n), Some(m)) = (even(old), even(new))
        && n != m
        && n.max(m) <= 100
    {
        let bags = |rows: &[Row], n| -> Vec<Bag> {
            let bag = |c: usize| Bag::of(rows.iter().map(|r| &r.cells[c].runs[..]));
            (0..n).map(bag).collect()
        };
        let (a, b) = (bags(old, n), bags(new, m));
        return lines(&pair(n, m, |i, j| a[i].alike(&b[j])), n, m);
    }
    let most = old.iter().chain(new).map(|r| r.cells.len()).max();
    let both = |c| (Some(c), Some(c));
    (0..most.unwrap_or(0)).map(both).collect()
}

fn slides(old: &[Slide], new: &[Slide]) -> Vec<SlideChange> {
    let key = |s: &Slide| {
        let all = s.blocks.iter().chain(&s.notes);
        all.fold(3, |k, b| hash((k, block_key(b))))
    };
    let bag = |s: &Slide| Bag::of(s.blocks.iter().flat_map(texts));
    let m = match_up(old, new, key, bag, |_, _| true);
    let change = |how, i: Option<usize>, j: Option<usize>| {
        let (a, b) = (i.map(|i| &old[i]), j.map(|j| &new[j]));
        let part = |pick: fn(&Slide) -> &[Block]| {
            blocks(a.map_or(&[], |s| pick(s)), b.map_or(&[], |s| pick(s)))
        };
        let (blocks, notes) = (part(|s| &s.blocks), part(|s| &s.notes));
        let hidden = |s: Option<&Slide>| s.is_some_and(|s| s.hidden);
        let inside: u32 = blocks.iter().chain(&notes).map(|b| b.count).sum();
        let (how, count) = match how {
            How::Changed => match inside + u32::from(hidden(a) != hidden(b)) {
                0 => (How::Same, 0),
                n => (How::Changed, n),
            },
            How::MovedAway => (how, 0),
            how => (how, 1),
        };
        SlideChange {
            how,
            old: i.map(|i| i as u32 + 1),
            new: j.map(|j| j as u32 + 1),
            hidden: hidden(b.or(a)),
            count,
            blocks,
            notes,
        }
    };
    let show = |(i, j): (Option<usize>, Option<usize>)| {
        let away = i.and_then(|i| m.away.get(&i));
        let here = j.and_then(|j| m.here.get(&j));
        match (away, here) {
            (Some(&(_, to)), _) => SlideChange {
                new: Some(to as u32 + 1),
                ..change(How::MovedAway, i, None)
            },
            (_, Some(&(_, from))) => change(How::Moved, Some(from), j),
            _ if j.is_none() => change(How::Removed, i, j),
            _ if i.is_none() => change(How::Added, i, j),
            _ => change(How::Changed, i, j),
        }
    };
    let lines = lines(&m.pairs, old.len(), new.len());
    lines.into_iter().map(show).collect()
}
