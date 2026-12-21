//! Updates use the signed lists attached to the latest GitHub release: one list for each platform, all signed with the same
//! offline key (docs/RELEASE.md).

/// The folder with the list and the setup programs, with `/` at the end. On GitHub:
/// `https://github.com/<owner>/<repository>/releases/latest/download/`
const RELEASES: &str = "https://github.com/savrion-app/savrion/releases/latest/download/";
/// The public half of every key that may sign a new version, as `node packaging/release.mjs key` prints it. Two at once only
/// while one takes over from the other.
const KEYS: &[&str] = &[
    "20a426e4cae15747d32d6e1c4aa6a00cb0c5d7bda60b4605ef152925721c856192d57911afe1bc5e414a97ab1ccbbf2f8b1d604ab9c3807eb558141da73e5399",
];

/// The keys inside this program, for the part of an update that runs as root.
#[cfg(unix)]
pub fn keys() -> Vec<String> {
    KEYS.iter().map(|k| (*k).to_owned()).collect()
}

#[derive(Clone)]
pub struct Source {
    pub at: String,
    pub keys: Vec<String>,
    /// How often it looks if there is something to do.
    pub every: std::time::Duration,
    /// Which list: `windows-x64`, `macos-arm64`, `macos-x64`, `linux-x64` (the .tar.gz), `linux-x64-appimage` or
    /// `linux-x64-deb`. See `release::PLATFORMS`.
    pub platform: &'static str,
}

impl Source {
    /// The list, next to the files of the release.
    pub fn list(&self) -> String {
        format!("{}.txt", self.platform)
    }
}

/// The platform of this program. `appimage`: it runs from an AppImage. `deb`: it was installed from the .deb.
pub fn platform(appimage: bool, deb: bool) -> Option<&'static str> {
    if cfg!(windows) {
        Some("windows-x64")
    } else if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        Some("macos-arm64")
    } else if cfg!(all(target_os = "macos", target_arch = "x86_64")) {
        Some("macos-x64")
    } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        Some(if appimage {
            "linux-x64-appimage"
        } else if deb {
            "linux-x64-deb"
        } else {
            "linux-x64"
        })
    } else {
        None
    }
}

/// None: there is nothing to look at. `appimage`: this copy runs from an AppImage. `deb`: from the .deb.
pub fn source(appimage: bool, deb: bool) -> Option<Source> {
    let platform = platform(appimage, deb)?;
    let usual = || {
        (!RELEASES.is_empty() && !KEYS.is_empty()).then(|| Source {
            at: RELEASES.into(),
            keys: KEYS.iter().map(|k| k.to_string()).collect(),
            every: std::time::Duration::from_secs(60),
            platform,
        })
    };
    tests(platform).or_else(usual)
}

/// `SAVRION_UPDATES` is `<address> <key> <milliseconds>`. Only in a test, so with its own data and its window out of sight, and
/// only from this computer itself.
fn tests(platform: &'static str) -> Option<Source> {
    let set = |name| std::env::var(name).ok().filter(|v| !v.is_empty());
    (set("SAVRION_DATA").is_some() && set("SAVRION_POS").is_some()).then_some(())?;
    let all = set("SAVRION_UPDATES")?;
    let mut parts = all.split(' ');
    let (at, key) = (parts.next()?, parts.next()?);
    at.starts_with("http://127.0.0.1:").then(|| Source {
        at: at.into(),
        keys: vec![key.into()],
        every: std::time::Duration::from_millis(
            parts.next().and_then(|n| n.parse().ok()).unwrap_or(1000),
        ),
        platform,
    })
}

#[cfg(test)]
mod tests {
    use super::platform;

    #[test]
    fn a_deb_reads_its_own_list() {
        if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
            assert_eq!(platform(false, false), Some("linux-x64"));
            assert_eq!(platform(true, false), Some("linux-x64-appimage"));
            assert_eq!(platform(false, true), Some("linux-x64-deb"));
        } else {
            // Only Linux has a .deb.
            assert_eq!(platform(false, true), platform(false, false));
        }
    }
}
