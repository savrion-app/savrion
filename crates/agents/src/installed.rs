//! Where Claude Code and Codex are. Both are one program, but each installer puts it somewhere else, and npm, pnpm, yarn,
//! Bun and Volta put a small `.cmd` in PATH that starts it. We start the real one: with a `.cmd` there would be a `cmd`
//! in between, and that reads what we give along in its own way.

use protocol::AgentKind;
use std::path::{Path, PathBuf};

/// `folders`: where a terminal looks, and behind those where installers put their commands. `packages`: the
/// `node_modules` that installers keep for the whole computer.
struct Places {
    folders: Vec<PathBuf>,
    packages: Vec<PathBuf>,
}

/// The real program, or None: not installed. Also sees what was installed while we ran.
pub fn find(kind: AgentKind) -> Option<PathBuf> {
    computer::refresh();
    look(&places(computer::folders(), computer::var), kind)
}

/// An old Claude Code from npm: only its script, which Savrion can't start on Windows. Only asked when `find` has nothing.
pub fn only_script() -> bool {
    old_script(&places(computer::folders(), computer::var))
}

fn old_script(places: &Places) -> bool {
    let its = "@anthropic-ai/claude-code/cli.js";
    let there = |script: &Path| computer::allowed(script) && script.is_file();
    let npm = places.folders.iter().map(|f| f.join("node_modules"));
    npm.chain(places.packages.iter().cloned())
        .any(|p| there(&p.join(its)))
        // pnpm and Yarn can keep their packages anywhere, but the `.cmd` says where.
        || cfg!(windows)
            && places.folders.iter().any(|f| {
                let script = |f: &Path| (f.ends_with(its) && there(f)).then(|| f.to_path_buf());
                named(&f.join("claude.cmd"), 0, &script).is_some()
            })
}

/// Where installers put their commands, besides what a terminal has in PATH.
pub fn folders() -> Vec<PathBuf> {
    places(vec![], computer::var).folders
}

fn places(path: Vec<PathBuf>, var: impl Fn(&str) -> Option<PathBuf>) -> Places {
    let home = var(if cfg!(windows) { "USERPROFILE" } else { "HOME" });
    let (mut folders, mut packages) = (path, vec![]);
    let mut add = |list: &str, base: &Option<PathBuf>, rest: &[&str]| {
        let to = match list {
            "folders" => &mut folders,
            _ => &mut packages,
        };
        to.extend(base.iter().flat_map(|b| rest.iter().map(|r| b.join(r))));
    };
    add(
        "folders",
        &home,
        &[".local/bin", ".bun/bin", ".yarn/bin", "scoop/shims"],
    );
    add("folders", &var("APPDATA"), &["npm"]);
    let local = var("LOCALAPPDATA");
    add(
        "folders",
        &local,
        &[
            "Programs/OpenAI/Codex/bin",
            "Microsoft/WinGet/Links",
            "pnpm",
            "pnpm/bin",
            "Yarn/bin",
        ],
    );
    add("folders", &var("ProgramFiles"), &["WinGet/Links"]);
    // pnpm: commands in its home up to version 10, and in `bin` in there since 11. https://pnpm.io/settings/other
    let data = var("XDG_DATA_HOME");
    let mut pnpm = vec![var("PNPM_HOME"), data.as_ref().map(|d| d.join("pnpm"))];
    add("folders", &pnpm[0], &["", "bin"]);
    add("folders", &pnpm[1], &["", "bin"]);
    add("folders", &var("BUN_INSTALL"), &["bin"]);
    add("folders", &var("SCOOP"), &["shims"]);
    if !cfg!(windows) {
        let root = Some(PathBuf::from("/"));
        add("folders", &root, &["opt/homebrew/bin", "usr/local/bin"]);
        add(
            "folders",
            &home,
            &[
                "Library/pnpm",
                "Library/pnpm/bin",
                ".local/share/pnpm",
                ".local/share/pnpm/bin",
                ".volta/bin",
            ],
        );
    }
    if cfg!(windows) {
        pnpm.push(local.as_ref().map(|l| l.join("pnpm")));
    } else {
        let at = |rest| home.as_ref().map(|h: &PathBuf| h.join(rest));
        pnpm.extend([at("Library/pnpm"), at(".local/share/pnpm")]);
    }
    // Yarn 1: commands in `bin` of its prefix, which can be any folder. Its packages are always here, each with its command
    // in `.bin`. https://classic.yarnpkg.com/en/docs/cli/global
    add("folders", &var("PREFIX"), &["bin"]);
    let yarn = if cfg!(windows) {
        vec![local.as_ref().map(|l| l.join("Yarn/Data/global"))]
    } else {
        vec![
            data.as_ref().map(|d| d.join("yarn/global")),
            home.as_ref().map(|h| h.join(".config/yarn/global")),
            // Of root, after `sudo yarn global add`.
            Some("/usr/local/share/.config/yarn/global".into()),
        ]
    };
    for global in &yarn {
        add("folders", global, &["node_modules/.bin"]);
        add("packages", global, &["node_modules"]);
    }
    let volta = var("VOLTA_HOME").or_else(|| local.as_ref().map(|l| l.join("Volta")));
    // OpenCode's own installer.
    add("folders", &home, &[".opencode/bin"]);
    for name in ["@anthropic-ai/claude-code", "@openai/codex", "opencode-ai"] {
        let package = format!("tools/image/packages/{name}");
        let (windows, others) = (
            format!("{package}/node_modules"),
            format!("{package}/lib/node_modules"),
        );
        add("packages", &volta, &[&windows, &others]);
    }
    add("packages", &home, &[".bun/install/global/node_modules"]);
    add(
        "packages",
        &var("BUN_INSTALL"),
        &["install/global/node_modules"],
    );
    packages.extend(pnpm.iter().flatten().flat_map(|p| pnpm_packages(p)));
    // npm with a folder of its own (`npm config set prefix`) only shows in PATH. nvm, fnm, mise and asdf too, but on a Mac and
    // Linux their usual places are here, for when the shell doesn't tell its PATH.
    if let Some(home) = &home {
        folders.extend(computer::managed(home));
    }
    Places { folders, packages }
}

/// The `node_modules` of pnpm for the whole computer, those of its newest version first: `global/5/node_modules` up to
/// version 10, and `global/v11/<one for each installed group>/node_modules` since 11.
fn pnpm_packages(home: &Path) -> Vec<PathBuf> {
    let inside = |folder: &Path| -> Vec<PathBuf> {
        let all = std::fs::read_dir(folder).into_iter().flatten().flatten();
        all.map(|f| f.path()).collect()
    };
    let version = |f: &Path| -> Option<u32> {
        let name = f.file_name()?.to_str()?;
        name.strip_prefix('v').unwrap_or(name).parse().ok()
    };
    let mut all: Vec<(u32, PathBuf)> = inside(&home.join("global"))
        .into_iter()
        .filter_map(|f| Some((version(&f)?, f)))
        .collect();
    all.sort_by_key(|(version, _)| std::cmp::Reverse(*version));
    all.into_iter()
        .flat_map(|(version, f)| if version < 11 { vec![f] } else { inside(&f) })
        .map(|f| f.join("node_modules"))
        .collect()
}

fn look(places: &Places, kind: AgentKind) -> Option<PathBuf> {
    let (name, package) = match kind {
        AgentKind::Claude => ("claude", "@anthropic-ai/claude-code"),
        AgentKind::OpenCode => ("opencode", "opencode-ai"),
        _ => ("codex", "@openai/codex"),
    };
    let exe = if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.into()
    };
    let in_folder = |folder: &PathBuf| {
        let direct = folder.join(&exe);
        if direct_program(&direct) {
            return Some(direct);
        }
        if cfg!(windows)
            && let Some(real) = behind(&folder.join(format!("{name}.cmd")), &exe, package)
        {
            return Some(real);
        }
        in_package(&folder.join("node_modules").join(package), &exe)
    };
    let found = places.folders.iter().find_map(in_folder);
    found.or_else(|| {
        let mut all = places.packages.iter();
        all.find_map(|p| in_package(&p.join(package), &exe))
    })
}

/// The program that a `.cmd` of an installer starts.
fn behind(cmd: &Path, exe: &str, package: &str) -> Option<PathBuf> {
    named(cmd, 0, &|f| {
        // From the package itself, because `bin` can hold a text that only says how to install it.
        let its = Path::new(package);
        let top = f.ancestors().find(|a| a.ends_with(its));
        match top {
            Some(top) => in_package(top, exe),
            None => {
                let name = f.file_name()?.to_string_lossy().to_lowercase();
                (name == *exe && is_program(f)).then(|| f.to_path_buf())
            }
        }
    })
}

/// The first of the files that a `.cmd` of an installer names of which `take` makes something. They differ, but each names
/// the file between quotes, from the folder of the `.cmd` itself:
/// `"%~dp0\global\5\node_modules\@openai\codex\bin\codex.js" %*`. Only read, nothing in it runs.
fn named(cmd: &Path, deep: u8, take: &dyn Fn(&Path) -> Option<PathBuf>) -> Option<PathBuf> {
    if deep > 3 || !computer::allowed(cmd) || std::fs::metadata(cmd).ok()?.len() > 64 << 10 {
        return None;
    }
    let text = std::fs::read(cmd).ok()?;
    let text = String::from_utf8_lossy(&text).into_owned();
    let folder = cmd.parent()?;
    let file = |part: &str| {
        let part = part.replace('/', "\\");
        let from_here = ["%~dp0", "%dp0%"].iter().find_map(|p| part.strip_prefix(p));
        let path = match from_here {
            Some(rest) => folder.join(rest.trim_start_matches('\\')),
            None => PathBuf::from(&part),
        };
        let whole = path.is_absolute() && !path.to_string_lossy().contains('%');
        whole.then(|| std::path::absolute(path).ok()).flatten()
    };
    // Every second part is between quotes.
    let quoted = text.lines().flat_map(|l| l.split('"').skip(1).step_by(2));
    quoted.filter_map(file).find_map(|f| {
        let name = f.file_name()?.to_string_lossy().to_lowercase();
        match name.ends_with(".cmd") && f != cmd {
            true => named(&f, deep + 1, take),
            false => take(&f),
        }
    })
}

/// The program in a package of npm. It comes in a second package, for this kind of computer, that lies in the first one
/// or next to it. Claude's own script then puts it in `bin`, but pnpm and Bun don't run such scripts.
fn in_package(top: &Path, exe: &str) -> Option<PathBuf> {
    if !top.is_dir() {
        return None;
    }
    // pnpm: a link to where everything lies next to each other.
    let real = std::fs::canonicalize(top).unwrap_or_else(|_| top.into());
    let real = match real.to_string_lossy().strip_prefix(r"\\?\") {
        Some(short) if !short.starts_with("UNC") => PathBuf::from(short),
        _ => real,
    };
    let its = real.file_name()?.to_string_lossy().into_owned();
    let system = match std::env::consts::OS {
        "windows" => "win32",
        "macos" => "darwin",
        other => other,
    };
    let mut places = vec![real.join("bin").join(exe)];
    // The kind of this computer first. Windows on ARM also runs the other one.
    let mut kinds = [("x64", "x86_64"), ("arm64", "aarch64")];
    if cfg!(target_arch = "aarch64") {
        kinds.reverse();
    }
    for (cpu, long) in kinds {
        let name = format!("{its}-{system}-{cpu}");
        let scope = real.parent()?;
        let inner = real.join("node_modules").join(scope.file_name()?);
        let target = match system {
            "win32" => format!("{long}-pc-windows-msvc"),
            "darwin" => format!("{long}-apple-darwin"),
            _ => format!("{long}-unknown-linux-musl"),
        };
        // The last one is the package itself: Codex 0.50.0 has the programs of every system in it.
        for package in [inner.join(&name), scope.join(&name), real.clone()] {
            places.push(package.join(exe));
            let vendor = package.join("vendor").join(&target);
            places.extend([vendor.join("bin").join(exe), vendor.join("codex").join(exe)]);
        }
    }
    // OpenCode has a package for each system, next to its own or inside it.
    if its == "opencode-ai" {
        let system = if cfg!(windows) { "windows" } else { system };
        for (cpu, _) in kinds {
            for kind in ["", "-baseline"] {
                let name = format!("opencode-{system}-{cpu}{kind}");
                let inner = real.join("node_modules").join(&name);
                for package in [Some(inner), real.parent().map(|p| p.join(&name))] {
                    places.extend(package.map(|p| p.join("bin").join(exe)));
                }
            }
        }
    }
    places.into_iter().find(|p| is_program(p))
}

/// Skip unfinished installations early in PATH. Windows app execution aliases are reparse
/// points and can have no readable executable header of their own.
fn direct_program(file: &Path) -> bool {
    if !computer::runs(file) || !computer::allowed(file) {
        return false;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        let plain = |m: std::fs::Metadata| m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0;
        if file.metadata().is_ok_and(plain) {
            return has_header(file);
        }
    }
    true
}

/// Not the text that Claude's package has in the place of its program until its own script ran.
fn is_program(file: &Path) -> bool {
    computer::runs(file) && has_header(file) && computer::allowed(file)
}

fn has_header(file: &Path) -> bool {
    use std::io::Read;
    let mut first = [0; 2];
    let read = std::fs::File::open(file).and_then(|mut f| f.read_exact(&mut first));
    read.is_ok() && (!cfg!(windows) || &first == b"MZ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use AgentKind::{Claude, Codex};

    #[cfg(windows)]
    const CLAUDE: &str = "node_modules/@anthropic-ai/claude-code";
    #[cfg(windows)]
    const CODEX: &str = "node_modules/@openai/codex";
    #[cfg(windows)]
    const VENDOR: &str = "vendor/x86_64-pc-windows-msvc";

    struct Home(tempfile::TempDir);

    impl Home {
        fn put(&self, file: &str, text: &str) -> PathBuf {
            let to = self.0.path().join(file);
            std::fs::create_dir_all(to.parent().unwrap()).unwrap();
            std::fs::write(&to, text).unwrap();
            to
        }

        /// One that may be started, also where a file needs permission for that.
        fn program(&self, file: &str) -> PathBuf {
            let to = self.put(file, "MZ");
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&to, std::fs::Permissions::from_mode(0o755)).unwrap();
            }
            to
        }

        /// As on a computer where only this folder is in PATH.
        fn places(&self, path: &[&str]) -> Places {
            let top = self.0.path();
            let var = |name: &str| match name {
                "USERPROFILE" | "HOME" => Some(top.to_path_buf()),
                "APPDATA" => Some(top.join("roaming")),
                "LOCALAPPDATA" => Some(top.join("local")),
                "ProgramFiles" => Some(top.join("programs")),
                "XDG_DATA_HOME" => Some(top.join("data")),
                "PREFIX" => Some(top.join("prefix")),
                _ => None,
            };
            places(path.iter().map(|p| top.join(p)).collect(), var)
        }

        fn find(&self, kind: AgentKind, path: &[&str]) -> Option<PathBuf> {
            let found = look(&self.places(path), kind)?;
            Some(std::fs::canonicalize(found).unwrap())
        }

        #[cfg(windows)]
        fn old_script(&self) -> bool {
            old_script(&self.places(&[]))
        }

        #[cfg(windows)]
        fn is(&self, kind: AgentKind, path: &[&str], file: &Path) {
            let real = std::fs::canonicalize(file).unwrap();
            assert_eq!(self.find(kind, path), Some(real));
        }
    }

    fn home() -> Home {
        Home(tempfile::tempdir().unwrap())
    }

    #[cfg(windows)]
    #[test]
    fn broken_cli_files_do_not_hide_an_installation() {
        for (kind, name, fallback) in [
            (Claude, "claude.exe", ".local/bin"),
            (Codex, "codex.exe", "local/Programs/OpenAI/Codex/bin"),
        ] {
            let h = home();
            h.put(&format!("empty/{name}"), "");
            h.put(&format!("text/{name}"), "unfinished installation");
            let path = ["empty", "text"];
            assert_eq!(h.find(kind, &path), None);
            let cli = h.put(&format!("{fallback}/{name}"), "MZ");
            h.is(kind, &path, &cli);
            let first = h.put(&format!("empty/{name}"), "MZ");
            h.is(kind, &path, &first);
        }
    }

    #[cfg(windows)]
    #[test]
    fn an_old_claude_from_npm_is_told_apart_from_none() {
        let h = home();
        assert!(!h.old_script());
        h.put(
            "roaming/npm/claude.cmd",
            "@ECHO off\r\nnode \"%~dp0\\node_modules\\@anthropic-ai\\claude-code\\cli.js\" %*\r\n",
        );
        h.put(
            &format!("roaming/npm/{CLAUDE}/cli.js"),
            "#!/usr/bin/env node",
        );
        assert_eq!(h.find(Claude, &[]), None);
        assert!(h.old_script());
    }

    #[cfg(windows)]
    #[test]
    fn an_old_claude_from_pnpm_or_yarn_is_told_apart_from_none() {
        let its = "node_modules/@anthropic-ai/claude-code/cli.js";
        for (shim, top) in [
            // pnpm up to 10, one with `global-dir` elsewhere, and 11.
            ("local/pnpm/claude.cmd", "local/pnpm/global/5"),
            ("local/pnpm/claude.cmd", "elsewhere/5"),
            ("local/pnpm/bin/claude.cmd", "local/pnpm/global/v11/1a2b"),
            ("data/pnpm/claude.cmd", "data/pnpm/global/5"),
            ("local/Yarn/bin/claude.cmd", "local/Yarn/Data/global"),
            ("prefix/bin/claude.cmd", "local/Yarn/Data/global"),
        ] {
            let h = home();
            assert!(!h.old_script());
            let script = h.put(&format!("{top}/{its}"), "#!/usr/bin/env node");
            let up = "..\\".repeat(shim.matches('/').count());
            let named = format!("{top}/{its}").replace('/', "\\");
            h.put(shim, &format!("@node \"%~dp0\\{up}{named}\" %*\r\n"));
            assert_eq!(h.find(Claude, &[]), None, "{shim}");
            assert!(h.old_script(), "{shim} to {top}");
            // A launcher of something that is gone is no installation.
            std::fs::remove_file(script).unwrap();
            assert!(!h.old_script(), "{shim} to nothing");
        }
    }

    /// Where the documentation of pnpm and Yarn 1 says that commands go, on this system.
    #[test]
    fn the_folders_of_pnpm_and_yarn() {
        let (pnpm, name) = if cfg!(windows) {
            ("local/pnpm", "claude.exe")
        } else if cfg!(target_os = "macos") {
            ("Library/pnpm", "claude")
        } else {
            (".local/share/pnpm", "claude")
        };
        let yarn = if cfg!(windows) {
            "local/Yarn/Data"
        } else {
            ".config/yarn"
        };
        for place in [
            pnpm,
            &format!("{pnpm}/bin"),
            "data/pnpm",
            "data/pnpm/bin",
            ".yarn/bin",
            &format!("{yarn}/global/node_modules/.bin"),
        ] {
            let h = home();
            let exe = h.program(&format!("{place}/{name}"));
            let real = std::fs::canonicalize(exe).unwrap();
            assert_eq!(h.find(Claude, &[]), Some(real), "{place}");
        }
    }

    /// With another folder for commands (`global-bin-dir`, `yarn config set prefix`) only the package itself is found.
    #[test]
    fn the_packages_of_pnpm_and_yarn_without_their_commands() {
        let name = if cfg!(windows) {
            "claude.exe"
        } else {
            "claude"
        };
        let its = format!("node_modules/@anthropic-ai/claude-code/bin/{name}");
        let h = home();
        // Each next one comes before those that are there already.
        for top in [
            "data/pnpm/global/4",
            "data/pnpm/global/5",
            "data/pnpm/global/10",
            "data/pnpm/global/v11/1a2b",
        ] {
            let exe = h.program(&format!("{top}/{its}"));
            let real = std::fs::canonicalize(exe).unwrap();
            assert_eq!(h.find(Claude, &[]), Some(real), "{top}");
        }
        let yarn = if cfg!(windows) {
            "local/Yarn/Data/global"
        } else {
            "data/yarn/global"
        };
        let h = home();
        let exe = h.program(&format!("{yarn}/{its}"));
        let real = std::fs::canonicalize(exe).unwrap();
        assert_eq!(h.find(Claude, &[]), Some(real));
    }

    #[cfg(windows)]
    #[test]
    fn codex_uses_the_cli_install_even_when_chatgpt_is_there() {
        let h = home();
        h.put("local/Programs/ChatGPT/ChatGPT.exe", "MZ");
        h.put("local/Programs/ChatGPT/resources/codex.exe", "MZ");
        assert_eq!(h.find(Codex, &[]), None);
        let cli = h.put("local/Programs/OpenAI/Codex/bin/codex.exe", "MZ");
        h.is(Codex, &[], &cli);
    }

    /// Such as one that came out of an archive without its marks.
    #[cfg(unix)]
    #[test]
    fn an_agent_skips_a_non_executable_first_copy() {
        use std::os::unix::fs::PermissionsExt;
        let h = home();
        let stale = h.put("stale/codex", "unfinished");
        let valid = h.put("tools/codex", "fixture");
        std::fs::set_permissions(stale, std::fs::Permissions::from_mode(0o644)).unwrap();
        std::fs::set_permissions(&valid, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(
            h.find(Codex, &["stale", "tools"]),
            Some(valid.canonicalize().unwrap())
        );
    }

    /// Where nvm, fnm, mise and asdf put commands, when nothing says it in PATH.
    #[cfg(unix)]
    #[test]
    fn the_folders_of_version_managers() {
        for place in [
            ".nvm/versions/node/v20.1.0/bin",
            ".local/share/fnm/aliases/default/bin",
            ".local/share/mise/shims",
            ".asdf/shims",
            ".npm-global/bin",
        ] {
            let h = home();
            for (kind, name) in [(Claude, "claude"), (Codex, "codex")] {
                let real = h.program(&format!("{place}/{name}")).canonicalize();
                assert_eq!(h.find(kind, &[]), real.ok(), "{place}");
            }
        }
    }

    #[test]
    fn nothing_is_nothing() {
        let h = home();
        h.put("bin/claude.cmd", "@echo off\r\nvolta run claude %*\r\n");
        h.put(
            "bin/codex.cmd",
            "\"%~dp0\\node_modules\\@openai\\codex\\bin\\codex.js\"",
        );
        assert_eq!(h.find(Claude, &["bin"]), None);
        assert_eq!(h.find(Codex, &["bin"]), None);
    }

    #[cfg(windows)]
    #[test]
    fn the_places_of_winget_scoop_and_the_own_installers() {
        for place in [
            ".local/bin",
            "local/Microsoft/WinGet/Links",
            "programs/WinGet/Links",
            "scoop/shims",
        ] {
            for (kind, name) in [(Claude, "claude.exe"), (Codex, "codex.exe")] {
                let h = home();
                let exe = h.put(&format!("{place}/{name}"), "MZ");
                h.is(kind, &[], &exe);
            }
        }
    }

    #[cfg(windows)]
    #[test]
    fn npm_with_a_folder_of_its_own() {
        let h = home();
        h.put("my npm/claude.cmd", "@ECHO off\r\nCALL :find_dp0\r\n\"%dp0%\\node_modules\\@anthropic-ai\\claude-code\\bin\\claude.exe\"   %*\r\n");
        let exe = h.put(&format!("my npm/{CLAUDE}/bin/claude.exe"), "MZ");
        h.is(Claude, &["my npm"], &exe);
        let codex = h.put(
            &format!("my npm/{CODEX}/node_modules/@openai/codex-win32-x64/{VENDOR}/bin/codex.exe"),
            "MZ",
        );
        h.is(Codex, &["my npm"], &codex);
    }

    /// Seen on a clean Windows with 0.50.0 of npm: Savrion said that Codex isn't installed, and not that it's too old.
    #[cfg(windows)]
    #[test]
    fn an_old_codex_has_its_program_in_the_package_itself() {
        let h = home();
        h.put(
            "my npm/codex.cmd",
            "\"%dp0%\\node_modules\\@openai\\codex\\bin\\codex.js\" %*\r\n",
        );
        h.put(&format!("my npm/{CODEX}/bin/codex.js"), "");
        let codex = h.put(&format!("my npm/{CODEX}/{VENDOR}/codex/codex.exe"), "MZ");
        h.is(Codex, &["my npm"], &codex);
        // A newer one in its own package goes first.
        let new = h.put(
            &format!("my npm/{CODEX}/node_modules/@openai/codex-win32-x64/{VENDOR}/bin/codex.exe"),
            "MZ",
        );
        h.is(Codex, &["my npm"], &new);
    }

    /// Without the script of its package there is only a start in JavaScript. The program is in a package next to it.
    #[cfg(windows)]
    #[test]
    fn opencode_is_in_the_package_of_this_system() {
        let h = home();
        h.put(
            "my npm/opencode.cmd",
            "\"%dp0%\\node_modules\\opencode-ai\\bin\\opencode\"   %*\r\n",
        );
        h.put(
            "my npm/node_modules/opencode-ai/bin/opencode",
            "#!/usr/bin/env node",
        );
        let exe = h.put(
            "my npm/node_modules/opencode-ai/node_modules/opencode-windows-x64/bin/opencode.exe",
            "MZ",
        );
        h.is(AgentKind::OpenCode, &["my npm"], &exe);
    }

    /// pnpm doesn't run the script of Claude's package, so `bin/claude.exe` is only a text.
    #[cfg(windows)]
    #[test]
    fn pnpm_also_when_it_ran_no_scripts() {
        let h = home();
        let cmd = |to: &str| {
            format!(
                "@SETLOCAL\r\n@IF NOT DEFINED NODE_PATH (\r\n  @SET \"NODE_PATH=C:\\x\\node_modules\"\r\n)\r\n\
                 @IF EXIST \"%~dp0\\node.exe\" (\r\n  \"%~dp0\\node.exe\"  \"%~dp0\\{to}\" %*\r\n)\r\n"
            )
        };
        h.put("local/pnpm/node.exe", "MZ");
        h.put(
            "local/pnpm/claude.cmd",
            &cmd(r"global\5\node_modules\@anthropic-ai\claude-code\bin\claude.exe"),
        );
        let top = "local/pnpm/global/5/node_modules";
        h.put(
            &format!("{top}/@anthropic-ai/claude-code/bin/claude.exe"),
            "echo not here",
        );
        let exe = h.put(
            &format!("{top}/@anthropic-ai/claude-code-win32-x64/claude.exe"),
            "MZ",
        );
        h.is(Claude, &[], &exe);

        h.put(
            "local/pnpm/codex.cmd",
            &cmd(r"global\5\node_modules\@openai\codex\bin\codex.js"),
        );
        h.put(&format!("{top}/@openai/codex/bin/codex.js"), "");
        let exe = h.put(
            &format!("{top}/@openai/codex-win32-x64/{VENDOR}/codex/codex.exe"),
            "MZ",
        );
        h.is(Codex, &[], &exe);
    }

    #[cfg(windows)]
    #[test]
    fn yarn_goes_from_one_cmd_to_the_next() {
        let h = home();
        h.put(
            "local/Yarn/bin/claude.cmd",
            "@\"%~dp0\\..\\Data\\global\\node_modules\\.bin\\claude.cmd\"   %*\r\n",
        );
        h.put(
            "local/Yarn/Data/global/node_modules/.bin/claude.cmd",
            "@\"%~dp0\\..\\@anthropic-ai\\claude-code\\bin\\claude.exe\"   %*\r\n",
        );
        let exe = h.put(
            &format!("local/Yarn/Data/global/{CLAUDE}/bin/claude.exe"),
            "MZ",
        );
        h.is(Claude, &["local/Yarn/bin"], &exe);
        // One that starts itself never ends.
        h.put("round/codex.cmd", "@\"%~dp0\\..\\round\\x.cmd\"");
        h.put("round/x.cmd", "@\"%~dp0\\codex.cmd\"");
        assert_eq!(h.find(Codex, &["round"]), None);
    }

    #[cfg(windows)]
    #[test]
    fn volta_and_bun_by_their_packages() {
        let h = home();
        h.put(
            "local/Volta/bin/claude.cmd",
            "@echo off\r\nvolta run claude %*\r\n",
        );
        let exe = h.put(
            &format!(
                "local/Volta/tools/image/packages/@anthropic-ai/claude-code/{CLAUDE}/bin/claude.exe"
            ),
            "MZ",
        );
        h.is(Claude, &["local/Volta/bin"], &exe);
        let exe = h.put(
            &format!(
                ".bun/install/global/node_modules/@openai/codex-win32-x64/{VENDOR}/bin/codex.exe"
            ),
            "MZ",
        );
        h.put(&format!(".bun/install/global/{CODEX}/package.json"), "{}");
        h.is(Codex, &[], &exe);
    }

    /// A package that is installed in a project is of the project, and an agent can change it.
    #[cfg(windows)]
    #[test]
    fn never_one_of_a_project() {
        let h = home();
        h.put(
            "bin/claude.cmd",
            "@\"%~dp0\\..\\project\\node_modules\\@anthropic-ai\\claude-code\\bin\\claude.exe\" %*",
        );
        let exe = h.put(&format!("project/{CLAUDE}/bin/claude.exe"), "MZ");
        h.put("project/codex.exe", "MZ");
        h.is(Claude, &["bin"], &exe);
        computer::keep_out(&h.0.path().join("project"));
        assert_eq!(h.find(Claude, &["bin"]), None);
        assert_eq!(h.find(Codex, &["project"]), None);
        let good = h.put("local/Microsoft/WinGet/Links/codex.exe", "MZ");
        h.is(Codex, &["project"], &good);
    }
}
