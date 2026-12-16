//! What a command writes as text, such as with `printf`, how `xargs` cuts that into names, and the programs that only start
//! another one. Part of `gone.rs`.

use super::{Arg, program};

/// `\n` and the like. None: one that isn't known here.
fn signs(text: &str) -> Option<String> {
    let (mut all, mut c) = (String::new(), text.chars());
    while let Some(one) = c.next() {
        if one != '\\' {
            all.push(one);
            continue;
        }
        all.push(match c.next()? {
            'n' => '\n',
            't' => '\t',
            'r' => '\r',
            '0' => '\0',
            '\\' => '\\',
            '"' => '"',
            '\'' => '\'',
            _ => return None,
        });
    }
    Some(all)
}

/// `printf '%s\n' a b`. It begins again as long as there are words.
pub fn printf(args: &[&str]) -> Option<String> {
    let args = args.strip_prefix(&["--"]).unwrap_or(args);
    let (format, mut words) = args.split_first()?;
    if format.starts_with("-v") {
        return None;
    }
    let mut all = String::new();
    loop {
        let (before, mut c) = (words.len(), format.chars().peekable());
        while let Some(one) = c.next() {
            match one {
                '\\' => {
                    let next = c.next()?;
                    all += &signs(&format!("\\{next}"))?;
                }
                '%' => match c.next()? {
                    '%' => all.push('%'),
                    kind @ ('s' | 'd' | 'b' | 'i') => {
                        let (word, rest) = words.split_first().unwrap_or((&"", &[]));
                        words = rest;
                        match kind {
                            'b' => all += &signs(word)?,
                            _ => all += word,
                        }
                    }
                    _ => return None,
                },
                c => all.push(c),
            }
        }
        if words.is_empty() || words.len() == before {
            return Some(all);
        }
    }
}

pub fn echo(args: &[&str]) -> Option<String> {
    let option = |a: &&&str| {
        a.strip_prefix('-')
            .is_some_and(|o| !o.is_empty() && o.chars().all(|c| "neE".contains(c)))
    };
    let n = args.iter().take_while(option).count();
    let (options, words) = args.split_at(n);
    let has = |c: char| options.iter().any(|o| o.contains(c));
    let mut text = words.join(" ");
    if has('e') {
        text = signs(&text)?;
    }
    if !has('n') {
        text.push('\n');
    }
    Some(text)
}

/// `date +%s`: a name with this second in it, so nothing had it before the command began.
pub fn this_second(args: &[&str]) -> bool {
    let (["-u", format] | [format]) = args else {
        return false;
    };
    let has = |s: &str| format.contains(s);
    let day = ["%d", "%F", "%j"].iter().any(|s| has(s));
    let time = has("%T") || has("%H") && has("%M") && has("%S");
    let odd = ["/", "..", "%D", "%x", "%c"].iter().any(|s| has(s));
    format.starts_with('+') && (has("%s") || has("%N") || day && time) && !odd
}

/// The options of `xargs`.
#[derive(Debug, Default, PartialEq)]
pub struct Takes {
    /// Stands for the name. Then it takes one line at a time.
    pub mark: Option<String>,
    /// What is between two names. None: spaces and lines, with quotes.
    pub cut: Option<char>,
    /// One name for each time.
    pub single: bool,
    /// From a file, or in a way that isn't known here.
    pub odd: bool,
    /// How many words these are.
    pub words: usize,
}

pub fn takes(args: &[Arg]) -> Takes {
    let (mut all, mut n) = (Takes::default(), 0);
    while let Some(t) = args.get(n).map(|a| a.text.as_str()) {
        if !t.starts_with('-') || t.len() < 2 {
            break;
        }
        n += 1;
        if t == "--" {
            break;
        }
        let mut set = |c: char, value: Option<String>| match (c, value) {
            ('I', v) => all.mark = v,
            ('i', v) => all.mark = Some(v.unwrap_or("{}".into())),
            ('0', _) => all.cut = Some('\0'),
            ('d', v) => match v
                .and_then(|v| signs(&v))
                .map(|v| v.chars().collect::<Vec<_>>())
            {
                Some(v) if v.len() == 1 => all.cut = Some(v[0]),
                _ => all.odd = true,
            },
            ('n' | 'L' | 'l', v) => all.single |= v.is_none_or(|v| v == "1"),
            ('a' | 'E' | 'e', _) => all.odd = true,
            _ => {}
        };
        if let Some(long) = t.strip_prefix("--") {
            let (name, mut value) = match long.split_once('=') {
                Some((n, v)) => (n, Some(v.to_string())),
                None => (long, None),
            };
            let c = match name {
                "null" => '0',
                "delimiter" => 'd',
                "replace" => 'i',
                "max-args" => 'n',
                "max-lines" => 'l',
                "arg-file" | "eof" => 'a',
                "max-procs" | "max-chars" => 'P',
                "no-run-if-empty" | "verbose" | "exit" | "interactive" | "open-tty" => 'r',
                _ => 'a',
            };
            if value.is_none() && "dnP".contains(c) {
                value = args.get(n).map(|a| a.text.clone());
                n += 1;
            }
            set(c, value);
            continue;
        }
        let letters: Vec<char> = t[1..].chars().collect();
        for (at, c) in letters.iter().enumerate() {
            let rest: String = letters[at + 1..].iter().collect();
            let glued = (!rest.is_empty()).then_some(rest);
            if "InPLsadE".contains(*c) {
                let value = glued.or_else(|| {
                    n += 1;
                    args.get(n - 1).map(|a| a.text.clone())
                });
                set(*c, value);
                break;
            }
            if "ile".contains(*c) {
                set(*c, glued);
                break;
            }
            set(*c, None);
        }
    }
    all.single |= all.mark.is_some();
    all.words = n.min(args.len());
    all
}

/// The names in a text. None: with a quote that never ends.
pub fn cut(text: &str, how: &Takes) -> Option<Vec<String>> {
    if let Some(c) = how.cut {
        let mut all: Vec<String> = text.split(c).map(String::from).collect();
        if all.last().is_some_and(String::is_empty) {
            all.pop();
        }
        return Some(all);
    }
    let by_line = how.mark.is_some();
    let (mut all, mut one, mut some, mut quote) = (vec![], String::new(), false, None);
    let mut letters = text.chars();
    while let Some(c) = letters.next() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), '\n') => return None,
            (Some(_), c) => one.push(c),
            (None, '\'' | '"') => (quote, some) = (Some(c), true),
            (None, '\\') => {
                one.push(letters.next()?);
                some = true;
            }
            (None, '\n') => {
                if some {
                    all.push(std::mem::take(&mut one));
                }
                some = false;
            }
            (None, ' ' | '\t') if !by_line || !some => {
                if some {
                    all.push(std::mem::take(&mut one));
                }
                some = false;
            }
            (None, c) => {
                one.push(c);
                some = true;
            }
        }
    }
    if quote.is_some() {
        return None;
    }
    if some {
        all.push(one);
    }
    Some(all)
}

/// How a program that only starts another one takes its own words.
enum Own {
    /// These options are about the next word.
    Takes(&'static [&'static str]),
    /// And `NAME=value` in front.
    Sets(&'static [&'static str]),
    /// And this many words of its own.
    Words(&'static [&'static str], usize),
}

fn own(name: &str) -> Option<Own> {
    Some(match name {
        "command" | "builtin" | "nohup" | "winpty" | "busybox" | "setsid" | "shx" | "unbuffer"
        | "caffeinate" => Own::Takes(&[]),
        "exec" => Own::Takes(&["-a"]),
        "time" => Own::Takes(&["-f", "-o", "--format", "--output"]),
        "stdbuf" => Own::Takes(&["-i", "-o", "-e", "--input", "--output", "--error"]),
        "sudo" | "doas" => Own::Sets(&[
            "-u", "-g", "-h", "-p", "-C", "-T", "-U", "-r", "-t", "--user", "--group", "--host",
            "--prompt",
        ]),
        "npx" | "bunx" | "pnpx" => Own::Takes(&["-p", "--package"]),
        "env" => Own::Sets(&["-u", "--unset"]),
        "cross-env" => Own::Sets(&[]),
        "nice" => Own::Takes(&["-n", "--adjustment"]),
        "ionice" => Own::Takes(&["-c", "-n", "--class", "--classdata"]),
        "timeout" => Own::Words(&["-s", "-k", "--signal", "--kill-after"], 1),
        _ => return None,
    })
}

/// With these it runs a text, or runs somewhere else.
const OTHER: [&str; 8] = [
    "-S",
    "--split-string",
    "-C",
    "--chdir",
    "-D",
    "-R",
    "--call",
    "-c",
];

/// Without the programs that only start another one. Err: one of them does it in a way that can't be followed.
pub fn unwrapped(mut all: &[Arg]) -> Result<&[Arg], ()> {
    while let Some((first, rest)) = all.split_first() {
        let name = match first.known() {
            true => program(&first.text),
            false => return Ok(all),
        };
        let script = ["pnpm", "yarn", "npm", "bun"].contains(&name.as_str())
            && rest
                .first()
                .is_some_and(|a| ["exec", "dlx", "x"].contains(&a.text.as_str()));
        let (how, mut n) = match script {
            true => (Own::Takes(&["-p", "--package", "--filter"]), 1),
            false => match own(&name) {
                Some(how) => (how, 0),
                None => return Ok(all),
            },
        };
        // It only says where it is.
        if name == "command"
            && rest
                .first()
                .is_some_and(|a| a.text.eq_ignore_ascii_case("-v"))
        {
            return Ok(&[]);
        }
        let (takes, sets, mut words) = match how {
            Own::Takes(t) => (t, false, 0),
            Own::Sets(t) => (t, true, 0),
            Own::Words(t, n) => (t, false, n),
        };
        while let Some(a) = rest.get(n) {
            let t = a.text.as_str();
            if t == "--" {
                n += 1;
                break;
            }
            if t.starts_with('-') && t.len() > 1 {
                let odd = ["env", "sudo", "npx", "pnpm", "npm", "yarn"].contains(&name.as_str());
                if odd
                    && !takes.contains(&t)
                    && OTHER
                        .iter()
                        .any(|o| t == *o || t.starts_with(&format!("{o}=")))
                {
                    return Err(());
                }
                n += 1 + usize::from(takes.contains(&t));
            } else if sets && t.contains('=') {
                n += 1;
            } else if words > 0 {
                words -= 1;
                n += 1;
            } else {
                break;
            }
        }
        all = rest.get(n..).unwrap_or(&[]);
    }
    Ok(all)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_command_writes() {
        assert_eq!(printf(&["%s\\n", "a", "b"]).unwrap(), "a\nb\n");
        assert_eq!(printf(&["a\\nb"]).unwrap(), "a\nb");
        assert_eq!(printf(&["%5d", "1"]), None);
        assert_eq!(echo(&["-n", "a", "b"]).unwrap(), "a b");
        assert_eq!(echo(&["-e", "a\\tb"]).unwrap(), "a\tb\n");
    }

    #[test]
    fn how_xargs_takes_names() {
        let of = |text: &str, args: &str| {
            let args: Vec<Arg> = args
                .split(' ')
                .filter(|a| !a.is_empty())
                .map(Arg::is)
                .collect();
            let t = takes(&args);
            (cut(text, &t).unwrap().join("|"), t.words, t.single)
        };
        assert_eq!(of("a 'b c'\nd\\ e\n", "rm"), ("a|b c|d e".into(), 0, false));
        assert_eq!(of("a b\0c\0", "-0r rm"), ("a b|c".into(), 1, false));
        assert_eq!(of("a b\n c\n", "-I {} rm {}"), ("a b|c".into(), 2, true));
        assert_eq!(of("a,b", "-d , -n1 rm"), ("a|b".into(), 3, true));
    }
}
