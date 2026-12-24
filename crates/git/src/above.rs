//! A project that is only a part of a repository: `packages/web` of a large one, or a folder with letters somewhere in a home
//! folder that is a repository by accident. The agent works in the folder that was chosen, and nothing else of the repository
//! is read, copied or put back. But what the repository leaves out, the project leaves out too: those rules can stand in
//! the folders above.

use crate::Git;
use std::path::{Path, PathBuf};

/// If this folder has a `.git`, whatever that is.
pub fn has(folder: &Path) -> bool {
    std::fs::symlink_metadata(folder.join(".git")).is_ok()
}

/// The top of the repository around this folder. None: it's the top itself, or there is no repository.
pub fn around(folder: &Path) -> Option<PathBuf> {
    if has(folder) { None } else { folder.ancestors().skip(1).find(|f| has(f)).map(Into::into) }
}

impl Git {
    /// The rules of the folders above, as a file in this folder would say them. Empty: there are none.
    pub(crate) fn rules_above(&self, folder: &Path) -> String {
        let Some(top) = around(folder) else { return String::new() };
        // The repository leaves out the whole folder, so its rules say nothing about what is in it.
        let out = self.git.user(folder).args(["check-ignore", "-q", "."]).run();
        if out.is_ok_and(|o| o.code == 0) {
            return String::new();
        }
        let own = self.git.user(folder).args(["rev-parse", "--path-format=absolute", "--git-path", "info/exclude"]);
        let own = own.text().map(PathBuf::from).unwrap_or_default();
        let mut files = vec![(own, top.clone())];
        let mut between: Vec<&Path> = folder.ancestors().skip(1).take_while(|f| f.starts_with(&top)).collect();
        between.reverse();
        files.extend(between.into_iter().map(|f| (f.join(".gitignore"), f.to_path_buf())));
        let mut all = String::new();
        for (file, at) in files {
            let Ok(text) = computer::read_plain(&file) else { continue };
            let Ok(sub) = folder.strip_prefix(&at) else { continue };
            let sub = crate::slashes(&sub.to_string_lossy());
            for rule in String::from_utf8_lossy(&text).lines().filter_map(|l| below(l, &sub)) {
                all += &rule;
                all.push('\n');
            }
        }
        all
    }
}

/// One rule of a folder, for the folder `sub` in it. None: it says nothing about what is in there.
fn below(rule: &str, sub: &str) -> Option<String> {
    let rule = rule.trim_end();
    if rule.is_empty() || rule.starts_with('#') {
        return None;
    }
    let (not, body) = rule.strip_prefix('!').map_or(("", rule), |r| ("!", r));
    let (path, end) = body.strip_suffix('/').map_or((body, ""), |p| (p, "/"));
    // Without a `/` it counts in every folder.
    if !path.contains('/') || path.starts_with("**/") {
        return Some(rule.into());
    }
    let mut parts: Vec<&str> = path.trim_start_matches('/').split('/').collect();
    for name in sub.split('/') {
        match parts.first() {
            Some(&"**") => break,
            Some(p) if fits(p, name) => drop(parts.remove(0)),
            _ => return None,
        }
    }
    (!parts.is_empty()).then(|| format!("{not}/{}{end}", parts.join("/")))
}

/// `*` stands for any letters. Windows and macOS don't look at capitals, and neither does Git there.
fn fits(pattern: &str, name: &str) -> bool {
    fn go(p: &[char], n: &[char]) -> bool {
        match (p.first(), n.first()) {
            (None, None) => true,
            (Some('*'), _) => go(&p[1..], n) || (!n.is_empty() && go(p, &n[1..])),
            (Some('?'), Some(_)) => go(&p[1..], &n[1..]),
            (Some(a), Some(b)) if a == b => go(&p[1..], &n[1..]),
            _ => false,
        }
    }
    let low = |s: &str| if cfg!(any(windows, target_os = "macos")) { s.to_lowercase() } else { s.into() };
    go(&low(pattern).chars().collect::<Vec<_>>(), &low(name).chars().collect::<Vec<_>>())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rules_of_a_folder_above() {
        let of = |rule: &str| below(rule, "packages/web");
        for same in ["node_modules/", "*.log", "!keep.log", "**/dist"] {
            assert_eq!(of(same).as_deref(), Some(same));
        }
        assert_eq!(of("/packages/web/dist/").as_deref(), Some("/dist/"));
        assert_eq!(of("packages/*/out").as_deref(), Some("/out"));
        assert_eq!(of("!packages/Web/out").is_some(), cfg!(any(windows, target_os = "macos")));
        assert_eq!(of("packages/**/tmp").as_deref(), Some("/**/tmp"));
        for other in ["", "# words", "/dist", "packages/api/dist", "/packages", "packages/web"] {
            assert_eq!(of(other), None, "{other}");
        }
    }
}
