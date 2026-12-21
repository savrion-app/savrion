//! Where the engine and the window find each other. `apps/desktop` uses this file too.

use std::path::{Path, PathBuf};

fn var(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

#[cfg(not(unix))]
pub fn data() -> PathBuf {
    let folder = var("SAVRION_DATA").unwrap_or_else(|| {
        var("LOCALAPPDATA")
            .unwrap_or_else(std::env::temp_dir)
            .join("Savrion")
    });
    std::path::absolute(&folder).unwrap_or(folder)
}

/// The window calls this first, so it can show why it can't start.
#[cfg(unix)]
pub fn checked_data() -> Result<PathBuf, String> {
    static DATA: std::sync::OnceLock<Result<PathBuf, String>> = std::sync::OnceLock::new();
    DATA.get_or_init(|| {
        private_data(var("SAVRION_DATA"), var("HOME"))
            .map_err(|why| format!("Savrion can't open a private data folder. {why}"))
    })
    .clone()
}

/// Both programs call this before writing a log, taking a lock or reading the engine address.
#[cfg(unix)]
pub fn data() -> PathBuf {
    checked_data().unwrap_or_else(|why| {
        eprintln!("{why}");
        std::process::exit(1)
    })
}

/// The existing part of a path without links, then the missing rest.
/// A home behind a link (automounted, network or relocated) is normal. From
/// here on only the real folders are checked and used, so a link can't change later.
#[cfg(unix)]
fn without_links(path: &Path) -> std::io::Result<PathBuf> {
    let (mut at, mut rest) = (path, vec![]);
    loop {
        match std::fs::canonicalize(at) {
            Ok(real) => return Ok(rest.into_iter().rev().fold(real, |p, name| p.join(name))),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                rest.push(at.file_name().ok_or_else(denied)?);
                at = at.parent().ok_or(e)?;
            }
            Err(e) => return Err(e),
        }
    }
}

#[cfg(unix)]
fn denied() -> std::io::Error {
    std::io::Error::new(
        std::io::ErrorKind::PermissionDenied,
        "Choose a private Savrion folder without shared files or links.",
    )
}

#[cfg(unix)]
fn current_user() -> libc::uid_t {
    // SAFETY: geteuid has no arguments or preconditions.
    unsafe { libc::geteuid() }
}

#[cfg(unix)]
fn private_data(given: Option<PathBuf>, home: Option<PathBuf>) -> std::io::Result<PathBuf> {
    use std::fs::{self, DirBuilder, OpenOptions, Permissions};
    use std::io::{Error, ErrorKind};
    use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};

    let explicit = given.is_some();
    let data = match given {
        Some(path) => std::path::absolute(path)?,
        None => home
            .filter(|p| p.is_absolute())
            .ok_or_else(|| Error::new(ErrorKind::NotFound, "Set HOME or SAVRION_DATA."))?
            .join(".savrion"),
    };
    let user = current_user();
    let parent = data.parent().ok_or_else(denied)?;
    // Remove a trailing slash, which would let the system follow a final link despite O_NOFOLLOW.
    let data = parent.join(data.file_name().ok_or_else(denied)?);
    // Both clients use the first UTF-8 line of the address file for the Unix socket path.
    // Check before creating even a parent, including paths that backtrack out of it.
    if data.to_str().is_none_or(|s| s.contains(['\n', '\r', '\0']))
        || data
            .components()
            .any(|c| c == std::path::Component::ParentDir)
    {
        return Err(Error::new(
            ErrorKind::InvalidInput,
            "Choose a folder with a single-line UTF-8 path and no .. components.",
        ));
    }
    let parent = without_links(parent)?;
    let data = parent.join(data.file_name().ok_or_else(denied)?);
    let parent = parent.as_path();
    // Let this target's Unix socket implementation check the full byte length
    // before creating folders or changing permissions on an existing profile.
    std::os::unix::net::SocketAddr::from_pathname(data.join("engine.sock"))?;
    let create = |path: &Path| match DirBuilder::new().mode(0o700).create(path) {
        Err(e) if e.kind() != ErrorKind::AlreadyExists => Err(e),
        _ => Ok(()),
    };
    // Check each parent before creating anything inside it. A sticky directory like /tmp
    // protects its users' entries, provided the next entry belongs to us or the system.
    for path in parent.ancestors().collect::<Vec<_>>().into_iter().rev() {
        let entry = match fs::symlink_metadata(path) {
            Err(e) if explicit && e.kind() == ErrorKind::NotFound => {
                create(path)?;
                fs::symlink_metadata(path)?
            }
            other => other?,
        };
        if entry.uid() != user && entry.uid() != 0 {
            return Err(denied());
        }
        // A link to an owned directory can hide a writable ancestor. Allow only the system
        // aliases used for temporary folders on macOS, with their actual parents checked too.
        let base = if entry.is_symlink() {
            if entry.uid() != 0 || (path != Path::new("/tmp") && path != Path::new("/var")) {
                return Err(denied());
            }
            let private = fs::symlink_metadata("/private")?;
            let target = Path::new("/private").join(path.file_name().ok_or_else(denied)?);
            if !private.is_dir()
                || private.uid() != 0
                || private.mode() & 0o022 != 0
                || Path::new("/").join(fs::read_link(path)?) != target
            {
                return Err(denied());
            }
            fs::symlink_metadata(target)?
        } else {
            entry
        };
        let home = !explicit && path == parent;
        if !base.is_dir()
            || (base.uid() != user && (home || base.uid() != 0))
            || (base.mode() & 0o022 != 0 && (home || base.mode() & 0o1000 == 0))
        {
            return Err(denied());
        }
    }
    create(&data)?;
    exact_spelling(&data)?;
    let dir = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW)
        .open(&data)?;
    let info = dir.metadata()?;
    if info.uid() != user || info.mode() & 0o700 != 0o700 || info.mode() & 0o022 != 0 {
        return Err(denied());
    }
    let migrate = info.mode() & 0o077 != 0;
    if migrate && (explicit || info.mode() & 0o7000 != 0) {
        return Err(denied());
    }
    check_entries(&data, user, migrate)?;
    if migrate {
        dir.set_permissions(Permissions::from_mode(0o700))?;
    }
    Ok(data)
}

/// An existing .Savrion can answer a lookup for .savrion on some volumes.
/// Check the actual directory entry without guessing a case or normalization rule.
#[cfg(unix)]
fn exact_spelling(path: &Path) -> std::io::Result<()> {
    let name = path.file_name().ok_or_else(denied)?;
    for entry in std::fs::read_dir(path.parent().ok_or_else(denied)?)? {
        if entry?.file_name() == name {
            return Ok(());
        }
    }
    Err(denied())
}

/// Inspect direct entries without opening their contents or walking into project checkouts.
/// A private root alone won't stop a pre-existing link from redirecting a log or lock.
#[cfg(unix)]
fn check_entries(data: &Path, user: libc::uid_t, migrate: bool) -> std::io::Result<()> {
    use std::fs;
    use std::os::unix::fs::{FileTypeExt, MetadataExt};

    // A name that resolves but was absent from the listing can alias another entry.
    // Check startup and draft locations before an existing profile can be changed.
    let mut missing = std::collections::HashSet::from([
        "engine.lock",
        "engine.log",
        "engine.address",
        "window.lock",
        "window.name",
        "window.json",
        "windows.json",
        "format.json",
        "format-copy.json",
        "started.json",
        "list.jsonl",
        "closed.once",
        "outside.txt",
    ]);
    #[cfg(target_os = "linux")]
    missing.extend(["accounts.json", "allowed.json"]);
    let directories = [
        "chats",
        "files",
        "copies",
        "webview",
        "browser",
        "update",
        #[cfg(target_os = "linux")]
        "accounts",
        #[cfg(target_os = "linux")]
        "aside",
        #[cfg(target_os = "linux")]
        "auto",
    ];
    missing.extend(directories);
    let (mut empty, mut list, mut chats, mut started) = (true, false, false, true);
    for entry in fs::read_dir(data)? {
        let entry = entry?;
        let info = match fs::symlink_metadata(entry.path()) {
            // A running engine can replace its temporary files while a window starts.
            Err(e) if !migrate && e.kind() == std::io::ErrorKind::NotFound => continue,
            other => other?,
        };
        let name = entry.file_name();
        let regular = info.is_file() && info.nlink() == 1;
        let kind = if name == "engine.sock" {
            // The listener removes its previous socket before binding.
            info.file_type().is_socket() && info.nlink() == 1
        } else if let Some(slot) = name.to_str().filter(|s| missing.remove(*s)) {
            if directories.contains(&slot) {
                info.is_dir()
            } else {
                regular
            }
        } else {
            info.is_dir() || regular
        };
        if !kind || info.uid() != user || (migrate && info.mode() & 0o022 != 0) {
            return Err(denied());
        }
        empty = false;
        list |= name == "list.jsonl" && info.is_file();
        chats |= name == "chats" && info.is_dir();
        // An engine that started once and stopped leaves only these.
        started &= name == "engine.log" || name == "engine.lock";
    }
    // Tighten an old default only when empty or recognizable as an existing chat store.
    if migrate && !empty && !(list && chats) && !started {
        return Err(denied());
    }
    for slot in missing {
        match fs::symlink_metadata(data.join(slot)) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            _ => return Err(denied()),
        }
    }
    // Use the listener's spelling too. The filesystem may ignore case.
    socket_present(data)?;
    Ok(())
}

#[cfg(unix)]
pub fn socket_present(data: &Path) -> std::io::Result<bool> {
    use std::os::unix::fs::{FileTypeExt, MetadataExt};
    let info = match std::fs::symlink_metadata(data.join("engine.sock")) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        other => other?,
    };
    if !info.file_type().is_socket() || info.uid() != current_user() || info.nlink() != 1 {
        return Err(denied());
    }
    Ok(true)
}

/// A copied address may still point to the running engine of the original profile.
#[cfg(unix)]
pub fn local_socket(data: &Path, name: &str) -> std::io::Result<()> {
    if data.join("engine.sock").as_os_str() != std::ffi::OsStr::new(name) || !socket_present(data)?
    {
        return Err(denied());
    }
    Ok(())
}

/// The engine writes its pipe name and a fresh secret on separate lines when ready.
pub fn address(data: &Path) -> PathBuf {
    data.join("engine.address")
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::{PermissionsExt, symlink};

    fn mode(path: &Path) -> u32 {
        fs::metadata(path).unwrap().permissions().mode() & 0o777
    }

    fn set_mode(path: &Path, mode: u32) {
        fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
    }

    fn sandbox() -> tempfile::TempDir {
        // Linkless, as Savrion returns it (/var is a link on macOS).
        let tmp = tempfile::tempdir_in(fs::canonicalize(std::env::temp_dir()).unwrap()).unwrap();
        set_mode(tmp.path(), 0o700);
        tmp
    }

    #[test]
    fn no_shared_fallback_without_a_home() {
        assert!(private_data(None, None).is_err());
        assert!(private_data(None, Some("relative".into())).is_err());
    }

    #[test]
    fn explicit_data_needs_no_home_and_is_created_private() {
        let tmp = sandbox();
        let data = tmp.path().join("nested/data");
        assert_eq!(private_data(Some(data.clone()), None).unwrap(), data);
        assert_eq!(mode(&data), 0o700);
        assert!(private_data(Some(data), None).is_ok());
    }

    #[test]
    fn old_default_folder_becomes_private_without_losing_chats() {
        let tmp = sandbox();
        let home = tmp.path();
        let data = home.join(".savrion");
        fs::create_dir(&data).unwrap();
        fs::create_dir(data.join("chats")).unwrap();
        fs::write(data.join("list.jsonl"), "synthetic").unwrap();
        fs::write(data.join("chat"), "kept").unwrap();
        for (name, bits) in [("chats", 0o755), ("list.jsonl", 0o644), ("chat", 0o644)] {
            set_mode(&data.join(name), bits);
        }
        set_mode(&data, 0o755);
        assert_eq!(private_data(None, Some(home.into())).unwrap(), data);
        assert_eq!(mode(&data), 0o700);
        assert_eq!(fs::read_to_string(data.join("chat")).unwrap(), "kept");
        assert_eq!(private_data(None, Some(home.into())).unwrap(), data);
        assert_eq!(
            fs::read_to_string(data.join("list.jsonl")).unwrap(),
            "synthetic"
        );
    }

    #[test]
    fn unrelated_or_incomplete_folders_keep_their_mode_and_contents() {
        let tmp = sandbox();
        let data = tmp.path().join(".savrion");
        fs::create_dir(&data).unwrap();
        fs::write(data.join("list.jsonl"), "kept").unwrap();
        set_mode(&data.join("list.jsonl"), 0o644);
        set_mode(&data, 0o755);
        assert!(private_data(None, Some(tmp.path().into())).is_err());
        assert_eq!(mode(&data), 0o755);
        assert_eq!(fs::read_to_string(data.join("list.jsonl")).unwrap(), "kept");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn profile_migration_validates_recovery_accounts_and_automation_paths() {
        let tmp = sandbox();
        let data = tmp.path().join(".savrion");
        fs::create_dir_all(data.join("chats")).unwrap();
        fs::write(data.join("list.jsonl"), "synthetic").unwrap();
        set_mode(&data, 0o755);
        set_mode(&data.join("chats"), 0o755);
        set_mode(&data.join("list.jsonl"), 0o644);
        for name in ["accounts", "aside", "auto"] {
            let file = data.join(name);
            fs::write(&file, "keep").unwrap();
            set_mode(&file, 0o644);
            assert!(private_data(None, Some(tmp.path().into())).is_err());
            assert_eq!(mode(&data), 0o755);
            assert_eq!(fs::read_to_string(&file).unwrap(), "keep");
            fs::remove_file(&file).unwrap();
            fs::create_dir(&file).unwrap();
            set_mode(&file, 0o700);
        }
        for name in ["accounts.json", "allowed.json"] {
            let dir = data.join(name);
            fs::create_dir(&dir).unwrap();
            set_mode(&dir, 0o700);
            assert!(private_data(None, Some(tmp.path().into())).is_err());
            assert_eq!(mode(&data), 0o755);
            fs::remove_dir(&dir).unwrap();
        }
        assert_eq!(private_data(None, Some(tmp.path().into())).unwrap(), data);
        assert_eq!(mode(&data), 0o700);
    }

    #[test]
    fn unsafe_migration_stops_before_chmod() {
        let tmp = sandbox();
        let data = tmp.path().join(".savrion");
        fs::create_dir_all(data.join("chats")).unwrap();
        fs::write(data.join("list.jsonl"), "kept").unwrap();
        set_mode(&data.join("list.jsonl"), 0o644);
        set_mode(&data.join("chats"), 0o777);
        set_mode(&data, 0o755);
        assert!(private_data(None, Some(tmp.path().into())).is_err());
        assert_eq!(mode(&data), 0o755);
        assert_eq!(mode(&data.join("chats")), 0o777);
        set_mode(&data.join("chats"), 0o755);
        symlink(tmp.path(), data.join("webview")).unwrap();
        assert!(private_data(None, Some(tmp.path().into())).is_err());
        assert_eq!(mode(&data), 0o755);
        assert_eq!(fs::read_to_string(data.join("list.jsonl")).unwrap(), "kept");
    }

    #[test]
    fn private_roots_still_reject_redirected_startup_files() {
        let tmp = sandbox();
        let data = tmp.path().join("data");
        private_data(Some(data.clone()), None).unwrap();
        let outside = tmp.path().join("kept");
        fs::write(&outside, "unchanged").unwrap();
        for name in [
            "engine.log",
            "engine.address",
            "window.lock",
            "webview",
            "chats",
        ] {
            let link = data.join(name);
            symlink(&outside, &link).unwrap();
            assert!(private_data(Some(data.clone()), None).is_err());
            fs::remove_file(link).unwrap();
        }
        fs::hard_link(&outside, data.join("engine.lock")).unwrap();
        assert!(private_data(Some(data), None).is_err());
        assert_eq!(fs::read_to_string(outside).unwrap(), "unchanged");
    }

    #[test]
    fn only_a_socket_can_occupy_the_listener_path() {
        let tmp = sandbox();
        let path = tmp.path().join("engine.sock");
        assert!(!socket_present(tmp.path()).unwrap());
        fs::write(&path, "kept").unwrap();
        assert!(private_data(Some(tmp.path().into()), None).is_err());
        assert!(socket_present(tmp.path()).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "kept");
        fs::remove_file(&path).unwrap();
        let _socket = std::os::unix::net::UnixListener::bind(path).unwrap();
        assert!(socket_present(tmp.path()).unwrap());
        assert!(private_data(Some(tmp.path().into()), None).is_ok());
    }

    #[test]
    fn a_copied_profile_cannot_connect_back_to_the_source() {
        let source = sandbox();
        let copy = sandbox();
        let path = source.path().join("engine.sock");
        let name = path.to_str().unwrap();
        let _socket = std::os::unix::net::UnixListener::bind(&path).unwrap();
        assert!(local_socket(source.path(), name).is_ok());
        assert!(local_socket(copy.path(), name).is_err());
        let local = copy.path().join("engine.sock");
        let local_name = local.to_str().unwrap();
        symlink(&path, &local).unwrap();
        assert!(local_socket(copy.path(), local_name).is_err());
        fs::remove_file(&local).unwrap();
        let _other = std::os::unix::net::UnixListener::bind(&local).unwrap();
        assert!(local_socket(copy.path(), name).is_err());
        assert!(local_socket(copy.path(), local_name).is_ok());
    }

    #[test]
    fn a_parent_link_cannot_bypass_a_writable_ancestor() {
        let tmp = sandbox();
        let shared = tmp.path().join("shared");
        let target = shared.join("target");
        fs::create_dir_all(&target).unwrap();
        set_mode(&shared, 0o777);
        set_mode(&target, 0o700);
        let link = tmp.path().join("link");
        symlink(&target, &link).unwrap();
        assert!(private_data(Some(link.join("data")), None).is_err());
        assert!(!target.join("data").exists());
    }

    #[test]
    fn invalid_address_paths_fail_before_creating_a_parent() {
        use std::os::unix::ffi::OsStrExt;
        let tmp = sandbox();
        let parent = tmp.path().join("missing");
        for name in [b"../elsewhere".as_slice(), b"a\nb", b"a\rb", b"bad\xff"] {
            let path = parent.join(std::ffi::OsStr::from_bytes(name));
            assert!(private_data(Some(path), None).is_err());
            assert!(!parent.exists());
        }
    }

    #[test]
    fn a_different_default_spelling_keeps_its_mode() {
        let tmp = sandbox();
        let other = tmp.path().join(".Savrion");
        fs::create_dir(&other).unwrap();
        set_mode(&other, 0o755);
        let folded = tmp.path().join(".savrion").try_exists().unwrap();
        let result = private_data(None, Some(tmp.path().into()));
        assert_eq!(result.is_err(), folded);
        assert_eq!(mode(&other), 0o755);
        assert_eq!(fs::read_dir(&other).unwrap().count(), 0);
    }

    #[test]
    fn differently_spelled_startup_files_are_left_alone() {
        for name in ["engine.lock", "engine.address", "window.json", "list.jsonl"] {
            let tmp = sandbox();
            let other = tmp.path().join(name.to_ascii_uppercase());
            fs::write(&other, "kept").unwrap();
            let folded = tmp.path().join(name).try_exists().unwrap();
            let result = private_data(Some(tmp.path().into()), None);
            assert_eq!(result.is_err(), folded);
            assert_eq!(fs::read_to_string(other).unwrap(), "kept");
        }
    }

    #[test]
    fn a_directory_in_a_file_slot_stops_migration() {
        let tmp = sandbox();
        let data = tmp.path().join(".savrion");
        fs::create_dir_all(data.join("chats")).unwrap();
        fs::write(data.join("list.jsonl"), "kept").unwrap();
        fs::create_dir(data.join("window.json")).unwrap();
        set_mode(&data, 0o755);
        assert!(private_data(None, Some(tmp.path().into())).is_err());
        assert_eq!(mode(&data), 0o755);
        assert!(data.join("window.json").is_dir());
    }

    #[test]
    fn migration_preserves_special_mode_bits() {
        let tmp = sandbox();
        let data = tmp.path().join(".savrion");
        fs::create_dir(&data).unwrap();
        set_mode(&data, 0o1755);
        assert!(private_data(None, Some(tmp.path().into())).is_err());
        assert_eq!(
            fs::metadata(&data).unwrap().permissions().mode() & 0o7777,
            0o1755
        );
    }

    #[test]
    fn unusable_socket_name_does_not_create_parents() {
        let tmp = sandbox();
        let missing = tmp.path().join("missing");
        let data = missing.join("é".repeat(64));
        assert!(private_data(Some(data), None).is_err());
        assert!(!missing.exists());
    }

    #[test]
    fn neither_a_link_nor_a_shared_folder_is_taken_over() {
        let tmp = sandbox();
        let target = tmp.path().join("other");
        fs::create_dir(&target).unwrap();
        set_mode(&target, 0o755);
        let data = tmp.path().join(".savrion");
        symlink(&target, &data).unwrap();
        assert!(private_data(None, Some(tmp.path().into())).is_err());
        assert_eq!(mode(&target), 0o755);
        set_mode(&target, 0o700);
        assert!(private_data(Some(data.join("")), None).is_err());
        assert!(private_data(Some(data), None).is_err());
        set_mode(&target, 0o777);
        assert!(private_data(Some(target.clone()), None).is_err());
        assert_eq!(mode(&target), 0o777);
    }

    #[test]
    fn an_explicit_folder_keeps_its_permissions_even_when_too_open() {
        let tmp = sandbox();
        let data = tmp.path().join("not-private");
        fs::create_dir(&data).unwrap();
        set_mode(&data, 0o755);
        assert!(private_data(Some(data.clone()), None).is_err());
        assert_eq!(mode(&data), 0o755);
    }

    #[test]
    fn a_regular_file_is_left_alone() {
        let tmp = sandbox();
        let data = tmp.path().join(".savrion");
        fs::write(&data, "kept").unwrap();
        set_mode(&data, 0o700);
        assert!(private_data(None, Some(tmp.path().into())).is_err());
        assert_eq!(fs::read_to_string(data).unwrap(), "kept");
    }

    #[test]
    fn a_home_behind_a_link_is_accepted_and_used_without_the_link() {
        let tmp = sandbox();
        let real = tmp.path().join("real-home");
        fs::create_dir(&real).unwrap();
        set_mode(&real, 0o700);
        let home = tmp.path().join("home");
        symlink(&real, &home).unwrap();
        let data = private_data(None, Some(home.clone())).unwrap();
        assert_eq!(data, fs::canonicalize(&real).unwrap().join(".savrion"));
        assert_eq!(mode(&data), 0o700);
        let explicit = private_data(Some(home.join("nested/data")), None).unwrap();
        assert_eq!(
            explicit,
            fs::canonicalize(&real).unwrap().join("nested/data")
        );
    }

    #[test]
    fn an_old_folder_with_only_a_log_and_lock_becomes_private() {
        let tmp = sandbox();
        let data = tmp.path().join(".savrion");
        fs::create_dir(&data).unwrap();
        for name in ["engine.log", "engine.lock"] {
            fs::write(data.join(name), "").unwrap();
            set_mode(&data.join(name), 0o644);
        }
        set_mode(&data, 0o755);
        assert!(private_data(None, Some(tmp.path().into())).is_ok());
        assert_eq!(mode(&data), 0o700);
    }

    #[test]
    fn a_writable_home_cannot_redirect_the_data() {
        let tmp = sandbox();
        let home = tmp.path().join("shared");
        fs::create_dir(&home).unwrap();
        set_mode(&home, 0o777);
        assert!(private_data(None, Some(home.clone())).is_err());
        assert!(!home.join(".savrion").exists());
        assert!(private_data(Some(home.join("nested/data")), None).is_err());
        assert!(!home.join("nested").exists());
    }
}
