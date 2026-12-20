//! Finder can omit Homebrew from PATH even though installed::find located the CLI.
//! Resolve just a known Node shebang. Do not source shell profiles, change PATH,
//! parse arbitrary interpreter arguments or execute a non-executable script.
use std::ffi::OsStr;
use std::io::Read;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

pub fn executable(file: &Path) -> bool {
    file.metadata()
        .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

#[cfg(target_os = "macos")]
pub fn interpreter(program: &OsStr) -> Option<PathBuf> {
    let inherited = std::env::var_os("PATH");
    let path = search_path(inherited.as_deref());
    let folders = [Path::new("/opt/homebrew/bin"), Path::new("/usr/local/bin")];
    let paths = std::env::split_paths(path).chain(folders.map(PathBuf::from));
    resolve(Path::new(program), path, paths)
}

// Discovery also checks Homebrew when the desktop inherits no PATH at all.
// Keep an explicitly empty PATH distinct and leave the child environment alone.
fn search_path(inherited: Option<&OsStr>) -> &OsStr {
    inherited.unwrap_or_else(|| OsStr::new("/usr/bin:/bin"))
}

fn resolve(
    script: &Path,
    path: &OsStr,
    folders: impl IntoIterator<Item = PathBuf>,
) -> Option<PathBuf> {
    const NODE: &[u8] = b"#!/usr/bin/env node\n";
    if !script.is_absolute()
        || !matches!(
            script.file_name()?.to_str()?,
            "claude" | "codex" | "opencode"
        )
    {
        return None;
    }
    // Preserve terminal, version-manager and user-selected PATH behaviour.
    if std::env::split_paths(path).any(|p| {
        !matches!(
            p.to_str(),
            Some("/bin" | "/usr/bin" | "/sbin" | "/usr/sbin")
        )
    }) || !computer::allowed(script)
        || !executable(script)
    {
        return None;
    }
    let mut line = [0; NODE.len()];
    std::fs::File::open(script)
        .ok()?
        .read_exact(&mut line)
        .ok()?;
    if line.as_slice() != NODE {
        return None;
    }
    // Prefer a system Node already on PATH. Check the named and resolved programs.
    folders.into_iter().find_map(|dir| {
        let named = dir.join("node");
        if !named.is_absolute() || !computer::allowed(&named) || !executable(&named) {
            return None;
        }
        let real = named.canonicalize().ok()?;
        computer::allowed(&real).then_some(real)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    // Fixtures contain no program body. Never spawn the apparent CLI or node.
    fn file(dir: &Path, name: &str, body: &str, mode: u32) -> PathBuf {
        std::fs::create_dir_all(dir).unwrap();
        let path = dir.join(name);
        std::fs::write(&path, body).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode)).unwrap();
        path
    }

    #[test]
    fn missing_path_allows_homebrew_but_explicit_empty_path_does_not() {
        let temp = tempfile::tempdir().unwrap();
        let bin = temp.path().join("homebrew/bin");
        let node = file(&bin, "node", "fixture", 0o755);
        let cli = file(&bin, "codex", "#!/usr/bin/env node\n", 0o755);
        let find = |path| resolve(&cli, search_path(path), [bin.clone()]);
        assert_eq!(find(None), Some(node.canonicalize().unwrap()));
        assert_eq!(find(Some(OsStr::new(""))), None);
    }

    #[test]
    fn finder_resolves_the_node_wrapper_without_changing_user_paths() {
        let temp = tempfile::tempdir().unwrap();
        let bin = temp.path().join("home brew/bin");
        let node = file(&bin, "node", "fixture", 0o755);
        for name in ["claude", "codex", "opencode"] {
            let cli = file(&bin, name, "#!/usr/bin/env node\n", 0o755);
            assert_eq!(
                resolve(&cli, OsStr::new("/usr/bin:/bin"), [bin.clone()]),
                Some(node.canonicalize().unwrap())
            );
            for custom in ["", ".:/bin", "/custom/node:/bin", "/usr/bin::/bin"] {
                assert_eq!(resolve(&cli, OsStr::new(custom), [bin.clone()]), None);
            }
        }
    }

    #[test]
    fn skips_non_executable_wrappers_unsupported_shebangs_and_project_aliases() {
        let temp = tempfile::tempdir().unwrap();
        let bin = temp.path().join("bin");
        let project = temp.path().join("project");
        let bad = file(&project, "node", "fixture", 0o755);
        computer::keep_out(&project);
        let path = OsStr::new("/bin");
        let cli = file(&bin, "codex", "#!/usr/bin/env node\n", 0o755);
        symlink(bad, bin.join("node")).unwrap();
        assert_eq!(resolve(&cli, path, [bin.clone()]), None);
        let other = temp.path().join("other");
        file(&other, "node", "fixture", 0o644);
        assert_eq!(resolve(&cli, path, [other.clone()]), None);
        file(&other, "node", "fixture", 0o755);
        for (text, mode) in [
            ("#!/usr/bin/env node\n", 0o644),
            ("#!/usr/bin/env node-extra\n", 0o755),
            ("#!/bin/sh\n", 0o755),
            ("native", 0o755),
        ] {
            let cli = file(&bin, "codex", text, mode);
            assert_eq!(resolve(&cli, path, [other.clone()]), None);
        }
    }
}
