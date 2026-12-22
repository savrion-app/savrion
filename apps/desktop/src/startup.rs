//! Starting Savrion at sign-in, quietly in the tray, so automations run. Off until the user
//! chooses it. Windows uses the user's Run key, Linux their XDG autostart folder and a Mac a file for launchd.
//!
//! Where that line is kept goes through [`Kept`], so that a test never touches the real one.

use std::path::{Path, PathBuf};

#[cfg(target_os = "linux")]
#[path = "linux_startup.rs"]
mod linux;
#[cfg(any(target_os = "macos", test))]
#[path = "mac_startup.rs"]
mod mac;

/// Savrion starts without a window. It comes back from the tray.
pub const QUIET: &str = "--tray";
/// For the uninstaller: takes the line out and ends.
pub const CLEAN: &str = "--uninstall";

pub trait Kept {
    fn line(&self) -> Option<String>;
    fn keep(&self, line: Option<&str>) -> Result<(), String>;
    /// The user switched it off in the Task Manager or the settings of Windows. The line is still there then.
    fn refused(&self) -> bool;
    fn allow(&self);
    fn follows_moves(&self) -> bool {
        true
    }
}

/// Instead of the real one, as soon as the data of Savrion is somewhere else, as in every test.
struct InFile(PathBuf);

impl Kept for InFile {
    fn line(&self) -> Option<String> {
        std::fs::read_to_string(&self.0).ok()
    }
    fn keep(&self, line: Option<&str>) -> Result<(), String> {
        match line {
            Some(line) => std::fs::write(&self.0, line).map_err(|e| e.to_string()),
            None if self.0.exists() => std::fs::remove_file(&self.0).map_err(|e| e.to_string()),
            None => Ok(()),
        }
    }
    fn refused(&self) -> bool {
        false
    }
    fn allow(&self) {}
}

/// None: this system can't do it yet.
pub fn kept(data: &Path) -> Option<Box<dyn Kept>> {
    let test = ["SAVRION_DATA", "SAVRION_POS"];
    if cfg!(test) || test.iter().any(|t| std::env::var_os(t).is_some()) {
        return Some(Box::new(InFile(data.join("startup.txt"))));
    }
    #[cfg(windows)]
    return Some(Box::new(real::Registry));
    #[cfg(target_os = "linux")]
    return linux::user();
    #[cfg(target_os = "macos")]
    return mac::user();
    #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
    None
}

/// What starts Savrion the next time. An AppImage runs from a folder that is gone when it ends, so there it's the file itself.
pub fn program() -> std::io::Result<PathBuf> {
    #[cfg(target_os = "linux")]
    if let Some(file) = linux::appimage() {
        return Ok(file);
    }
    std::env::current_exe()
}

fn line(exe: &Path) -> String {
    format!("\"{}\" {QUIET}", exe.display())
}

pub fn on(k: &dyn Kept) -> bool {
    k.line().is_some() && !k.refused()
}

pub fn set(k: &dyn Kept, exe: &Path, on: bool) -> Result<(), String> {
    if on {
        #[cfg(target_os = "linux")]
        if exe.to_str().is_none() {
            return Err("The program folder name isn't valid text.".into());
        }
        k.keep(Some(&line(exe)))?;
        k.allow();
        return Ok(());
    }
    k.keep(None)?;
    k.allow();
    Ok(())
}

/// Savrion was moved, so the line points at nothing. A second Savrion elsewhere leaves the line of the first alone.
pub fn follow(k: &dyn Kept, exe: &Path) {
    if !k.follows_moves() {
        return;
    }
    let Some(old) = k.line() else { return };
    let there = old.strip_prefix('"').and_then(|l| l.split('"').next());
    if there.is_none_or(|p| !Path::new(p).exists()) {
        let _ = k.keep(Some(&line(exe)));
    }
}

#[cfg(windows)]
mod real {
    use super::Kept;
    use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
    use windows_sys::Win32::System::Registry::{
        HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_BINARY, RRF_RT_REG_SZ, RegDeleteKeyValueW,
        RegGetValueW, RegSetKeyValueW,
    };

    pub struct Registry;

    const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    /// Where Windows remembers what the user switched off. An odd first number means off.
    const ASKED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
    const NAME: &str = "Savrion";

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain([0]).collect()
    }

    fn read(key: &str, kind: u32) -> Option<Vec<u8>> {
        let (key, name) = (wide(key), wide(NAME));
        let mut bytes = vec![0u8; 4096];
        let mut len = bytes.len() as u32;
        // SAFETY: both names end with a 0, and `len` is the size of `bytes`.
        let r = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                name.as_ptr(),
                kind,
                std::ptr::null_mut(),
                bytes.as_mut_ptr().cast(),
                &mut len,
            )
        };
        bytes.truncate(len as usize);
        (r == ERROR_SUCCESS).then_some(bytes)
    }

    fn remove(key: &str) -> Result<(), String> {
        let (key, name) = (wide(key), wide(NAME));
        // SAFETY: both end with a 0.
        match unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr()) } {
            ERROR_SUCCESS | ERROR_FILE_NOT_FOUND => Ok(()),
            e => Err(std::io::Error::from_raw_os_error(e as i32).to_string()),
        }
    }

    impl Kept for Registry {
        fn line(&self) -> Option<String> {
            let bytes = read(RUN, RRF_RT_REG_SZ)?;
            let all: Vec<u16> = bytes
                .chunks_exact(2)
                .map(|b| u16::from_le_bytes([b[0], b[1]]))
                .take_while(|c| *c != 0)
                .collect();
            Some(String::from_utf16_lossy(&all))
        }

        fn keep(&self, line: Option<&str>) -> Result<(), String> {
            let Some(line) = line else { return remove(RUN) };
            let (key, name, value) = (wide(RUN), wide(NAME), wide(line));
            // SAFETY: all three end with a 0, and the length is that of `value` in bytes.
            let r = unsafe {
                RegSetKeyValueW(
                    HKEY_CURRENT_USER,
                    key.as_ptr(),
                    name.as_ptr(),
                    REG_SZ,
                    value.as_ptr().cast(),
                    (value.len() * 2) as u32,
                )
            };
            match r {
                ERROR_SUCCESS => Ok(()),
                e => Err(std::io::Error::from_raw_os_error(e as i32).to_string()),
            }
        }

        fn refused(&self) -> bool {
            read(ASKED, RRF_RT_REG_BINARY).is_some_and(|b| b.first().is_some_and(|f| f & 1 == 1))
        }

        fn allow(&self) {
            let _ = remove(ASKED);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_off_until_chosen_and_leaves_nothing_behind() {
        let dir = tempfile::tempdir().unwrap();
        // A test never gets the real one.
        let k = kept(dir.path()).unwrap();
        let exe = dir.path().join("my apps").join("savrion.exe");
        std::fs::create_dir_all(exe.parent().unwrap()).unwrap();
        std::fs::write(&exe, "").unwrap();
        assert!(!on(&*k));
        follow(&*k, &exe);
        assert!(!on(&*k), "only the user switches it on");
        set(&*k, &exe, true).unwrap();
        assert!(on(&*k));
        assert_eq!(k.line().unwrap(), format!("\"{}\" --tray", exe.display()));
        // Another Savrion leaves it alone, until this one is gone.
        let other = dir.path().join("other.exe");
        follow(&*k, &other);
        assert_eq!(k.line().unwrap(), line(&exe));
        std::fs::remove_file(&exe).unwrap();
        follow(&*k, &other);
        assert_eq!(k.line().unwrap(), line(&other));
        set(&*k, &other, false).unwrap();
        set(&*k, &other, false).unwrap();
        assert!(!on(&*k) && std::fs::read_dir(dir.path()).unwrap().count() == 1);
    }
}
