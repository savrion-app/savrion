//! Names in a command, for `gone.rs`: patterns, brackets, where a name leads to, and the words of cmd.

use super::Shell;
use super::gone::World;

/// So many names at once are still looked at one by one.
pub const MANY: usize = 300;
/// Stands for something in a word that isn't known.
pub const HOLE: char = '\u{1}';
/// Before a name that counts from the folder of the task, and not from where the command is now.
pub const TOP: char = '\u{3}';

/// A letter of a word, and whether it was between quotes. Then it means only itself.
type Letter = (char, bool);

/// `a{b,c}` is `ab` and `ac`.
pub fn braces(word: &[Letter], deep: u8) -> Vec<Vec<Letter>> {
    if deep > 6 {
        return vec![word.to_vec()];
    }
    for (from, _) in word.iter().enumerate().filter(|(_, c)| **c == ('{', false)) {
        let (mut open, mut cuts, mut end) = (0, vec![from], None);
        for (n, c) in word.iter().enumerate().skip(from) {
            match c {
                ('{', false) => open += 1,
                ('}', false) => {
                    open -= 1;
                    if open == 0 {
                        end = Some(n);
                        break;
                    }
                }
                (',', false) if open == 1 => cuts.push(n),
                _ => {}
            }
        }
        let Some(end) = end else { continue };
        let inner: String = word[from + 1..end].iter().map(|c| c.0).collect();
        let mut ways: Vec<Vec<Letter>> = vec![];
        if cuts.len() > 1 {
            cuts.push(end);
            ways.extend(cuts.windows(2).map(|w| word[w[0] + 1..w[1]].to_vec()));
        } else if let Some((a, b)) = inner.split_once("..")
            && let (Ok(x), Ok(y)) = (a.parse::<i64>(), b.parse::<i64>())
            && x.abs_diff(y) < MANY as u64
        {
            let wide = if a.starts_with('0') { a.len() } else { 0 };
            for n in x.min(y)..=x.max(y) {
                ways.push(format!("{n:0wide$}").chars().map(|c| (c, true)).collect());
            }
        } else {
            continue;
        }
        let mut all = vec![];
        for way in ways {
            let one = [&word[..from], &way[..], &word[end + 1..]].concat();
            all.extend(braces(&one, deep + 1));
            if all.len() > MANY {
                return vec![vec![(HOLE, true)]];
            }
        }
        return all;
    }
    vec![word.to_vec()]
}

/// `[ab].txt` is `a.txt`, `b.txt`, or a file that has brackets in its name. None: it's a pattern that isn't read here.
pub fn brackets(name: &str) -> Option<Vec<String>> {
    let (mut all, mut rest) = (vec![String::new()], name);
    while let Some((before, after)) = rest.split_once('[') {
        let Some((set, end)) = after.split_once(']').filter(|(s, _)| !s.is_empty()) else {
            break;
        };
        if set.starts_with(['!', '^']) || set.contains(['[', ':']) {
            return None;
        }
        rest = end;
        let letters: Vec<char> = set.chars().collect();
        let (mut ways, mut n) = (vec![format!("[{set}]")], 0);
        while n < letters.len() {
            match (letters.get(n + 1), letters.get(n + 2)) {
                (Some('-'), Some(last)) => {
                    ways.extend((letters[n]..=*last).map(String::from));
                    n += 3;
                }
                _ => {
                    ways.push(letters[n].into());
                    n += 1;
                }
            }
            if ways.len() * all.len() > MANY {
                return None;
            }
        }
        all = all
            .iter()
            .flat_map(|a| ways.iter().map(move |w| format!("{a}{before}{w}")))
            .collect();
    }
    Some(all.into_iter().map(|a| a + rest).collect())
}

/// Cut where cmd begins with another command.
pub fn cmd_pieces(text: &str) -> Vec<String> {
    let (mut all, mut one, mut quoted) = (vec![], String::new(), false);
    for c in text.chars() {
        match c {
            '&' | '|' | '(' | ')' if !quoted => all.push(std::mem::take(&mut one)),
            c => {
                quoted ^= c == '"';
                one.push(c);
            }
        }
    }
    all.push(one);
    all.retain(|o| !o.trim().is_empty());
    all
}

pub fn cmd_words(text: &str) -> Option<Vec<String>> {
    let (mut all, mut one, mut quoted) = (vec![], String::new(), false);
    for c in text.chars() {
        // `rd/s/q old`
        let glued = one.len() == 2 && one.starts_with('/')
            || ["rd", "del", "rmdir", "erase"].contains(&one.to_lowercase().as_str());
        match c {
            '"' => quoted = !quoted,
            c if !quoted && (c.is_whitespace() || c == ',' || c == ';') => {
                if !one.is_empty() {
                    all.push(std::mem::take(&mut one));
                }
            }
            // Where its output goes to.
            '>' if !quoted => break,
            '/' if !quoted && glued => {
                all.push(std::mem::take(&mut one));
                one.push('/');
            }
            c => one.push(c),
        }
    }
    if !one.is_empty() {
        all.push(one);
    }
    (!quoted).then_some(all)
}

/// It doesn't matter for this name where the command is, on one of the systems.
pub fn whole(path: &str) -> bool {
    path.starts_with(['/', '\\', '~', TOP]) || path.as_bytes().get(1) == Some(&b':')
}

/// The same, but exactly as this shell on this system takes it.
pub fn from_top(path: &str, shell: Shell) -> bool {
    match cfg!(windows) || shell == Shell::PowerShell {
        true => whole(path),
        false => path.starts_with(['/', '~', TOP]),
    }
}

/// Without `..`, as a shell does it when it goes somewhere.
pub fn straight(path: &str) -> String {
    let mut all: Vec<&str> = vec![];
    for p in path.split('/') {
        match p {
            // `./~` isn't the home folder.
            "." if all.is_empty() && path.starts_with("./~") => all.push(p),
            "." => {}
            ".." if all
                .last()
                .is_some_and(|l| !l.is_empty() && *l != ".." && *l != "~") =>
            {
                all.pop();
            }
            p => all.push(p),
        }
    }
    let all = all.join("/");
    match all.len() {
        0 | 1 => all,
        _ => all.trim_end_matches('/').into(),
    }
}

/// With a `/` between its parts. In a Unix shell on Mac and Linux a `\` is a letter in a name.
pub fn parted(path: &str, shell: Shell) -> String {
    match shell {
        Shell::PowerShell => path.replace('\\', "/"),
        Shell::Bash => git::slashes(path),
    }
}

/// A `/` at the end stays: behind a link it's something else than without.
pub fn join(cwd: &str, to: &str, shell: Shell, world: &dyn World) -> String {
    let mut to = parted(to, shell);
    if let Some(own) = to.strip_prefix(TOP) {
        return own.strip_prefix('/').unwrap_or(own).to_string();
    }
    // How Git Bash writes `C:/` and the folder for temporary files.
    if cfg!(windows) && shell == Shell::Bash {
        let b = to.as_bytes();
        let disk = b.len() > 1
            && b[0] == b'/'
            && b[1].is_ascii_alphabetic()
            && b.get(2).is_none_or(|c| *c == b'/');
        if disk {
            to = format!("{}:/{}", &to[1..2], to[2..].trim_start_matches('/'));
        } else if let Some(rest) = to
            .strip_prefix("/tmp")
            .filter(|r| r.is_empty() || r.starts_with('/'))
            && let Some(temp) = world.env("TEMP")
        {
            to = format!("{}{rest}", temp.replace('\\', "/").trim_end_matches('/'));
        }
    }
    // Behind `./` a `~` is only a letter, so it has to stay there or be behind a folder.
    let own = to.starts_with("./");
    while let Some(rest) = to.strip_prefix("./") {
        to = rest.trim_start_matches('/').to_string();
    }
    if own && cwd.is_empty() && to.starts_with('~') {
        format!("./{to}")
    } else if !own && from_top(&to, shell) || cwd.is_empty() {
        to
    } else if to.is_empty() || to == "." {
        cwd.into()
    } else {
        format!("{}/{to}", cwd.trim_end_matches('/'))
    }
}

/// Whether a name fits a pattern with `*` and `?`. A star also goes past a `/`, as `find -path` has it. `exact`: large
/// letters are others than small ones.
pub fn like(pattern: &str, name: &str, exact: bool) -> bool {
    let low = |s: &str| -> Vec<char> {
        match exact {
            true => s.chars().collect(),
            false => s.to_lowercase().chars().collect(),
        }
    };
    let (p, n) = (low(pattern), low(name));
    let (mut i, mut j, mut star) = (0, 0, None);
    while j < n.len() {
        if i < p.len() && p[i] != '*' && (p[i] == '?' || p[i] == n[j]) {
            (i, j) = (i + 1, j + 1);
        } else if i < p.len() && p[i] == '*' {
            star = Some((i, j));
            i += 1;
        } else if let Some((s, at)) = star {
            (i, j) = (s + 1, at + 1);
            star = Some((s, at + 1));
        } else {
            return false;
        }
    }
    p[i..].iter().all(|c| *c == '*')
}
