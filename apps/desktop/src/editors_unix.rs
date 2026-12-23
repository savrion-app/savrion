//! Where editors are on a Mac and on Linux. An app that starts from the Dock or a menu has a short `PATH`, so most of them are
//! only found by their usual place.

use super::{Editor, JETBRAINS, KNOWN, newest_first};
use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// Id, the app, and the command inside it.
type InApp = (&'static str, &'static str, &'static [&'static str]);
const APPS: &[InApp] = &[
    (
        "vscode",
        "Visual Studio Code.app",
        &["Contents/Resources/app/bin/code"],
    ),
    (
        "cursor",
        "Cursor.app",
        &[
            "Contents/Resources/app/bin/cursor",
            "Contents/Resources/app/bin/code",
        ],
    ),
    (
        "windsurf",
        "Windsurf.app",
        &["Contents/Resources/app/bin/windsurf"],
    ),
    (
        "insiders",
        "Visual Studio Code - Insiders.app",
        &[
            "Contents/Resources/app/bin/code-insiders",
            "Contents/Resources/app/bin/code",
        ],
    ),
    (
        "vscodium",
        "VSCodium.app",
        &["Contents/Resources/app/bin/codium"],
    ),
    ("zed", "Zed.app", &["Contents/MacOS/cli"]),
    (
        "sublime",
        "Sublime Text.app",
        &["Contents/SharedSupport/bin/subl"],
    ),
];
/// The apps of JetBrains: the paid one and the free one, by the start of their names. Toolbox puts them in the same places.
const JET_APPS: &[(&str, &[&str])] = &[
    ("idea", &["IntelliJ IDEA"]),
    ("webstorm", &["WebStorm"]),
    ("pycharm", &["PyCharm"]),
    ("phpstorm", &["PhpStorm"]),
    ("rider", &["Rider", "JetBrains Rider"]),
    ("goland", &["GoLand"]),
    ("clion", &["CLion"]),
    ("rubymine", &["RubyMine"]),
    ("rustrover", &["RustRover"]),
];

/// The names of the editors as Flatpak has them. It makes a small program of each.
const FLATPAKS: &[(&str, &[&str])] = &[
    ("vscode", &["com.visualstudio.code"]),
    ("vscodium", &["com.vscodium.codium"]),
    ("zed", &["dev.zed.Zed"]),
    ("sublime", &["com.sublimetext.three"]),
    (
        "idea",
        &[
            "com.jetbrains.IntelliJ-IDEA-Ultimate",
            "com.jetbrains.IntelliJ-IDEA-Community",
        ],
    ),
    ("webstorm", &["com.jetbrains.WebStorm"]),
    (
        "pycharm",
        &[
            "com.jetbrains.PyCharm-Professional",
            "com.jetbrains.PyCharm-Community",
        ],
    ),
    ("phpstorm", &["com.jetbrains.PhpStorm"]),
    ("rider", &["com.jetbrains.Rider"]),
    ("goland", &["com.jetbrains.GoLand"]),
    ("clion", &["com.jetbrains.CLion"]),
    ("rubymine", &["com.jetbrains.RubyMine"]),
    ("rustrover", &["com.jetbrains.RustRover"]),
];

/// A file that this user may run.
fn runs(p: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

/// Every editor, in the order of the lists in editors.rs. `root` is `/` outside tests.
pub fn all(mac: bool, path: &[PathBuf], home: Option<&Path>, root: &Path) -> Vec<Editor> {
    let at_home = |p: &str| home.map(|h| h.join(p));
    let scripts = at_home(match mac {
        true => "Library/Application Support/JetBrains/Toolbox/scripts",
        false => ".local/share/JetBrains/Toolbox/scripts",
    });
    let mut folders = path.to_vec();
    let usual = match mac {
        true => &["opt/homebrew/bin", "usr/local/bin"][..],
        false => &["usr/local/bin", "usr/bin", "snap/bin"][..],
    };
    folders.extend(usual.iter().map(|p| root.join(p)));
    folders.extend(at_home(".local/bin"));
    folders.extend(scripts);
    let named = |name: &str| folders.iter().map(|f| f.join(name)).find(|p| runs(p));

    let apps: Vec<PathBuf> = [Some(root.join("Applications")), at_home("Applications")]
        .into_iter()
        .flatten()
        .collect();
    let exports: Vec<PathBuf> = [
        at_home(".local/share/flatpak/exports/bin"),
        Some(root.join("var/lib/flatpak/exports/bin")),
    ]
    .into_iter()
    .flatten()
    .collect();
    let flatpak = |id: &str| {
        let names = FLATPAKS.iter().find(|f| f.0 == id)?.1;
        exports
            .iter()
            .flat_map(|e| names.iter().map(|n| e.join(n)))
            .find(|p| runs(p))
    };
    let in_app = |id: &str| {
        let (_, app, inside) = APPS.iter().find(|a| a.0 == id)?;
        apps.iter()
            .flat_map(|a| inside.iter().map(move |i| a.join(app).join(i)))
            .find(|p| runs(p))
    };

    let mut out = vec![];
    for &(id, name, command, _) in KNOWN {
        // Arch and Nix call Zed `zeditor`, because `zed` is something else there.
        let command =
            || named(command).or_else(|| (id == "zed" && !mac).then(|| named("zeditor")).flatten());
        let found = match mac {
            true => in_app(id).or_else(command),
            false => command().or_else(|| flatpak(id)),
        };
        if let Some(program) = found {
            out.push(Editor {
                id,
                name,
                program,
                ide: false,
            });
        }
    }
    for &(id, name, file) in JETBRAINS {
        let program = named(file).or_else(|| match mac {
            true => jet_app(id, &apps),
            false => unpacked(file, root, home).or_else(|| flatpak(id)),
        });
        if let Some(program) = program {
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

/// `/Applications/PyCharm CE.app` or `~/Applications/WebStorm 2026.1.app`. The app itself: `open` starts it, or gives the
/// file to the one that runs.
fn jet_app(id: &str, places: &[PathBuf]) -> Option<PathBuf> {
    let names = JET_APPS.iter().find(|a| a.0 == id)?.1;
    places.iter().flat_map(|p| newest_first(p)).find(|app| {
        let name = app.file_name().unwrap_or_default().to_string_lossy();
        let Some(name) = name.strip_suffix(".app") else {
            return false;
        };
        // Not "Rider Helper" or another program that begins with the same word.
        names.iter().any(|n| {
            let rest = name.strip_prefix(n).map(str::trim);
            rest.is_some_and(|r| {
                let edition = [
                    "",
                    "CE",
                    "Ultimate",
                    "Community Edition",
                    "Professional Edition",
                ];
                edition.contains(&r) || r.starts_with(|c: char| c.is_ascii_digit())
            })
        })
    })
}

/// Where Toolbox puts them on Linux, and where people unpack them: `/opt/idea-IU-251.1/bin/idea.sh`.
fn unpacked(file: &str, root: &Path, home: Option<&Path>) -> Option<PathBuf> {
    let toolbox = home.map(|h| h.join(".local/share/JetBrains/Toolbox/apps"));
    toolbox
        .into_iter()
        .chain([root.join("opt")])
        .flat_map(|top| newest_first(&top))
        .flat_map(|f| [format!("bin/{file}"), format!("bin/{file}.sh")].map(|b| f.join(b)))
        .find(|p| runs(p))
}

/// What starts this app of a Mac: `open`, with its own arguments behind `--args`. `-n` asks for a new one, and those of
/// JetBrains give the file to the one that runs already.
pub fn opened(app: &Path, args: Vec<OsString>) -> (PathBuf, Vec<OsString>) {
    let mut all: Vec<OsString> = vec!["-na".into(), app.into(), "--args".into()];
    all.extend(args);
    ("/usr/bin/open".into(), all)
}

/// No editor was found: the text in what this system uses for plain text. It only shows it, also when the file is a program.
pub fn as_text(file: &Path) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        let mut c = crate::hidden::command("/usr/bin/open");
        let done = c.arg("-t").arg(file).status().map_err(|e| e.to_string())?;
        done.success().then_some(()).ok_or_else(|| "open".into())
    }
    #[cfg(not(target_os = "macos"))]
    {
        use gtk::gio::{self, prelude::*};
        // Never by the kind of the file itself: that of a script can be a program that runs it.
        let app = gio::AppInfo::default_for_type("text/plain", false).ok_or("no text editor")?;
        app.launch(&[gio::File::for_path(file)], None::<&gio::AppLaunchContext>)
            .map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editors::At;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    /// A pretend program that writes down what it was started with.
    fn put(top: &Path, file: &str) -> PathBuf {
        let p = top.join(file);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, "#!/bin/sh\nprintf '%s\\n' \"$@\" > \"$0.said\"\n").unwrap();
        fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
        p
    }
    fn ids(all: &[Editor]) -> Vec<&str> {
        all.iter().map(|e| e.id).collect()
    }

    #[test]
    fn the_apps_of_a_mac_are_found_without_path() {
        let dir = tempfile::tempdir().unwrap();
        let (root, home) = (dir.path().join("root"), dir.path().join("home"));
        let find = || all(true, &[], Some(&home), &root);
        assert_eq!(find(), []);
        let code = put(
            &root,
            "Applications/Visual Studio Code.app/Contents/Resources/app/bin/code",
        );
        put(
            &home,
            "Applications/Cursor.app/Contents/Resources/app/bin/cursor",
        );
        put(&root, "Applications/Zed.app/Contents/MacOS/cli");
        put(&root, "Applications/PyCharm CE.app/Contents/MacOS/pycharm");
        put(
            &home,
            "Applications/WebStorm 2025.9.app/Contents/MacOS/webstorm",
        );
        put(
            &home,
            "Applications/WebStorm 2025.10.app/Contents/MacOS/webstorm",
        );
        put(&root, "Applications/Rider Helper.app/Contents/MacOS/x");
        // Something with the name of a command that nobody may run isn't one.
        fs::create_dir_all(root.join("usr/local/bin")).unwrap();
        fs::write(root.join("usr/local/bin/subl"), "").unwrap();
        let found = find();
        assert_eq!(
            ids(&found),
            ["vscode", "cursor", "zed", "webstorm", "pycharm"]
        );
        assert_eq!(found[0].program, code);
        assert!(found[3].program.ends_with("WebStorm 2025.10.app"));
        // The app of JetBrains goes through `open`, at the right line.
        let c = found[3]
            .command(Path::new("/a/x.ts"), At::new(Some(12), Some(3)))
            .unwrap();
        let args: Vec<_> = c
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert_eq!(c.get_program(), "/usr/bin/open");
        assert_eq!(args[0], "-na");
        assert_eq!(
            args[2..],
            ["--args", "--line", "12", "--column", "3", "/a/x.ts"]
        );
        assert!(found[3].command(Path::new("/a/pom.xml"), None).is_none());
    }

    #[test]
    fn the_places_of_linux_are_found_without_path() {
        let dir = tempfile::tempdir().unwrap();
        let (root, home) = (dir.path().join("root"), dir.path().join("home"));
        let find = |path: &[PathBuf]| all(false, path, Some(&home), &root);
        assert_eq!(find(&[]), []);
        put(&root, "snap/bin/code");
        put(&root, "var/lib/flatpak/exports/bin/com.vscodium.codium");
        put(&home, ".local/bin/zeditor");
        put(&home, ".local/share/JetBrains/Toolbox/scripts/idea");
        put(&root, "opt/WebStorm-251.9/bin/webstorm.sh");
        let storm = put(&root, "opt/WebStorm-251.10/bin/webstorm.sh");
        let found = find(&[]);
        assert_eq!(
            ids(&found),
            ["vscode", "vscodium", "zed", "idea", "webstorm"]
        );
        assert_eq!(found[4].program, storm);
        // What is in PATH goes first.
        let own = put(dir.path(), "own/code");
        assert_eq!(find(&[dir.path().join("own")])[0].program, own);
    }

    /// Really started, with a name that a shell would read in another way.
    #[test]
    fn the_editor_gets_the_file_as_one_word() {
        let dir = tempfile::tempdir().unwrap();
        let program = put(dir.path(), "snap/bin/code");
        let editor = &all(false, &[], None, dir.path())[0];
        let file = dir.path().join("a $(b) 'c.ts");
        let mut c = editor.command(&file, At::new(Some(7), None)).unwrap();
        assert!(c.status().unwrap().success());
        let said = fs::read_to_string(program.with_file_name("code.said")).unwrap();
        assert_eq!(said, format!("--goto\n{}:7\n", file.display()));
    }

    /// Says on the page of the run what a real computer has. The machines of GitHub have changed what is on them before.
    #[test]
    fn what_this_computer_has_can_run() {
        let found = crate::editors::all(&crate::editors::Places::here());
        println!("editors here: {:?}", ids(&found));
        for e in found {
            assert!(e.program.exists(), "{e:?}");
        }
    }
}
