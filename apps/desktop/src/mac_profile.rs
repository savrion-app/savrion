//! Main and detached windows must agree about which WebKit store owns their drafts.

use std::io;
use std::path::Path;
use tauri::{Manager, Runtime, WebviewWindowBuilder};

pub struct Profile(Option<[u8; 16]>);

impl Profile {
    pub fn new(data: &Path) -> io::Result<Self> {
        // Keep existing Mac users' drafts in the original default WebKit store.
        if std::env::var_os("SAVRION_DATA").is_none_or(|v| v.is_empty()) {
            return Ok(Self(None));
        }
        let version = product_version();
        check(version.as_deref())?;
        identifier(data).map(|id| Self(Some(id)))
    }

    pub fn apply<'a, R: Runtime, M: Manager<R>>(
        &self,
        window: WebviewWindowBuilder<'a, R, M>,
    ) -> WebviewWindowBuilder<'a, R, M> {
        match self.0 {
            Some(id) => window.profile_identifier(id),
            None => window,
        }
    }
}

// Wry silently uses the default store on older systems. Don't open a separate
// profile there, even briefly, or it can read and overwrite the user's drafts.
fn check(version: Option<&str>) -> io::Result<()> {
    let major = version.and_then(|v| v.split('.').next()?.parse::<u32>().ok());
    if major.is_some_and(|n| n >= 14) {
        return Ok(());
    }
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "A separate Savrion data folder needs macOS 14 or later.",
    ))
}

/// Of macOS, such as `14.2.1`.
pub fn product_version() -> Option<String> {
    let mut bytes = [0u8; 64];
    let mut len = bytes.len();
    // SAFETY: the name is terminated, the output fits len bytes and no new value is supplied.
    let rc = unsafe {
        libc::sysctlbyname(
            c"kern.osproductversion".as_ptr(),
            bytes.as_mut_ptr().cast(),
            &mut len,
            std::ptr::null_mut(),
            0,
        )
    };
    if rc != 0 {
        return None;
    }
    let text = std::ffi::CStr::from_bytes_until_nul(&bytes).ok()?;
    Some(text.to_str().ok()?.to_owned())
}

// WebKit stores the data outside Savrion's own directory. Include the directory's
// birth time so a fresh folder at a previous test path doesn't inherit old data.
fn identifier(data: &Path) -> io::Result<[u8; 16]> {
    use std::os::unix::ffi::OsStrExt;
    let path = data.canonicalize()?;
    let born = path
        .metadata()?
        .created()?
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(io::Error::other)?;
    let mut key = path.as_os_str().as_bytes().to_vec();
    key.extend(born.as_nanos().to_be_bytes());
    let len = u32::try_from(key.len()).map_err(io::Error::other)?;
    let mut digest = [0u8; 32];
    // CommonCrypto's one-shot SHA-256 is part of libSystem on macOS.
    unsafe extern "C" {
        fn CC_SHA256(data: *const libc::c_void, len: u32, digest: *mut u8) -> *mut u8;
    }
    // SAFETY: key has exactly len readable bytes and SHA-256 writes 32 bytes.
    if unsafe { CC_SHA256(key.as_ptr().cast(), len, digest.as_mut_ptr()) }.is_null() {
        return Err(io::Error::other("Could not identify this Savrion profile."));
    }
    let mut id = [0u8; 16];
    id.copy_from_slice(&digest[..16]);
    Ok(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unknown_or_older_version_cannot_silently_share_the_default_store() {
        for version in [
            None,
            Some(""),
            Some("unknown"),
            Some("13.6.1"),
            Some("10.16"),
        ] {
            assert!(check(version).is_err());
        }
        for version in ["14.0", "15.1.1", "26.0"] {
            assert!(check(Some(version)).is_ok());
        }
    }

    #[test]
    fn detached_windows_and_restarts_share_only_their_own_profile() {
        let parent = tempfile::tempdir().unwrap();
        let first = tempfile::tempdir_in(parent.path()).unwrap();
        let second = tempfile::tempdir_in(parent.path()).unwrap();
        let main = identifier(first.path()).unwrap();
        assert_eq!(main, identifier(&first.path().join(".")).unwrap());
        std::fs::write(first.path().join("window.json"), "{}").unwrap();
        assert_eq!(main, identifier(first.path()).unwrap());
        assert_ne!(main, identifier(second.path()).unwrap());
        assert!(identifier(&first.path().join("missing")).is_err());
    }
}
