//! Putting a new version in place on macOS and Linux. Savrion fetches and checks it as on Windows (update.rs). Here it is
//! unpacked next to the installed copy and checked once more, while Savrion still runs. Then a helper, this same program
//! started with `--finish-update`, waits until Savrion is gone, swaps the new copy in and opens it again.
//!
//! - macOS: the `.app` bundle. Its ad-hoc signature must hold, and the quarantine flag goes from this copy only, as in
//!   packaging/mac/install.sh.
//! - Linux AppImage: the file, which keeps its mode and so `+x`.
//! - Linux .tar.gz: the whole folder. It must hold `savrion`, `savrion-engine`, `LICENSE.txt` and `third-party.txt`.
//!   `packaging/linux` sees to it that `savrion-dictation` is there too.
//! - The .deb: after Savrion is gone and with the user's password, root checks and installs it (update/deb.rs).
//! - Another system package, or a place this user can't write: Savrion only says where the new version is.
//!
//! The swap is one step where the system has one (`renamex_np` on macOS, `renameat2` on Linux). Elsewhere it is two
//! renames, and the old copy goes back when the second fails. If anything fails, the old version stays and opens again,
//! and its next start says that the new one couldn't be installed (`Kind::Install`).

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// The helper's argument. It must come first.
#[cfg_attr(not(unix), allow(dead_code))]
pub const FINISH: &str = "--finish-update";
/// The bundle in the macOS archive.
const APP: &str = "Savrion.app";
const ID: &str = "dev.savrion.desktop";
/// What a Linux folder holds next to `savrion`. A build of its own lacks the last two. `savrion-dictation` isn't asked for: without
/// it only the microphone is gone, and a later version that brings it in another way must still be able to come.
const MARKS: [&str; 3] = ["savrion-engine", "LICENSE.txt", "third-party.txt"];

/// How this copy was installed.
#[derive(Debug, Clone, PartialEq)]
pub enum Install {
    /// macOS: the `.app` bundle.
    Bundle(PathBuf),
    /// Linux: the AppImage file.
    AppImage(PathBuf),
    /// Linux: the folder of the .tar.gz.
    Folder(PathBuf),
    /// Linux: the program of the .deb, which dpkg lists. apt installs the new .deb, see update/deb.rs.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    Deb(PathBuf),
    /// A system package, or a place this user can't write. The user installs the new version.
    Package,
}

impl Install {
    pub fn target(&self) -> Option<&Path> {
        match self {
            Self::Bundle(p) | Self::AppImage(p) | Self::Folder(p) => Some(p),
            Self::Deb(_) | Self::Package => None,
        }
    }
}

/// This copy, or None when it is a build of its own.
#[cfg(unix)]
pub fn detect() -> Option<Install> {
    let exe = std::env::current_exe().ok()?;
    let env = |name: &str| std::env::var_os(name).map(PathBuf::from);
    let found = detect_with(
        cfg!(target_os = "macos"),
        &exe,
        env("APPIMAGE").as_deref(),
        env("APPDIR").as_deref(),
        writable,
    );
    #[cfg(target_os = "linux")]
    if found == Some(Install::Package) && super::deb::owned(Path::new(super::deb::INFO), &exe) {
        return Some(Install::Deb(exe));
    }
    found
}

#[cfg(unix)]
fn writable(path: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    std::ffi::CString::new(path.as_os_str().as_bytes())
        // SAFETY: the name ends with a 0.
        .is_ok_and(|name| unsafe { libc::access(name.as_ptr(), libc::W_OK) } == 0)
}

/// `exe`: this program. `appimage` and `appdir`: what the AppImage runtime set. Pure apart from looking at files.
pub fn detect_with(
    mac: bool,
    exe: &Path,
    appimage: Option<&Path>,
    appdir: Option<&Path>,
    writable: impl Fn(&Path) -> bool,
) -> Option<Install> {
    let can = |p: &Path| writable(p) && p.parent().is_some_and(&writable);
    if mac {
        let macos = exe.parent()?;
        let contents = macos.parent()?;
        let bundle = contents.parent()?;
        let ours = macos.file_name()? == "MacOS"
            && contents.file_name()? == "Contents"
            && bundle.extension()? == "app"
            && bundle.join("Contents/Info.plist").is_file();
        // Read-only places, such as a disk image or App Translocation, can't be updated in place.
        return ours.then(|| {
            if can(bundle) {
                Install::Bundle(bundle.to_owned())
            } else {
                Install::Package
            }
        });
    }
    // Only when this program runs from that AppImage: the variable alone could come from anywhere.
    if let (Some(file), Some(dir)) = (appimage, appdir)
        && file.is_absolute()
        && file.is_file()
        && exe.starts_with(dir)
    {
        return Some(if can(file) {
            Install::AppImage(file.to_owned())
        } else {
            Install::Package
        });
    }
    let folder = exe.parent()?;
    if exe.file_name()? != "savrion" || !folder.join(MARKS[0]).is_file() {
        return None;
    }
    let system = folder.starts_with("/usr") || folder.starts_with("/opt");
    let marked = MARKS.iter().all(|m| folder.join(m).is_file());
    if marked && !system && can(folder) {
        Some(Install::Folder(folder.to_owned()))
    } else if marked || system {
        Some(Install::Package)
    } else {
        None
    }
}

/// `.<name>.savrion-new` or `-old`, next to the target, so that a rename stays on the same disk.
fn beside(target: &Path, what: &str) -> Option<PathBuf> {
    let name = target.file_name()?.to_str()?;
    Some(target.parent()?.join(format!(".{name}.savrion-{what}")))
}

fn remove_any(path: &Path) -> io::Result<()> {
    match fs::symlink_metadata(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
        Ok(m) if m.is_dir() => fs::remove_dir_all(path),
        Ok(_) => fs::remove_file(path),
    }
}

fn real_dir(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.is_dir())
}

fn real_file(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.is_file())
}

fn said(text: impl Into<String>) -> io::Error {
    io::Error::other(text.into())
}

/// Where the new copy waits, and what it replaces.
#[derive(Debug, Clone, PartialEq)]
pub struct Staged {
    pub target: PathBuf,
    /// The new copy: what takes the place of `target`.
    pub new: PathBuf,
    /// Everything of this attempt, removed at the end.
    pub scratch: PathBuf,
}

/// Where the new copy of this install lies, once it was unpacked. None: nothing complete is there.
pub fn staged(install: &Install) -> Option<Staged> {
    let target = install.target()?.to_owned();
    let scratch = beside(&target, "new")?;
    let new = match install {
        Install::Bundle(_) => scratch.join(APP),
        Install::AppImage(_) => scratch.clone(),
        Install::Folder(_) => folder_root(&scratch)?,
        Install::Deb(_) | Install::Package => return None,
    };
    let whole = match install {
        Install::AppImage(_) => real_file(&new),
        Install::Folder(_) => {
            real_dir(&new)
                && ["savrion"]
                    .iter()
                    .chain(&MARKS)
                    .all(|m| real_file(&new.join(m)))
        }
        _ => real_dir(&new),
    };
    whole.then_some(Staged {
        target,
        new,
        scratch,
    })
}

/// The archive holds the files itself, or one folder with them.
fn folder_root(scratch: &Path) -> Option<PathBuf> {
    if real_file(&scratch.join("savrion")) {
        return Some(scratch.to_owned());
    }
    let mut inside = fs::read_dir(scratch).ok()?.flatten();
    let one = inside.next()?.path();
    (inside.next().is_none() && real_dir(&one)).then_some(one)
}

/// A value of an XML Info.plist.
fn plist_value<'a>(plist: &'a str, key: &str) -> Option<&'a str> {
    let after = &plist[plist.find(&format!("<key>{key}</key>"))?..];
    let start = after.find("<string>")? + "<string>".len();
    let end = after.find("</string>")?;
    (start <= end).then(|| after[start..end].trim())
}

/// Why a bundle with this Info.plist can't start on the macOS `has`. None: it can, or one of the two isn't known.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn too_old(plist: &str, has: &str) -> Option<String> {
    let numbers = |v: &str| {
        let mut n = v
            .split('.')
            .map(|p| p.parse::<u32>().ok())
            .collect::<Option<Vec<_>>>()?;
        n.resize(3, 0);
        Some(n)
    };
    let needs = plist_value(plist, "LSMinimumSystemVersion")?;
    (numbers(has)? < numbers(needs)?).then(|| {
        format!("It needs macOS {needs} or newer, and this Mac has {has}. You keep the version you have.")
    })
}

/// Unpacks and checks the new copy next to the old one. Nothing of the old one changes. `untar(archive, into)`, and
/// `check(new copy)` for what only the system can check (the code signature on macOS).
pub fn prepare(
    install: &Install,
    download: &Path,
    untar: impl Fn(&Path, &Path) -> io::Result<()>,
    check: impl Fn(&Path) -> io::Result<()>,
) -> io::Result<Staged> {
    let target = install
        .target()
        .ok_or_else(|| said("This copy came from a package. Install the new version yourself."))?;
    let scratch =
        beside(target, "new").ok_or_else(|| said("This copy of Savrion has no folder."))?;
    remove_any(&scratch)?;
    let result = (|| {
        if let Install::AppImage(_) = install {
            fs::copy(download, &scratch)?;
            fs::OpenOptions::new()
                .write(true)
                .open(&scratch)?
                .sync_all()?;
            // The copy must be the file that was checked.
            if super::here::sum_of(&mut fs::File::open(download)?)?
                != super::here::sum_of(&mut fs::File::open(&scratch)?)?
            {
                return Err(said("The copy of the new version came out different."));
            }
            keep_mode(target, &scratch)?;
        } else {
            fs::create_dir(&scratch)?;
            untar(download, &scratch)?;
        }
        if let Install::Bundle(_) = install {
            let app = scratch.join(APP);
            let plist = fs::read_to_string(app.join("Contents/Info.plist")).unwrap_or_default();
            if !real_dir(&app) || plist_value(&plist, "CFBundleIdentifier") != Some(ID) {
                return Err(said("The download doesn’t hold Savrion."));
            }
        }
        let staged = staged(install)
            .ok_or_else(|| said("The download doesn’t hold all files of Savrion."))?;
        check(&staged.new)?;
        Ok(staged)
    })();
    if result.is_err() {
        let _ = remove_any(&scratch);
    }
    result
}

/// The new AppImage gets the mode of the old one, and can run.
#[cfg(unix)]
fn keep_mode(old: &Path, new: &Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let mode = fs::metadata(old)?.permissions().mode() & 0o7777;
    fs::set_permissions(new, fs::Permissions::from_mode(mode | 0o100))
}

#[cfg(not(unix))]
fn keep_mode(_: &Path, _: &Path) -> io::Result<()> {
    Ok(())
}

/// Swaps the new copy in. On success the old one lies where the new one was. On failure everything is as before, or the
/// error says where the old copy is.
pub fn put_in_place(
    s: &Staged,
    exchange: impl Fn(&Path, &Path) -> io::Result<()>,
    rename: impl Fn(&Path, &Path) -> io::Result<()>,
) -> io::Result<()> {
    if real_file(&s.new) {
        // One file: a rename replaces it in one step.
        return rename(&s.new, &s.target);
    }
    if exchange(&s.new, &s.target).is_ok() {
        return Ok(());
    }
    let old = beside(&s.target, "old").ok_or_else(|| said("No folder"))?;
    remove_any(&old)?;
    rename(&s.target, &old)?;
    if let Err(e) = rename(&s.new, &s.target) {
        return match rename(&old, &s.target) {
            Ok(()) => Err(e),
            Err(back) => Err(said(format!(
                "{e}. The previous version is in {}: {back}",
                old.display()
            ))),
        };
    }
    // Where the new one was, so that removing the scratch removes it too.
    let _ = rename(&old, &s.new);
    Ok(())
}

/// Both names at once, in one step of the system.
#[cfg(target_os = "macos")]
fn exchange(a: &Path, b: &Path) -> io::Result<()> {
    use std::os::unix::ffi::OsStrExt;
    let (a, b) = (
        std::ffi::CString::new(a.as_os_str().as_bytes())?,
        std::ffi::CString::new(b.as_os_str().as_bytes())?,
    );
    // SAFETY: both names end with a 0.
    match unsafe { libc::renamex_np(a.as_ptr(), b.as_ptr(), libc::RENAME_SWAP) } {
        0 => Ok(()),
        _ => Err(io::Error::last_os_error()),
    }
}

#[cfg(target_os = "linux")]
fn exchange(a: &Path, b: &Path) -> io::Result<()> {
    use std::os::unix::ffi::OsStrExt;
    let (a, b) = (
        std::ffi::CString::new(a.as_os_str().as_bytes())?,
        std::ffi::CString::new(b.as_os_str().as_bytes())?,
    );
    // SAFETY: both names end with a 0. The system call, so that older C libraries without renameat2 work too.
    let done = unsafe {
        libc::syscall(
            libc::SYS_renameat2,
            libc::AT_FDCWD,
            a.as_ptr(),
            libc::AT_FDCWD,
            b.as_ptr(),
            libc::RENAME_EXCHANGE,
        )
    };
    if done == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
#[allow(dead_code)]
fn exchange(_: &Path, _: &Path) -> io::Result<()> {
    Err(io::ErrorKind::Unsupported.into())
}

/// Leftovers of an attempt that ended early. Only when they are older than a few minutes, so that a helper at work keeps
/// its files.
pub fn tidy(install: &Install) {
    let Some(target) = install.target() else {
        return;
    };
    for what in ["new", "old"] {
        let Some(path) = beside(target, what) else {
            continue;
        };
        let old = fs::symlink_metadata(&path)
            .and_then(|m| m.modified())
            .is_ok_and(|t| t.elapsed().is_ok_and(|e| e.as_secs() > 600));
        if old {
            let _ = remove_any(&path);
        }
    }
}

#[cfg(unix)]
mod system {
    use super::*;
    use crate::hidden;
    use std::os::unix::process::CommandExt;
    use std::process::{Child, Command, Stdio};

    fn run(c: &mut Command) -> io::Result<bool> {
        Ok(c.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()?
            .success())
    }

    pub fn untar(archive: &Path, into: &Path) -> io::Result<()> {
        let ok = run(hidden::command("tar")
            .arg("-xzf")
            .arg(archive)
            .arg("-C")
            .arg(into))?;
        ok.then_some(())
            .ok_or_else(|| said("The download couldn’t be unpacked."))
    }

    /// As packaging/mac/install.sh: the quarantine flag goes from this copy only, and the ad-hoc signature must hold.
    #[cfg(target_os = "macos")]
    pub fn check(app: &Path) -> io::Result<()> {
        // macOS itself would only say so once the old version is gone.
        let plist = fs::read_to_string(app.join("Contents/Info.plist")).unwrap_or_default();
        let has = crate::mac_profile::product_version();
        if let Some(why) = has.and_then(|has| too_old(&plist, &has)) {
            return Err(said(why));
        }
        let flag = "com.apple.quarantine";
        let mut find = hidden::command("/usr/bin/find");
        find.arg(app).args([
            "-xattrname",
            flag,
            "-exec",
            "/usr/bin/xattr",
            "-d",
            flag,
            "{}",
            "+",
        ]);
        if !run(&mut find)? {
            return Err(said(
                "The quarantine flag couldn’t be removed from the new version.",
            ));
        }
        let mut sign = hidden::command("/usr/bin/codesign");
        sign.args(["--verify", "--deep", "--strict"]).arg(app);
        run(&mut sign)?.then_some(()).ok_or_else(|| {
            said("The new version’s code signature is broken, so it wasn’t installed.")
        })
    }

    #[cfg(not(target_os = "macos"))]
    pub fn check(_: &Path) -> io::Result<()> {
        Ok(())
    }

    /// Its own session, so that closing a terminal that started Savrion doesn't end it.
    fn detached(c: &mut Command) -> &mut Command {
        // SAFETY: setsid is safe to call between fork and exec.
        unsafe {
            c.pre_exec(|| {
                libc::setsid();
                Ok(())
            })
        }
    }

    /// Unpacks, checks, and starts the helper. `how` as for Windows setup: `/R` opens Savrion again, `/TRAY` without a
    /// window. Savrion must end soon after; killing the helper before that changes nothing.
    pub fn start(download: &Path, target: &Path, how: &[&str]) -> io::Result<Child> {
        if let Some(Install::Deb(exe)) = detect()
            && exe.parent() == Some(target)
        {
            return start_deb(download, &exe, how);
        }
        let install = detect()
            .filter(|i| i.target() == Some(target))
            .ok_or_else(|| said("This copy of Savrion moved."))?;
        let staged = prepare(&install, download, untar, check)?;
        // The AppImage starts its own copy, outside the folder that goes away with this Savrion.
        let helper = match &install {
            Install::AppImage(file) => file.clone(),
            _ => std::env::current_exe()?,
        };
        let mut c = hidden::command(helper);
        c.arg(FINISH);
        if how.contains(&"/R") {
            c.arg("--open");
        }
        if how.contains(&"/TRAY") {
            c.arg(crate::startup::QUIET);
        }
        let child = detached(
            c.stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null()),
        )
        .spawn();
        let mut child = child.inspect_err(|_| {
            let _ = remove_any(&staged.scratch);
        })?;
        // The helper reads until this end closes, which is when Savrion is gone. It stays open until then.
        if let Some(end) = child.stdin.take() {
            std::mem::forget(end);
        }
        Ok(child)
    }

    /// Starts the helper for a .deb, which waits until Savrion is gone. See update/deb.rs.
    fn start_deb(download: &Path, exe: &Path, how: &[&str]) -> io::Result<Child> {
        super::super::deb::tools().ok_or_else(|| said("pkexec or apt-get isn’t there."))?;
        let mut c = hidden::command(exe);
        c.arg(FINISH).arg("--deb").arg(download);
        if how.contains(&"/R") {
            c.arg("--open");
        }
        if how.contains(&"/TRAY") {
            c.arg(crate::startup::QUIET);
        }
        let mut child = detached(
            c.stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null()),
        )
        .spawn()?;
        // As for the other helper: it waits until this end closes, which is when Savrion is gone.
        if let Some(end) = child.stdin.take() {
            std::mem::forget(end);
        }
        Ok(child)
    }

    /// The helper for a .deb, after Savrion is gone: gives the signed list and the file to the part that runs as root,
    /// after the user's password, and opens Savrion again, new or old. What it sends is checked there.
    fn finish_deb(file: &Path, open: bool, tray: bool) -> i32 {
        let _ = io::copy(&mut io::stdin().lock(), &mut io::sink());
        let Some(Install::Deb(exe)) = detect() else {
            return 2;
        };
        let done = install_deb(file, &exe);
        if open {
            let _ = relaunch(&Install::Deb(exe.clone()), &exe, tray);
        }
        i32::from(!done.unwrap_or(false))
    }

    /// Whether it was installed. The file can be changed by the user at any moment, so nothing is checked here: root does.
    fn install_deb(file: &Path, exe: &Path) -> io::Result<bool> {
        use super::super::deb;
        let tools = deb::tools().ok_or(io::ErrorKind::NotFound)?;
        if !deb::only_root_writes(exe) {
            return Ok(false);
        }
        let list = fs::read(file.with_file_name("ready.txt"))?;
        let mut from = fs::File::open(file)?;
        let mut child = hidden::command(tools.pkexec)
            .arg(exe)
            .arg(deb::ROOT)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        if let Some(mut to) = child.stdin.take() {
            // It breaks off when the user closes the password window. How pkexec ended says enough.
            let _ = deb::send(&mut to, &list, &mut from);
        }
        Ok(child.wait()?.success())
    }

    /// The helper. Returns the exit code.
    pub fn finish(args: &[String]) -> i32 {
        let open = args.iter().any(|a| a == "--open");
        let tray = args.iter().any(|a| a == crate::startup::QUIET);
        if let Some(at) = args.iter().position(|a| a == "--deb") {
            let Some(file) = args.get(at + 1) else {
                return 2;
            };
            return finish_deb(Path::new(file), open, tray);
        }
        // Savrion is gone when its end of stdin closes.
        let _ = io::copy(&mut io::stdin().lock(), &mut io::sink());
        let Some(install) = detect() else {
            return 2;
        };
        let done = match staged(&install) {
            Some(s) => put_in_place(&s, exchange, |a, b| fs::rename(a, b)),
            None => Err(said("Nothing to install")),
        };
        if let Some(target) = install.target() {
            for what in ["new", "old"] {
                if let Some(p) = beside(target, what) {
                    let _ = remove_any(&p);
                }
            }
            if open {
                let _ = relaunch(&install, target, tray);
            }
        }
        i32::from(done.is_err())
    }

    fn relaunch(install: &Install, target: &Path, tray: bool) -> io::Result<()> {
        let mut c = match install {
            Install::Bundle(_) => {
                let mut c = hidden::command("/usr/bin/open");
                c.arg(target);
                if tray {
                    c.args(["--args", crate::startup::QUIET]);
                }
                c
            }
            _ => {
                let program = match install {
                    Install::Folder(f) => f.join("savrion"),
                    _ => target.to_owned(),
                };
                let mut c = hidden::command(program);
                if tray {
                    c.arg(crate::startup::QUIET);
                }
                c
            }
        };
        detached(
            c.stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null()),
        )
        .spawn()?;
        Ok(())
    }
}

#[cfg(unix)]
pub use system::{finish, start};

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(root: &Path, files: &[&str]) {
        for f in files {
            let p = root.join(f);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(&p, f.as_bytes()).unwrap();
        }
    }

    const PLIST: &str = "<?xml version=\"1.0\"?><plist><dict><key>CFBundleIdentifier</key>\n  <string>dev.savrion.desktop</string><key>CFBundleShortVersionString</key><string>0.2.0</string></dict></plist>";

    #[test]
    fn a_mac_bundle_is_found_from_its_program() {
        let d = tempfile::tempdir().unwrap();
        let app = d.path().join("Applications/Savrion.app");
        tree(&app, &["Contents/MacOS/savrion", "Contents/Info.plist"]);
        let exe = app.join("Contents/MacOS/savrion");
        let yes = |_: &Path| true;
        assert_eq!(
            detect_with(true, &exe, None, None, yes),
            Some(Install::Bundle(app.clone()))
        );
        // A disk image or App Translocation: read-only.
        assert_eq!(
            detect_with(true, &exe, None, None, |_| false),
            Some(Install::Package)
        );
        // A build of its own, outside a bundle.
        let loose = d.path().join("target/release/savrion");
        tree(d.path(), &["target/release/savrion"]);
        assert_eq!(detect_with(true, &loose, None, None, yes), None);
        fs::remove_file(app.join("Contents/Info.plist")).unwrap();
        assert_eq!(detect_with(true, &exe, None, None, yes), None);
    }

    #[test]
    fn linux_copies_are_told_apart() {
        let d = tempfile::tempdir().unwrap();
        let yes = |_: &Path| true;
        // AppImage: only with both variables and the program inside its folder.
        let image = d.path().join("Apps/Savrion.AppImage");
        tree(d.path(), &["Apps/Savrion.AppImage"]);
        let mount = d.path().join("mount");
        let inner = mount.join("usr/bin/savrion");
        assert_eq!(
            detect_with(false, &inner, Some(&image), Some(&mount), yes),
            Some(Install::AppImage(image.clone()))
        );
        assert_eq!(
            detect_with(false, &inner, Some(&image), Some(&mount), |_| false),
            Some(Install::Package)
        );
        assert_eq!(
            detect_with(
                false,
                &inner,
                Some(&image),
                Some(&d.path().join("elsewhere")),
                yes
            ),
            None
        );
        assert_eq!(
            detect_with(
                false,
                &inner,
                Some(Path::new("Savrion.AppImage")),
                Some(&mount),
                yes
            ),
            None
        );
        // The folder of the .tar.gz.
        let folder = d.path().join("savrion");
        tree(
            &folder,
            &[
                "savrion",
                "savrion-engine",
                "LICENSE.txt",
                "third-party.txt",
            ],
        );
        let exe = folder.join("savrion");
        assert_eq!(
            detect_with(false, &exe, None, None, yes),
            Some(Install::Folder(folder.clone()))
        );
        assert_eq!(
            detect_with(false, &exe, None, None, |_| false),
            Some(Install::Package)
        );
        // A build of its own has the engine but not the licence files.
        let build = d.path().join("target/release");
        tree(&build, &["savrion", "savrion-engine"]);
        assert_eq!(
            detect_with(false, &build.join("savrion"), None, None, yes),
            None
        );
        assert_eq!(
            detect_with(false, &build.join("other"), None, None, yes),
            None
        );
    }

    #[test]
    fn names_beside_the_target() {
        assert_eq!(
            beside(Path::new("/Applications/Savrion.app"), "new").unwrap(),
            Path::new("/Applications/.Savrion.app.savrion-new")
        );
        assert_eq!(
            beside(Path::new("/home/a/Apps/Savrion.AppImage"), "old").unwrap(),
            Path::new("/home/a/Apps/.Savrion.AppImage.savrion-old")
        );
        assert_eq!(beside(Path::new("/"), "new"), None);
        assert_eq!(plist_value(PLIST, "CFBundleIdentifier"), Some(ID));
        assert_eq!(
            plist_value(PLIST, "CFBundleShortVersionString"),
            Some("0.2.0")
        );
        assert_eq!(plist_value(PLIST, "CFBundleName"), None);
    }

    #[test]
    fn a_mac_that_is_too_old_keeps_its_version_and_hears_why() {
        let needs = |v: &str| {
            format!("<dict><key>LSMinimumSystemVersion</key>\n<string>{v}</string></dict>")
        };
        for has in ["11.7.10", "13.2.1", "13", "10.15"] {
            let why = too_old(&needs("13.3.0"), has).unwrap();
            assert!(why.contains("macOS 13.3.0") && why.contains(has), "{why}");
        }
        for has in ["13.3", "13.3.0", "13.3.1", "13.10", "14", "26.1"] {
            assert_eq!(too_old(&needs("13.3.0"), has), None, "{has}");
        }
        // What can't be read stops nothing.
        assert_eq!(too_old(&needs("new"), "11.0"), None);
        assert_eq!(too_old(&needs("13.3"), ""), None);
        assert_eq!(too_old(PLIST, "11.0"), None);
    }

    /// Stands in for tar: copies a prepared folder.
    fn copy_tree(from: &Path) -> impl Fn(&Path, &Path) -> io::Result<()> + '_ {
        fn copy(a: &Path, b: &Path) -> io::Result<()> {
            for e in fs::read_dir(a)? {
                let e = e?;
                let to = b.join(e.file_name());
                if e.file_type()?.is_dir() {
                    fs::create_dir_all(&to)?;
                    copy(&e.path(), &to)?;
                } else {
                    fs::copy(e.path(), to)?;
                }
            }
            Ok(())
        }
        move |_: &Path, into: &Path| copy(from, into)
    }

    fn fine(_: &Path) -> io::Result<()> {
        Ok(())
    }

    fn no_exchange(_: &Path, _: &Path) -> io::Result<()> {
        Err(io::ErrorKind::Unsupported.into())
    }

    #[test]
    fn a_bundle_is_unpacked_beside_and_swapped_in() {
        let d = tempfile::tempdir().unwrap();
        let app = d.path().join("Savrion.app");
        tree(&app, &["Contents/MacOS/savrion", "Contents/old.txt"]);
        fs::write(app.join("Contents/Info.plist"), PLIST).unwrap();
        let archive = d.path().join("archive");
        tree(
            &archive,
            &[
                "Savrion.app/Contents/MacOS/savrion",
                "Savrion.app/Contents/new.txt",
            ],
        );
        fs::write(archive.join("Savrion.app/Contents/Info.plist"), PLIST).unwrap();
        let install = Install::Bundle(app.clone());
        let s = prepare(&install, Path::new("x"), copy_tree(&archive), fine).unwrap();
        assert_eq!(s.new, d.path().join(".Savrion.app.savrion-new/Savrion.app"));
        assert!(
            app.join("Contents/old.txt").is_file(),
            "nothing changed yet"
        );
        // The helper finds the same, later.
        assert_eq!(staged(&install), Some(s.clone()));
        put_in_place(&s, no_exchange, |a, b| fs::rename(a, b)).unwrap();
        assert!(app.join("Contents/new.txt").is_file() && !app.join("Contents/old.txt").exists());
        assert!(
            s.new.join("Contents/old.txt").is_file(),
            "the old one waits to be removed"
        );
        assert!(!beside(&app, "old").unwrap().exists());
    }

    #[test]
    fn a_bad_download_leaves_nothing_behind() {
        let d = tempfile::tempdir().unwrap();
        let app = d.path().join("Savrion.app");
        tree(&app, &["Contents/MacOS/savrion"]);
        let install = Install::Bundle(app.clone());
        let archive = d.path().join("archive");
        // Another program.
        tree(&archive, &["Savrion.app/Contents/MacOS/savrion"]);
        fs::write(
            archive.join("Savrion.app/Contents/Info.plist"),
            PLIST.replace(ID, "com.other"),
        )
        .unwrap();
        let e = prepare(&install, Path::new("x"), copy_tree(&archive), fine).unwrap_err();
        assert!(e.to_string().contains("doesn’t hold Savrion"), "{e}");
        assert!(!beside(&app, "new").unwrap().exists());
        // A broken signature, as the system says.
        fs::write(archive.join("Savrion.app/Contents/Info.plist"), PLIST).unwrap();
        let broken = |_: &Path| Err(said("signature"));
        assert!(prepare(&install, Path::new("x"), copy_tree(&archive), broken).is_err());
        assert!(!beside(&app, "new").unwrap().exists());
        // tar failed.
        let untar = |_: &Path, _: &Path| Err(said("tar"));
        assert!(prepare(&install, Path::new("x"), untar, fine).is_err());
        assert!(
            !beside(&app, "new").unwrap().exists() && app.join("Contents/MacOS/savrion").is_file()
        );
        assert!(prepare(&Install::Package, Path::new("x"), untar, fine).is_err());
    }

    #[test]
    fn a_folder_comes_back_when_the_second_rename_fails() {
        let d = tempfile::tempdir().unwrap();
        let folder = d.path().join("savrion");
        let all = [
            "savrion",
            "savrion-engine",
            "LICENSE.txt",
            "third-party.txt",
        ];
        tree(&folder, &all);
        tree(&folder, &["mine.txt"]);
        let archive = d.path().join("archive");
        // One folder inside the archive.
        tree(&archive.join("savrion-0.2.0"), &all);
        let install = Install::Folder(folder.clone());
        let s = prepare(&install, Path::new("x"), copy_tree(&archive), fine).unwrap();
        assert_eq!(s.new, d.path().join(".savrion.savrion-new/savrion-0.2.0"));
        let calls = std::cell::Cell::new(0);
        let second_fails = |a: &Path, b: &Path| {
            calls.set(calls.get() + 1);
            if calls.get() == 2 {
                Err(said("disk gone"))
            } else {
                fs::rename(a, b)
            }
        };
        let e = put_in_place(&s, no_exchange, second_fails).unwrap_err();
        assert_eq!(e.to_string(), "disk gone");
        assert!(folder.join("mine.txt").is_file(), "the old folder is back");
        assert!(!beside(&folder, "old").unwrap().exists());
        assert!(
            s.new.join("savrion").is_file(),
            "the new one is still beside"
        );
        // The first rename fails: nothing moved.
        assert!(put_in_place(&s, no_exchange, |_, _| Err(said("busy"))).is_err());
        assert!(folder.join("mine.txt").is_file());
        // Then it works.
        put_in_place(&s, no_exchange, |a, b| fs::rename(a, b)).unwrap();
        assert!(!folder.join("mine.txt").exists() && folder.join("savrion-engine").is_file());
    }

    #[test]
    fn a_folder_needs_all_its_files() {
        let d = tempfile::tempdir().unwrap();
        let folder = d.path().join("savrion");
        tree(&folder, &["savrion"]);
        let archive = d.path().join("archive");
        tree(&archive, &["savrion", "savrion-engine"]);
        let install = Install::Folder(folder.clone());
        assert!(prepare(&install, Path::new("x"), copy_tree(&archive), fine).is_err());
        assert!(!beside(&folder, "new").unwrap().exists());
        // Two folders: which one?
        let archive = d.path().join("two");
        let all = [
            "savrion",
            "savrion-engine",
            "LICENSE.txt",
            "third-party.txt",
        ];
        tree(&archive.join("a"), &all);
        tree(&archive.join("b"), &all);
        assert!(prepare(&install, Path::new("x"), copy_tree(&archive), fine).is_err());
    }

    #[test]
    fn an_appimage_is_copied_checked_and_renamed() {
        let d = tempfile::tempdir().unwrap();
        let image = d.path().join("Savrion.AppImage");
        fs::write(&image, b"old").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&image, fs::Permissions::from_mode(0o750)).unwrap();
        }
        let download = d.path().join("download");
        fs::write(&download, b"new version").unwrap();
        let install = Install::AppImage(image.clone());
        let never = |_: &Path, _: &Path| -> io::Result<()> { panic!("no tar for an AppImage") };
        let s = prepare(&install, &download, never, fine).unwrap();
        assert_eq!(s.new, d.path().join(".Savrion.AppImage.savrion-new"));
        assert_eq!(fs::read(&image).unwrap(), b"old");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(&s.new).unwrap().permissions().mode() & 0o777,
                0o750,
                "keeps +x"
            );
        }
        // A rename that fails changes nothing.
        assert!(put_in_place(&s, no_exchange, |_, _| Err(said("busy"))).is_err());
        assert_eq!(fs::read(&image).unwrap(), b"old");
        put_in_place(
            &s,
            |_, _| panic!("a file is renamed"),
            |a, b| fs::rename(a, b),
        )
        .unwrap();
        assert_eq!(fs::read(&image).unwrap(), b"new version");
        assert!(!s.new.exists());
    }

    #[test]
    fn leftovers_go_only_when_old() {
        let d = tempfile::tempdir().unwrap();
        let app = d.path().join("Savrion.app");
        tree(&app, &["Contents/MacOS/savrion"]);
        let new = beside(&app, "new").unwrap();
        tree(&new, &["Savrion.app/x"]);
        let install = Install::Bundle(app.clone());
        tidy(&install);
        assert!(new.exists(), "a helper may still be at work");
        tidy(&Install::Package);
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    #[test]
    fn the_system_swaps_two_folders_in_one_step() {
        let d = tempfile::tempdir().unwrap();
        let (a, b) = (d.path().join("a"), d.path().join("b"));
        tree(&a, &["one"]);
        tree(&b, &["two"]);
        // Some file systems have no exchange; then the two renames above are used.
        if exchange(&a, &b).is_ok() {
            assert!(a.join("two").is_file() && b.join("one").is_file());
        }
    }

    #[cfg(unix)]
    #[test]
    fn tar_unpacks_a_real_archive() {
        let d = tempfile::tempdir().unwrap();
        let src = d.path().join("src");
        tree(
            &src,
            &[
                "savrion/savrion",
                "savrion/savrion-engine",
                "savrion/LICENSE.txt",
                "savrion/third-party.txt",
            ],
        );
        let archive = d.path().join("a.tar.gz");
        let made = crate::hidden::command("tar")
            .arg("-czf")
            .arg(&archive)
            .arg("-C")
            .arg(&src)
            .arg("savrion")
            .status()
            .unwrap();
        assert!(made.success());
        let folder = d.path().join("installed/savrion");
        tree(
            &folder,
            &[
                "savrion",
                "savrion-engine",
                "LICENSE.txt",
                "third-party.txt",
                "old.txt",
            ],
        );
        let install = Install::Folder(folder.clone());
        let s = prepare(&install, &archive, system::untar, fine).unwrap();
        put_in_place(&s, exchange, |a, b| fs::rename(a, b)).unwrap();
        assert!(!folder.join("old.txt").exists() && folder.join("savrion-engine").is_file());
    }
}
