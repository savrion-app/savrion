//! The one line in the log of a failed check that says what went wrong.

use crate::{lines, one_line};
use protocol::CiWhy;

/// Without colours, times and marks of GitHub, so that it reads as the program wrote it.
pub fn plain(log: &str) -> String {
    let mut out = String::with_capacity(log.len());
    for line in log.trim_start_matches('\u{feff}').lines() {
        out += lines(&no_colours(no_time(line))).trim_end();
        out.push('\n');
    }
    out
}

/// `2026-12-15T14:05:01.1234567Z ` in front of every line of GitHub Actions.
fn no_time(line: &str) -> &str {
    let time = |t: &str| t.len() >= 20 && t.ends_with('Z') && t.as_bytes()[10] == b'T';
    match line.split_once(' ') {
        Some((t, rest)) if time(t) => rest,
        None if time(line) => "",
        _ => line,
    }
}

fn no_colours(line: &str) -> String {
    let mut parts = line.split('\u{1b}');
    let mut out = parts.next().unwrap_or_default().to_string();
    for p in parts {
        let rest = p.strip_prefix('[').unwrap_or(p);
        out += rest.find(|c: char| c.is_ascii_alphabetic()).map_or("", |i| &rest[i + 1..]);
    }
    out
}

/// How sure it is that this line is the reason. 0: it isn't.
fn weight(line: &str) -> u32 {
    let l = line.trim();
    let low = l.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| l.contains(w));
    let begins = |words: &[&str]| words.iter().any(|w| l.starts_with(w));
    let none =
        ["0 errors", "0 error(s)", "no errors", "0 failed", "errors: 0", "failures: 0", "failed: 0", "exit code"];
    let marks = ["##[group]", "##[debug]", "##[command]", "##[warning]", "##[endgroup]", "##[section]"];
    if l.is_empty() || l.len() > 2000 || begins(&marks) || none.iter().any(|w| low.contains(w)) {
        return 0;
    }
    if l.starts_with("##[error]") {
        return 95;
    }
    if has(&["npm ERR!", "npm error", "ELIFECYCLE", "Command failed", "make: ***", "error: test failed"]) {
        return 20;
    }
    if has(&["panicked at", "error[E", "error TS", "AssertionError", "Traceback (most recent"]) {
        return 90;
    }
    let named = [
        "TypeError:",
        "ReferenceError:",
        "SyntaxError:",
        "RangeError:",
        "ModuleNotFoundError:",
        "Exception:",
        "FATAL:",
    ];
    if has(&named) || begins(&["ERROR:", "Error:", "error:"]) {
        return 88;
    }
    if begins(&["✕", "✖", "✗", "not ok ", "FAIL ", "FAILED ", "--- FAIL"]) || l.ends_with("... FAILED") {
        return 80;
    }
    if has(&["ERROR", "Error:", "error:", ": error "]) {
        return 60;
    }
    if low.contains("failed") || low.contains("error") { 30 } else { 0 }
}

pub fn why(log: &str) -> CiWhy {
    let log = plain(log);
    let all: Vec<&str> = log.lines().collect();
    let (mut found, mut i) = (0, 0);
    for (n, line) in all.iter().enumerate() {
        // The first of equals: what comes after is often only a result of it.
        let w = weight(line);
        if w > found {
            (found, i) = (w, n);
        }
    }
    let of = all.len() as u32;
    if found == 0 {
        return CiWhy { line: None, after: vec![], at: 0, of, place: None };
    }
    let show = |l: &str| one_line(l.trim_start_matches("##[error]"));
    let after = all[i + 1..].iter().map(|l| show(l)).take_while(|l| !l.starts_with("##["));
    let after = after.filter(|l| !l.is_empty() && !l.contains("exit code")).take(3).collect();
    // The place is in the line itself, or in what is around it.
    let around = all[i.saturating_sub(2)..].iter().take(6);
    let place = place(all[i]).or_else(|| around.filter_map(|l| place(l)).next());
    CiWhy { line: Some(show(all[i])), after, at: i as u32 + 1, of, place }
}

/// `src/a.ts:12:3` or `src/a.ts(12,3)`, as `src/a.ts:12`. Only a file of a project: no address and no whole path.
fn place(line: &str) -> Option<String> {
    let odd = |c: char| c.is_whitespace() || "'\"`<>[]{}|,;".contains(c);
    for word in line.replace('(', ":").split(odd) {
        let mut parts = word.trim_start_matches("./").split(':').peekable();
        while let Some(file) = parts.next() {
            let digits: String =
                parts.peek().map_or(String::new(), |n| n.chars().take_while(|c| c.is_ascii_digit()).collect());
            let Some((name, end)) = file.rsplit('/').next().and_then(|f| f.rsplit_once('.')) else { continue };
            let ending = (1..=6).contains(&end.len())
                && end.chars().all(|c| c.is_ascii_alphanumeric())
                && end.chars().any(|c| c.is_ascii_alphabetic());
            let outside = file.starts_with(['/', '~']) || file.contains('\\');
            if !digits.is_empty() && !name.is_empty() && ending && !outside {
                return Some(format!("{file}:{digits}"));
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_line_that_matters() {
        let t = "2026-12-15T14:05:01.1234567Z ";
        let log = [
            "##[group]Run npm run migrate",
            "0041 ok, 0 errors",
            "psql:migrations/0043_fill_keys.sql:2",
            "\u{1b}[31mERROR:  function gen_random_uuid() does not exist\u{1b}[0m",
            "UPDATE orders SET pay_key = gen_random_uuid()",
            "npm ERR! code ELIFECYCLE",
            "##[error]Process completed with exit code 1.",
        ];
        let w = why(&log.map(|l| format!("{t}{l}\r\n")).concat());
        assert_eq!(w.line.as_deref(), Some("ERROR: function gen_random_uuid() does not exist"));
        assert_eq!((w.at, w.of), (4, 7));
        assert_eq!(w.after[0], "UPDATE orders SET pay_key = gen_random_uuid()");
        assert_eq!(w.place.as_deref(), Some("migrations/0043_fill_keys.sql:2"));
    }

    #[test]
    fn known_programs() {
        let first = |log: &str| {
            let w = why(log);
            (w.line.unwrap_or_default(), w.place.unwrap_or_default())
        };
        assert_eq!(
            first("running\nsrc/a.ts(12,3): error TS2304: Cannot find name 'x'.\nFound 1 error."),
            ("src/a.ts(12,3): error TS2304: Cannot find name 'x'.".into(), "src/a.ts:12".into())
        );
        let rust = "test a ... ok\nthread 'b' panicked at src/lib.rs:9:5:\nboom\ntest b ... FAILED";
        assert_eq!(first(rust).1, "src/lib.rs:9");
        let js = "FAIL push.test.ts\n  Error: expected 1\n at https://x.y:80";
        assert_eq!(first(js), ("Error: expected 1".into(), String::new()));
        assert_eq!(why("all fine\nbye").line, None);
        assert_eq!(why("").of, 0);
    }
}
