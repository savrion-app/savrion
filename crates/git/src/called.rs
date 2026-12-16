//! Who a commit is from, when Git doesn't know that yet.

use crate::{Git, other};
use protocol::Problem;
use std::path::Path;

impl Git {
    /// Puts the name and address that the user typed in Git's own settings: of this project, or (`all`) of every project.
    /// Nothing is ever filled in for them.
    pub fn call_me(&self, folder: &Path, name: &str, email: &str, all: bool) -> Result<(), Problem> {
        let (name, email) = (name.trim(), email.trim());
        if let Some(text) = wrong(name, email) {
            return Err(other(text, String::new()));
        }
        let at = if all { "--global" } else { "--local" };
        for (what, value) in [("user.name", name), ("user.email", email)] {
            // `--replace-all`: an empty one can be there more than once.
            self.git.user(folder).args(["config", at, "--replace-all", what, value]).ok()?;
        }
        Ok(())
    }
}

/// Git drops these signs from a name without a word, or writes a commit that nobody can read.
fn wrong(name: &str, email: &str) -> Option<&'static str> {
    let odd = |s: &str| s.starts_with('-') || s.chars().any(|c| c.is_control() || matches!(c, '<' | '>'));
    if name.is_empty() || odd(name) || !name.chars().any(char::is_alphanumeric) {
        return Some("Type a name, without < or >.");
    }
    let whole = email.split_once('@').is_some_and(|(who, at)| !who.is_empty() && !at.is_empty() && !at.contains('@'));
    if !whole || odd(email) || email.contains(char::is_whitespace) {
        return Some("That isn't a whole email address, such as you@example.com.");
    }
    None
}

#[cfg(test)]
mod tests {
    use super::wrong;

    #[test]
    fn what_git_could_not_use() {
        assert!(wrong("Sam de Vries", "sam@example.com").is_none());
        assert!(wrong("山田", "y@local").is_none());
        for (name, email) in [
            ("", "a@b"),
            ("--global", "a@b"),
            ("a <b>", "a@b"),
            ("a\nb", "a@b"),
            ("...", "a@b"),
            ("Sam", ""),
            ("Sam", "sam"),
            ("Sam", "@b"),
            ("Sam", "a@"),
            ("Sam", "a@b c"),
            ("Sam", "a@b@c"),
        ] {
            assert!(wrong(name, email).is_some(), "{name:?} {email:?}");
        }
    }
}
