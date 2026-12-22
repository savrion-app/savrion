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
    let npm = places.folders.iter().map(|f| f.join("node_modules"));
    npm.chain(places.packages.iter().cloned())
        .map(|p| p.join(its))
        .any(|script| computer::allowed(&script) && script.is_file())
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
    add("folders", &var("PNPM_HOME"), &["", "bin"]);
    add("folders", &var("BUN_INSTALL"), &["bin"]);
    add("folders", &var("SCOOP"), &["shims"]);
    if !cfg!(windows) {
        let root = Some(PathBuf::from("/"));
        add("folders", &root, &["opt/homebrew/bin", "usr/local/bin"]);
        add(
            "folders",
            &home,
            &["Library/pnpm", ".local/share/pnpm", ".volta/bin"],
        );
    }
    // npm with a folder of its own (`npm config set prefix`) only shows in PATH, and so does nvm.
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
    add("packages", &local, &["Yarn/Data/global/node_modules"]);
    add("packages", &home, &[".bun/install/global/node_modules"]);
    add(
        "packages",
        &var("BUN_INSTALL"),
        &["install/global/node_modules"],
    );
    Places { folders, packages }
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
            && let Some(real) = behind(&folder.join(format!("{name}.cmd")), &exe, package, 0)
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

/// What a `.cmd` of an installer starts. They differ, but each names the file between quotes, from the folder of the
/// `.cmd` itself: `"%~dp0\global\5\node_modules\@openai\codex\bin\codex.js" %*`.
fn behind(cmd: &Path, exe: &str, package: &str, deep: u8) -> Option<PathBuf> {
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
    let named = text.lines().flat_map(|l| l.split('"').skip(1).step_by(2));
    named.filter_map(file).find_map(|f| {
        let name = f.file_name()?.to_string_lossy().to_lowercase();
        if name.ends_with(".cmd") && f != cmd {
            return behind(&f, exe, package, deep + 1);
        }
        // From the package itself, because `bin` can hold a text that only says how to install it.
        let its = Path::new(package);
        let top = f.ancestors().find(|a| a.ends_with(its));
        match top {
            Some(top) => in_package(top, exe),
            None => (name == *exe && is_program(&f)).then_some(f),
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
        for package in [inner.join(&name), scope.join(&name)] {
            places.push(package.join(exe));
            let target = match system {
                "win32" => format!("{long}-pc-windows-msvc"),
                "darwin" => format!("{long}-apple-darwin"),
                _ => format!("{long}-unknown-linux-musl"),
            };
            let vendor = package.join("vendor").join(target);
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
    let Ok(meta) = file.metadata() else {
        return false;
    };
    if !meta.is_file() || !computer::allowed(file) {
        return false;
    }
    #[cfg(target_os = "macos")]
    if !crate::mac_node::executable(file) {
        return false;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0 {
            return has_header(file);
        }
    }
    true
}

/// Not the text that Claude's package has in the place of its program until its own script ran.
fn is_program(file: &Path) -> bool {
    #[cfg(target_os = "macos")]
    if !crate::mac_node::executable(file) {
        return false;
    }
    has_header(file) && computer::allowed(file)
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

        /// As on a computer where only this folder is in PATH.
        fn find(&self, kind: AgentKind, path: &[&str]) -> Option<PathBuf> {
            let top = self.0.path();
            let var = |name: &str| match name {
                "USERPROFILE" | "HOME" => Some(top.to_path_buf()),
                "APPDATA" => Some(top.join("roaming")),
                "LOCALAPPDATA" => Some(top.join("local")),
                "ProgramFiles" => Some(top.join("programs")),
                _ => None,
            };
            let path = path.iter().map(|p| top.join(p)).collect();
            let found = look(&places(path, var), kind)?;
            Some(std::fs::canonicalize(found).unwrap())
        }

        #[cfg(windows)]
        fn old_script(&self) -> bool {
            let top = self.0.path();
            old_script(&places(vec![], |name| {
                (name == "APPDATA").then(|| top.join("roaming"))
            }))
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
    fn codex_uses_the_cli_install_even_when_chatgpt_is_there() {
        let h = home();
        h.put("local/Programs/ChatGPT/ChatGPT.exe", "MZ");
        h.put("local/Programs/ChatGPT/resources/codex.exe", "MZ");
        assert_eq!(h.find(Codex, &[]), None);
        let cli = h.put("local/Programs/OpenAI/Codex/bin/codex.exe", "MZ");
        h.is(Codex, &[], &cli);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn mac_agent_skips_a_non_executable_first_copy() {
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
