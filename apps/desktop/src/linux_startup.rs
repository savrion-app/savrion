//! Per-user XDG autostart for a normally installed Linux binary, or for the file of an AppImage.
//! https://specifications.freedesktop.org/autostart/latest/
//! https://specifications.freedesktop.org/desktop-entry/latest/exec-variables.html

use super::{Kept, QUIET};
use std::fs;
use std::io::{self, ErrorKind, Read, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};
use std::path::{Component, Path, PathBuf};

const HEAD: &str = concat!(
    "[Desktop Entry]\nType=Application\nName=Savrion\n",
    "Terminal=false\nX-Savrion-Managed=true\nExec="
);
const OTHER: &str = "Check your desktop’s Startup Applications. Another entry is already there.";
const UNSAFE: &str = "Savrion can’t safely use this folder for sign-in.";

/// The folder with the settings of the user, and whether this is an AppImage. That one is a file that people move, so its entry
/// follows it.
struct Entry(PathBuf, bool);

#[derive(Clone, Copy)]
enum Use {
    Ancestor,
    Personal,
    Program,
}

fn current_user() -> u32 {
    // SAFETY: Linux geteuid has no arguments or preconditions.
    unsafe { libc::geteuid() }
}

/// Ubuntu gives each user a group of their own with the same number, and lets that group write in new files: also in an
/// AppImage that was just downloaded, and in its folder. Nobody else is in that group. Only for where an AppImage is: our own
/// entry and an installed program stay stricter.
fn mode_of(m: &fs::Metadata, image: bool) -> u32 {
    let own = image && m.uid() == m.gid() && m.uid() == current_user() && m.uid() != 0;
    if own { m.mode() & !0o020 } else { m.mode() }
}

fn trusted(user: u32, owner: u32, mode: u32, usage: Use) -> bool {
    // A sticky system directory such as /tmp protects its users' entries.
    // Check the owner of the next component before going any further.
    let system = owner == 0 && !matches!(usage, Use::Personal);
    let sticky = matches!(usage, Use::Ancestor) && mode & 0o1000 != 0;
    (owner == user || system) && (mode & 0o022 == 0 || sticky)
}

fn folders(path: &Path, config: Option<&Path>, create: bool, image: bool) -> io::Result<()> {
    if !path.is_absolute() || path.components().any(|c| c == Component::ParentDir) {
        return Err(io::Error::other(UNSAFE));
    }
    let user = current_user();
    for dir in path.ancestors().collect::<Vec<_>>().into_iter().rev() {
        let usage = if config.is_some_and(|p| dir.starts_with(p)) {
            Use::Personal
        } else if dir == path {
            Use::Program
        } else {
            Use::Ancestor
        };
        let m = match fs::symlink_metadata(dir) {
            Err(e) if create && e.kind() == ErrorKind::NotFound => {
                fs::DirBuilder::new().mode(0o700).create(dir)?;
                fs::symlink_metadata(dir)?
            }
            other => other?,
        };
        if !m.is_dir() || !trusted(user, m.uid(), mode_of(&m, image), usage) {
            return Err(io::Error::other(UNSAFE));
        }
    }
    Ok(())
}

fn config(xdg: Option<PathBuf>, home: Option<PathBuf>) -> Option<PathBuf> {
    xdg.filter(|p| p.is_absolute())
        .or_else(|| home.filter(|p| p.is_absolute()).map(|p| p.join(".config")))
}

pub(super) fn user() -> Option<Box<dyn Kept>> {
    // Sandboxed installations need a portal.
    if ["FLATPAK_ID", "SNAP"]
        .iter()
        .any(|key| std::env::var_os(key).is_some())
    {
        return None;
    }
    let var = |key: &str| std::env::var_os(key).map(PathBuf::from);
    let folder = config(var("XDG_CONFIG_HOME"), var("HOME"))?;
    Some(Box::new(Entry(folder, appimage().is_some())))
}

/// The file of the AppImage that this program runs from.
pub(super) fn appimage() -> Option<PathBuf> {
    let var = |key: &str| std::env::var_os(key).map(PathBuf::from);
    image(
        &std::env::current_exe().ok()?,
        var("APPIMAGE")?,
        &var("APPDIR")?,
    )
}

/// Only when this program is in its mount: a terminal that is an AppImage itself gives these words to all it starts.
fn image(exe: &Path, file: PathBuf, mount: &Path) -> Option<PathBuf> {
    (file.is_absolute() && file.is_file() && mount.is_absolute() && exe.starts_with(mount))
        .then_some(file)
}

// Only our exact quoted absolute command. Refuse paths needing a second layer of
// escaping or desktop field expansion. No shell, environment lookup or placeholders.
fn executable(line: &str) -> Option<&Path> {
    let path = line
        .strip_prefix('"')?
        .strip_suffix(&format!("\" {QUIET}"))?;
    (path.starts_with('/')
        && !path.contains("/.mount_")
        && !path.contains(['"', '\\', '$', '`', '%', '='])
        && !path.chars().any(char::is_control))
    .then(|| Path::new(path))
}

fn check_program(line: &str, image: bool) -> io::Result<()> {
    let path = executable(line).ok_or_else(|| {
        io::Error::other("Choose a permanent program folder with a simpler name.")
    })?;
    let parent = path.parent().ok_or_else(|| io::Error::other(UNSAFE))?;
    folders(parent, None, false, image)?;
    let m = fs::symlink_metadata(path)?;
    if !m.is_file()
        || m.mode() & 0o111 == 0
        || !trusted(current_user(), m.uid(), mode_of(&m, image), Use::Program)
    {
        return Err(io::Error::other(UNSAFE));
    }
    Ok(())
}

impl Entry {
    fn path(&self) -> PathBuf {
        self.0.join("autostart/dev.savrion.desktop")
    }

    fn folder(&self, create: bool) -> io::Result<()> {
        folders(&self.0.join("autostart"), Some(&self.0), create, false)
    }

    fn read(&self) -> io::Result<String> {
        self.folder(false)?;
        let path = self.path();
        let m = fs::symlink_metadata(&path)?;
        // A crash between publishing and unlinking the temporary name may have
        // left a second hard link. We only unlink our own name, never edit bytes.
        if !m.is_file() || !trusted(current_user(), m.uid(), m.mode(), Use::Personal) {
            return Err(io::Error::other(OTHER));
        }
        let f = fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(path)?;
        let opened = f.metadata()?;
        if (opened.dev(), opened.ino()) != (m.dev(), m.ino())
            || !trusted(current_user(), opened.uid(), opened.mode(), Use::Personal)
        {
            return Err(io::Error::other(OTHER));
        }
        // One executable path (Linux PATH_MAX) plus our short, fixed desktop entry.
        let mut text = String::new();
        f.take(8193).read_to_string(&mut text)?;
        text.strip_prefix(HEAD)
            .and_then(|s| s.strip_suffix('\n'))
            .filter(|s| text.len() <= 8192 && executable(s).is_some())
            .map(String::from)
            .ok_or_else(|| io::Error::other(OTHER))
    }

    fn write(&self, line: Option<&str>) -> io::Result<()> {
        if let Some(line) = line {
            check_program(line, self.1)?;
        }
        match self.read() {
            Ok(old) => match line {
                Some(s) if s == old => return Ok(()),
                // The AppImage was moved or has another name now. One that is still there keeps its entry.
                Some(_) if self.1 && executable(&old).is_some_and(|p| !p.exists()) => {
                    fs::remove_file(self.path())?;
                }
                Some(_) => return Err(io::Error::other(OTHER)),
                None => return fs::remove_file(self.path()),
            },
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
        let Some(line) = line else { return Ok(()) };
        self.folder(true)?;
        // Publish only a complete entry. A concurrent arrival wins and stays untouched.
        let path = self.path();
        let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
        let mut f = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&tmp)?;
        let result = writeln!(f, "{HEAD}{line}")
            .and_then(|_| f.sync_all())
            .and_then(|_| fs::hard_link(&tmp, &path));
        let removed = fs::remove_file(tmp);
        result.and(removed)
    }
}

impl Kept for Entry {
    fn line(&self) -> Option<String> {
        self.read().ok()
    }

    fn keep(&self, line: Option<&str>) -> Result<(), String> {
        self.write(line).map_err(|e| e.to_string())
    }

    fn refused(&self) -> bool {
        false
    }

    fn allow(&self) {}

    // A second copy or moved binary may not silently change a login entry. Only an AppImage follows its own file.
    fn follows_moves(&self) -> bool {
        self.1
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::startup::{follow, line, on, set};
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::{PermissionsExt, symlink};

    // Empty files stand in for the executable. Nothing here launches a program.
    fn program(dir: &Path) -> PathBuf {
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700)).unwrap();
        let exe = dir.join("Savrion café & apps/savrion");
        fs::DirBuilder::new()
            .mode(0o700)
            .create(exe.parent().unwrap())
            .unwrap();
        fs::write(&exe, "").unwrap();
        fs::set_permissions(&exe, fs::Permissions::from_mode(0o700)).unwrap();
        exe
    }

    #[test]
    fn only_trusted_owners_and_permissions() {
        let me = 1001;
        for usage in [Use::Ancestor, Use::Personal, Use::Program] {
            assert!(!trusted(me, 1002, 0o755, usage));
            assert!(!trusted(me, 1002, 0o1777, usage));
            assert!(!trusted(me, me, 0o720, usage));
            assert!(!trusted(me, 0, 0o777, usage));
            assert!(trusted(me, me, 0o700, usage));
        }
        assert!(trusted(me, 0, 0o1777, Use::Ancestor));
        assert!(trusted(me, 0, 0o755, Use::Program));
        assert!(!trusted(me, 0, 0o755, Use::Personal));
        for usage in [Use::Personal, Use::Program] {
            assert!(!trusted(me, me, 0o1777, usage));
            assert!(!trusted(me, 0, 0o1777, usage));
        }
    }

    #[test]
    fn writable_folders_and_entry_are_refused_in_place() {
        let dir = tempfile::tempdir().unwrap();
        let k = Entry(dir.path().join("config"), false);
        let exe = program(dir.path());
        set(&k, &exe, true).unwrap();
        let bytes = fs::read(k.path()).unwrap();
        for file in [k.0.clone(), k.0.join("autostart"), k.path()] {
            let original = fs::metadata(&file).unwrap().permissions();
            for mode in [0o770, 0o1777] {
                fs::set_permissions(&file, fs::Permissions::from_mode(mode)).unwrap();
                assert!(!on(&k));
                assert!(set(&k, &exe, true).is_err());
                assert!(set(&k, &exe, false).is_err());
                assert_eq!(fs::read(k.path()).unwrap(), bytes);
                assert_eq!(fs::metadata(&file).unwrap().mode() & 0o7777, mode);
            }
            fs::set_permissions(file, original).unwrap();
        }
    }

    #[test]
    fn login_cannot_target_a_replaceable_program() {
        let dir = tempfile::tempdir().unwrap();
        let k = Entry(dir.path().join("config"), false);
        let exe = program(dir.path());
        let link = dir.path().join("link");
        symlink(&exe, &link).unwrap();
        assert!(set(&k, &link, true).is_err());
        for file in [exe.as_path(), exe.parent().unwrap()] {
            fs::set_permissions(file, fs::Permissions::from_mode(0o777)).unwrap();
            assert!(set(&k, &exe, true).is_err());
            fs::set_permissions(file, fs::Permissions::from_mode(0o700)).unwrap();
        }
        fs::set_permissions(&exe, fs::Permissions::from_mode(0o600)).unwrap();
        assert!(set(&k, &exe, true).is_err());
        fs::set_permissions(&exe, fs::Permissions::from_mode(0o700)).unwrap();
        assert!(!k.0.exists());
        set(&k, &exe, true).unwrap();
        fs::remove_file(&exe).unwrap();
        set(&k, &exe, false).unwrap();
        assert!(!k.path().exists());
    }

    #[test]
    fn unsafe_xdg_root_does_not_redirect_or_fall_back_to_home() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path();
        let exe = program(home);
        let shared = home.join("shared");
        let link = home.join("alias");
        fs::create_dir(&shared).unwrap();
        fs::set_permissions(&shared, fs::Permissions::from_mode(0o777)).unwrap();
        symlink(&shared, &link).unwrap();
        let backtrack = home.join("missing/../elsewhere");
        for path in [shared.clone(), link, backtrack] {
            let entry = Entry(config(Some(path), Some(home.into())).unwrap(), false);
            assert!(set(&entry, &exe, true).is_err());
            assert!(set(&entry, &exe, false).is_err());
        }
        assert_eq!(fs::read_dir(shared).unwrap().count(), 0);
        assert!(!home.join(".config").exists());
        assert!(!home.join("missing").exists());
    }

    #[test]
    fn an_appimage_starts_by_its_own_file_and_is_followed() {
        let dir = tempfile::tempdir().unwrap();
        let k = Entry(dir.path().join("config"), true);
        let first = program(dir.path());
        // As a download has it on Ubuntu.
        fs::set_permissions(&first, fs::Permissions::from_mode(0o775)).unwrap();
        let m = fs::metadata(&first).unwrap();
        if m.uid() == m.gid() && m.uid() != 0 {
            assert!(set(&Entry(k.0.clone(), false), &first, true).is_err());
        } else {
            fs::set_permissions(&first, fs::Permissions::from_mode(0o755)).unwrap();
        }
        set(&k, &first, true).unwrap();
        assert_eq!(k.line().unwrap(), line(&first));
        // Another one leaves it alone while this one is there. When it was moved, the entry follows.
        let moved = dir.path().join("Savrion.AppImage");
        fs::copy(&first, &moved).unwrap();
        follow(&k, &moved);
        assert_eq!(k.line().unwrap(), line(&first));
        assert!(set(&k, &moved, true).is_err());
        fs::remove_file(&first).unwrap();
        follow(&k, &moved);
        assert_eq!(k.line().unwrap(), line(&moved));
        // Everybody can write in it: never.
        fs::set_permissions(&moved, fs::Permissions::from_mode(0o777)).unwrap();
        set(&k, &moved, false).unwrap();
        assert!(set(&k, &moved, true).is_err());
    }

    #[test]
    fn only_the_appimage_that_this_program_runs_from_counts() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("Savrion.AppImage");
        fs::write(&file, "").unwrap();
        let mount = Path::new("/tmp/.mount_Savrio1");
        let inside = mount.join("usr/lib/savrion/savrion");
        let of = |exe: &Path, file: &Path| image(exe, file.into(), mount);
        assert_eq!(of(&inside, &file), Some(file.clone()));
        // A terminal that is an AppImage started an installed Savrion.
        assert_eq!(of(Path::new("/opt/savrion/savrion"), &file), None);
        assert_eq!(of(&inside, Path::new("Savrion.AppImage")), None);
        assert_eq!(of(&inside, &dir.path().join("gone")), None);
    }

    #[test]
    fn config_is_absolute_and_per_user() {
        let home = || Some(PathBuf::from("/home/test"));
        let xdg = PathBuf::from("/example/config");
        assert_eq!(config(Some(xdg.clone()), home()), Some(xdg));
        for value in [None, Some("".into()), Some("relative".into())] {
            assert_eq!(
                config(value, home()).unwrap(),
                Path::new("/home/test/.config")
            );
        }
        assert!(config(None, Some("relative".into())).is_none());
        assert!(config(None, None).is_none());
    }

    #[test]
    fn an_explicit_choice_only_and_a_single_quoted_program() {
        let dir = tempfile::tempdir().unwrap();
        let k = Entry(dir.path().join("config"), false);
        let exe = program(dir.path());
        follow(&k, &exe);
        assert!(!on(&k));
        set(&k, &exe, false).unwrap();
        assert!(!k.0.exists());
        set(&k, &exe, true).unwrap();
        assert!(on(&k));
        let path = k.path();
        let exact = format!(
            "[Desktop Entry]\nType=Application\nName=Savrion\nTerminal=false\nX-Savrion-Managed=true\nExec=\"{}\" --tray\n",
            exe.display()
        );
        assert_eq!(fs::read_to_string(&path).unwrap(), exact);
        assert_eq!(fs::metadata(&path).unwrap().mode() & 0o077, 0);
        let other = dir.path().join("another");
        fs::hard_link(&exe, &other).unwrap();
        follow(&k, &other);
        assert_eq!(fs::read_to_string(&path).unwrap(), exact);
        set(&k, &exe, true).unwrap();
        assert!(set(&k, &other, true).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), exact);
        set(&k, &exe, false).unwrap();
        set(&k, &exe, false).unwrap();
        assert!(!on(&k));
        assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 0);
    }

    #[test]
    fn paths_cannot_add_fields_arguments_or_replacements() {
        let dir = tempfile::tempdir().unwrap();
        let k = Entry(dir.path().join("config"), false);
        for bad in [
            "relative",
            "/a\nExec=/other",
            "/x\r",
            "/app\" --other",
            "/%u",
            "/a=b",
            "/a\\b",
            "/a$b",
            "/a`b",
            "/tmp/.mount_test/usr/bin/savrion",
        ] {
            assert!(executable(&line(Path::new(bad))).is_none());
            assert!(set(&k, Path::new(bad), true).is_err(), "{bad:?}");
        }
        let bytes = std::ffi::OsStr::from_bytes(b"/bad\xff");
        assert!(set(&k, Path::new(bytes), true).is_err());
        assert!(!k.0.exists());
    }

    #[test]
    fn interrupted_publish_and_stale_temporary_file() {
        let dir = tempfile::tempdir().unwrap();
        let k = Entry(dir.path().join("config"), false);
        let exe = program(dir.path());
        set(&k, &exe, true).unwrap();
        let saved = fs::read(k.path()).unwrap();
        let tmp = k
            .path()
            .with_extension(format!("{}.tmp", std::process::id()));
        fs::hard_link(k.path(), &tmp).unwrap();
        assert!(on(&k));
        set(&k, &exe, false).unwrap();
        assert!(!on(&k));
        assert!(set(&k, &exe, true).is_err());
        assert_eq!(fs::read(tmp).unwrap(), saved);
        assert!(!k.path().exists());
    }

    #[test]
    fn desktop_overrides_and_foreign_files_survive() {
        let dir = tempfile::tempdir().unwrap();
        let k = Entry(dir.path().join("config"), false);
        let exe = program(dir.path());
        set(&k, &exe, true).unwrap();
        let line = fs::read_to_string(k.path()).unwrap();
        for other in [
            format!("{line}Hidden=true\n"),
            format!("{line}X-GNOME-Autostart-enabled=false\n"),
            format!("{line}Exec=/another\n"),
            "[Desktop Entry]\nExec=/unrelated\n".into(),
            "x".repeat(30_000),
        ] {
            fs::write(k.path(), &other).unwrap();
            assert!(!on(&k));
            follow(&k, &exe);
            assert!(set(&k, &exe, true).is_err());
            assert!(set(&k, &exe, false).is_err());
            assert_eq!(fs::read_to_string(k.path()).unwrap(), other);
        }
    }

    #[test]
    fn no_redirected_writes_or_deletion_of_a_link() {
        let dir = tempfile::tempdir().unwrap();
        let k = Entry(dir.path().join("config"), false);
        let exe = program(dir.path());
        let target = dir.path().join("elsewhere");
        fs::create_dir(&target).unwrap();
        fs::DirBuilder::new().mode(0o700).create(&k.0).unwrap();
        let parent = k.0.join("autostart");
        symlink(&target, &parent).unwrap();
        assert!(set(&k, &exe, true).is_err());
        assert_eq!(fs::read_dir(&target).unwrap().count(), 0);
        fs::remove_file(&parent).unwrap();
        fs::DirBuilder::new().mode(0o700).create(&parent).unwrap();
        let file = target.join("other");
        fs::write(&file, "keep me").unwrap();
        symlink(&file, k.path()).unwrap();
        assert!(set(&k, &exe, true).is_err());
        assert!(set(&k, &exe, false).is_err());
        assert!(k.path().is_symlink());
        assert_eq!(fs::read_to_string(file).unwrap(), "keep me");
    }
}
