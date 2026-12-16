//! The question that `find` asks about every file: `-name a -o ! \( -type d -mtime +3 \)`, and what it does with the answer.
//! Part of `gone.rs`.

use super::Arg;

#[derive(Debug, Clone, PartialEq)]
pub enum Rule {
    And(Box<Rule>, Box<Rule>),
    Or(Box<Rule>, Box<Rule>),
    Not(Box<Rule>),
    /// A pattern, for the last part of the name or (`true`) for the whole path, and whether large letters are others.
    Name(String, bool, bool),
    /// `f`, `d` or `l`: one of these.
    Kind(String),
    Empty,
    Is(bool),
    Prune,
    /// Comes to the thing it does with this number, and goes on when that worked.
    Does(usize, bool),
    /// Such as how old it is. That isn't looked at here.
    Maybe,
}

/// What `find` does with a file.
#[derive(Debug, Clone)]
pub(super) enum Does {
    Print,
    Delete,
    /// The words, and whether it runs again for every file.
    Runs(Vec<Arg>, bool),
    Other,
}

pub(super) struct Asked {
    pub rule: Rule,
    pub does: Vec<Does>,
    pub min: usize,
    pub max: usize,
    /// Some answers are only known while it runs.
    pub maybe: bool,
}

/// One file, as the rule sees it.
pub struct File<'a> {
    pub name: &'a str,
    /// As `find` would write it.
    pub path: &'a str,
    pub kind: char,
    pub empty: &'a dyn Fn() -> bool,
}

/// What came out for one file.
#[derive(Default)]
pub struct Came {
    pub hit: bool,
    pub prune: bool,
}

impl Rule {
    /// Whether it can be true, and whether it can be false. `goal`: the thing it does that we ask about.
    pub fn ask(&self, f: &File, goal: usize, came: &mut Came) -> (bool, bool) {
        let is = |b: bool| (b, !b);
        match self {
            Rule::And(a, b) => match a.ask(f, goal, came) {
                (true, no) => {
                    let (yes, not) = b.ask(f, goal, came);
                    (yes, not || no)
                }
                all => all,
            },
            Rule::Or(a, b) => match a.ask(f, goal, came) {
                (yes, true) => {
                    let (also, not) = b.ask(f, goal, came);
                    (yes || also, not)
                }
                all => all,
            },
            Rule::Not(a) => {
                let (yes, no) = a.ask(f, goal, came);
                (no, yes)
            }
            Rule::Name(p, whole, exact) => {
                is(fits(p, if *whole { f.path } else { f.name }, *exact))
            }
            Rule::Kind(k) => is(k.contains(f.kind)),
            Rule::Empty => is((f.empty)()),
            Rule::Is(b) => is(*b),
            Rule::Prune => {
                came.prune = true;
                (true, false)
            }
            Rule::Does(n, sure) => {
                came.hit |= *n == goal;
                (true, !sure)
            }
            Rule::Maybe => (true, true),
        }
    }
}

/// None: there is something in it that isn't known here. `fills`: whether a pattern without quotes already becomes names of
/// files before `find` sees it.
pub(super) fn read(all: &[Arg], fills: &dyn Fn(&str) -> bool) -> Option<Asked> {
    let mut r = Reader {
        all,
        fills,
        does: vec![],
        min: 0,
        max: usize::MAX,
        maybe: false,
        depth: false,
        prunes: false,
    };
    let mut rule = match all.is_empty() {
        true => Rule::Is(true),
        false => r.list()?,
    };
    // With -depth it begins at the bottom, and -prune does nothing.
    if !r.all.is_empty() || r.prunes && r.depth {
        return None;
    }
    if r.does.is_empty() {
        r.does.push(Does::Print);
        rule = Rule::And(Box::new(rule), Box::new(Rule::Does(0, true)));
    }
    // It refuses this: with -delete it begins at the bottom, and then -prune does nothing.
    if r.prunes && !r.depth && r.does.iter().any(|d| matches!(d, Does::Delete)) {
        rule = Rule::Is(false);
    }
    Some(Asked {
        rule,
        does: r.does,
        min: r.min,
        max: r.max,
        maybe: r.maybe,
    })
}

struct Reader<'a> {
    all: &'a [Arg],
    fills: &'a dyn Fn(&str) -> bool,
    does: Vec<Does>,
    min: usize,
    max: usize,
    maybe: bool,
    depth: bool,
    prunes: bool,
}

/// These ask for one more word, and only the file itself knows the answer.
const ASKS: &str = " -mtime -mmin -atime -amin -ctime -cmin -newer -anewer -cnewer -size -perm -user -group -uid -gid -regex \
    -iregex -links -inum -samefile -lname -ilname -fstype -used -xtype -context ";
const ALONE: &str = " -nouser -nogroup -readable -writable -executable ";
const SETS: &str =
    " -xdev -mount -noleaf -daystart -warn -nowarn -ignore_readdir_race -noignore_readdir_race ";

fn within(list: &str, t: &str) -> bool {
    !t.contains(' ') && list.contains(&format!(" {t} "))
}

impl Reader<'_> {
    fn next(&mut self) -> Option<&Arg> {
        let (first, rest) = self.all.split_first()?;
        self.all = rest;
        Some(first)
    }

    fn at(&self) -> &str {
        self.all.first().map_or("", |a| a.text.as_str())
    }

    /// `a , b`: both, and only the answer of the last one counts.
    fn list(&mut self) -> Option<Rule> {
        let mut all = self.or()?;
        while self.at() == "," {
            self.next();
            let first = Rule::Or(Box::new(all), Box::new(Rule::Is(true)));
            all = Rule::And(Box::new(first), Box::new(self.or()?));
        }
        Some(all)
    }

    fn or(&mut self) -> Option<Rule> {
        let mut all = self.and()?;
        while matches!(self.at(), "-o" | "-or") {
            self.next();
            all = Rule::Or(Box::new(all), Box::new(self.and()?));
        }
        Some(all)
    }

    fn and(&mut self) -> Option<Rule> {
        let mut all = self.one(0)?;
        while !matches!(self.at(), "" | "-o" | "-or" | ")" | ",") {
            if matches!(self.at(), "-a" | "-and") {
                self.next();
            }
            all = Rule::And(Box::new(all), Box::new(self.one(0)?));
        }
        Some(all)
    }

    fn known(&mut self) -> Option<String> {
        self.next().filter(|a| a.known()).map(|a| a.text.clone())
    }

    /// A pattern. Without quotes the shell can have made something else of it.
    fn pattern(&mut self, whole: bool, exact: bool) -> Option<Rule> {
        let a = self.next().filter(|a| a.known())?.clone();
        let name = Rule::Name(a.text.clone(), whole, exact);
        if a.glob && (self.fills)(&a.text) {
            self.maybe = true;
            return Some(Rule::And(Box::new(name), Box::new(Rule::Maybe)));
        }
        Some(name)
    }

    fn one(&mut self, deep: usize) -> Option<Rule> {
        if deep > 50 {
            return None;
        }
        let a = self.next()?.clone();
        if !a.known() {
            return None;
        }
        let t = a.text.as_str();
        Some(match t {
            "!" | "-not" => Rule::Not(Box::new(self.one(deep + 1)?)),
            "(" => {
                let all = match deep + self.all.len() {
                    0..5000 => self.list()?,
                    _ => return None,
                };
                if self.next()?.text != ")" {
                    return None;
                }
                all
            }
            "-name" | "-iname" => self.pattern(false, t == "-name")?,
            "-path" | "-ipath" | "-wholename" | "-iwholename" => {
                self.pattern(true, !t.starts_with("-i"))?
            }
            "-type" => {
                let kinds = self.known()?;
                let fine =
                    !kinds.is_empty() && kinds.split(',').all(|k| ["f", "d", "l"].contains(&k));
                Rule::Kind(fine.then_some(kinds)?)
            }
            "-maxdepth" => {
                self.max = self.known()?.parse().ok()?;
                Rule::Is(true)
            }
            "-mindepth" => {
                self.min = self.known()?.parse().ok()?;
                Rule::Is(true)
            }
            "-depth" | "-d" => {
                self.depth = true;
                Rule::Is(true)
            }
            "-true" => Rule::Is(true),
            "-false" => Rule::Is(false),
            "-empty" => Rule::Empty,
            "-prune" => {
                self.prunes = true;
                Rule::Prune
            }
            "-regextype" => {
                self.known()?;
                Rule::Is(true)
            }
            // It stops at the first one, and nobody knows which that is.
            "-quit" => {
                self.maybe = true;
                Rule::Is(true)
            }
            "-print" | "-print0" => self.does(Does::Print, true),
            "-delete" => self.does(Does::Delete, true),
            "-ls" => self.does(Does::Other, true),
            "-printf" | "-fprint" | "-fprint0" | "-fls" => {
                self.known()?;
                self.does(Does::Other, true)
            }
            "-fprintf" => {
                self.known()?;
                self.known()?;
                self.does(Does::Other, true)
            }
            "-exec" | "-execdir" | "-ok" | "-okdir" => self.runs()?,
            t if within(SETS, t) => Rule::Is(true),
            t if within(ALONE, t) => {
                self.maybe = true;
                Rule::Maybe
            }
            t if within(ASKS, t) || t.starts_with("-newer") => {
                self.next()?;
                self.maybe = true;
                Rule::Maybe
            }
            _ => return None,
        })
    }

    fn does(&mut self, what: Does, sure: bool) -> Rule {
        self.does.push(what);
        Rule::Does(self.does.len() - 1, sure)
    }

    fn runs(&mut self) -> Option<Rule> {
        let end = |(n, a): (usize, &Arg)| {
            a.text == ";" || a.text == "+" && n > 0 && self.all[n - 1].text == "{}"
        };
        let n = self.all.iter().enumerate().position(end)?;
        let (words, rest) = self.all.split_at(n);
        let each = rest[0].text == ";";
        self.all = &rest[1..];
        // With `+` it goes on at once, and these only fail when something is wrong.
        let fine = words.first().is_some_and(|w| {
            ["rm", "echo", "printf", "chmod", "touch", "ls"].contains(&w.text.as_str())
        });
        let sure = !each || fine;
        self.maybe |= !sure && !matches!(self.at(), "" | ")");
        Some(self.does(Does::Runs(words.to_vec(), each), sure))
    }
}

/// Whether a name fits a pattern of `find`: `*`, `?`, `[ab]`, `[!a-c]`, and a backslash before a sign that only means itself.
/// A star also goes past a `/`.
pub fn fits(pattern: &str, name: &str, exact: bool) -> bool {
    let low = |s: &str| -> Vec<char> {
        match exact {
            true => s.chars().collect(),
            false => s.to_lowercase().chars().collect(),
        }
    };
    let (p, n) = (low(pattern), low(name));
    let (mut i, mut j, mut star) = (0, 0, None);
    while j < n.len() {
        if p.get(i) == Some(&'*') {
            star = Some((i, j));
            i += 1;
        } else if let Some(wide) = one(&p[i..], n[j]) {
            (i, j) = (i + wide, j + 1);
        } else if let Some((s, at)) = star {
            (i, j) = (s + 1, at + 1);
            star = Some((s, at + 1));
        } else {
            return false;
        }
    }
    p[i..].iter().all(|c| *c == '*')
}

/// How much of the pattern this one letter uses up. None: it doesn't fit.
fn one(p: &[char], c: char) -> Option<usize> {
    match p.first()? {
        '?' => Some(1),
        '\\' if p.len() > 1 => (p[1] == c).then_some(2),
        '[' => {
            let not = matches!(p.get(1), Some('!' | '^'));
            let from = 1 + usize::from(not);
            // A `]` right at the beginning is one of the letters.
            let Some(end) = (from + 1..p.len()).find(|n| p[*n] == ']') else {
                return (c == '[').then_some(1);
            };
            let (set, mut n, mut is) = (&p[from..end], 0, false);
            while n < set.len() {
                if n + 2 < set.len() && set[n + 1] == '-' {
                    is |= set[n] <= c && c <= set[n + 2];
                    n += 3;
                } else {
                    is |= set[n] == c;
                    n += 1;
                }
            }
            (is != not).then_some(end + 1)
        }
        own => (*own == c).then_some(1),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patterns_of_find() {
        for (p, n, is) in [
            ("*.mov", "a.mov", true),
            ("[ab]*.mov", "b c.mov", true),
            ("[!ab]*.mov", "b c.mov", false),
            ("[a-c]?", "bx", true),
            ("[]x]", "]", true),
            ("a[b", "a[b", true),
            ("\\*.mov", "a.mov", false),
            ("./raw/*", "./raw/in/x", true),
            ("A*", "a", false),
        ] {
            assert_eq!(fits(p, n, true), is, "{p} {n}");
        }
        assert!(fits("A*", "abc", false));
    }
}
