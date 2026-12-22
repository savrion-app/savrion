//! A setup that was cut off halfway, by a power cut or a crash. Setup moves every new file in place of the old one in one go,
//! `savrion.exe` last, and keeps the old ones in `.savrion-old` until it's done. So as long as the new `savrion.exe` still lies in
//! `.savrion-new`, the old version counts, and its other files come back.

use std::fs;
use std::path::Path;

const MAIN: &str = "savrion.exe";
const OTHERS: [&str; 5] = [
    "savrion-engine.exe",
    "uninstall.exe",
    "LICENSE.txt",
    "third-party.txt",
    SPEECH,
];
/// Savrion works without it, only the microphone is gone. So it isn't asked for in what is whole.
const SPEECH: &str = "savrion-dictation.exe";

fn linked(info: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        std::os::windows::fs::MetadataExt::file_attributes(info) & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        info.is_symlink()
    }
}

// Setup creates the backup directory before replacing any installed file and
// removes it only after recovery or a complete swap. If staging failed earlier,
// leave the conflict alone and let a complete installation start normally.
fn intact(program: &Path) -> bool {
    matches!(
        fs::symlink_metadata(program.join(".savrion-old")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound
    ) && OTHERS.into_iter().chain([MAIN]).all(|name| {
        match fs::symlink_metadata(program.join(name)) {
            Ok(i) => i.is_file() && !linked(&i),
            Err(e) => name == SPEECH && e.kind() == std::io::ErrorKind::NotFound,
        }
    })
}

/// Only with the lock of the window: setup holds it while it works.
pub fn mend(program: &Path) -> std::io::Result<()> {
    let (new, old) = (program.join(".savrion-new"), program.join(".savrion-old"));
    let mut found = false;
    for folder in [&old, &new] {
        let info = match fs::symlink_metadata(folder) {
            Ok(info) => info,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e),
        };
        if folder == &new && info.is_file() && !linked(&info) && intact(program) {
            return Ok(());
        }
        if linked(&info) || !info.is_dir() {
            return Err(std::io::Error::other("Unexpected setup folder"));
        }
        found = true;
    }
    if !found {
        return Ok(());
    }
    let marker = new.join("installing");
    let info = match fs::symlink_metadata(&marker) {
        Ok(info) => info,
        Err(e)
            if e.kind() == std::io::ErrorKind::NotFound
                && !old.try_exists()?
                && fs::read_dir(&new)?.next().is_none() =>
        {
            return Ok(());
        }
        Err(_) if intact(program) => return Ok(()),
        Err(e) => return Err(e),
    };
    if linked(&info) {
        return Err(std::io::Error::other("Unexpected setup marker"));
    }
    if !info.is_file()
        || info.len() != 13
        || !fs::read(&marker).is_ok_and(|bytes| bytes == b"Savrion setup")
    {
        if intact(program) {
            return Ok(());
        }
        return Err(std::io::Error::other("Unrecognized setup folder"));
    }
    let halfway = new.join(MAIN).try_exists()?;
    for name in OTHERS.iter().filter(|_| halfway) {
        if old.join(name).try_exists()? && !new.join(name).try_exists()? {
            // Keep the remaining backups and marker on error. Retry before launching any engine.
            computer::rename(old.join(name), program.join(name))?;
        }
    }
    // By name: the user may have chosen a folder with other things in it. First the old ones, because without those there is
    // nothing left to put back.
    let _ = fs::remove_file(old.join("copy"));
    for folder in [&old, &new] {
        for name in OTHERS.iter().chain([&MAIN]) {
            let _ = fs::remove_file(folder.join(name));
        }
        if folder == &new {
            if !fs::read_dir(folder)?.all(|f| f.is_ok_and(|f| f.file_name() == "installing")) {
                return Ok(());
            }
            let _ = fs::remove_file(&marker);
        }
        if let Err(e) = fs::remove_dir(folder)
            && e.kind() != std::io::ErrorKind::NotFound
        {
            return Ok(());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn installed(top: &Path) {
        for name in OTHERS.into_iter().chain([MAIN]) {
            fs::write(top.join(name), "installed").unwrap();
        }
    }

    #[test]
    fn staging_conflict_preserves_the_complete_install_and_unrelated_files() {
        let dir = tempfile::tempdir().unwrap();
        let top = dir.path();
        let new = top.join(".savrion-new");
        fs::write(&new, "mine").unwrap();
        assert!(mend(top).is_err());
        installed(top);
        mend(top).unwrap();
        // The program for speech can be gone, and Savrion still starts.
        fs::remove_file(top.join(SPEECH)).unwrap();
        mend(top).unwrap();
        assert_eq!(fs::read_to_string(&new).unwrap(), "mine");
        fs::remove_file(&new).unwrap();
        fs::create_dir(&new).unwrap();
        fs::write(new.join(MAIN), "mine").unwrap();
        mend(top).unwrap();
        fs::write(new.join("installing"), "unknown").unwrap();
        mend(top).unwrap();
        assert_eq!(fs::read_to_string(new.join(MAIN)).unwrap(), "mine");
        fs::create_dir(top.join(".savrion-old")).unwrap();
        assert!(mend(top).is_err());
        assert_eq!(fs::read_to_string(top.join(MAIN)).unwrap(), "installed");
    }

    #[cfg(windows)]
    #[test]
    fn staging_conflict_with_locked_marker_does_not_prevent_startup() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = tempfile::tempdir().unwrap();
        let top = dir.path();
        installed(top);
        let new = top.join(".savrion-new");
        fs::create_dir(&new).unwrap();
        let marker = new.join("installing");
        fs::write(&marker, "Savrion setup").unwrap();
        let lock = fs::File::options()
            .read(true)
            .share_mode(0)
            .open(&marker)
            .unwrap();
        mend(top).unwrap();
        fs::create_dir(top.join(".savrion-old")).unwrap();
        assert!(mend(top).is_err());
        drop(lock);
        assert_eq!(fs::read_to_string(marker).unwrap(), "Savrion setup");
    }

    #[test]
    fn recovery_requires_the_setup_marker() {
        for marker in [None, Some("not setup"), Some("Savrion setup\nother")] {
            let dir = tempfile::tempdir().unwrap();
            let top = dir.path();
            let old = top.join(".savrion-old");
            let new = top.join(".savrion-new");
            fs::create_dir(&old).unwrap();
            fs::create_dir(&new).unwrap();
            fs::write(old.join("LICENSE.txt"), "mine").unwrap();
            fs::write(new.join(MAIN), "mine").unwrap();
            fs::write(top.join("LICENSE.txt"), "installed").unwrap();
            if let Some(text) = marker {
                fs::write(new.join("installing"), text).unwrap();
            }
            assert!(mend(top).is_err());
            assert_eq!(
                fs::read_to_string(top.join("LICENSE.txt")).unwrap(),
                "installed"
            );
            assert_eq!(fs::read_to_string(old.join("LICENSE.txt")).unwrap(), "mine");
            assert!(new.join(MAIN).exists());
        }
    }

    #[cfg(windows)]
    #[test]
    fn staging_conflict_with_locked_leftover_keeps_the_installed_version() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = tempfile::tempdir().unwrap();
        let top = dir.path();
        installed(top);
        let new = top.join(".savrion-new");
        fs::create_dir(&new).unwrap();
        fs::write(new.join("installing"), "Savrion setup").unwrap();
        let leftover = new.join("LICENSE.txt");
        fs::write(&leftover, "new").unwrap();
        let lock = fs::File::options()
            .read(true)
            .share_mode(0)
            .open(&leftover)
            .unwrap();
        mend(top).unwrap();
        assert!(new.join("installing").exists());
        drop(lock);
        mend(top).unwrap();
        assert!(!new.exists());
        assert_eq!(
            fs::read_to_string(top.join("LICENSE.txt")).unwrap(),
            "installed"
        );
    }

    #[cfg(windows)]
    #[test]
    fn cleanup_can_retry_after_the_old_version_is_unlocked() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = tempfile::tempdir().unwrap();
        let top = dir.path();
        let old = top.join(".savrion-old");
        let new = top.join(".savrion-new");
        fs::create_dir(&old).unwrap();
        fs::create_dir(&new).unwrap();
        fs::write(new.join("installing"), "Savrion setup").unwrap();
        fs::write(old.join(OTHERS[0]), "old").unwrap();
        fs::write(top.join(OTHERS[0]), "new").unwrap();
        let lock = fs::File::options()
            .read(true)
            .share_mode(0)
            .open(old.join(OTHERS[0]))
            .unwrap();
        mend(top).unwrap();
        assert!(new.join("installing").exists());
        drop(lock);
        mend(top).unwrap();
        assert!(!old.exists() && !new.exists());
        assert_eq!(fs::read_to_string(top.join(OTHERS[0])).unwrap(), "new");
    }

    #[test]
    fn recovery_never_cleans_a_linked_folder() {
        for name in [".savrion-new", ".savrion-old"] {
            let dir = tempfile::tempdir().unwrap();
            let other = tempfile::tempdir().unwrap();
            let file = other.path().join("LICENSE.txt");
            fs::write(&file, "another project").unwrap();
            let link = dir.path().join(name);
            computer::link_folder(&link, other.path()).unwrap();
            let result = mend(dir.path());
            if link.exists() {
                computer::unlink_folder(&link).unwrap();
            }
            assert!(result.is_err());
            assert_eq!(fs::read_to_string(file).unwrap(), "another project");
        }
    }

    #[test]
    fn a_failed_restore_keeps_both_versions_until_retry() {
        let dir = tempfile::tempdir().unwrap();
        let top = dir.path();
        let engine = OTHERS[0];
        let backup = top.join(".savrion-old").join(engine);
        let marker = top.join(".savrion-new").join(MAIN);
        fs::create_dir(backup.parent().unwrap()).unwrap();
        fs::create_dir(marker.parent().unwrap()).unwrap();
        fs::write(marker.with_file_name("installing"), "Savrion setup").unwrap();
        fs::write(&backup, "old").unwrap();
        fs::write(&marker, "new").unwrap();
        fs::create_dir(top.join(engine)).unwrap();
        assert!(mend(top).is_err());
        assert_eq!(fs::read_to_string(&backup).unwrap(), "old");
        assert!(marker.exists());
        fs::remove_dir(top.join(engine)).unwrap();
        mend(top).unwrap();
        assert_eq!(fs::read_to_string(top.join(engine)).unwrap(), "old");
        assert!(!marker.exists());
    }

    /// Every place where a setup can be cut off.
    #[test]
    fn wherever_setup_was_cut_off_all_files_are_of_one_version() {
        let order: Vec<&str> = OTHERS.iter().copied().chain([MAIN]).collect();
        // `unpacked` new files are there, `kept` old ones have their second name, `moved` are in place.
        let all = order.len();
        let cuts = (0..=all)
            .map(|n| (n, 0, 0))
            .chain((0..=all).map(|n| (all, n, 0)))
            .chain((0..=all).map(|n| (all, all, n)));
        for (unpacked, kept, moved) in cuts {
            let dir = tempfile::tempdir().unwrap();
            let (d, new, old) = (
                dir.path(),
                dir.path().join(".savrion-new"),
                dir.path().join(".savrion-old"),
            );
            fs::create_dir(&new).unwrap();
            fs::create_dir(&old).unwrap();
            fs::write(new.join("installing"), "Savrion setup").unwrap();
            for (i, name) in order.iter().enumerate() {
                fs::write(d.join(name), "old").unwrap();
                if i < unpacked {
                    fs::write(new.join(name), "new").unwrap();
                }
                if i < kept {
                    fs::hard_link(d.join(name), old.join(name)).unwrap();
                }
                if i < moved {
                    fs::rename(new.join(name), d.join(name)).unwrap();
                }
            }
            mend(d).unwrap();
            let want = if moved == all { "new" } else { "old" };
            for name in &order {
                assert_eq!(
                    fs::read_to_string(d.join(name)).unwrap(),
                    want,
                    "{name} after {unpacked} {kept} {moved}"
                );
            }
            assert!(!old.exists() && !new.exists(), "{unpacked} {kept} {moved}");
        }
    }
}
