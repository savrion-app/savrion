//! The editors for code on this computer. Their installers put them in different places, and not all of them in `PATH`.
//! The page only knows an editor by its id, so it can never name a program.

#[cfg(windows)]
use crate::files::plain;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

#[cfg(unix)]
#[path = "editors_unix.rs"]
mod unix;
#[cfg(unix)]
pub use unix::as_text;

#[derive(Debug, Clone, PartialEq)]
pub struct Editor {
    pub id: &'static str,
    pub name: &'static str,
    pub program: PathBuf,
    /// It opens whole projects too, and those can run something.
    ide: bool,
}

/// Where programs are put: for this user, and for everyone.
pub struct Places {
    /// The folders of `PATH`.
    path: Vec<PathBuf>,
    #[cfg(windows)]
    local: Option<PathBuf>,
    #[cfg(windows)]
    shared: Vec<PathBuf>,
    #[cfg(unix)]
    home: Option<PathBuf>,
}

impl Places {
    pub fn here() -> Self {
        // Also one that was installed while this window was open.
        computer::refresh();
        Self::of(|name| std::env::var_os(name))
    }

    /// Only folders given in full, so never the folder that happens to be current.
    fn of(var: impl Fn(&str) -> Option<OsString>) -> Self {
        let folder = |name: &str| var(name).map(PathBuf::from).filter(|f| f.is_absolute());
        let path = var("PATH").unwrap_or_default();
        #[cfg(windows)]
        let mut shared: Vec<PathBuf> = ["ProgramFiles", "ProgramW6432", "ProgramFiles(x86)"]
            .iter()
            .filter_map(|n| folder(n))
            .collect();
        #[cfg(windows)]
        shared.dedup();
        Self {
            path: std::env::split_paths(&path)
                .filter(|f| f.is_absolute())
                .collect(),
            #[cfg(windows)]
            local: folder("LOCALAPPDATA"),
            #[cfg(windows)]
            shared,
            #[cfg(unix)]
            home: folder("HOME"),
        }
    }
}

/// Id, name, the command in `PATH`, and where it is from the folder that holds programs. VS Code and its kind start with
/// a `.cmd`, which hands the file to the window that is open already.
type Known = (
    &'static str,
    &'static str,
    &'static str,
    &'static [&'static str],
);
const KNOWN: &[Known] = &[
    (
        "vscode",
        "VS Code",
        "code",
        &["Microsoft VS Code/bin/code.cmd"],
    ),
    (
        "cursor",
        "Cursor",
        "cursor",
        &[
            "cursor/resources/app/bin/cursor.cmd",
            "cursor/resources/app/bin/code.cmd",
        ],
    ),
    (
        "windsurf",
        "Windsurf",
        "windsurf",
        &["Windsurf/bin/windsurf.cmd"],
    ),
    (
        "insiders",
        "VS Code Insiders",
        "code-insiders",
        &["Microsoft VS Code Insiders/bin/code-insiders.cmd"],
    ),
    (
        "vscodium",
        "VSCodium",
        "codium",
        &["VSCodium/bin/codium.cmd"],
    ),
    ("zed", "Zed", "zed", &["Zed/bin/zed.exe"]),
    (
        "sublime",
        "Sublime Text",
        "subl",
        &["Sublime Text/subl.exe", "Sublime Text 3/subl.exe"],
    ),
    (
        "notepad++",
        "Notepad++",
        "notepad++",
        &["Notepad++/notepad++.exe"],
    ),
];

/// The programs of JetBrains. Each has its own folder with the version in its name, or a small `.cmd` of their Toolbox.
const JETBRAINS: &[(&str, &str, &str)] = &[
    ("idea", "IntelliJ IDEA", "idea"),
    ("webstorm", "WebStorm", "webstorm"),
    ("pycharm", "PyCharm", "pycharm"),
    ("phpstorm", "PhpStorm", "phpstorm"),
    ("rider", "Rider", "rider"),
    ("goland", "GoLand", "goland"),
    ("clion", "CLion", "clion"),
    ("rubymine", "RubyMine", "rubymine"),
    ("rustrover", "RustRover", "rustrover"),
];

/// Every editor that is here. The first one is used until the user chooses.
#[cfg(unix)]
pub fn all(places: &Places) -> Vec<Editor> {
    let mac = cfg!(target_os = "macos");
    unix::all(mac, &places.path, places.home.as_deref(), Path::new("/"))
}

/// Every editor that is here. The first one is used until the user chooses.
#[cfg(windows)]
pub fn all(places: &Places) -> Vec<Editor> {
    let mut bases: Vec<PathBuf> = places.local.iter().map(|l| l.join("Programs")).collect();
    bases.extend(places.shared.iter().cloned());
    let in_path = |name: &str| {
        places.path.iter().find_map(|f| {
            [".cmd", ".exe", ""]
                .iter()
                .map(|ext| f.join(format!("{name}{ext}")))
                .find(|p| p.is_file())
        })
    };
    let mut out = vec![];
    for &(id, name, command, usual) in KNOWN {
        let usual = || {
            bases
                .iter()
                .flat_map(|b| usual.iter().map(|u| b.join(u)))
                .find(|p| p.is_file())
        };
        if let Some(program) = in_path(command).or_else(usual) {
            out.push(Editor {
                id,
                name,
                program: plain(&program),
                ide: false,
            });
        }
    }
    if let Some(program) = visual_studio(&places.shared) {
        out.push(Editor {
            id: "visualstudio",
            name: "Visual Studio",
            program,
            ide: true,
        });
    }
    for &(id, name, file) in JETBRAINS {
        let toolbox = places
            .local
            .iter()
            .map(|l| l.join(format!("JetBrains/Toolbox/scripts/{file}.cmd")))
            .find(|p| p.is_file());
        let installed = || {
            let holders = bases
                .iter()
                .cloned()
                .chain(bases.iter().map(|b| b.join("JetBrains")));
            holders
                .flat_map(|h| newest_first(&h))
                .map(|f| f.join(format!("bin/{file}64.exe")))
                .find(|p| p.is_file())
        };
        if let Some(program) = toolbox.or_else(installed) {
            out.push(Editor {
                id,
                name,
                program,
                ide: true,
            });
        }
    }
    out
}

#[cfg(windows)]
/// `Microsoft Visual Studio/2022/Community/Common7/IDE/devenv.exe`, the newest year first.
fn visual_studio(shared: &[PathBuf]) -> Option<PathBuf> {
    shared
        .iter()
        .flat_map(|s| newest_first(&s.join("Microsoft Visual Studio")))
        .flat_map(|year| newest_first(&year))
        .map(|kind| kind.join("Common7/IDE/devenv.exe"))
        .find(|p| p.is_file())
}

/// The folders in a folder, by the numbers in their names: 2025.10 comes before 2025.9.
fn newest_first(folder: &Path) -> Vec<PathBuf> {
    let read = std::fs::read_dir(folder).into_iter().flatten().flatten();
    let mut all: Vec<(Vec<u32>, PathBuf)> = read
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let numbers = name.split(|c: char| !c.is_ascii_digit());
            (numbers.filter_map(|n| n.parse().ok()).collect(), e.path())
        })
        .collect();
    all.sort();
    all.into_iter().rev().map(|(_, p)| p).collect()
}

/// The one the user chose, or the first when that one is gone or nothing was chosen.
pub fn chosen(all: Vec<Editor>, id: Option<&str>) -> Option<Editor> {
    let at = all.iter().position(|e| Some(e.id) == id).unwrap_or(0);
    all.into_iter().nth(at)
}

/// Where in a file to open it: a line and maybe a column, both counted from 1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct At {
    pub line: u32,
    pub column: Option<u32>,
}

impl At {
    /// Nothing below 1, because editors read a 0 differently or not at all. A column only with a line.
    pub fn new(line: Option<u32>, column: Option<u32>) -> Option<Self> {
        Some(Self {
            line: line.filter(|l| *l > 0)?,
            column: column.filter(|c| *c > 0),
        })
    }
    /// `file:12` or `file:12:3`, as VS Code's `--goto`, Zed and Sublime Text read it.
    fn after(self, file: &Path) -> OsString {
        let mut s = file.as_os_str().to_owned();
        s.push(format!(":{}", self.line));
        if let Some(c) = self.column {
            s.push(format!(":{c}"));
        }
        s
    }
}

impl Editor {
    /// Opens a file, at a line when one is given and the editor can go there. The path is a whole one, so it can't be
    /// read as an option.
    pub fn command(&self, file: &Path, at: Option<At>) -> Option<std::process::Command> {
        if !file.is_absolute() || (self.ide && is_project(file)) {
            return None;
        }
        let (program, args) = (self.program.clone(), self.args(file, at));
        #[cfg(unix)]
        let (program, args) = match self.program.extension().is_some_and(|e| e == "app") {
            true => unix::opened(&self.program, args),
            false => (program, args),
        };
        let mut c = crate::hidden::command(program);
        c.args(args);
        Some(c)
    }

    fn args(&self, file: &Path, at: Option<At>) -> Vec<OsString> {
        let name = self.program.to_string_lossy().to_ascii_lowercase();
        let plain = || vec![file.as_os_str().to_owned()];
        match (self.id, at) {
            // In the window that is open, instead of a new one for every file. It has no way to go to a line from
            // outside that doesn't run a command in it, so only the file.
            ("visualstudio", _) => vec!["/Edit".into(), file.into()],
            ("zed" | "sublime", Some(at)) => vec![at.after(file)],
            ("notepad++", Some(at)) => {
                let mut out = vec![OsString::from(format!("-n{}", at.line))];
                out.extend(at.column.map(|c| OsString::from(format!("-c{c}"))));
                out.push(file.into());
                out
            }
            ("sublime" | "notepad++" | "zed", None) => plain(),
            // JetBrains.
            (_, Some(at)) if self.ide => {
                let mut out: Vec<OsString> = vec!["--line".into(), at.line.to_string().into()];
                if let Some(c) = at.column {
                    out.extend(["--column".into(), c.to_string().into()]);
                }
                out.push(file.into());
                out
            }
            _ if self.ide => plain(),
            // The programs of VS Code itself. The path is a whole one, so after `--goto` it can't be an option either.
            (_, Some(at)) if self.vs_code(&name) => vec!["--goto".into(), at.after(file)],
            _ if self.vs_code(&name) => vec!["--".into(), file.into()],
            _ => plain(),
        }
    }
}

impl Editor {
    /// VS Code and its kind. On Windows by their `.cmd` or `.exe`; elsewhere their command is a script without an
    /// extension (`/usr/bin/code`), so by id.
    fn vs_code(&self, name: &str) -> bool {
        name.ends_with(".cmd")
            || name.ends_with(".exe")
            || (cfg!(not(windows))
                && matches!(
                    self.id,
                    "vscode" | "cursor" | "windsurf" | "insiders" | "vscodium"
                ))
    }
}

/// Visual Studio and JetBrains open these as a whole project, which can run what stands in it. An agent wrote it, so
/// only as text.
fn is_project(file: &Path) -> bool {
    let name = file
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase();
    let kind = name.rsplit('.').next().unwrap_or_default();
    kind.ends_with("proj")
        || [
            "sln", "slnx", "slnf", "props", "targets", "iml", "ipr", "gradle", "sbt",
        ]
        .contains(&kind)
        || [
            "pom.xml",
            "build.gradle.kts",
            "settings.gradle.kts",
            "cargo.toml",
            "cmakelists.txt",
        ]
        .contains(&name.as_str())
}

/// For the settings: id and name.
#[tauri::command]
pub async fn editors() -> Vec<(String, String)> {
    let read = || {
        let all = all(&Places::here());
        all.iter().map(|e| (e.id.into(), e.name.into())).collect()
    };
    tauri::async_runtime::spawn_blocking(read)
        .await
        .unwrap_or_default()
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::fs;

    fn put(top: &Path, file: &str) -> PathBuf {
        let p = top.join(file);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, b"").unwrap();
        p
    }
    fn places(top: &Path, path: &str) -> Places {
        let (top, path) = (top.to_path_buf(), path.to_owned());
        Places::of(move |name| match name {
            "PATH" => Some(path.clone().into()),
            "LOCALAPPDATA" => Some(top.join("local").into()),
            "ProgramFiles" => Some(top.join("programs").into()),
            _ => None,
        })
    }
    fn ids(all: &[Editor]) -> Vec<&str> {
        all.iter().map(|e| e.id).collect()
    }

    #[test]
    fn editors_are_found_without_path() {
        let top = tempfile::tempdir().unwrap();
        let top = top.path();
        assert_eq!(all(&places(top, "")), []);
        put(top, "local/Programs/cursor/resources/app/bin/cursor.cmd");
        put(top, "programs/Microsoft VS Code/bin/code.cmd");
        put(top, "programs/Notepad++/notepad++.exe");
        put(top, "programs/Sublime Text/subl.exe");
        put(top, "local/Programs/Zed/bin/zed.exe");
        put(
            top,
            "programs/Microsoft Visual Studio/2019/Community/Common7/IDE/devenv.exe",
        );
        let vs = put(
            top,
            "programs/Microsoft Visual Studio/2022/Professional/Common7/IDE/devenv.exe",
        );
        put(top, "programs/JetBrains/WebStorm 2025.9/bin/webstorm64.exe");
        let storm = put(
            top,
            "programs/JetBrains/WebStorm 2025.10/bin/webstorm64.exe",
        );
        put(top, "local/JetBrains/Toolbox/scripts/rider.cmd");
        let all = all(&places(top, ""));
        assert_eq!(
            ids(&all),
            [
                "vscode",
                "cursor",
                "zed",
                "sublime",
                "notepad++",
                "visualstudio",
                "webstorm",
                "rider"
            ]
        );
        let program = |id: &str| all.iter().find(|e| e.id == id).unwrap().program.clone();
        assert_eq!(program("visualstudio"), vs);
        assert_eq!(program("webstorm"), storm, "2025.10 is newer than 2025.9");
        // The choice counts, and when it's gone the first one does.
        assert_eq!(chosen(all.clone(), Some("zed")).unwrap().id, "zed");
        assert_eq!(chosen(all.clone(), Some("emacs")).unwrap().id, "vscode");
        assert_eq!(chosen(all, None).unwrap().id, "vscode");
    }

    #[test]
    fn a_relative_folder_in_path_never_counts() {
        let top = tempfile::tempdir().unwrap();
        let code = put(top.path(), "bin/code.cmd");
        let full = top.path().join("bin");
        let path = format!(".;bin;{}", full.display());
        assert_eq!(all(&places(top.path(), &path))[0].program, code);
        assert_eq!(all(&places(top.path(), ".;bin")), []);
    }

    #[test]
    fn a_project_never_opens_in_a_program_that_runs_it() {
        let e = |id, ide| Editor {
            id,
            name: "x",
            program: r"C:\x\x.exe".into(),
            ide,
        };
        for file in [
            r"C:\a\x.sln",
            r"C:\a\x.CSPROJ",
            r"C:\a\pom.xml",
            r"C:\a\build.gradle",
            r"C:\a\Directory.Build.props",
        ] {
            assert!(
                e("visualstudio", true)
                    .command(Path::new(file), None)
                    .is_none(),
                "{file}"
            );
            assert!(e("vscode", false).command(Path::new(file), None).is_some());
        }
        let c = e("visualstudio", true)
            .command(Path::new(r"C:\a\x.cs"), None)
            .unwrap();
        let args: Vec<_> = c.get_args().collect();
        assert_eq!(args, ["/Edit", r"C:\a\x.cs"]);
        assert!(
            e("vscode", false)
                .command(Path::new("x.ts"), None)
                .is_none()
        );
    }

    /// What each editor is given to open a file at a line. Only the arguments: nothing is started.
    #[test]
    fn each_editor_opens_at_the_line_its_own_way() {
        let e = |id, program: &str, ide| Editor {
            id,
            name: "x",
            program: program.into(),
            ide,
        };
        let file = Path::new(r"C:\a\src\x.ts");
        let args = |ed: &Editor, at| -> Vec<String> {
            ed.command(file, at)
                .unwrap()
                .get_args()
                .map(|a| a.to_string_lossy().into_owned())
                .collect()
        };
        let line = At::new(Some(12), None);
        let both = At::new(Some(12), Some(3));
        let code = e("vscode", r"C:\p\Microsoft VS Code\bin\code.cmd", false);
        let cursor = e("cursor", r"C:\p\cursor\cursor.exe", false);
        for ed in [&code, &cursor] {
            assert_eq!(args(ed, None), ["--", r"C:\a\src\x.ts"]);
            assert_eq!(args(ed, line), ["--goto", r"C:\a\src\x.ts:12"]);
            assert_eq!(args(ed, both), ["--goto", r"C:\a\src\x.ts:12:3"]);
        }
        let storm = e("webstorm", r"C:\p\WebStorm\bin\webstorm64.exe", true);
        assert_eq!(args(&storm, None), [r"C:\a\src\x.ts"]);
        assert_eq!(args(&storm, line), ["--line", "12", r"C:\a\src\x.ts"]);
        assert_eq!(
            args(&storm, both),
            ["--line", "12", "--column", "3", r"C:\a\src\x.ts"]
        );
        for id in ["zed", "sublime"] {
            let ed = e(id, r"C:\p\x.exe", false);
            assert_eq!(args(&ed, None), [r"C:\a\src\x.ts"]);
            assert_eq!(args(&ed, line), [r"C:\a\src\x.ts:12"]);
            assert_eq!(args(&ed, both), [r"C:\a\src\x.ts:12:3"]);
        }
        let npp = e("notepad++", r"C:\p\notepad++.exe", false);
        assert_eq!(args(&npp, None), [r"C:\a\src\x.ts"]);
        assert_eq!(args(&npp, both), ["-n12", "-c3", r"C:\a\src\x.ts"]);
        // Visual Studio can't be told a line from outside: only the file.
        let vs = e("visualstudio", r"C:\p\devenv.exe", true);
        assert_eq!(args(&vs, both), ["/Edit", r"C:\a\src\x.ts"]);
        // A program without a known way: only the file.
        assert_eq!(
            args(&e("vscode", r"C:\p\code", false), both),
            [r"C:\a\src\x.ts"]
        );
    }

    #[test]
    fn a_line_starts_at_one() {
        assert_eq!(At::new(None, Some(3)), None);
        assert_eq!(At::new(Some(0), Some(3)), None);
        assert_eq!(
            At::new(Some(7), Some(0)),
            Some(At {
                line: 7,
                column: None
            })
        );
    }
}
