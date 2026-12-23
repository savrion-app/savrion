//! Looks at every name in a folder before Git does. Git for Windows walks through links to other folders, skips the files of
//! a repository inside the folder, and stops at names such as `nul`.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;
use std::time::SystemTime;

/// What Git already has in its list: the names, with their kind.
pub struct Tracked {
    pub names: HashMap<String, Mode>,
    /// Folders called `node_modules` that Git has files of.
    modules: HashSet<String>,
    /// The user's own files that stay out of Git, in small letters.
    pub out: HashSet<String>,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Mode {
    File,
    Link,
    Submodule,
}

impl Mode {
    pub fn of(mode: &str) -> Mode {
        match mode {
            "120000" => Mode::Link,
            "160000" => Mode::Submodule,
            _ => Mode::File,
        }
    }
}

impl Tracked {
    /// From the lines of `git ls-files -s -z`.
    pub fn new(lines: &[String]) -> Tracked {
        let mut t = Tracked { names: HashMap::new(), modules: HashSet::new(), out: HashSet::new() };
        for (info, name) in lines.iter().filter_map(|l| l.split_once('\t')) {
            t.names.insert(name.to_string(), Mode::of(info.split(' ').next().unwrap_or("")));
            for (i, _) in name.match_indices("node_modules/") {
                if i == 0 || name.as_bytes()[i - 1] == b'/' {
                    t.modules.insert(name[..i + "node_modules".len()].to_string());
                }
            }
        }
        t
    }

    fn stays_out(&self, path: &str) -> bool {
        !self.out.is_empty() && self.out.contains(&path.to_lowercase())
    }
}

#[derive(Default)]
pub struct Scan {
    /// Never followed and never saved.
    pub links: Vec<String>,
    /// Other things that Git has to leave alone.
    pub skip: Vec<String>,
    /// Repositories inside the folder, the outer ones first.
    pub repos: Vec<String>,
    /// The `.gitattributes` files.
    pub rules: Vec<String>,
    /// How many files are new or changed since the time that was given. An estimate, that only says what's faster.
    pub fresh: usize,
    /// Files by their name in small letters, where names that differ only in that are the same file.
    pub names: HashMap<String, String>,
}

pub fn scan(top: &Path, tracked: &Tracked, since: Option<SystemTime>) -> Scan {
    let mut found = Scan::default();
    walk(top, "", tracked, since, &mut found);
    found
}

fn walk(dir: &Path, rel: &str, tracked: &Tracked, since: Option<SystemTime>, found: &mut Scan) {
    // Gone or not readable: Git comes across the same and says so.
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let Ok(kind) = e.file_type() else { continue };
        if name.eq_ignore_ascii_case(".git") {
            if !rel.is_empty() && !found.repos.iter().any(|r| r == rel) {
                found.repos.push(rel.to_string());
            }
            continue;
        }
        let path = if rel.is_empty() { name.clone() } else { format!("{rel}/{name}") };
        let mode = tracked.names.get(&path);
        if kind.is_symlink() {
            // On Windows this is also true for a folder link (junction), which Git would follow.
            if mode != Some(&Mode::Link) && (cfg!(windows) || leads_outside(&e.path(), &path)) {
                found.links.push(path);
            }
        } else if (mode.is_none() && (is_env(&name) || !can_save(&name) || tracked.stays_out(&path)))
            || mode == Some(&Mode::Submodule)
            || (kind.is_dir() && name == "node_modules" && !tracked.modules.contains(&path))
        {
            found.skip.push(path);
        } else if kind.is_dir() {
            walk(&e.path(), &path, tracked, since, found);
        } else {
            let changed = e.metadata().and_then(|m| m.modified()).ok();
            found.fresh += usize::from(mode.is_none() || changed > since);
            if name.eq_ignore_ascii_case(".gitattributes") {
                found.rules.push(path.clone());
            }
            if cfg!(any(windows, target_os = "macos")) {
                found.names.insert(path.to_lowercase(), path);
            }
        }
    }
}

fn leads_outside(link: &Path, rel: &str) -> bool {
    let Ok(to) = fs::read_link(link) else {
        return true;
    };
    let mut depth = rel.matches('/').count() as i32;
    to.components().any(|c| match c {
        std::path::Component::Normal(_) => {
            depth += 1;
            false
        }
        std::path::Component::ParentDir => {
            depth -= 1;
            depth < 0
        }
        std::path::Component::CurDir => false,
        _ => true,
    })
}

/// A file with secrets of the user, not an example of one.
pub fn is_env(name: &str) -> bool {
    let name = name.to_lowercase();
    let example = ["example", "sample", "template", "dist", "defaults"].iter().any(|e| name.ends_with(e));
    name == ".env" || (name.starts_with(".env.") && !example)
}

/// Windows opens a device for names such as `nul`, and drops a dot or space at the end.
pub fn can_save(name: &str) -> bool {
    if !cfg!(windows) {
        return true;
    }
    let first = name.split('.').next().unwrap_or("").trim_end().to_lowercase();
    let numbered =
        |p: &str| first.strip_prefix(p).is_some_and(|n| n.len() == 1 && n != "0" && n.as_bytes()[0].is_ascii_digit());
    let device = ["con", "prn", "aux", "nul", "conin$", "conout$"].contains(&first.as_str())
        || numbered("com")
        || numbered("lpt");
    let short_git = name.to_lowercase().starts_with("git~");
    !(device || short_git || name.ends_with(['.', ' ']) || name.contains(['\\', ':']))
}

/// If this name, from the top of a folder and with `/`, stays in that folder as long as no link is on the way. What came from
/// a project of another system can have any name. On Windows a `:` names a drive or a hidden part of a file, and a `\` is
/// a `/`. On Mac and Linux both are letters: Finder saves "10/30" as `10:30`.
pub fn stays_in(path: &str) -> bool {
    let odd = |p: &str| ["", ".", ".."].contains(&p) || p.eq_ignore_ascii_case(".git");
    !path.split('/').any(odd) && !(cfg!(windows) && path.contains(['\\', ':']))
}

/// A path of this system with `/` between its parts.
pub fn slashes(path: &str) -> String {
    if cfg!(windows) { path.replace('\\', "/") } else { path.into() }
}

/// All `.env` files of a folder, without the ones that belong to packages.
pub fn env_files(dir: &Path, rel: &str, found: &mut Vec<String>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let Ok(kind) = e.file_type() else { continue };
        let path = if rel.is_empty() { name.clone() } else { format!("{rel}/{name}") };
        if kind.is_dir() && name != ".git" && name != "node_modules" {
            env_files(&e.path(), &path, found);
        } else if kind.is_file() && is_env(&name) {
            found.push(path);
        }
    }
}
