//! What is special about PowerShell: its options, what its commands give to the next one, and the ways of .NET. Part of
//! `gone.rs`. Compared with the real Windows PowerShell 5.1 in `tests/power_desk.rs`.

use super::*;

/// The words behind a command, each with the option that it belongs to.
#[derive(Default)]
struct Bound {
    by: Vec<(&'static str, Vec<Arg>)>,
    /// Without an option. What stands behind a comma belongs together.
    loose: Vec<Vec<Arg>>,
    /// An option that isn't known here.
    odd: Option<String>,
}

impl Bound {
    fn has(&self, name: &str) -> bool {
        self.by.iter().any(|(n, _)| *n == name)
    }

    fn all(&self, name: &str) -> Vec<Arg> {
        let mine = self.by.iter().filter(|(n, _)| *n == name);
        mine.flat_map(|(_, v)| v.clone()).collect()
    }

    /// With one of these options, or else the first one without any.
    fn or_first(&mut self, names: &[&str]) -> Vec<Arg> {
        let all: Vec<Arg> = names.iter().flat_map(|n| self.all(n)).collect();
        match all.is_empty() && !self.loose.is_empty() {
            true => self.loose.remove(0),
            false => all,
        }
    }
}

/// Each option as its whole name and its short ones.
type Options = [&'static [&'static str]];

/// Every command has these. The first ones take a value.
const COMMON: &Options = &[
    &["erroraction", "ea"],
    &["warningaction", "wa"],
    &["informationaction", "infa"],
    &["errorvariable", "ev"],
    &["warningvariable", "wv"],
    &["informationvariable", "iv"],
    &["outvariable", "ov"],
    &["outbuffer", "ob"],
    &["pipelinevariable", "pv"],
    &["credential"],
];
const SWITCHES: &Options = &[
    &["verbose", "vb"],
    &["debug", "db"],
    &["confirm", "cf"],
    &["whatif", "wi"],
];
const PATH: &[&str] = &["path"];
const LITERAL: &[&str] = &["literalpath", "lp", "pspath"];

/// A part of a name is enough, and when it fits more than one, the first one counts. The bool: it's the whole name.
fn option(name: &str, of: &Options) -> Option<(&'static str, bool)> {
    let exact = of.iter().find(|o| o.contains(&name)).map(|o| (o[0], true));
    let begins = || of.iter().find(|o| o[0].starts_with(name));
    exact.or_else(|| begins().map(|o| (o[0], false)))
}

fn bind(args: &[Arg], values: &Options, switches: &Options) -> Bound {
    let mut b = Bound::default();
    let mut args = args.iter().peekable();
    while let Some(a) = args.next() {
        let letter = a.text.chars().nth(1).is_some_and(char::is_alphabetic);
        if a.quoted || !a.option() || !letter {
            match b.loose.last_mut().filter(|_| a.next) {
                Some(g) => g.push(a.clone()),
                None => b.loose.push(vec![a.clone()]),
            }
            continue;
        }
        // `-Path:old`
        let cut = a.text.find(':').filter(|n| a.hole.is_none_or(|h| h > *n));
        let name = a.text[1..cut.unwrap_or(a.text.len())].to_lowercase();
        let value = cut.map(|n| Arg {
            text: a.text[n + 1..].into(),
            hole: a.hole.map(|h| h - n - 1),
            ..a.clone()
        });
        let value = value.filter(|v| !v.text.is_empty());
        let (own, switch) = (option(&name, values), option(&name, switches));
        let (full, takes) = match (own, switch) {
            (Some((v, true)), _) => (Some(v), true),
            (_, Some((s, _))) => (Some(s), false),
            (Some((v, _)), None) => (Some(v), true),
            (None, None) => match (option(&name, COMMON), option(&name, SWITCHES)) {
                (_, Some((s, true))) | (None, Some((s, _))) => (Some(s), false),
                (Some((v, _)), _) => (Some(v), true),
                (None, None) => (None, false),
            },
        };
        let Some(full) = full else {
            b.odd = Some(a.text.clone());
            continue;
        };
        if takes {
            let mut all: Vec<Arg> = value.into_iter().collect();
            if all.is_empty() {
                all.extend(args.next().cloned());
            }
            while let Some(a) = args.next_if(|a| a.next) {
                all.push(a.clone());
            }
            b.by.push((full, all));
            continue;
        }
        match value.map(|v| v.text.to_lowercase()).as_deref() {
            Some("false") => {}
            None | Some("true") => b.by.push((full, vec![])),
            Some(_) => b.odd = Some(a.text.clone()),
        }
    }
    b
}

/// What a command in a block can do that matters after it, besides deleting.
pub fn acts(text: &str) -> bool {
    const GOES: &str = " mklink new-item ni move-item move mi mv rename-item ren rni set-location sl cd chdir push-location pushd \
        pop-location popd robocopy ";
    let low = text.to_lowercase();
    let mut words = low.split(|c: char| !(c.is_alphanumeric() || "-_".contains(c)));
    mentions(text)
        || ["::move(", ".moveto(", "currentdirectory"]
            .iter()
            .any(|t| low.contains(t))
        || words.any(|w| !w.is_empty() && GOES.contains(&format!(" {w} ")))
}

/// The variables that get something else in a block or between brackets in these words.
pub fn set_in(words: &[Vec<Part>], names: &mut Vec<String>) {
    for part in words.iter().flatten() {
        if let Part::Run(t) | Part::Told(t) | Part::Block(t) | Part::Hash(t) = part
            && t.contains('$')
            && let Ok((list, _)) = parts(t, Shell::PowerShell)
        {
            changed(&list, names);
        }
    }
}

/// Where `=`, `+=` or `++` stands behind the first word.
pub fn sets(words: &[Vec<Part>]) -> Option<usize> {
    let sign = |w: &Vec<Part>| match &w[..] {
        [Part::Text(t, false)] => {
            t == "++" || t == "--" || t.ends_with('=') && t.len() < 3 && t != "=="
        }
        _ => false,
    };
    words.iter().skip(1).position(sign).map(|n| n + 1)
}

/// A file with more than three letters behind its dot also has a short name, and the old ways to look find that one too:
/// `*.mov` is also about `c.movie`.
pub fn short_too(name: &str) -> Vec<String> {
    let mut all = vec![name.to_string()];
    if let Some((_, end)) = name.rsplit_once('.')
        && name.contains(['*', '?'])
        && end.len() == 3
        && !end.contains(['*', '?'])
    {
        all.push(format!("{name}?*"));
    }
    all
}

/// `1..3`
pub fn range(text: &str) -> Option<Vec<Val>> {
    let (a, b) = text.split_once("..")?;
    let (a, b) = (a.parse::<i64>().ok()?, b.parse::<i64>().ok()?);
    let all = a.min(b)..=a.max(b);
    (a.abs_diff(b) < MANY as u64).then(|| all.map(|n| Val::Is(n.to_string())).collect())
}

/// The folder that all that fits this pattern is in, or the thing itself.
fn begin(pattern: &str) -> String {
    let folder = match pattern.find(['*', '?']) {
        Some(n) => pattern[..n].rfind('/').map_or("", |n| &pattern[..n]),
        None => pattern,
    };
    here(folder.into())
}

fn unsure(text: &str) -> Arg {
    Arg {
        text: text.into(),
        hole: Some(0),
        ..Arg::default()
    }
}

/// A name that counts as it is. Where a name can also be a pattern, it's written as PowerShell does that.
fn escaped(text: &str) -> String {
    text.replace('[', "`[").replace(']', "`]")
}

/// `odd\[x].mov` without `-LiteralPath` is about `odd\x.mov`.
fn wild(a: &Arg) -> Vec<Arg> {
    const OPEN: &str = "\u{4}";
    const CLOSE: &str = "\u{5}";
    if !a.known() || !a.text.contains('[') {
        return vec![a.clone()];
    }
    let text = a.text.replace("`[", OPEN).replace("`]", CLOSE);
    let back = |text: String| Arg {
        text: text.replace(OPEN, "[").replace(CLOSE, "]"),
        ..a.clone()
    };
    if !text.contains('[') {
        return vec![back(text)];
    }
    match brackets(&text) {
        Some(all) => {
            let all = all.into_iter().filter(|t| !t.contains('['));
            all.map(back).collect()
        }
        None => vec![Arg {
            hole: text.find('['),
            ..a.clone()
        }],
    }
}

/// With `-LiteralPath`, or for .NET. A star is only a star then, but not in what `Get-ChildItem` gave.
fn exact(a: &Arg) -> Arg {
    Arg {
        star: a.known() && !a.glob && a.text.contains(['*', '?']),
        text: a.text.replace("`[", "[").replace("`]", "]"),
        ..a.clone()
    }
}

/// The places that come through a `|`. None: there is no `|` before it.
fn piped(at: &State) -> Option<Vec<Arg>> {
    at.piped.as_ref()?;
    Some(match at.found() {
        Some(all) => all.into_iter().map(Arg::from).collect(),
        None => vec![unsure("what comes through the |")],
    })
}

/// `Join-Path`. None: not all of it is known.
fn joined(all: &[Arg]) -> Option<Arg> {
    let odd = |a: &Arg| a.hole.is_some() || a.found.is_some() || a.glob;
    if all.is_empty() || all.iter().any(odd) || all[1..].iter().any(|a| whole(&a.text)) {
        return None;
    }
    let new = all.iter().any(|a| a.new);
    let one = |a: &Arg| a.text.trim_end_matches(['/', '\\']).to_string();
    let text = all.iter().map(one).collect::<Vec<_>>().join("/");
    let fine = !new || !text.contains("..");
    fine.then(|| Arg {
        new,
        ..Arg::is(&text)
    })
}

impl Walk<'_> {
    /// One command, or a value that stands on its own. True: it stops there.
    pub fn power_one(&mut self, w: &Words, at: &mut State) -> bool {
        let before = self.ok;
        let Some(first) = w.all.first() else {
            return false;
        };
        let mut names = vec![];
        set_in(&w.all, &mut names);
        names.iter().for_each(|n| forget(n, at));
        let begins = match first.first() {
            Some(Part::Text(t, false)) => t.to_lowercase(),
            _ => String::new(),
        };
        if ["start-job", "start-threadjob"].contains(&begins.as_str()) {
            // That one begins in another folder.
            let mut own = at.clone();
            own.cwd = None;
            self.inside(&w.all, &own);
        } else {
            self.within(&w.all, at);
        }
        (self.ok, self.asks) = (None, false);
        self.members(&w.all);
        match &w.all.concat()[..] {
            // `-not (Test-Path a)`
            [Part::Text(t, false), Part::Run(inner)]
                if t == "!" || t.eq_ignore_ascii_case("-not") =>
            {
                self.text(inner, &mut at.clone());
                self.ok = self.ok.map(|ok| !ok);
                return false;
            }
            // `(Test-Path a) -and (Test-Path b)`
            [Part::Text(_, false), Part::Run(inner)] if begins == "-and" || begins == "-or" => {
                self.text(inner, &mut at.clone());
                // With this answer of one of them the other doesn't matter.
                let one = begins == "-or";
                self.ok = match (before, self.ok) {
                    (a, b) if a == Some(one) || b == Some(one) => Some(one),
                    (Some(_), Some(_)) => Some(!one),
                    _ => None,
                };
                return false;
            }
            [Part::Var(name, false)] if name == "true" || name == "false" => {
                self.ok = Some(name == "true");
                return false;
            }
            _ => {}
        }
        let called = begins == "&";
        let words = &w.all[usize::from(called)..];
        if begins.starts_with('[') {
            self.net(&begins, first, at);
            return false;
        }
        // `7z` is a program, and `1..3` isn't.
        let number = begins.chars().all(|c| c.is_ascii_digit() || c == '.');
        let program = |c: char| c.is_alphanumeric() || ".\\/_%?*".contains(c);
        if !called && (number || !begins.starts_with(program)) {
            if let Some(n) = sets(words) {
                if let [Part::Var(name, _)] = &first[..] {
                    forget(name, at);
                }
                // `$x += Remove-Item a`
                let rest = words[n + 1..].to_vec();
                if matches!(
                    rest.first().map(|w| &w[..]),
                    Some([Part::Text(_, false), ..])
                ) {
                    self.power_one(&Words::of(rest), at);
                }
            }
            (self.ok, self.asks) = (None, true);
            return false;
        }
        let mut all: Vec<Arg> = vec![];
        for w in words {
            all.extend(self.arg(w, at));
        }
        self.run(&all, words, at)
    }

    /// `.Delete()` and `.MoveTo()` of something in these words.
    pub fn members(&mut self, words: &[Vec<Part>]) {
        let has = |p: Part| words.iter().flatten().any(|w| *w == p);
        if has(Part::Kill) {
            let text = "a file that is deleted with .Delete()";
            self.out.unknown(text, None);
        }
        if has(Part::Moved) {
            let text = "a file that was moved with .MoveTo()";
            let one = Was::Unknown(text.into(), None);
            self.moved.push((String::new(), one));
        }
    }

    /// Walks through the commands in these words. In PowerShell those can go to another folder.
    pub fn within(&mut self, words: &[Vec<Part>], at: &mut State) {
        if self.inside(words, at) && at.power() {
            at.cwd = None;
        }
    }

    /// Whether a part of a word has to be walked through too.
    pub fn matters(text: &str, at: &State) -> bool {
        match at.power() {
            true => acts(text),
            false => mentions(text),
        }
    }

    /// `[IO.File]::Delete('a')`. Its names count from where PowerShell began, so after `Set-Location` nobody can know which
    /// one was meant.
    fn net(&mut self, begins: &str, word: &[Part], at: &mut State) {
        let name = begins.rsplit("::").next().unwrap_or_default();
        if begins.contains("currentdirectory") {
            at.began = None;
            return;
        }
        let Some(Part::Run(inner)) = word.get(1) else {
            return;
        };
        let mut own = at.clone();
        own.cwd = at.began.clone().filter(|b| at.cwd.as_ref() == Some(b));
        if name == "create" && begins.contains("scriptblock") {
            for a in self.net_args(inner, &own).concat() {
                match a.known() {
                    true => drop(self.again(&a.text, &mut at.clone())),
                    false => self.out.unknown(&a.text, None),
                }
            }
        } else if name == "setenvironmentvariable" {
            for n in ["env:temp", "env:tmp"] {
                at.vars.insert(n.into(), None);
            }
        } else if name.starts_with("delete") {
            let args = self.net_args(inner, &own);
            let all = |a: &Vec<Arg>| !a.iter().all(|a| a.text.eq_ignore_ascii_case("false"));
            let folder = begins.contains("directory");
            let deep = name == "deletedirectory" || folder && args.get(1).is_some_and(all);
            let names = args.into_iter().next();
            for a in names.unwrap_or_else(|| vec![unsure(inner)]) {
                self.add(&exact(&a), deep, &own);
            }
        } else if ["move", "movefile", "movedirectory"].contains(&name) {
            let mut args = self.net_args(inner, &own).into_iter();
            let (from, to) = (args.next(), args.next());
            let (from, to) = (from.unwrap_or_default(), to.unwrap_or_default());
            self.went(from, to.first(), &own);
        } else if name == "exists" {
            let args = self.net_args(inner, &own);
            let one = args.first().filter(|a| a.len() == 1);
            let is = one.and_then(|a| self.there(&exact(&a[0]), &own));
            let folder = begins.contains("directory");
            self.ok = is.map(|is| is == Some(folder));
        }
    }

    /// What stands between the brackets of .NET, each with every name that it can be.
    fn net_args(&mut self, inner: &str, at: &State) -> Vec<Vec<Arg>> {
        let read = parts(&format!("x {inner}"), Shell::PowerShell);
        let words = match read.as_ref().map(|(list, _)| &list[..]) {
            Ok([(Node::One(w), _)]) => w.all[1..].to_vec(),
            _ => return vec![],
        };
        let mut groups: Vec<Vec<Vec<Part>>> = vec![];
        for mut w in words {
            let next = w.last() == Some(&Part::Next);
            w.retain(|p| *p != Part::Next);
            match groups.last_mut().filter(|_| !next) {
                Some(g) => g.push(w),
                None => groups.push(vec![w]),
            }
        }
        let mut all = vec![];
        for g in groups {
            all.push(match &g[..] {
                [one] => self.arg(one, at),
                _ => match self.values(&g, at) {
                    Some(all) => all.into_iter().map(Arg::from).collect(),
                    None => vec![unsure(inner)],
                },
            });
        }
        all
    }

    /// What .NET gives back, and a value with its type before it. None: it's a normal word.
    pub fn net_value(&mut self, word: &[Part], at: &State) -> Option<Vec<Arg>> {
        const SAME: [&str; 6] = [
            "[string]",
            "[string[]]",
            "[io.fileinfo]",
            "[system.io.fileinfo]",
            "[io.directoryinfo]",
            "[system.io.directoryinfo]",
        ];
        let [Part::Text(t, false), rest @ ..] = word else {
            return None;
        };
        let low = t.to_lowercase();
        if rest.is_empty() || rest == [Part::Next] || !low.starts_with('[') {
            return None;
        }
        if SAME.contains(&low.as_str()) {
            return Some(self.arg(rest, at));
        }
        let (_, name) = low.rsplit_once("]::")?;
        if ["gettempfilename", "getrandomfilename", "newguid"].contains(&name) {
            return Some(vec![Arg {
                new: true,
                ..Arg::default()
            }]);
        }
        let odd = Some(vec![unsure(t)]);
        let ([Part::Run(inner)] | [Part::Run(inner), Part::Next]) = rest else {
            return odd;
        };
        let mut all = vec![];
        for a in self.net_args(inner, at) {
            let Ok([a]) = <[Arg; 1]>::try_from(a) else {
                return odd;
            };
            all.push(a);
        }
        let got = match (name, &all[..]) {
            ("gettemppath", _) => self
                .env_now("TMP", at)
                .map(|t| Arg::is(&format!("{}/", t.trim_end_matches(['/', '\\'])))),
            ("combine", all) => joined(all),
            ("getfullpath", [a]) if a.known() && !a.glob => {
                let mut own = at.clone();
                own.cwd = at.began.clone().filter(|b| at.cwd.as_ref() == Some(b));
                let path = self.path(&a.text, &own);
                path.map(|p| Arg::from(top(&p)))
            }
            _ => None,
        };
        got.map(|a| vec![a]).or(odd)
    }

    /// What is in `to` later can be what was `from`. Without a `to` that we know it can be everywhere.
    pub fn went(&mut self, from: Vec<Arg>, to: Option<&Arg>, at: &State) {
        let to = to.filter(|t| t.known() && !t.glob && !t.text.is_empty());
        let to = to.and_then(|t| self.path(&t.text, at));
        let to = to.map(|p| low(&straight(&p))).unwrap_or_default();
        for a in from {
            let path = Some(&a).filter(|a| a.known());
            let path = path.and_then(|a| self.path(&a.text, at));
            let one = match (a.found, path) {
                (Some(f), _) => Was::Found(f),
                (None, Some(p)) => Was::Path(low(&p)),
                _ if a.new && a.hole.is_none() => continue,
                _ => Was::Unknown(format!("{}, moved before", a.text), a.under),
            };
            self.used.push(match &one {
                Was::Path(p) => p.clone(),
                Was::Found(f) => low(&f.root),
                // It can be any of them.
                Was::Unknown(_, under) => under.as_deref().map(low).unwrap_or_default(),
            });
            self.moved.push((to.clone(), one));
        }
    }

    /// `Move-Item a b`, `Rename-Item a b`
    pub fn power_moves(&mut self, args: &[Arg], renames: bool, at: &State) {
        let goal: &[&str] = match renames {
            true => &["newname"],
            false => &["destination"],
        };
        let only: [&[&str]; 3] = [&["filter"], &["include"], &["exclude"]];
        let values = [PATH, LITERAL, goal, only[0], only[1], only[2]];
        let mut b = bind(args, &values, &[&["force"], &["passthru"]]);
        if b.has("whatif") {
            return;
        }
        let mut from: Vec<Arg> = b.all("literalpath").iter().map(exact).collect();
        from.extend(b.all("path").iter().flat_map(wild));
        if from.is_empty() {
            from = piped(at).unwrap_or_else(|| b.or_first(PATH));
            from = from.iter().flat_map(wild).collect();
        }
        let to = b.or_first(goal);
        if !renames {
            return self.went(from, to.first(), at);
        }
        for a in from {
            let name = to.first().filter(|t| t.known() && a.known() && !a.glob);
            let next = name.map(|t| {
                let path = a.text.replace('\\', "/");
                let folder = path.trim_end_matches('/').rsplit_once('/');
                let text = folder.map(|(f, _)| format!("{f}/{}", t.text));
                Arg::is(text.as_ref().unwrap_or(&t.text))
            });
            self.went(vec![a], next.as_ref(), at);
        }
    }

    /// A variable of the computer, unless the command gave it something else.
    pub fn env_now(&self, name: &str, at: &State) -> Option<String> {
        let own = [format!("env:{}", name.to_lowercase()), name.to_uppercase()];
        match own.iter().find_map(|n| at.vars.get(n)) {
            Some(v) => match v.as_deref() {
                Some([Val::Is(t)]) => Some(t.clone()),
                _ => None,
            },
            None => self.env(name),
        }
    }

    /// `New-Item -ItemType Junction j -Target raw`
    pub fn power_makes(&mut self, args: &[Arg], at: &State) {
        let values: [&[&str]; 4] = [PATH, &["name"], &["itemtype", "type"], &["value", "target"]];
        let mut b = bind(args, &values, &[&["force"]]);
        let kind = b.all("itemtype");
        let link = |a: &Arg| {
            let t = a.text.to_lowercase();
            !a.known() || t == "junction" || t == "symboliclink"
        };
        if kind.iter().any(link) {
            let to = [b.or_first(PATH), b.all("name")].concat();
            self.links(joined(&to).as_ref(), at);
        }
    }

    /// The command makes a link here, and what is behind it isn't followed.
    pub fn links(&mut self, to: Option<&Arg>, at: &State) {
        let to = to.filter(|t| t.known() && !t.glob);
        let to = to.and_then(|t| self.path(&t.text, at));
        let text = "what is behind a link that this command makes";
        let to = to.map(|t| low(&straight(&t))).unwrap_or_default();
        self.moved.push((to, Was::Unknown(text.into(), None)));
    }

    /// Where this is, as far as that's known.
    fn root(&self, a: &Arg, at: &State) -> Option<String> {
        match (&a.found, a.hole) {
            (Some(f), _) => Some(here(f.root.clone())),
            (None, Some(_)) => a.under.clone(),
            (None, None) => self.path(&a.text, at).map(|p| begin(&p)),
        }
    }

    pub fn power_deletes(&mut self, args: &[Arg], at: &State) {
        let only: [&[&str]; 3] = [&["include"], &["exclude"], &["filter"]];
        let values = [PATH, LITERAL, only[0], only[1], only[2], &["stream"]];
        // Windows PowerShell says no to `-rf`, but an `rm` of the user's own may know it.
        let switches: [&[&str]; 2] = [&["force", "f"], &["recurse", "r", "rf", "fr"]];
        let mut b = bind(args, &values, &switches);
        if b.has("whatif") {
            // It only says what it would do.
            return;
        }
        let deep = b.has("recurse");
        let mut found: Vec<Arg> = b.all("literalpath").iter().map(exact).collect();
        let loose = b.loose.concat();
        // `'a' + $b` without brackets around it.
        let sum = loose.iter().any(|a| !a.quoted && a.text == "+");
        found.extend(b.all("path").iter().chain(&loose).flat_map(wild));
        if found.is_empty() {
            match at.found() {
                Some(all) => found.extend(all.into_iter().flat_map(|v| wild(&Arg::from(v)))),
                None => {
                    let text = "what comes through the | into Remove-Item";
                    let near = at.piped.as_ref().and_then(|p| p.near.clone());
                    return self.out.unknown(text, near);
                }
            }
        }
        if b.odd.is_none() && b.has("stream") {
            b.odd = Some("-Stream".into());
        }
        if let Some(odd) = b.odd.take().or(sum.then(String::new)) {
            let text = format!("{} {odd}", together(&found));
            return self.out.unknown(&text, None);
        }
        let only: [Vec<Arg>; 3] = ["include", "exclude", "filter"].map(|n| b.all(n));
        if only.iter().all(Vec::is_empty) {
            return found.iter().for_each(|f| self.add(f, deep, at));
        }
        for f in found {
            match self.only_some(&f, &only, deep, at) {
                Some(all) => all.iter().for_each(|f| self.add(f, deep, at)),
                None => {
                    let text = format!("{} with {}", f.text, together(&only.concat()));
                    let root = self.root(&f, at);
                    self.out.unknown(&text, root);
                }
            }
        }
    }

    /// `raw\* -Include *.mov, *.mp4`. None: it isn't clear which ones that are.
    fn only_some(&self, f: &Arg, only: &[Vec<Arg>; 3], deep: bool, at: &State) -> Option<Vec<Arg>> {
        let [include, exclude, filter] = only;
        let plain = |a: &Arg| a.known() && !a.text.contains(['[', '/', '\\', '`']);
        let fine = exclude.is_empty() && include.iter().chain(filter).all(plain);
        if !fine || !f.known() || f.star {
            return None;
        }
        let folder = f.text.strip_suffix('*');
        let folder = folder.filter(|f| f.is_empty() || f.ends_with(['/', '\\']));
        if deep {
            // This goes through links too.
            let root = folder.unwrap_or(&f.text);
            let root = self.path(root, at).filter(|r| !r.contains(['*', '?']))?;
            let find = Find {
                root: root.trim_end_matches('/').into(),
                names: include.iter().map(|a| a.text.clone()).collect(),
                min: usize::from(folder.is_some()),
                max: usize::MAX,
                through: true,
                follows: true,
                ..Find::default()
            };
            return filter.is_empty().then(|| vec![Arg::from(Val::Found(find))]);
        }
        if !include.is_empty() && !filter.is_empty() {
            return None;
        }
        let names = filter.iter().flat_map(|a| short_too(&a.text));
        let names = names.chain(include.iter().map(|a| a.text.clone()));
        let one = |n: String| {
            folder.map(|folder| Arg {
                text: format!("{folder}{n}"),
                ..f.clone()
            })
        };
        names.map(one).collect()
    }

    /// What goes on to the next command, or into a variable. None: only known once it ran.
    pub fn power_gives(
        &mut self,
        words: &[Vec<Part>],
        first: &Arg,
        args: &[Arg],
        at: &State,
    ) -> Option<Vec<Val>> {
        match first.text.to_lowercase().as_str() {
            "join-path" => {
                let mut b = bind(args, &[PATH, &["childpath"]], &[]);
                let path = piped(at).unwrap_or_else(|| b.or_first(PATH));
                let all = [path, b.or_first(&["childpath"])].concat();
                let fine = all.len() == 2 && b.odd.is_none() && b.loose.is_empty();
                // `Join-Path raw $_.Name`
                if let ([a, c], true) = (&all[..], fine)
                    && a.known()
                    && !a.glob
                    && c.hole.is_some()
                    && !c.text.contains("..")
                {
                    return self.path(&a.text, at).map(|p| vec![Val::Under(here(p))]);
                }
                let one = joined(&all).filter(|_| fine)?;
                Some(vec![if one.new { Val::New } else { Val::Is(one.text) }])
            }
            "split-path" => {
                let mut b = bind(args, &[PATH, LITERAL], &[&["parent"], &["leaf"]]);
                let all = piped(at).unwrap_or_else(|| b.or_first(&["path", "literalpath"]));
                let [a] = &all[..] else { return None };
                if !a.known() || a.glob || b.odd.is_some() || !b.loose.is_empty() {
                    return None;
                }
                let path = a.text.replace('\\', "/");
                let (folder, name) = path.trim_end_matches('/').rsplit_once('/')?;
                let text = if b.has("leaf") { name } else { folder };
                let top = text.is_empty() || text.ends_with([':', TOP]);
                (!top).then(|| vec![Val::Is(text.into())])
            }
            "get-location" | "gl" | "pwd" if args.is_empty() => {
                Some(vec![top(at.cwd.as_deref()?)])
            }
            "new-temporaryfile" | "new-guid" | "get-random" => Some(vec![Val::New]),
            // Another one each time.
            "get-date" if args.iter().any(|a| a.known() && a.text.contains("ss")) => {
                Some(vec![Val::New])
            }
            "get-item" | "gi" | "resolve-path" | "rvpa" | "convert-path" => {
                let mut b = bind(args, &[PATH, LITERAL], &[&["force"]]);
                let mut all: Vec<Arg> = b.all("literalpath").iter().map(exact).collect();
                if all.is_empty() {
                    all = piped(at).unwrap_or_else(|| b.or_first(PATH));
                    all = all.iter().flat_map(wild).collect();
                }
                if all.is_empty() {
                    return None;
                }
                if b.odd.is_some() || !b.loose.is_empty() {
                    return None;
                }
                let mut got = vec![];
                for a in all.into_iter().filter(|a| !a.star) {
                    got.push(match a.found {
                        Some(f) => Val::Found(f),
                        None if a.known() => top(&self.path(&a.text, at)?),
                        None => return None,
                    });
                }
                Some(got)
            }
            "get-childitem" | "gci" | "ls" | "dir" => self.children(args, at),
            "write-output" | "echo" | "write" if !args.iter().any(Arg::option) => vals(args),
            // The same files in another order.
            "sort-object" | "sort" | "tee-object" | "tee" => at.found(),
            "select-object" | "select" | "where-object" | "where" | "?" => {
                let found = at.found()?;
                let expands = |a: &Arg| {
                    let o = a.text.to_lowercase();
                    !a.quoted && o.len() > 3 && "-expandproperty".starts_with(&o)
                };
                let full = |a: &Arg| a.text.eq_ignore_ascii_case("fullname");
                match args {
                    [a, b] if expands(a) && full(b) => return Some(found),
                    // Something else of them, such as only the name.
                    _ if args.iter().any(expands) && !args.iter().any(full) => return None,
                    _ => {}
                }
                let mut roots = vec![];
                for v in found {
                    let root = Val::Under(self.root(&Arg::from(v), at)?);
                    if !roots.contains(&root) {
                        roots.push(root);
                    }
                }
                Some(roots)
            }
            "foreach-object" | "%" => {
                let found = at.found().filter(|f| f.len() <= MANY)?;
                if let [a] = args
                    && a.text.eq_ignore_ascii_case("fullname")
                {
                    return Some(found);
                }
                let [_, block] = words else { return None };
                let [Part::Block(text)] = &block[..] else {
                    return None;
                };
                let mut all = vec![];
                for v in found {
                    let mut own = at.clone();
                    own.vars.insert("_".into(), Some(vec![v]));
                    all.extend(self.becomes(text, &own)?);
                }
                Some(all)
            }
            _ => None,
        }
    }

    /// `Get-ChildItem old -Recurse -Filter *.log`
    fn children(&self, args: &[Arg], at: &State) -> Option<Vec<Val>> {
        let values: [&[&str]; 7] = [
            PATH,
            LITERAL,
            &["filter"],
            &["include"],
            &["exclude"],
            &["depth"],
            &["attributes"],
        ];
        let switches: [&[&str]; 9] = [
            &["recurse", "s", "r"],
            &["force"],
            &["file", "af"],
            &["directory", "ad", "d"],
            &["name"],
            &["hidden", "ah", "h"],
            &["readonly", "ar"],
            &["system", "as"],
            &["followsymlink"],
        ];
        let mut b = bind(args, &values, &switches);
        if b.has("name") {
            return None;
        }
        let mut paths: Vec<Arg> = b.all("literalpath").iter().map(exact).collect();
        if let Some(all) = piped(at) {
            paths = all.iter().flat_map(wild).collect();
        } else if paths.is_empty() {
            paths = b.or_first(PATH).iter().flat_map(wild).collect();
        }
        if paths.is_empty() {
            paths = vec![Arg::is("")];
        }
        let (filter, include, depth) = (b.or_first(&["filter"]), b.all("include"), b.all("depth"));
        let mut one = Find {
            min: 1,
            max: if b.has("recurse") { usize::MAX } else { 1 },
            through: true,
            follows: b.has("recurse") && !include.is_empty(),
            kind: match (b.has("file"), b.has("directory")) {
                (true, false) => Some('f'),
                (false, true) => Some('d'),
                _ => None,
            },
            ..Find::default()
        };
        if let [d] = &depth[..] {
            one.max = d.text.parse::<usize>().ok()?.saturating_add(1);
        }
        // Only some of them, or both at once, and which ones isn't read here.
        let plain = |a: &Arg| a.known() && !a.text.contains(['[', '`', '/', '\\']);
        let odd = [
            "exclude",
            "attributes",
            "hidden",
            "readonly",
            "system",
            "followsymlink",
        ];
        let some = b.odd.is_some()
            || !b.loose.is_empty()
            || filter.len() > 1
            || !filter.is_empty() && !include.is_empty()
            || !filter.iter().chain(&include).all(plain)
            || odd.iter().any(|o| b.has(o));
        one.names = match filter.first() {
            Some(f) => short_too(&f.text),
            None => include.iter().map(|a| a.text.clone()).collect(),
        };
        let mut all = vec![];
        for p in paths.iter().filter(|p| !p.star) {
            match some || !p.known() {
                true => all.push(Val::Under(self.root(p, at)?)),
                false => self.child(p, &one, !include.is_empty(), at, &mut all)?,
            }
        }
        Some(all)
    }

    /// What is in one place, or fits one pattern.
    fn child(
        &self,
        p: &Arg,
        one: &Find,
        include: bool,
        at: &State,
        all: &mut Vec<Val>,
    ) -> Option<()> {
        let path = self.path(&p.text, at)?;
        let simple = one.max == 1 && one.kind.is_none();
        let is = self.there(&exact(p), at);
        // Without a folder of that name it's a name to look for, in all folders there.
        let name = one.max > 1 && one.names.is_empty() && matches!(is, Some(None | Some(false)));
        if name || path.contains(['*', '?']) {
            if simple && one.names.is_empty() {
                all.push(top(&path));
                return Some(());
            }
            // Deeper, the last part is the name to look for.
            let (root, last) = path.rsplit_once('/').unwrap_or(("", &path));
            all.push(
                match root.contains(['*', '?']) || !one.names.is_empty() && last != "*" {
                    true => Val::Under(begin(&path)),
                    false => Val::Found(Find {
                        root: root.into(),
                        names: match one.names.is_empty() {
                            true => vec![last.to_string()],
                            false => one.names.clone(),
                        },
                        // It goes through links then.
                        follows: one.max > 1,
                        ..one.clone()
                    }),
                },
            );
        } else if is.flatten() == Some(false) {
            all.push(top(&path));
        } else if include && one.max == 1 {
            // Without a star or `-Recurse` this gives nothing in Windows PowerShell.
            all.push(Val::Under(here(path)));
        } else if simple {
            let star = vec!["*".to_string()];
            let names = if one.names.is_empty() {
                &star
            } else {
                &one.names
            };
            for name in names {
                all.push(match path.trim_end_matches('/') {
                    "" | "." => top(name),
                    p => top(&format!("{p}/{name}")),
                });
            }
        } else {
            all.push(Val::Found(Find {
                root: path.trim_end_matches('/').into(),
                ..one.clone()
            }));
        }
        Some(())
    }

    /// `Test-Path a`. None: only known once it ran.
    pub fn power_truth(&self, args: &[Arg], at: &State) -> Option<bool> {
        let mut b = bind(args, &[PATH, LITERAL, &["pathtype"]], &[]);
        let literal = b.has("literalpath");
        let all = b.or_first(&["path", "literalpath"]);
        let [a] = &all[..] else { return None };
        if b.odd.is_some() || !b.loose.is_empty() || !literal && a.text.contains('[') {
            return None;
        }
        let is = self.there(&exact(a), at)?;
        match b.all("pathtype").first().map(|t| t.text.to_lowercase()) {
            None => Some(is.is_some()),
            Some(t) if t == "any" => Some(is.is_some()),
            Some(t) if t == "container" => Some(is == Some(true)),
            Some(t) if t == "leaf" => Some(is == Some(false)),
            _ => None,
        }
    }

    /// The folder in `Set-Location -LiteralPath raw -ErrorAction Stop`. Without one it's what comes through the `|`.
    pub fn power_place(&self, args: &[Arg]) -> Vec<Arg> {
        let mut b = bind(args, &[PATH, LITERAL], &[&["passthru"]]);
        let literal = b.has("literalpath");
        let all = b.or_first(&["path", "literalpath"]);
        let wild = !literal && all.iter().any(|a| a.text.contains('['));
        match b.odd.is_none() && b.loose.is_empty() && all.len() == 1 && !wild {
            true => all.iter().map(exact).collect(),
            false => vec![unsure("a folder")],
        }
    }

    /// Commands that give a variable something else.
    pub fn power_forgets(&mut self, name: &str, args: &[Arg], at: &mut State) {
        const BY_NAME: &str = " set-variable sv new-variable nv clear-variable clv remove-variable rv tee-object tee ";
        let by_name = BY_NAME.contains(&format!(" {name} "));
        for (n, a) in args.iter().enumerate() {
            let low = a.text.to_lowercase();
            let (o, value) = match low.split_once(':') {
                Some((o, v)) => (o, Some(v.to_string())),
                None => (low.as_str(), None),
            };
            let full = ["-outvariable", "-errorvariable", "-pipelinevariable"];
            let gives = ["-ov", "-ev", "-pv"].contains(&o)
                || o.len() > 4 && full.iter().any(|f| f.starts_with(o));
            if a.option() && gives {
                let next = || args.get(n + 1).map(|a| a.text.to_lowercase());
                if let Some(name) = value.or_else(next) {
                    forget(name.trim_start_matches('+'), at);
                }
            } else if by_name && !a.option() && low.len() < 100 {
                forget(&low, at);
            }
            // `Set-Item Env:TEMP raw`
            if let Some(name) = low.strip_prefix("variable:") {
                forget(name.trim_start_matches(['/', '\\']), at);
            } else if let Some(name) = low.strip_prefix("env:") {
                let name = name.trim_start_matches(['/', '\\']);
                at.vars.insert(format!("env:{name}"), None);
            }
        }
    }

    /// `'raw\' + $name`. None: it isn't only that, or it can't be known.
    pub fn sum(&mut self, words: &[Vec<Part>], at: &State) -> Option<Vec<Val>> {
        let plus = |w: &Vec<Part>| *w == [Part::Text("+".into(), false)];
        if words.len().is_multiple_of(2) || !words.iter().skip(1).step_by(2).all(plus) {
            return None;
        }
        // `@('a') + 'b'` are two names, and a variable can have more than one too.
        let is_text = match &words[0][..] {
            [Part::Text(t, quoted), ..] => *quoted || t.starts_with('['),
            _ => false,
        };
        let goes_on = |w: &Vec<Part>| {
            let mut texts = w.iter().filter_map(|p| match p {
                Part::Text(t, _) => Some(t.as_str()),
                _ => None,
            });
            let first = texts.find(|t| !t.is_empty()).unwrap_or_default();
            matches!(w.first(), Some(Part::Text(..))) && first.starts_with(['/', '\\'])
        };
        if !is_text && !words.get(2).is_some_and(goes_on) {
            return None;
        }
        let (mut text, mut new, mut number) = (String::new(), false, true);
        for w in words.iter().step_by(2) {
            let Ok([a]) = <[Arg; 1]>::try_from(self.arg(w, at)) else {
                return None;
            };
            if a.hole.is_some() || a.found.is_some() || a.glob {
                return None;
            }
            number &= a.text.parse::<f64>().is_ok();
            text += match text.is_empty() {
                true => &a.text,
                false => a.text.trim_start_matches(TOP),
            };
            new |= a.new;
        }
        if number || new && text.contains("..") {
            return None;
        }
        Some(vec![if new { Val::New } else { Val::Is(text) }])
    }
}

/// A name from the folder of the task, as `Get-Item` gives it.
fn top(path: &str) -> Val {
    match path.contains(['*', '?']) {
        _ if path.is_empty() || path == "." => Val::Is(TOP.into()),
        true => Val::Glob(format!("{TOP}/{path}")),
        false => Val::Is(format!("{TOP}/{}", escaped(path))),
    }
}
