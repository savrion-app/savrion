//! The agent as it was before an update: how it was installed, as far as its own command is known to renew it there, and a copy
//! that comes back when the new one doesn't work.
//!
//! Nothing is guessed. What isn't surely the agent's own installer or npm gives None, and then Savrion leaves it alone.

use protocol::AgentKind;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{Error, Result};
use std::path::{Component, Path, PathBuf};

/// Written last, so a copy without it isn't whole and doesn't count.
const WHOLE: &str = "whole.json";

/// What an update of this agent replaces.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Parts {
    /// Each link on the way to the program, and where it leads.
    pub links: Vec<(PathBuf, PathBuf)>,
    /// Files and folders.
    pub whole: Vec<PathBuf>,
}

/// None: it isn't there, or in a way that Savrion doesn't know.
pub fn parts(kind: AgentKind) -> Option<Parts> {
    let program = crate::installed::find(kind)?;
    let home = computer::var(if cfg!(windows) { "USERPROFILE" } else { "HOME" })?;
    known(
        kind,
        &program,
        &home,
        computer::var("LOCALAPPDATA").as_deref(),
    )
}

fn known(kind: AgentKind, program: &Path, home: &Path, local: Option<&Path>) -> Option<Parts> {
    let (name, scope, package) = match kind {
        AgentKind::Claude => ("claude", "@anthropic-ai", "claude-code"),
        AgentKind::Codex => ("codex", "@openai", "codex"),
        _ => return None,
    };
    let (links, real) = follow(program)?;
    if let Some(top) = package_of(&real, scope, package) {
        return npm(name, package, &top, links);
    }
    let file = if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.into()
    };
    let at = |folder: PathBuf| same(program, &folder.join(&file));
    let whole = match kind {
        AgentKind::Claude => {
            let versions = home.join(".local/share/claude/versions");
            let its = match cfg!(windows) {
                true => versions.is_dir(),
                false => real.parent().is_some_and(|p| same(p, &versions)),
            };
            (at(home.join(".local/bin")) && its).then(|| real.clone())
        }
        _ => {
            let own = local.is_some_and(|l| at(l.join("Programs/OpenAI/Codex/bin")));
            let release = |a: &&Path| {
                let up = a.parent();
                up.is_some_and(|p| p.ends_with("packages/standalone/releases"))
            };
            match real.ancestors().find(release) {
                Some(release) if own || at(home.join(".local/bin")) => Some(release.into()),
                // Without links: the program itself stands there.
                None if cfg!(windows) && own => real.parent().map(Into::into),
                _ => None,
            }
        }
    }?;
    Some(Parts {
        links,
        whole: vec![whole],
    })
}

/// The package that a program belongs to. The program can be in a second one, inside it or beside it.
fn package_of(real: &Path, scope: &str, package: &str) -> Option<PathBuf> {
    let scope = Path::new("node_modules").join(scope);
    let beside = format!("{package}-");
    real.ancestors().find_map(|a| {
        let name = a.file_name()?.to_string_lossy();
        let main = a.with_file_name(package);
        let its = name == package || name.starts_with(&beside) && main.is_dir();
        (its && a.parent()?.ends_with(&scope)).then_some(main)
    })
}

/// `top`: the package. npm puts it in `<prefix>/node_modules` on Windows and `<prefix>/lib/node_modules` elsewhere, with a
/// command beside it. pnpm, Yarn and Bun have another shape, and tools that make one like it have a folder of their own.
fn npm(name: &str, package: &str, top: &Path, links: Vec<(PathBuf, PathBuf)>) -> Option<Parts> {
    let scope = top.parent()?;
    let modules = scope.parent()?;
    let prefix = match cfg!(windows) {
        true => modules.parent()?,
        false => modules.parent().filter(|l| l.ends_with("lib"))?.parent()?,
    };
    let text = top.to_string_lossy().replace('\\', "/").to_lowercase();
    let others = [
        "/tools/image/packages/",
        "/mise/installs/npm-",
        "/cellar/",
        "/caskroom/",
        "/.pnpm/",
    ];
    if others.iter().any(|o| text.contains(o)) {
        return None;
    }
    let mut parts = Parts {
        links,
        whole: vec![top.into()],
    };
    // The program for this kind of computer can stand beside the package.
    let beside = format!("{package}-");
    for f in fs::read_dir(scope).ok()?.flatten() {
        if f.file_name().to_string_lossy().starts_with(&beside) {
            parts.whole.push(f.path());
        }
    }
    let commands = match cfg!(windows) {
        true => [name.into(), format!("{name}.cmd"), format!("{name}.ps1")]
            .map(|c| prefix.join(c))
            .to_vec(),
        false => vec![prefix.join("bin").join(name)],
    };
    let mut command = false;
    for c in commands {
        if let Ok(to) = fs::read_link(&c) {
            command = true;
            if !parts.links.iter().any(|(l, _)| *l == c) {
                parts.links.push((c, to));
            }
        } else if c.is_file() {
            command |= !cfg!(windows) || c.extension().is_some_and(|e| e == "cmd");
            parts.whole.push(c);
        }
    }
    command.then_some(parts)
}

/// The links on the way to a file, the first folder first, and the file itself. None: they go round.
fn follow(file: &Path) -> Option<(Vec<(PathBuf, PathBuf)>, PathBuf)> {
    let (mut links, mut at) = (vec![], file.to_path_buf());
    for _ in 0..32 {
        let mut all: Vec<&Path> = at.ancestors().collect();
        all.reverse();
        let Some((link, to)) = all
            .into_iter()
            .find_map(|p| Some((p.to_path_buf(), computer::leads_to(p)?)))
        else {
            return Some((links, at));
        };
        let mut next = link.parent()?.to_path_buf();
        // An absolute `to` takes the place of all before it.
        let rest = at.strip_prefix(&link).ok()?;
        for part in to.components().chain(rest.components()) {
            match part {
                Component::ParentDir => {
                    next.pop();
                }
                Component::CurDir => {}
                part => next.push(part),
            }
        }
        links.push((link, to));
        at = next;
    }
    None
}

fn same(a: &Path, b: &Path) -> bool {
    let real = |p: &Path| {
        Some((
            fs::canonicalize(p.parent()?).ok()?,
            p.file_name()?.to_owned(),
        ))
    };
    match (real(a), real(b)) {
        (Some((a, x)), Some((b, y))) => {
            a == b && (x == y || cfg!(windows) && x.eq_ignore_ascii_case(&y))
        }
        _ => false,
    }
}

/// Copies all of it into `folder`, which is only for this. Real copies: a second name for the same file would change with it.
pub fn keep(folder: &Path, parts: &Parts) -> Result<()> {
    forget(folder)?;
    fs::create_dir_all(folder)?;
    let done = (|| {
        for (n, from) in parts.whole.iter().enumerate() {
            copy(from, &folder.join(n.to_string()))?;
        }
        let text = serde_json::to_vec(parts).map_err(Error::other)?;
        computer::save(&folder.join(WHOLE), &text)
    })();
    if done.is_err() {
        let _ = forget(folder);
    }
    done
}

/// What `folder` has a whole copy of.
pub fn kept(folder: &Path) -> Option<Parts> {
    computer::load(&folder.join(WHOLE))
}

pub fn forget(folder: &Path) -> Result<()> {
    let gone = |r: Result<()>| match r {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        r => r,
    };
    gone(fs::remove_file(folder.join(WHOLE)))?;
    gone(fs::remove_dir_all(folder))
}

/// Whether each part is still there. An update that ended halfway can leave the program without its command.
pub fn all_there(parts: &Parts) -> bool {
    let there = |p: &PathBuf| fs::symlink_metadata(p).is_ok();
    parts.whole.iter().all(there) && parts.links.iter().all(|(l, _)| there(l))
}

/// Puts everything back as it was. What stands there now goes aside first, and comes back when this fails.
pub fn put_back(folder: &Path) -> Result<()> {
    let parts = kept(folder).ok_or_else(|| Error::other("there is no copy"))?;
    for (n, to) in parts.whole.iter().enumerate() {
        instead(to, || copy(&folder.join(n.to_string()), to))?;
    }
    for (link, to) in &parts.links {
        if computer::leads_to(link).as_ref() != Some(to) {
            instead(link, || link_to(link, to))?;
        }
    }
    Ok(())
}

fn instead(at: &Path, make: impl FnOnce() -> Result<()>) -> Result<()> {
    let up = at.parent().ok_or_else(|| Error::other("no folder"))?;
    fs::create_dir_all(up)?;
    let name = at.file_name().unwrap_or_default().to_string_lossy();
    let aside = up.join(format!(".{name}.savrion-{}", std::process::id()));
    let was = fs::symlink_metadata(at).is_ok();
    if was {
        // Windows moves a program that runs, but doesn't write over it.
        computer::rename(at, &aside)?;
    }
    let made = make();
    if made.is_err() {
        let _ = remove(at);
        if was {
            let _ = computer::rename(&aside, at);
        }
    } else if was {
        // A program that still runs from it holds it. The name says whose it is.
        let _ = remove(&aside);
    }
    made
}

/// Never through a link.
fn remove(at: &Path) -> Result<()> {
    let is = fs::symlink_metadata(at)?;
    if computer::leads_to(at).is_some() {
        return fs::remove_file(at).or_else(|_| fs::remove_dir(at));
    }
    match is.is_dir() {
        true => fs::remove_dir_all(at),
        false => fs::remove_file(at),
    }
}

fn copy(from: &Path, to: &Path) -> Result<()> {
    if let Some(leads) = computer::leads_to(from) {
        return link_to(to, &leads);
    }
    if !fs::symlink_metadata(from)?.is_dir() {
        return fs::copy(from, to).map(|_| ());
    }
    fs::create_dir(to)?;
    for f in fs::read_dir(from)? {
        let f = f?;
        copy(&f.path(), &to.join(f.file_name()))?;
    }
    Ok(())
}

fn link_to(link: &Path, to: &Path) -> Result<()> {
    #[cfg(unix)]
    return std::os::unix::fs::symlink(to, link);
    // Only a junction works without more rights. A link to a file stops the update before it begins.
    #[cfg(windows)]
    computer::link_folder(link, to)
}

#[cfg(test)]
mod tests {
    use super::*;
    use AgentKind::{Claude, Codex};

    struct Home(tempfile::TempDir);

    impl Home {
        fn new() -> Home {
            Home(tempfile::tempdir().unwrap())
        }
        /// As the disk calls it: on a Mac the temporary folder is behind a link.
        fn top(&self) -> PathBuf {
            #[cfg(unix)]
            return self.0.path().canonicalize().unwrap();
            #[cfg(windows)]
            self.0.path().into()
        }
        fn put(&self, file: &str, text: &str) -> PathBuf {
            let to = self.top().join(file);
            fs::create_dir_all(to.parent().unwrap()).unwrap();
            fs::write(&to, text).unwrap();
            to
        }
        fn known(&self, kind: AgentKind, program: &Path) -> Option<Parts> {
            known(kind, program, &self.top(), Some(&self.top().join("local")))
        }
    }

    /// Codex from npm: its package, the program beside it, and the command. Gives the program that Savrion finds.
    fn from_npm(h: &Home, prefix: &str, version: &str) -> PathBuf {
        if cfg!(windows) {
            let modules = format!("{prefix}/node_modules/@openai");
            h.put(&format!("{prefix}/codex.cmd"), version);
            h.put(&format!("{prefix}/codex"), version);
            h.put(&format!("{modules}/codex/package.json"), version);
            h.put(&format!("{modules}/codex-win32-x64/codex.exe"), version)
        } else {
            let modules = format!("{prefix}/lib/node_modules/@openai");
            h.put(&format!("{modules}/codex-linux-x64/codex"), version);
            let real = h.put(&format!("{modules}/codex/bin/codex.js"), version);
            let command = h.top().join(prefix).join("bin/codex");
            fs::create_dir_all(command.parent().unwrap()).unwrap();
            link_to(
                &command,
                Path::new("../lib/node_modules/@openai/codex/bin/codex.js"),
            )
            .unwrap();
            assert!(real.is_file());
            command
        }
    }

    #[test]
    fn a_broken_update_from_npm_goes_back_whole() {
        let h = Home::new();
        let program = from_npm(&h, "npm", "1");
        let parts = h.known(Codex, &program).expect("npm is known");
        let copy = h.top().join("copy");
        keep(&copy, &parts).unwrap();
        // The new one came halfway: another package, no program, no command.
        let scope = if cfg!(windows) {
            "npm/node_modules/@openai"
        } else {
            "npm/lib/node_modules/@openai"
        };
        for gone in &parts.whole {
            remove(gone).unwrap();
        }
        for (link, _) in &parts.links {
            let _ = remove(link);
        }
        h.put(&format!("{scope}/codex/half.txt"), "2");
        assert!(!all_there(&parts));
        put_back(&copy).unwrap();
        assert!(all_there(&parts) && !h.top().join(scope).join("codex/half.txt").exists());
        let command = h.top().join(if cfg!(windows) {
            "npm/codex.cmd"
        } else {
            "npm/bin/codex"
        });
        assert_eq!(fs::read_to_string(command).unwrap(), "1");
        // Nothing of ours is left there.
        let left = fs::read_dir(h.top().join(scope)).unwrap().flatten();
        assert!(
            !left
                .into_iter()
                .any(|f| f.file_name().to_string_lossy().contains("savrion"))
        );
        forget(&copy).unwrap();
        assert!(!copy.exists() && kept(&copy).is_none());
    }

    #[test]
    fn an_installer_that_is_not_known_gives_nothing() {
        for prefix in [
            "volta/tools/image/packages/x",
            "mise/installs/npm-openai-codex/1",
            "homebrew/Cellar/codex/1",
        ] {
            let h = Home::new();
            let program = from_npm(&h, prefix, "1");
            assert_eq!(h.known(Codex, &program), None, "{prefix}");
        }
        let h = Home::new();
        let exe = |f: &str| {
            if cfg!(windows) {
                format!("{f}.exe")
            } else {
                f.into()
            }
        };
        // Bun, WinGet, a folder of the user, and one where the own installer would stand but nothing else of it is there.
        for (kind, file) in [
            (
                Codex,
                ".bun/install/global/node_modules/@openai/codex/bin/codex",
            ),
            (Codex, "local/Microsoft/WinGet/Links/codex"),
            (Claude, "tools/claude"),
            (Claude, ".local/bin/claude"),
            (Codex, ".local/bin/codex"),
        ] {
            assert_eq!(h.known(kind, &h.put(&exe(file), "MZ")), None, "{file}");
        }
        assert_eq!(
            h.known(
                AgentKind::OpenCode,
                &h.put(&exe(".opencode/bin/opencode"), "MZ")
            ),
            None
        );
    }

    #[test]
    fn claude_from_its_own_installer() {
        let h = Home::new();
        let version = h.put(".local/share/claude/versions/2.1.300", "old");
        let program = if cfg!(windows) {
            h.put(".local/bin/claude.exe", "old")
        } else {
            let link = h.top().join(".local/bin/claude");
            fs::create_dir_all(link.parent().unwrap()).unwrap();
            link_to(&link, &version).unwrap();
            link
        };
        let parts = h
            .known(Claude, &program)
            .expect("the own installer is known");
        let copy = h.top().join("copy");
        keep(&copy, &parts).unwrap();
        remove(&program).unwrap();
        fs::write(&program, "").unwrap();
        put_back(&copy).unwrap();
        assert_eq!(fs::read_to_string(&program).unwrap(), "old");
        assert_eq!(computer::leads_to(&program).is_some(), !cfg!(windows));
    }

    #[test]
    fn codex_from_its_own_installer_goes_back_through_its_link() {
        let h = Home::new();
        let name = if cfg!(windows) { "codex.exe" } else { "codex" };
        let releases = "codex/packages/standalone/releases";
        let old = h.put(&format!("{releases}/1/bin/{name}"), "old");
        let new = h.put(&format!("{releases}/2/bin/{name}"), "");
        let link = h.top().join(if cfg!(windows) {
            "local/Programs/OpenAI/Codex/bin"
        } else {
            ".local/bin/codex"
        });
        fs::create_dir_all(link.parent().unwrap()).unwrap();
        let lead = |f: &Path| match cfg!(windows) {
            true => f.parent().unwrap().to_path_buf(),
            false => f.to_path_buf(),
        };
        link_to(&link, &lead(&old)).unwrap();
        let program = if cfg!(windows) {
            link.join(name)
        } else {
            link.clone()
        };
        let parts = h
            .known(Codex, &program)
            .expect("the own installer is known");
        assert_eq!(parts.whole, [old.parent().unwrap().parent().unwrap()]);
        let copy = h.top().join("copy");
        keep(&copy, &parts).unwrap();
        remove(&link).unwrap();
        link_to(&link, &lead(&new)).unwrap();
        fs::remove_dir_all(old.parent().unwrap()).unwrap();
        put_back(&copy).unwrap();
        assert_eq!(fs::read_to_string(&program).unwrap(), "old");
    }

    #[test]
    fn a_copy_that_is_not_whole_does_not_count() {
        let h = Home::new();
        let copy = h.top().join("copy");
        let parts = Parts {
            links: vec![],
            whole: vec![h.put("a", "1"), h.top().join("gone")],
        };
        assert!(keep(&copy, &parts).is_err());
        assert!(kept(&copy).is_none() && put_back(&copy).is_err() && !copy.exists());
        assert_eq!(fs::read_to_string(h.top().join("a")).unwrap(), "1");
    }
}
