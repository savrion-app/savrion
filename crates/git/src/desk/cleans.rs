//! What `git clean` would delete. Only Git knows: it depends on the rules of the project and on the words after it.

use crate::{Git, Problem, other};
use std::path::Path;

impl Git {
    /// `args`: the words after `git clean`, as the agent wrote them. Nothing is deleted. From `folder`.
    pub fn would_clean(&self, folder: &Path, args: &[String]) -> Result<Vec<String>, Problem> {
        // Quiet it would say nothing.
        let loud = args.iter().filter(|a| *a != "--quiet").map(|a| match a.strip_prefix('-') {
            Some(short) if !short.starts_with('-') && !short.starts_with('e') => format!("-{}", short.replace('q', "")),
            _ => a.clone(),
        });
        let args = loud.filter(|a| a != "-");
        // The dry run wins from the force that is in there too.
        let out = self.git.user(folder).set("core.quotePath", "false").args(["clean", "-n"]).args(args).run()?;
        if out.code != 0 {
            // Then the command itself fails in the same way, and deletes nothing.
            return Ok(vec![]);
        }
        read(&String::from_utf8_lossy(&out.out)).ok_or_else(|| {
            let text = "Savrion can't read the name of a file that git clean would delete, so nothing was deleted.";
            other(text, String::from_utf8_lossy(&out.out))
        })
    }
}

/// None: one of the names can't be read.
fn read(says: &str) -> Option<Vec<String>> {
    let names = says.lines().filter_map(|l| l.strip_prefix("Would remove "));
    let names = names.map(|name| {
        // One that isn't UTF-8. Linux can have those.
        if name.contains('\u{fffd}') {
            return None;
        }
        // Git puts a name with a quote, a tab or a `\` in it between quotes. Windows has no such names.
        let plain = match name.strip_prefix('"').and_then(|n| n.strip_suffix('"')) {
            Some(quoted) => unquoted(quoted)?,
            None => name.into(),
        };
        Some(plain.trim_end_matches('/').to_string())
    });
    let names: Option<Vec<String>> = names.collect();
    names.map(|all| all.into_iter().filter(|n| !n.is_empty()).collect())
}

/// What Git wrote between quotes, as the name really is.
fn unquoted(text: &str) -> Option<String> {
    let mut all = vec![];
    let mut bytes = text.bytes();
    while let Some(b) = bytes.next() {
        if b != b'\\' {
            all.push(b);
            continue;
        }
        all.push(match bytes.next()? {
            b @ (b'\\' | b'"') => b,
            b'a' => 7,
            b'b' => 8,
            b't' => b'\t',
            b'n' => b'\n',
            b'v' => 11,
            b'f' => 12,
            b'r' => b'\r',
            a @ b'0'..=b'3' => {
                let mut next = || bytes.next().filter(|b| (b'0'..=b'7').contains(b)).map(|b| b - b'0');
                (a - b'0') * 64 + next()? * 8 + next()?
            }
            _ => return None,
        });
    }
    String::from_utf8(all).ok()
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_names_that_git_would_delete() {
        let says = "Would remove my film.mov\nWould skip repository other/\nWould remove old/\r\n";
        assert_eq!(super::read(says).unwrap(), ["my film.mov", "old"]);
    }

    #[test]
    fn a_name_between_quotes_is_read_as_it_is() {
        for (says, is) in [
            (r#""old\\c.mov""#, "old\\c.mov"),
            (r#""a \"b\".mov""#, "a \"b\".mov"),
            (r#""a\tb\nc/""#, "a\tb\nc"),
            (r#""\303\251\001.mov""#, "\u{e9}\u{1}.mov"),
        ] {
            assert_eq!(super::read(&format!("Would remove {says}\n")).unwrap(), [is]);
        }
        for says in [r#""a\qb""#, r#""a\30""#, r#""\377""#, "caf\u{fffd}.mov"] {
            assert_eq!(super::read(&format!("Would remove {says}\n")), None);
        }
    }
}
