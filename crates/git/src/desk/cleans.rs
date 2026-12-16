//! What `git clean` would delete. Only Git knows: it depends on the rules of the project and on the words after it.

use crate::{Git, Problem};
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
        Ok(read(&String::from_utf8_lossy(&out.out)))
    }
}

fn read(says: &str) -> Vec<String> {
    let name = |l: &str| {
        let name = l.strip_prefix("Would remove ")?;
        // Git puts a name with a quote or a tab in it between quotes. Windows has no such names.
        let plain = name.strip_prefix('"').and_then(|n| n.strip_suffix('"'));
        Some(plain.unwrap_or(name).trim_end_matches('/').to_string())
    };
    says.lines().filter_map(name).filter(|n| !n.is_empty()).collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_names_that_git_would_delete() {
        let says = "Would remove my film.mov\nWould skip repository other/\nWould remove old/\r\n";
        assert_eq!(super::read(says), ["my film.mov", "old"]);
    }
}
