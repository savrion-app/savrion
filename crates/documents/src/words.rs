//! Compares two pieces of text word by word, so that it stays calm to read. A few new words in a sentence are marked one
//! by one. A sentence that was rewritten is shown as one that was replaced, also when some words happen to be the same.

use crate::diff::{align, gaps, hash, pair};
use crate::{Edit, Run};
use std::ops::Range;
use std::slice::from_ref;

/// A word or a sign, with the white space behind it.
struct Token {
    start: usize,
    end: usize,
    /// Where the next one starts.
    next: usize,
    id: u64,
    /// How much it says: the letters of a word, at most 8. Signs say nothing.
    weight: u32,
}

/// Runs put together, because a word can be half bold.
struct Text<'a> {
    all: String,
    tokens: Vec<Token>,
    runs: &'a [Run],
    /// Where each run ends.
    ends: Vec<usize>,
}

impl Text<'_> {
    fn new(runs: &[Run]) -> Text<'_> {
        let mut all = String::with_capacity(runs.iter().map(|r| r.text.len()).sum());
        let mut ends = Vec::with_capacity(runs.len());
        for r in runs {
            all.push_str(&r.text);
            ends.push(all.len());
        }
        let mut t = Text {
            tokens: Vec::new(),
            all,
            runs,
            ends,
        };
        t.cut();
        t
    }

    fn cut(&mut self) {
        let mut chars = self.all.char_indices().peekable();
        let mut last = ' ';
        while let Some((start, c)) = chars.next() {
            if c.is_whitespace() {
                if let Some(t) = self.tokens.last_mut() {
                    t.next = start + c.len_utf8();
                }
                continue;
            }
            let word = c.is_alphanumeric() && !alone(c);
            let (mut end, mut letters) = (start + c.len_utf8(), u32::from(c.is_alphanumeric()));
            last = if word { c } else { last };
            while let Some(&(at, c)) = chars.peek() {
                let after = self.all[at + c.len_utf8()..].chars().next();
                let digit = |c: Option<char>| c.is_some_and(|c| c.is_ascii_digit());
                let goes_on = sticks(c)
                    || word
                        && match c {
                            '.' | ',' => digit(Some(last)) && digit(after),
                            '\'' | '’' | '-' | '_' => {
                                last != c && after.is_some_and(|a| a.is_alphanumeric() && !alone(a))
                            }
                            c => c.is_alphanumeric() && !alone(c),
                        };
                if !goes_on {
                    break;
                }
                letters += 1;
                last = c;
                end = at + c.len_utf8();
                chars.next();
            }
            let run = self.ends.partition_point(|&e| e <= start);
            let link = self.runs.get(run).and_then(|r| r.link.as_ref());
            self.tokens.push(Token {
                start,
                end,
                next: end,
                // Another address behind the same word is a change that has to be seen
                id: hash((&self.all[start..end], link)),
                weight: if alone(c) { 3 } else { letters.min(8) } * u32::from(letters > 0),
            });
        }
    }

    fn text(&self, t: &Token) -> &str {
        &self.all[t.start..t.end]
    }

    /// Where sentences begin and end.
    fn sentences(&self) -> Vec<Range<usize>> {
        let (mut all, mut from) = (Vec::new(), 0);
        for (i, t) in self.tokens.iter().enumerate() {
            let stops = |t: &Token| matches!(self.text(t), "." | "!" | "?" | "…" | "。");
            let closes = matches!(self.text(t), ")" | "\"" | "”" | "’" | "'")
                && i > 0
                && stops(&self.tokens[i - 1]);
            let space = &self.all[t.end..t.next];
            if space.contains('\n') || (stops(t) || closes) && !space.is_empty() {
                all.push(from..i + 1);
                from = i + 1;
            }
        }
        if from < self.tokens.len() {
            all.push(from..self.tokens.len());
        }
        all
    }

    fn ids(&self, r: &Range<usize>) -> Vec<u64> {
        self.tokens[r.clone()].iter().map(|t| t.id).collect()
    }

    /// Adds this part to what we show.
    fn show(&self, part: Range<usize>, edit: Option<Edit>, out: &mut Vec<Run>) {
        let mut at = part.start;
        let mut i = self.ends.partition_point(|&e| e <= at);
        while at < part.end {
            let end = self.ends[i].min(part.end);
            let text = &self.all[at..end];
            let like = &self.runs[i];
            match out.last_mut() {
                Some(o)
                    if o.edit == edit
                        && (o.bold, o.italic, &o.link) == (like.bold, like.italic, &like.link) =>
                {
                    o.text.push_str(text);
                }
                _ => out.push(Run {
                    text: text.to_string(),
                    edit,
                    ..like.clone()
                }),
            }
            (at, i) = (end, i + 1);
        }
    }
}

/// Languages without spaces: each sign is a word.
fn alone(c: char) -> bool {
    matches!(c, '\u{2e80}'..='\u{a4cf}' | '\u{f900}'..='\u{faff}' | '\u{20000}'..='\u{3ffff}')
}

/// Accents and parts of an emoji, which never stand alone.
fn sticks(c: char) -> bool {
    matches!(c, '\u{300}'..='\u{36f}' | '\u{200d}' | '\u{fe00}'..='\u{fe0f}' | '\u{1f3fb}'..='\u{1f3ff}')
}

/// The words of a text without their order, to see quickly how much two texts are alike.
#[derive(Default)]
pub struct Bag {
    /// Every word once, with the weight of all its places together.
    words: Vec<(u64, u32)>,
    pub weight: u32,
}

impl Bag {
    pub fn new(words: impl IntoIterator<Item = (u64, u32)>) -> Bag {
        let mut words: Vec<_> = words.into_iter().filter(|w| w.1 > 0).collect();
        words.sort_unstable();
        words.dedup_by(|b, a| {
            let same = a.0 == b.0;
            a.1 = a.1.saturating_add(if same { b.1 } else { 0 });
            same
        });
        Bag {
            weight: words.iter().fold(0, |n, w| n.saturating_add(w.1)),
            words,
        }
    }

    pub fn of<'a>(texts: impl IntoIterator<Item = &'a [Run]>) -> Bag {
        Bag::new(texts.into_iter().flat_map(|runs| {
            let tokens = Text::new(runs).tokens;
            tokens.into_iter().map(|t| (t.id, t.weight))
        }))
    }

    /// From 0 to 1. 0 when they have so little in common that they're two different things.
    pub fn alike(&self, other: &Bag) -> f32 {
        let (small, big) = (
            self.weight.min(other.weight) as f32,
            self.weight.max(other.weight) as f32,
        );
        if small / (small + big) < 0.15 || small == 0.0 {
            return 0.0;
        }
        let (mut a, mut b, mut common) = (0, 0, 0);
        while let (Some(x), Some(y)) = (self.words.get(a), other.words.get(b)) {
            match x.0.cmp(&y.0) {
                std::cmp::Ordering::Less => a += 1,
                std::cmp::Ordering::Greater => b += 1,
                std::cmp::Ordering::Equal => {
                    common += x.1.min(y.1);
                    (a, b) = (a + 1, b + 1);
                }
            }
        }
        let common = common as f32;
        let both = 2.0 * common / (small + big);
        if common / small >= 0.5 && both >= 0.3 {
            both
        } else {
            0.0
        }
    }
}

/// A number for the words of a text. White space and looks don't count.
pub fn key(runs: &[Run]) -> u64 {
    Text::new(runs)
        .tokens
        .iter()
        .fold(0, |k, t| hash((k, t.id)))
}

/// Both texts in one, and how many changes are in it.
pub fn compare(old: &[Run], new: &[Run]) -> (Vec<Run>, u32) {
    let (a, b) = (Text::new(old), Text::new(new));
    let pairs = pairs(&a, &b);
    let mut out = Vec::new();
    let first = b.tokens.first().map_or(b.all.len(), |t| t.start);
    b.show(0..first, None, &mut out);
    let changes = gaps(&pairs, a.tokens.len(), b.tokens.len());
    let mut at = 0;
    for (x, y) in &changes {
        show_same(&b, at..y.start, &mut out);
        at = y.end;
        if let (Some(first), Some(last)) = (a.tokens.get(x.start), x.end.checked_sub(1))
            && !x.is_empty()
        {
            // The space before it, when the new text has none there
            let spaced = out
                .last()
                .is_none_or(|r| r.text.ends_with(char::is_whitespace));
            let start = match x.start.checked_sub(1) {
                Some(before) if !spaced => a.tokens[before].end,
                _ => first.start,
            };
            let last = &a.tokens[last];
            let end = if y.is_empty() { last.next } else { last.end };
            a.show(start..end, Some(Edit::Removed), &mut out);
        }
        if !y.is_empty() {
            let last = &b.tokens[y.end - 1];
            b.show(
                b.tokens[y.start].start..last.end,
                Some(Edit::Added),
                &mut out,
            );
            b.show(last.end..last.next, None, &mut out);
        }
    }
    show_same(&b, at..b.tokens.len(), &mut out);
    (out, changes.len() as u32)
}

fn show_same(t: &Text, tokens: Range<usize>, out: &mut Vec<Run>) {
    if !tokens.is_empty() {
        let part = t.tokens[tokens.start].start..t.tokens[tokens.end - 1].next;
        t.show(part, None, out);
    }
}

/// The tokens that stayed.
fn pairs(a: &Text, b: &Text) -> Vec<(usize, usize)> {
    let (sa, sb) = (a.sentences(), b.sentences());
    let keys = |t: &Text, all: &[Range<usize>]| -> Vec<u64> {
        all.iter().map(|s| hash(t.ids(s))).collect()
    };
    let bags = |t: &Text, all: &[Range<usize>]| -> Vec<Bag> {
        let words = |s: &Range<usize>| t.tokens[s.clone()].iter().map(|t| (t.id, t.weight));
        all.iter().map(|s| Bag::new(words(s))).collect()
    };
    let same = align(&keys(a, &sa), &keys(b, &sb));
    let mut all = Vec::new();
    for &(i, j) in &same {
        all.extend(sa[i].clone().zip(sb[j].clone()));
    }
    for (x, y) in gaps(&same, sa.len(), sb.len()) {
        let (x, y) = (&sa[x], &sb[y]);
        let (Some(x0), Some(x1), Some(y0), Some(y1)) = (x.first(), x.last(), y.first(), y.last())
        else {
            continue;
        };
        // One sentence that became two, or the other way round
        if x.len() != y.len() && x.len().min(y.len()) == 1 && x.len().max(y.len()) <= 3 {
            let (x, y) = (x0.start..x1.end, y0.start..y1.end);
            if bags(a, from_ref(&x))[0].alike(&bags(b, from_ref(&y))[0]) >= 0.75 {
                inside(a, b, x, y, &mut all);
                continue;
            }
        }
        let (bx, by) = (bags(a, x), bags(b, y));
        for (i, j) in pair(x.len(), y.len(), |i, j| bx[i].alike(&by[j])) {
            inside(a, b, x[i].clone(), y[j].clone(), &mut all);
        }
    }
    all.sort_unstable();
    all
}

/// The words that stayed in a sentence, if marking the others is calm enough. Otherwise none: the sentence is replaced.
fn inside(a: &Text, b: &Text, x: Range<usize>, y: Range<usize>, all: &mut Vec<(usize, usize)>) {
    let mut same = align(&a.ids(&x), &b.ids(&y));
    // Small words alone between two changes, such as "of the", would only make it restless
    let mut keep = vec![true; same.len()];
    let mut from = 0;
    while from < same.len() {
        let mut to = from + 1;
        while to < same.len() && same[to] == (same[to - 1].0 + 1, same[to - 1].1 + 1) {
            to += 1;
        }
        let words = || (from..to).map(|i| a.tokens[x.start + same[i].0].weight);
        let small = words().all(|w| w < 4) && words().sum::<u32>() <= 6;
        let at_begin = from == 0 && same[0] == (0, 0);
        let at_end = to == same.len() && same[to - 1] == (x.len() - 1, y.len() - 1);
        if small && !at_begin && !at_end {
            keep[from..to].fill(false);
        }
        from = to;
    }
    let mut keep = keep.into_iter();
    same.retain(|_| keep.next().unwrap_or(false));
    let weight =
        |t: &Text, r: &Range<usize>| -> u32 { t.tokens[r.clone()].iter().map(|t| t.weight).sum() };
    let stays: u32 = same.iter().map(|s| a.tokens[x.start + s.0].weight).sum();
    let changes = gaps(&same, x.len(), y.len()).len();
    let most = weight(a, &x).max(weight(b, &y));
    // Half or more is new, in more than two places
    if changes > 2 && stays * 2 < most {
        return;
    }
    all.extend(same.iter().map(|s| (x.start + s.0, y.start + s.1)));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(text: &str) -> Vec<Run> {
        vec![Run {
            text: text.into(),
            ..Run::default()
        }]
    }

    /// `[-old-]` and `{+new+}`.
    fn show(old: &str, new: &str) -> String {
        let (runs, _) = compare(&run(old), &run(new));
        let plain = |skip: Edit| -> String {
            let keep = runs.iter().filter(|r| r.edit != Some(skip));
            keep.map(|r| r.text.as_str()).collect()
        };
        assert_eq!(plain(Edit::Removed), new);
        let squeeze = |s: &str| s.split_whitespace().collect::<String>();
        assert_eq!(squeeze(&plain(Edit::Added)), squeeze(old));
        runs.iter()
            .map(|r| match r.edit {
                None => r.text.clone(),
                Some(Edit::Removed) => format!("[-{}-]", r.text),
                Some(Edit::Added) => format!("{{+{}+}}", r.text),
            })
            .collect()
    }

    #[test]
    fn marks_the_words_of_the_design() {
        for (old, new, want) in [
            (
                "Annual report 2025",
                "Annual report 2026",
                "Annual report [-2025-]{+2026+}",
            ),
            (
                "On 31 August the club had 412 members, 9 more than a year before. 44 people joined and 35 left.",
                "On 31 August the club had 435 members, 23 more than a year before. 61 people joined and 38 left.",
                "On 31 August the club had [-412-]{+435+} members, [-9-]{+23+} more than a year before. \
                 [-44-]{+61+} people joined and [-35-]{+38+} left.",
            ),
            (
                "At the end of the season €2,150 was left over.",
                "At the end of the season €4,800 was left over.",
                "At the end of the season €[-2,150-]{+4,800+} was left over.",
            ),
            (
                "Sponsors are a growing part of our income.",
                "Sponsors gave €800 less than last season.",
                "[-Sponsors are a growing part of our income.-]{+Sponsors gave €800 less than last season.+}",
            ),
            (
                "The board decides in February.",
                "The board decides on 20 January, because the offer ends on 31 January.",
                "The board decides [-in February-]{+on 20 January, because the offer ends on 31 January+}.",
            ),
            (
                "The pool has not sent a new price yet.",
                "From 1 January the pool asks €47.25 an hour. That's 5% more than now.",
                "[-The pool has not sent a new price yet.-]{+From 1 January the pool asks €47.25 an hour. That's 5% \
                 more than now.+}",
            ),
            // Only the rewritten sentence is replaced
            (
                "It was cold. The cost of the hall is low. We stay.",
                "It was cold. The size of the team is big. We stay.",
                "It was cold. [-The cost of the hall is low.-]{+The size of the team is big.+} We stay.",
            ),
            (
                "We swim on Monday, and we play on Friday.",
                "We swim on Monday. We play on Friday.",
                "We swim on Monday[-, and we-]{+. We+} play on Friday.",
            ),
            (
                "One two three.",
                "One two three. Four.",
                "One two three. {+Four.+}",
            ),
            (
                "One two three. Four.",
                "One two three.",
                "One two three.[- Four.-]",
            ),
            (
                "the old big house",
                "the big house",
                "the [-old -]big house",
            ),
            ("", "new", "{+new+}"),
            ("old", "", "[-old-]"),
            ("same", "same", "same"),
            ("a  b", "a b", "a b"),
            (
                "Peter's plan for May",
                "Peter’s plan for May",
                "[-Peter's-]{+Peter’s+} plan for May",
            ),
        ] {
            assert_eq!(show(old, new), want);
        }
    }

    #[test]
    fn keeps_looks_and_sees_links() {
        let bold = |text: &str, bold| Run {
            text: text.into(),
            bold,
            ..Run::default()
        };
        let old = [bold("The to", true), bold("tal is 5", false)];
        let new = [bold("The total ", false), bold("is 6", true)];
        let (runs, count) = compare(&old, &new);
        assert_eq!(count, 1);
        assert_eq!(runs[0], bold("The total ", false));
        assert_eq!(runs[1], bold("is ", true));
        let link = |to: &str| {
            vec![Run {
                link: Some(to.into()),
                ..bold("here", false)
            }]
        };
        assert_eq!(compare(&link("https://a"), &link("https://b")).1, 1);
    }

    #[test]
    fn any_text_comes_out_whole() {
        let parts = [
            "a",
            "The ",
            "é",
            "e\u{301}",
            "👩‍🚀",
            "漢字",
            " ",
            "\n",
            ". ",
            "? ",
            "1,5",
            "-",
            "’",
            "_",
            "\u{200d}",
            "(",
            "€",
        ];
        let mut seed = 3u64;
        let mut text = || {
            let mut s = String::new();
            for _ in 0..30 {
                seed = seed
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                s.push_str(parts[(seed >> 33) as usize % parts.len()]);
            }
            s
        };
        for _ in 0..3000 {
            show(&text(), &text());
        }
    }
}
